import React, { useEffect, useRef, useState } from 'react';
import {
  Command as CommandIcon,
  Crosshair,
  Pause,
  Play,
  Repeat,
  SkipBack,
  SkipForward,
  StepBack,
  StepForward,
} from 'lucide-react';
import { queryAudioLevels } from '../core/commands';
import { formatTimecode } from '../core/keyframes';
import type { Command, KeymapPreset, ProjectState } from '../core/types';
import { preloadAssetImages, renderProjectFrame } from '../engine/compositor';

interface PreviewViewportProps {
  project: ProjectState;
  isPlaying: boolean;
  loopEnabled: boolean;
  keymapPreset: KeymapPreset;
  onTogglePlay: () => void;
  onToggleLoop: () => void;
  onChangeKeymap: (preset: KeymapPreset) => void;
  onOpenCommandPalette: () => void;
  onDispatch: (cmd: Command) => void;
}

export const PreviewViewport: React.FC<PreviewViewportProps> = ({
  project,
  isPlaying,
  loopEnabled,
  keymapPreset,
  onTogglePlay,
  onToggleLoop,
  onChangeKeymap,
  onOpenCommandPalette,
  onDispatch,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [showSafeGuides, setShowSafeGuides] = useState(false);
  const [imagesTick, setImagesTick] = useState(0);

  useEffect(() => {
    preloadAssetImages(project, () => setImagesTick((t) => t + 1));
  }, [project.assets]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const isVertical = project.config.aspectLabel === '9:16';
    const renderW = isVertical ? 540 : 960;
    const renderH = isVertical ? 960 : 540;
    if (canvas.width !== renderW || canvas.height !== renderH) {
      canvas.width = renderW;
      canvas.height = renderH;
    }

    renderProjectFrame(ctx, project, project.playheadFrame, renderW, renderH, {
      showSafeGuides,
    });
  }, [project, showSafeGuides, imagesTick]);

  const audioMeters = queryAudioLevels(project, project.playheadFrame);
  const isVertical = project.config.aspectLabel === '9:16';
  const leftMeterPct = Math.max(6, Math.min(100, Math.round(audioMeters.normalizedLevel * 100)));
  const rightMeterPct = Math.max(4, Math.min(100, leftMeterPct - 5));

  return (
    <section
      aria-label="Preview Viewport"
      className="flex-1 min-w-0 min-h-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col overflow-hidden select-none"
    >
      {/* Viewport Toolbar: 40px, no bottom border */}
      <div className="h-10 px-3.5 flex items-center justify-between gap-3 shrink-0">
        <div className="flex items-center gap-3 min-w-0">
          <span className="text-xs font-mono text-[var(--text)] truncate">{project.name}</span>
          <span className="text-[11px] font-mono tabular-nums text-[var(--text-dim)] whitespace-nowrap">
            {project.config.width}×{project.config.height} · {project.config.fps}fps
          </span>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            onClick={() =>
              onDispatch({
                type: isVertical ? 'reframe_16_9' : 'reframe_9_16',
              })
            }
            aria-label="Toggle aspect ratio"
            title="Switch 16:9 / 9:16"
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] font-mono text-[var(--text)] transition-colors duration-[120ms] whitespace-nowrap"
          >
            {project.config.aspectLabel}
          </button>

          <button
            type="button"
            onClick={() => setShowSafeGuides((v) => !v)}
            aria-label="Toggle safe-area guides"
            aria-pressed={showSafeGuides}
            title="Title and action safe guides"
            className={`w-7 h-7 rounded-[var(--r-md)] flex items-center justify-center transition-colors duration-[120ms] ${
              showSafeGuides
                ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised-2)]'
            }`}
          >
            <Crosshair className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>

          <button
            type="button"
            onClick={() => onChangeKeymap(keymapPreset === 'premiere' ? 'capcut' : 'premiere')}
            title="Switch keymap preset"
            aria-label={`Keymap preset: ${keymapPreset}`}
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)] hover:bg-[var(--raised)] text-[11px] font-medium transition-colors duration-[120ms] whitespace-nowrap"
          >
            {keymapPreset === 'premiere' ? 'Premiere' : 'CapCut'}
          </button>

          <button
            type="button"
            onClick={onOpenCommandPalette}
            aria-label="Open Command Palette"
            title="Command palette (Ctrl+K)"
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms] flex items-center gap-1.5 whitespace-nowrap"
          >
            <CommandIcon className="w-3 h-3" strokeWidth={1.75} />
            <kbd className="px-1 py-0.5 rounded-[var(--r-sm)] bg-[var(--raised-2)] font-mono text-[10px] text-[var(--text)]">
              Ctrl K
            </kbd>
          </button>
        </div>
      </div>

      {/* Preview Stage (--bg, rounded) + Stereo Gradient LUFS Meter */}
      <div className="flex-1 min-h-0 mx-3 px-3 py-3 rounded-[var(--r-md)] bg-[var(--bg)] flex items-center justify-center gap-3 overflow-hidden">
        <div className="flex-1 h-full flex items-center justify-center min-w-0 min-h-0">
          <canvas
            ref={canvasRef}
            data-testid="preview-canvas"
            data-frame={project.playheadFrame}
            data-aspect={project.config.aspectLabel}
            className={`rounded-[var(--r-md)] border border-[var(--line)] bg-[var(--bg)] ${
              isVertical ? 'h-full w-auto max-w-full' : 'max-w-full max-h-full aspect-video'
            }`}
          />
        </div>

        {/* Solid --accent Stereo LUFS Meter with --text Peak Hold Line */}
        <div
          aria-label="Master Audio Meter"
          className="w-8 h-full max-h-64 shrink-0 bg-[var(--panel)] rounded-[var(--r-md)] p-1.5 flex flex-col justify-between items-center gap-1.5"
        >
          <div className="flex-1 w-full flex gap-1 items-end">
            <div className="relative flex-1 h-full bg-[var(--raised)] rounded-[var(--r-full)] overflow-hidden">
              <div
                className="absolute inset-x-0 bottom-0 bg-[var(--accent)] rounded-[var(--r-full)]"
                style={{ height: `${leftMeterPct}%` }}
              />
              <div
                aria-hidden="true"
                className="absolute inset-x-0 h-0.5 bg-[var(--text)] rounded-[var(--r-full)]"
                style={{ bottom: `${Math.min(97, leftMeterPct + 4)}%` }}
              />
            </div>
            <div className="relative flex-1 h-full bg-[var(--raised)] rounded-[var(--r-full)] overflow-hidden">
              <div
                className="absolute inset-x-0 bottom-0 bg-[var(--accent)] rounded-[var(--r-full)]"
                style={{ height: `${rightMeterPct}%` }}
              />
              <div
                aria-hidden="true"
                className="absolute inset-x-0 h-0.5 bg-[var(--text)] rounded-[var(--r-full)]"
                style={{ bottom: `${Math.min(97, rightMeterPct + 4)}%` }}
              />
            </div>
          </div>
          <span className="text-[9px] font-mono tabular-nums text-[var(--text-dim)]">
            {audioMeters.momentaryLufs > -55 ? `${Math.round(audioMeters.momentaryLufs)}` : '-∞'}
          </span>
        </div>
      </div>

      {/* Transport Bar */}
      <div className="h-11 px-4 flex items-center justify-between gap-4 shrink-0">
        {/* Timecode */}
        <div className="flex items-center gap-2 font-mono tabular-nums">
          <span
            data-testid="playhead-timecode"
            className="text-xs font-semibold text-[var(--text)]"
          >
            {formatTimecode(project.playheadFrame, project.config.fps)}
          </span>
          <span className="text-[11px] text-[var(--text-mute)]">/</span>
          <span className="text-[11px] text-[var(--text-dim)]">
            {formatTimecode(project.totalFrames, project.config.fps)}
          </span>
        </div>

        {/* Center Playback Controls */}
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => onDispatch({ type: 'set_playhead', frame: 0 })}
            aria-label="Jump to start"
            title="Jump to start (Home)"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <SkipBack className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={() =>
              onDispatch({
                type: 'set_playhead',
                frame: Math.max(0, project.playheadFrame - 1),
              })
            }
            aria-label="Step back 1 frame"
            title="Previous frame (Left Arrow)"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <StepBack className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={onTogglePlay}
            aria-label={isPlaying ? 'Pause' : 'Play'}
            title="Play / Pause (Space)"
            className="w-9 h-7 mx-0.5 rounded-[var(--r-md)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] flex items-center justify-center transition-colors duration-[120ms]"
          >
            {isPlaying ? (
              <Pause className="w-3.5 h-3.5" strokeWidth={1.75} />
            ) : (
              <Play className="w-3.5 h-3.5" strokeWidth={1.75} />
            )}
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
            title="Next frame (Right Arrow)"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <StepForward className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={() => onDispatch({ type: 'set_playhead', frame: project.totalFrames })}
            aria-label="Jump to end"
            title="Jump to end (End)"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <SkipForward className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={onToggleLoop}
            aria-label="Toggle loop playback"
            aria-pressed={loopEnabled}
            title="Loop Playback"
            className={`relative w-7 h-7 ml-1 rounded-[var(--r-md)] flex items-center justify-center transition-colors duration-[120ms] ${
              loopEnabled
                ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised-2)]'
            }`}
          >
            <Repeat className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
        </div>

        {/* Frame Number */}
        <div className="text-[11px] font-mono tabular-nums text-[var(--text-dim)]">
          F {String(project.playheadFrame).padStart(4, '0')}
        </div>
      </div>
    </section>
  );
};
