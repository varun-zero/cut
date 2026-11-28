import React, { useEffect, useMemo, useRef, useState } from 'react';
import { queryAudioLevels } from '../core/commands';
import { BUILTIN_COMPOSITIONS } from '../core/compositions';
import { formatTimecode, getClipParamAtFrame } from '../core/keyframes';
import type { Command, ProjectState } from '../core/types';
import {
  normalizedLevelToDb,
  parseTimecodeToFrame,
  type PreviewQuality,
  type PreviewZoom,
} from '../core/uiHelpers';
import { preloadAssetImages, renderProjectFrame } from '../engine/compositor';
import { BrowserSandboxStage } from './BrowserSandboxStage';
import {
  IconFastForward,
  IconLoop,
  IconMarkIn,
  IconMarkOut,
  IconPause,
  IconPlay,
  IconRewind,
  IconRuleGrid,
  IconRuler,
  IconSafeGuides,
  IconScopes,
  IconSkipBack,
  IconSkipForward,
  IconStepBack,
  IconStepForward,
  IconTransform,
} from './Icons';

interface PreviewViewportProps {
  project: ProjectState;
  isPlaying: boolean;
  playbackRate: number;
  loopEnabled: boolean;
  showScopes: boolean;
  onToggleScopes: () => void;
  onTogglePlay: () => void;
  onShuttle: (dir: -1 | 0 | 1) => void;
  onToggleLoop: () => void;
  onDispatch: (cmd: Command) => void;
}

const DB_TICKS = [0, -6, -12, -24, -48];

export const PreviewViewport: React.FC<PreviewViewportProps> = ({
  project,
  isPlaying,
  playbackRate,
  loopEnabled,
  showScopes,
  onToggleScopes,
  onTogglePlay,
  onShuttle,
  onToggleLoop,
  onDispatch,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const scopeCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const stageContainerRef = useRef<HTMLDivElement | null>(null);
  const [stageSize, setStageSize] = useState<{ w: number; h: number }>({ w: 0, h: 0 });
  const [showSafeGuides, setShowSafeGuides] = useState(false);
  const [showGrid, setShowGrid] = useState(false);
  const [showRulers, setShowRulers] = useState(false);
  const [showTransformBox, setShowTransformBox] = useState(true);
  const [zoom, setZoom] = useState<PreviewZoom>('fit');
  const [quality, setQuality] = useState<PreviewQuality>('full');
  const [imagesTick, setImagesTick] = useState(0);

  useEffect(() => {
    const el = stageContainerRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      setStageSize({ w: rect.width, h: rect.height });
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Editable timecode state
  const [editingTc, setEditingTc] = useState(false);
  const [tcDraft, setTcDraft] = useState('');
  const tcInputRef = useRef<HTMLInputElement | null>(null);

  // Peak hold state for stereo dB meter
  const [peakHold, setPeakHold] = useState<{ l: number; r: number }>({ l: 0.45, r: 0.4 });

  // Interactive transform pan on canvas
  const dragLayerRef = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(null);

  const selectedClip = project.clips.find((c) => c.id === project.selectedClipId) ?? null;
  const isVertical = project.config.aspectLabel === '9:16';

  useEffect(() => {
    preloadAssetImages(project, () => setImagesTick((t) => t + 1));
  }, [project.assets]);

  useEffect(() => {
    if (editingTc) {
      tcInputRef.current?.focus();
      tcInputRef.current?.select();
    }
  }, [editingTc]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d', { willReadFrequently: showScopes });
    if (!ctx) return;

    const qualityScale = quality === 'full' ? 1 : quality === 'half' ? 0.5 : 0.25;
    const baseW = isVertical ? 540 : 960;
    const baseH = isVertical ? 960 : 540;
    const renderW = Math.round(baseW * qualityScale);
    const renderH = Math.round(baseH * qualityScale);

    if (canvas.width !== renderW || canvas.height !== renderH) {
      canvas.width = renderW;
      canvas.height = renderH;
    }

    renderProjectFrame(ctx, project, project.playheadFrame, renderW, renderH, {
      showSafeGuides,
      showGrid,
    });

    // Draw real RGB parade / waveform scope from rendered canvas when Scopes enabled
    if (showScopes && scopeCanvasRef.current) {
      const sCanvas = scopeCanvasRef.current;
      const sCtx = sCanvas.getContext('2d');
      if (sCtx) {
        const sw = 240;
        const sh = 92;
        if (sCanvas.width !== sw || sCanvas.height !== sh) {
          sCanvas.width = sw;
          sCanvas.height = sh;
        }
        sCtx.fillStyle = '#10100F';
        sCtx.fillRect(0, 0, sw, sh);

        // IRE graticule lines (0, 25, 50, 75, 100)
        sCtx.strokeStyle = 'rgba(236,234,228,0.12)';
        sCtx.lineWidth = 1;
        for (const frac of [0.15, 0.38, 0.62, 0.85]) {
          const gy = Math.round(frac * sh) + 0.5;
          sCtx.beginPath();
          sCtx.moveTo(0, gy);
          sCtx.lineTo(sw, gy);
          sCtx.stroke();
        }

        try {
          const imgData = ctx.getImageData(0, 0, renderW, renderH).data;
          const cols = 72;
          const thirdW = sw / 3;
          const colors = ['rgba(224,98,88,0.75)', 'rgba(84,186,124,0.75)', 'rgba(92,152,216,0.75)'];

          for (let ch = 0; ch < 3; ch++) {
            sCtx.fillStyle = colors[ch];
            const offsetX = ch * thirdW + 4;
            const channelW = thirdW - 8;
            for (let c = 0; c < cols; c++) {
              const srcX = Math.floor((c / cols) * renderW);
              const px = offsetX + (c / cols) * channelW;
              for (let r = 0; r < 18; r++) {
                const srcY = Math.floor((r / 18) * renderH);
                const idx = (srcY * renderW + srcX) * 4 + ch;
                const val = imgData[idx] / 255;
                const py = sh - 6 - val * (sh - 12);
                sCtx.fillRect(px, py, 1.5, 1.5);
              }
            }
          }
        } catch {
          // Safe fallback if canvas is tainted by external CORS media
        }
      }
    }
  }, [project, showSafeGuides, showGrid, showScopes, quality, isVertical, imagesTick]);

  const audioMeters = queryAudioLevels(project, project.playheadFrame);
  const leftLevel = Math.max(0.04, Math.min(0.98, audioMeters.normalizedLevel));
  const rightLevel = Math.max(0.03, Math.min(0.96, leftLevel * 0.92));

  useEffect(() => {
    setPeakHold((prev) => ({
      l: Math.max(leftLevel, prev.l * 0.96),
      r: Math.max(rightLevel, prev.r * 0.96),
    }));
  }, [leftLevel, rightLevel, project.playheadFrame]);

  const leftPct = Math.round(leftLevel * 100);
  const rightPct = Math.round(rightLevel * 100);
  const peakLPct = Math.min(98, Math.round(peakHold.l * 100));
  const peakRPct = Math.min(98, Math.round(peakHold.r * 100));
  const lufsReadout =
    audioMeters.momentaryLufs > -55
      ? `${audioMeters.momentaryLufs.toFixed(1)}`
      : `${normalizedLevelToDb(leftLevel).toFixed(0)}`;

  const commitTimecode = () => {
    const parsed = parseTimecodeToFrame(tcDraft, project.config.fps, project.totalFrames);
    if (parsed !== null) {
      onDispatch({ type: 'set_playhead', frame: parsed });
    }
    setEditingTc(false);
  };

  const canDragSelected =
    showTransformBox &&
    selectedClip &&
    selectedClip.kind !== 'audio' &&
    project.playheadFrame >= selectedClip.startFrame &&
    project.playheadFrame < selectedClip.startFrame + selectedClip.durationFrames;

  const inFrame = project.inFrame ?? 0;
  const outFrame = project.outFrame ?? project.totalFrames;

  const activeBrowserComps = useMemo(() => {
    const orderedTracks = [...project.tracks].reverse();
    const layers: Array<{
      clipId: string;
      name: string;
      code: string;
      css: string;
      localFrame: number;
      props: Record<string, unknown>;
      config: { width: number; height: number; fps: number; durationInFrames: number };
      x: number;
      y: number;
      scale: number;
      rotation: number;
      opacity: number;
      blendMode: React.CSSProperties['mixBlendMode'];
    }> = [];

    for (const track of orderedTracks) {
      if (!track.visible || track.kind === 'audio') continue;
      for (const clip of project.clips) {
        if (
          clip.trackId !== track.id ||
          clip.disabled ||
          clip.kind !== 'comp' ||
          !clip.compConfig
        ) {
          continue;
        }
        const tpl = BUILTIN_COMPOSITIONS.find((t) => t.id === clip.compConfig?.templateId);
        const runtime = clip.compConfig.runtime ?? tpl?.runtime ?? 'canvas';
        if (runtime !== 'browser') continue;
        if (
          project.playheadFrame < clip.startFrame ||
          project.playheadFrame >= clip.startFrame + clip.durationFrames
        ) {
          continue;
        }
        const localFrame = Math.max(
          0,
          Math.floor((project.playheadFrame - clip.startFrame) * (clip.speed || 1))
        );
        const x = getClipParamAtFrame(clip, 'x', project.playheadFrame);
        const y = getClipParamAtFrame(clip, 'y', project.playheadFrame);
        const scale = getClipParamAtFrame(clip, 'scale', project.playheadFrame);
        const rotation = getClipParamAtFrame(clip, 'rotation', project.playheadFrame);
        const opacity = getClipParamAtFrame(clip, 'opacity', project.playheadFrame);
        layers.push({
          clipId: clip.id,
          name: clip.name,
          code: clip.compConfig.customScript ?? tpl?.sourceCode ?? '',
          css: clip.compConfig.customCss ?? tpl?.defaultCss ?? '',
          localFrame,
          props: { ...(tpl?.defaultProps ?? {}), ...(clip.compConfig.props ?? {}) },
          config: {
            width: project.config.width,
            height: project.config.height,
            fps: project.config.fps,
            durationInFrames: clip.durationFrames,
          },
          x,
          y,
          scale,
          rotation,
          opacity,
          blendMode:
            clip.blendMode === 'normal'
              ? 'normal'
              : (clip.blendMode as React.CSSProperties['mixBlendMode']),
        });
      }
    }
    return layers;
  }, [project.tracks, project.clips, project.playheadFrame, project.config]);

  const fitBox = (() => {
    const pad = showRulers ? 28 : 20;
    const availW = Math.max(120, stageSize.w - pad);
    const availH = Math.max(80, stageSize.h - pad);
    const aspect = project.config.width / Math.max(1, project.config.height);
    if (stageSize.w === 0 || stageSize.h === 0) return null;
    let w = availW;
    let h = w / aspect;
    if (h > availH) {
      h = availH;
      w = h * aspect;
    }
    return { w: Math.floor(w), h: Math.floor(h) };
  })();

  return (
    <section
      aria-label="Program Viewer"
      className="@container flex-1 min-w-0 min-h-0 bg-[var(--surface-panel)] flex flex-col overflow-hidden select-none"
    >
      {/* Viewer Top Strip (32px: compact resolution badge + icon-only view/scope toggles) */}
      <div className="h-8 px-2.5 bg-[var(--surface-elevated)] border-b border-[var(--border)] flex items-center justify-between gap-2 shrink-0 overflow-hidden">
        <div className="flex items-center gap-1.5 min-w-0 overflow-hidden">
          <span
            title={`${project.config.width}×${project.config.height} · ${project.config.fps} fps · Render cache ready`}
            className="h-5 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)] text-[10px] font-mono tabular-nums text-[var(--text-secondary)] inline-flex items-center whitespace-nowrap"
          >
            {isVertical
              ? `${project.config.width}p ${project.config.fps}`
              : `${project.config.height}p ${project.config.fps}`}
          </span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {/* Zoom Dropdown */}
          <select
            aria-label="Viewer zoom"
            value={String(zoom)}
            onChange={(e) => {
              const v = e.target.value;
              setZoom(v === 'fit' ? 'fit' : (Number(v) as PreviewZoom));
            }}
            className="h-6 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)] text-[11px] font-mono text-[var(--text-primary)] outline-none cursor-pointer"
          >
            <option value="fit" className="bg-[var(--surface-elevated)]">Fit</option>
            <option value="0.25" className="bg-[var(--surface-elevated)]">25%</option>
            <option value="0.5" className="bg-[var(--surface-elevated)]">50%</option>
            <option value="1" className="bg-[var(--surface-elevated)]">100%</option>
            <option value="2" className="bg-[var(--surface-elevated)]">200%</option>
          </select>

          {/* Quality Dropdown */}
          <select
            aria-label="Playback resolution"
            value={quality}
            onChange={(e) => setQuality(e.target.value as PreviewQuality)}
            className="h-6 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)] text-[11px] text-[var(--text-secondary)] outline-none cursor-pointer"
          >
            <option value="full" className="bg-[var(--surface-elevated)]">Full</option>
            <option value="half" className="bg-[var(--surface-elevated)]">½</option>
            <option value="quarter" className="bg-[var(--surface-elevated)]">¼</option>
          </select>

          {/* Aspect Switch */}
          <button
            type="button"
            onClick={() =>
              onDispatch({ type: isVertical ? 'reframe_16_9' : 'reframe_9_16' })
            }
            aria-label="Switch aspect ratio"
            title="Toggle 16:9 / 9:16"
            className="h-6 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[10px] font-mono tabular-nums text-[var(--text-primary)] cut-transition"
          >
            {project.config.aspectLabel}
          </button>

          <span className="h-3.5 w-px bg-[var(--border)] mx-0.5" aria-hidden="true" />

          {/* Icon-Only Overlay & Scope Toggles */}
          <button
            type="button"
            onClick={() => setShowTransformBox((v) => !v)}
            aria-label="Transform handles"
            aria-pressed={showTransformBox}
            title="Transform handles"
            className={`w-6 h-6 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              showTransformBox
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconTransform size={13} />
          </button>
          <button
            type="button"
            onClick={() => setShowSafeGuides((v) => !v)}
            aria-label="Safe-area guides"
            aria-pressed={showSafeGuides}
            title="Safe-area guides"
            className={`w-6 h-6 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              showSafeGuides
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconSafeGuides size={13} />
          </button>
          <button
            type="button"
            onClick={() => setShowGrid((v) => !v)}
            aria-label="Rule-of-thirds grid"
            aria-pressed={showGrid}
            title="Rule-of-thirds grid"
            className={`w-6 h-6 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              showGrid
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconRuleGrid size={13} />
          </button>
          <button
            type="button"
            onClick={() => setShowRulers((v) => !v)}
            aria-label="Viewport rulers"
            aria-pressed={showRulers}
            title="Viewport rulers"
            className={`w-6 h-6 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              showRulers
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconRuler size={13} />
          </button>
          <button
            type="button"
            onClick={onToggleScopes}
            aria-label="RGB Parade scopes"
            aria-pressed={showScopes}
            title="RGB Parade Scopes"
            className={`w-6 h-6 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              showScopes
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconScopes size={13} />
          </button>
        </div>
      </div>

      {/* Main Stage (Maximized Video Frame + Calibrated Broadcast Stereo dB Meter) */}
      <div className="flex-1 min-h-0 bg-[var(--surface-bg)] flex overflow-hidden relative">
        {/* Optional Top & Left Viewport Rulers */}
        {showRulers && (
          <>
            <div
              aria-hidden="true"
              className="absolute top-0 left-4 right-14 h-4 bg-[var(--surface-elevated)] border-b border-[var(--border)] z-20 flex items-end justify-between px-4 text-[8px] font-mono tabular-nums text-[var(--text-tertiary)]"
            >
              <span>0</span>
              <span>480</span>
              <span>960</span>
              <span>1440</span>
              <span>1920</span>
            </div>
            <div
              aria-hidden="true"
              className="absolute top-4 left-0 bottom-0 w-4 bg-[var(--surface-elevated)] border-r border-[var(--border)] z-20 flex flex-col items-center justify-between py-4 text-[8px] font-mono tabular-nums text-[var(--text-tertiary)]"
            >
              <span>0</span>
              <span>540</span>
              <span>1080</span>
            </div>
          </>
        )}

        {/* Video Frame Container (Pixel-exact aspect fit — zero void, exact transform handle wrap) */}
        <div
          ref={stageContainerRef}
          className={`flex-1 min-w-0 min-h-0 flex items-center justify-center overflow-auto relative ${
            showRulers ? 'pt-5 pl-5 pr-2 pb-2' : 'p-2.5'
          }`}
        >
          <div
            style={
              fitBox
                ? {
                    width: zoom === 'fit' ? fitBox.w : Math.round(fitBox.w * zoom),
                    height: zoom === 'fit' ? fitBox.h : Math.round(fitBox.h * zoom),
                  }
                : undefined
            }
            className={`relative shrink-0 ${
              fitBox ? '' : isVertical ? 'h-full aspect-[9/16]' : 'w-full aspect-video max-h-full'
            }`}
          >
            <canvas
              ref={canvasRef}
              data-testid="preview-canvas"
              data-frame={project.playheadFrame}
              data-aspect={project.config.aspectLabel}
              className="w-full h-full block rounded-[2px] border border-[var(--border)] bg-black"
            />

            {/* Live Browser Sandbox Composition Overlays (React / Tailwind v4 / Motion) */}
            {activeBrowserComps.map((layer) => (
              <div
                key={layer.clipId}
                className="absolute inset-0 overflow-hidden rounded-[2px] pointer-events-none"
                style={{
                  opacity: layer.opacity,
                  mixBlendMode: layer.blendMode,
                  transform: `translate3d(${layer.x * 100}%, ${layer.y * 100}%, 0) scale(${layer.scale}) rotate(${layer.rotation}deg)`,
                  transformOrigin: 'center center',
                }}
              >
                <BrowserSandboxStage
                  code={layer.code}
                  css={layer.css}
                  frame={layer.localFrame}
                  props={layer.props}
                  config={layer.config}
                  transparent
                  title={`Browser composition: ${layer.name}`}
                  testId="program-browser-comp-overlay"
                  className="w-full h-full"
                />
              </div>
            ))}

              {/* Direct-Manipulation Transform Bounding Box on Selected Layer */}
              {canDragSelected && selectedClip && (
                <div
                  onPointerDown={(e) => {
                    e.currentTarget.setPointerCapture(e.pointerId);
                    dragLayerRef.current = {
                      startX: e.clientX,
                      startY: e.clientY,
                      origX: selectedClip.transform.x,
                      origY: selectedClip.transform.y,
                    };
                  }}
                  onPointerMove={(e) => {
                    if (!dragLayerRef.current) return;
                    const rect = e.currentTarget.getBoundingClientRect();
                    const dx = (e.clientX - dragLayerRef.current.startX) / Math.max(1, rect.width);
                    const dy = (e.clientY - dragLayerRef.current.startY) / Math.max(1, rect.height);
                    onDispatch({
                      type: 'update_clip_transform',
                      clipId: selectedClip.id,
                      patch: {
                        x: Number(Math.max(-0.8, Math.min(0.8, dragLayerRef.current.origX + dx)).toFixed(3)),
                        y: Number(Math.max(-0.8, Math.min(0.8, dragLayerRef.current.origY + dy)).toFixed(3)),
                      },
                    });
                  }}
                  onPointerUp={(e) => {
                    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                      e.currentTarget.releasePointerCapture(e.pointerId);
                    }
                    dragLayerRef.current = null;
                  }}
                  title={`Drag to reposition ${selectedClip.name}`}
                  className="absolute inset-0 cursor-move group"
                >
                  <div className="absolute inset-2 border border-[var(--accent)]/55 group-hover:border-[var(--accent)] pointer-events-none">
                    {/* 4 Corner Handles */}
                    <span className="absolute -top-1 -left-1 w-2 h-2 bg-[var(--text-primary)] border border-[var(--accent)] rounded-[1px]" />
                    <span className="absolute -top-1 -right-1 w-2 h-2 bg-[var(--text-primary)] border border-[var(--accent)] rounded-[1px]" />
                    <span className="absolute -bottom-1 -left-1 w-2 h-2 bg-[var(--text-primary)] border border-[var(--accent)] rounded-[1px]" />
                    <span className="absolute -bottom-1 -right-1 w-2 h-2 bg-[var(--text-primary)] border border-[var(--accent)] rounded-[1px]" />
                    {/* Center Anchor */}
                    <span className="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-2.5 h-2.5 rounded-full border border-[var(--accent)]/80" />
                  </div>
                </div>
              )}
          </div>

          {/* Floating RGB Parade Scopes Overlay (Docked bottom-left of viewer when active) */}
          {showScopes && (
            <div
              aria-label="RGB Parade Scope"
              className="absolute bottom-3 left-3 z-20 p-1.5 rounded-[var(--r-md)] bg-[var(--surface-panel)]/95 border border-[var(--border-strong)] space-y-1"
            >
              <div className="flex items-center justify-between text-[10px] text-[var(--text-secondary)] px-0.5">
                <span>RGB Parade</span>
                <span className="font-mono tabular-nums text-[var(--text-tertiary)]">Rec.709</span>
              </div>
              <canvas
                ref={scopeCanvasRef}
                className="w-[240px] h-[92px] block rounded-[2px] border border-[var(--border)]"
              />
            </div>
          )}
        </div>

        {/* Broadcast Stereo dB Meter Column (Green / Yellow / Red zones + dB Ticks + Peak Hold) */}
        <div
          aria-label="Master Audio dB Meter"
          className="w-14 shrink-0 bg-[var(--surface-panel)] border-l border-[var(--border)] px-1.5 py-2 flex flex-col justify-between gap-1.5"
        >
          <div className="flex items-center justify-between text-[9px] font-mono text-[var(--text-tertiary)] px-0.5">
            <span>dB</span>
            <span>L</span>
            <span>R</span>
          </div>

          <div className="flex-1 min-h-0 flex gap-1 items-stretch">
            {/* dB Tick Scale */}
            <div className="w-5 flex flex-col justify-between text-right text-[8px] font-mono tabular-nums text-[var(--text-tertiary)] py-0.5 leading-none">
              {DB_TICKS.map((tick) => (
                <span key={tick}>{tick}</span>
              ))}
            </div>

            {/* Stereo Meter Bars */}
            {[
              { id: 'L', pct: leftPct, peak: peakLPct },
              { id: 'R', pct: rightPct, peak: peakRPct },
            ].map((ch) => (
              <div
                key={ch.id}
                className="relative flex-1 bg-[var(--surface-bg)] border border-[var(--border)] rounded-[2px] overflow-hidden"
              >
                {/* Segmented Green -> Amber -> Red Gradient clipped to current level */}
                <div
                  className="absolute inset-x-0 bottom-0 overflow-hidden transition-[height] duration-[60ms]"
                  style={{ height: `${ch.pct}%` }}
                >
                  <div
                    className="w-full absolute bottom-0 inset-x-0"
                    style={{
                      height: '100%',
                      minHeight: '180px',
                      background:
                        'linear-gradient(to top, var(--success) 0%, var(--success) 68%, var(--warning) 84%, var(--danger) 96%)',
                    }}
                  />
                </div>
                {/* Tick hairlines */}
                {[20, 40, 65, 85].map((pos) => (
                  <div
                    key={pos}
                    aria-hidden="true"
                    style={{ bottom: `${pos}%` }}
                    className="absolute inset-x-0 h-px bg-[var(--surface-bg)]/70 pointer-events-none"
                  />
                ))}
                {/* White Peak Hold Line */}
                <div
                  aria-hidden="true"
                  style={{ bottom: `${ch.peak}%` }}
                  className="absolute inset-x-0 h-[1.5px] bg-[var(--text-primary)] pointer-events-none"
                />
              </div>
            ))}
          </div>

          <div className="text-center text-[10px] font-mono tabular-nums text-[var(--text-secondary)] border-t border-[var(--border)] pt-1">
            {lufsReadout}
          </div>
        </div>
      </div>

      {/* Pro Transport Bar (36px: Click-to-edit Timecode, In/Out, JKL Shuttle, Neutral Play) */}
      <div className="h-9 px-3 bg-[var(--surface-elevated)] border-t border-[var(--border)] flex items-center justify-between gap-3 shrink-0">
        {/* Left: Editable Timecode + Legible Frame Counter */}
        <div className="flex items-center gap-2 font-mono tabular-nums">
          {editingTc ? (
            <input
              ref={tcInputRef}
              type="text"
              aria-label="Jump to timecode or frame"
              value={tcDraft}
              onChange={(e) => setTcDraft(e.target.value)}
              onBlur={commitTimecode}
              onKeyDown={(e) => {
                if (e.key === 'Enter') commitTimecode();
                if (e.key === 'Escape') setEditingTc(false);
              }}
              className="w-24 h-6 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--accent)] text-[12px] font-semibold text-[var(--text-primary)] outline-none"
            />
          ) : (
            <button
              type="button"
              data-testid="playhead-timecode"
              onClick={() => {
                setTcDraft(formatTimecode(project.playheadFrame, project.config.fps));
                setEditingTc(true);
              }}
              title="Click to edit timecode or enter frame number"
              className="h-6 px-1.5 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] text-[12px] font-semibold text-[var(--text-primary)] cut-transition"
            >
              {formatTimecode(project.playheadFrame, project.config.fps)}
            </button>
          )}
          <span className="text-[11px] text-[var(--text-disabled)]">/</span>
          <span className="text-[11px] text-[var(--text-tertiary)] whitespace-nowrap">
            {formatTimecode(project.totalFrames, project.config.fps)}
          </span>
        </div>

        {/* Center: Icon-Only In/Out + JKL Shuttle + Neutral Play/Pause */}
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={() => onDispatch({ type: 'set_work_area', inFrame: project.playheadFrame })}
            aria-label="Mark In"
            title="Mark In (I)"
            className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center cut-transition"
          >
            <IconMarkIn size={13} />
          </button>
          <button
            type="button"
            onClick={() => onDispatch({ type: 'set_work_area', outFrame: project.playheadFrame })}
            aria-label="Mark Out"
            title="Mark Out (O)"
            className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center cut-transition"
          >
            <IconMarkOut size={13} />
          </button>

          <span className="h-3.5 w-px bg-[var(--border)] mx-1" aria-hidden="true" />

          <button
            type="button"
            onClick={() => onDispatch({ type: 'set_playhead', frame: inFrame })}
            aria-label="Jump to In point"
            title="Jump to start / In (Home)"
            className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
          >
            <IconSkipBack size={13} />
          </button>
          <button
            type="button"
            onClick={() => onShuttle(-1)}
            aria-label="Shuttle reverse"
            title="Shuttle reverse (J)"
            className={`w-7 h-7 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              isPlaying && playbackRate < 0
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconRewind size={13} />
          </button>
          <button
            type="button"
            onClick={() =>
              onDispatch({ type: 'set_playhead', frame: Math.max(0, project.playheadFrame - 1) })
            }
            aria-label="Step back 1 frame"
            title="Step back 1 frame (Left Arrow)"
            className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
          >
            <IconStepBack size={13} />
          </button>

          {/* Neutral Play Button — Accent tint ONLY while actively playing */}
          <button
            type="button"
            onClick={onTogglePlay}
            aria-label={isPlaying ? 'Pause' : 'Play'}
            aria-pressed={isPlaying}
            title="Play / Pause (Space / K)"
            className={`w-8 h-7 mx-0.5 rounded-[var(--r-sm)] border flex items-center justify-center cut-transition ${
              isPlaying
                ? 'bg-[var(--accent-tint)] border-[var(--accent)] text-[var(--accent)]'
                : 'bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border-[var(--border-strong)] text-[var(--text-primary)]'
            }`}
          >
            {isPlaying ? <IconPause size={13} /> : <IconPlay size={13} />}
          </button>

          <button
            type="button"
            onClick={() =>
              onDispatch({
                type: 'set_playhead',
                frame: Math.min(project.totalFrames, project.playheadFrame + 1),
              })
            }
            aria-label="Step forward 1 frame"
            title="Step forward 1 frame (Right Arrow)"
            className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
          >
            <IconStepForward size={13} />
          </button>
          <button
            type="button"
            onClick={() => onShuttle(1)}
            aria-label="Shuttle forward"
            title="Shuttle forward (L)"
            className={`w-7 h-7 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              isPlaying && playbackRate > 1
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconFastForward size={13} />
          </button>
          <button
            type="button"
            onClick={() => onDispatch({ type: 'set_playhead', frame: outFrame })}
            aria-label="Jump to Out point"
            title="Jump to end / Out (End)"
            className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
          >
            <IconSkipForward size={13} />
          </button>

          <button
            type="button"
            onClick={onToggleLoop}
            aria-label="Loop In/Out range"
            aria-pressed={loopEnabled}
            title="Loop work area"
            className={`w-7 h-7 ml-0.5 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
              loopEnabled
                ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconLoop size={13} />
          </button>
        </div>

        {/* Right: Shuttle Speed Indicator Only (when != 1x) */}
        <div className="w-8 flex items-center justify-end font-mono tabular-nums text-[11px] shrink-0">
          {playbackRate !== 1 && isPlaying && (
            <span className="text-[var(--accent)] font-semibold">{playbackRate}x</span>
          )}
        </div>
      </div>
    </section>
  );
};
