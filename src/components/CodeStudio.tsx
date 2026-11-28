import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  BUILTIN_COMPOSITIONS,
  evaluateComposition,
  evaluateCustomScript,
  resolveCompositionMetadata,
} from '../core/compositions';
import { formatTimecode } from '../core/keyframes';
import type { Command, ProjectState } from '../core/types';
import { drawSceneNodes } from '../engine/compositor';
import { BrowserSandboxStage, type SandboxStatusInfo } from './BrowserSandboxStage';
import {
  IconCheck,
  IconComps,
  IconLayers,
  IconLink,
  IconPause,
  IconPlay,
  IconPlus,
  IconReset,
  IconUnlink,
} from './Icons';
import { RangeSlider } from './RangeSlider';
import { ScrubField } from './ScrubField';

interface CodeStudioProps {
  project: ProjectState;
  initialTemplateId?: string | null;
  linkedClipId?: string | null;
  onClearLinkedClip?: () => void;
  onDispatch: (cmd: Command) => void;
  onJumpToEdit: () => void;
}

type StudioRightTab = 'props' | 'code' | 'batch';

export const CodeStudio: React.FC<CodeStudioProps> = ({
  project,
  initialTemplateId,
  linkedClipId,
  onClearLinkedClip,
  onDispatch,
  onJumpToEdit,
}) => {
  const linkedClip = useMemo(
    () =>
      linkedClipId
        ? project.clips.find((c) => c.id === linkedClipId && c.kind === 'comp') ?? null
        : null,
    [linkedClipId, project.clips]
  );

  const initialTemplate = useMemo(() => {
    const id = initialTemplateId ?? linkedClip?.compConfig?.templateId ?? BUILTIN_COMPOSITIONS[0].id;
    return BUILTIN_COMPOSITIONS.find((c) => c.id === id) ?? BUILTIN_COMPOSITIONS[0];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const [selectedId, setSelectedId] = useState(initialTemplate.id);
  const template = useMemo(
    () => BUILTIN_COMPOSITIONS.find((c) => c.id === selectedId) ?? BUILTIN_COMPOSITIONS[0],
    [selectedId]
  );

  const runtimeMode: 'browser' | 'canvas' =
    linkedClip?.compConfig?.runtime ?? template.runtime ?? 'canvas';

  const [rightTab, setRightTab] = useState<StudioRightTab>('code');
  const [codeSubTab, setCodeSubTab] = useState<'tsx' | 'css'>('tsx');
  const [propsObj, setPropsObj] = useState<Record<string, unknown>>(() => ({
    ...initialTemplate.defaultProps,
    ...(linkedClip?.compConfig?.props ?? {}),
  }));
  const [propsJson, setPropsJson] = useState(() =>
    JSON.stringify(
      {
        ...initialTemplate.defaultProps,
        ...(linkedClip?.compConfig?.props ?? {}),
      },
      null,
      2
    )
  );
  const [scriptText, setScriptText] = useState(
    () => linkedClip?.compConfig?.customScript ?? initialTemplate.sourceCode
  );
  const [cssText, setCssText] = useState(
    () => linkedClip?.compConfig?.customCss ?? initialTemplate.defaultCss ?? ''
  );
  const [batchText, setBatchText] = useState(() =>
    JSON.stringify(initialTemplate.sampleBatchRows, null, 2)
  );
  const [activeBatchRow, setActiveBatchRow] = useState<number | null>(null);
  const [frame, setFrame] = useState(28);
  const [playing, setPlaying] = useState(false);
  const [insertedNotice, setInsertedNotice] = useState<string | null>(null);
  const [sandboxStatus, setSandboxStatus] = useState<SandboxStatusInfo>({
    status: 'loading',
    error: null,
  });
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const stageWrapRef = useRef<HTMLDivElement | null>(null);
  const [stageSize, setStageSize] = useState<{ w: number; h: number }>({ w: 0, h: 0 });

  useEffect(() => {
    const el = stageWrapRef.current;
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

  // Synchronize studio when user clicks "Edit code" on a timeline comp clip or media bin comp
  useEffect(() => {
    const targetId = linkedClip?.compConfig?.templateId ?? initialTemplateId;
    if (!targetId) return;
    const next = BUILTIN_COMPOSITIONS.find((c) => c.id === targetId);
    if (!next) return;
    const nextProps = linkedClip?.compConfig?.props
      ? { ...next.defaultProps, ...linkedClip.compConfig.props }
      : { ...next.defaultProps };
    setSelectedId(next.id);
    setPropsObj(nextProps);
    setPropsJson(JSON.stringify(nextProps, null, 2));
    setScriptText(linkedClip?.compConfig?.customScript ?? next.sourceCode);
    setCssText(linkedClip?.compConfig?.customCss ?? next.defaultCss ?? '');
    setCodeSubTab('tsx');
    setBatchText(JSON.stringify(next.sampleBatchRows, null, 2));
    setActiveBatchRow(null);
    setInsertedNotice(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialTemplateId, linkedClipId]);

  const handleSelectTemplate = (id: string) => {
    const next = BUILTIN_COMPOSITIONS.find((c) => c.id === id);
    if (!next) return;
    onClearLinkedClip?.();
    setSelectedId(id);
    setPropsObj({ ...next.defaultProps });
    setPropsJson(JSON.stringify(next.defaultProps, null, 2));
    setScriptText(next.sourceCode);
    setCssText(next.defaultCss ?? '');
    setCodeSubTab('tsx');
    setBatchText(JSON.stringify(next.sampleBatchRows, null, 2));
    setActiveBatchRow(null);
    setFrame(28);
    setPlaying(false);
    setInsertedNotice(null);
    setSandboxStatus({ status: next.runtime === 'browser' ? 'compiling' : 'ready', error: null });
  };

  const parsedJson = useMemo(() => {
    try {
      const obj = JSON.parse(propsJson);
      if (obj && typeof obj === 'object' && !Array.isArray(obj)) {
        return { ok: true as const, value: obj as Record<string, unknown> };
      }
      return { ok: false as const, error: 'Props must be a JSON object.' };
    } catch (e) {
      return { ok: false as const, error: e instanceof Error ? e.message : 'Invalid JSON' };
    }
  }, [propsJson]);

  const parsedBatch = useMemo(() => {
    try {
      const arr = JSON.parse(batchText);
      if (Array.isArray(arr) && arr.every((r) => r && typeof r === 'object' && !Array.isArray(r))) {
        return { ok: true as const, rows: arr as Array<Record<string, unknown>> };
      }
      return { ok: false as const, error: 'Batch data must be a JSON array of prop objects.' };
    } catch (e) {
      return { ok: false as const, error: e instanceof Error ? e.message : 'Invalid JSON' };
    }
  }, [batchText]);

  const effectiveProps = useMemo(() => {
    if (activeBatchRow !== null && parsedBatch.ok && parsedBatch.rows[activeBatchRow]) {
      return { ...template.defaultProps, ...parsedBatch.rows[activeBatchRow] };
    }
    return parsedJson.ok ? parsedJson.value : propsObj;
  }, [activeBatchRow, parsedBatch, parsedJson, propsObj, template.defaultProps]);

  const metadata = useMemo(
    () => resolveCompositionMetadata(template.id, effectiveProps, project.config),
    [template.id, effectiveProps, project.config]
  );

  const sandboxConfig = useMemo(
    () => ({
      width: metadata.width,
      height: metadata.height,
      fps: metadata.fps,
      durationInFrames: metadata.durationInFrames,
    }),
    [metadata.width, metadata.height, metadata.fps, metadata.durationInFrames]
  );

  const stageFit = useMemo(() => {
    if (stageSize.w === 0 || stageSize.h === 0) return null;
    const availW = Math.max(160, stageSize.w - 24);
    const availH = Math.max(90, stageSize.h - 24);
    const aspect = metadata.width / Math.max(1, metadata.height);
    let w = availW;
    let h = w / aspect;
    if (h > availH) {
      h = availH;
      w = h * aspect;
    }
    return { w: Math.floor(w), h: Math.floor(h) };
  }, [stageSize, metadata.width, metadata.height]);

  // Live hot-reload script evaluation (Canvas runtime only — Browser runtime compiles in sandbox)
  const evalResult = useMemo(() => {
    if (runtimeMode === 'browser') {
      return { ok: true as const, nodes: [], error: null };
    }
    const customAttempt = evaluateCustomScript(
      scriptText,
      frame,
      effectiveProps,
      project.config,
      metadata.durationInFrames
    );
    if (customAttempt.ok) {
      return { ok: true as const, nodes: customAttempt.nodes, error: null };
    }
    return {
      ok: false as const,
      nodes: evaluateComposition(template.id, frame, effectiveProps, project.config),
      error: customAttempt.error,
    };
  }, [runtimeMode, scriptText, frame, effectiveProps, project.config, metadata.durationInFrames, template.id]);

  // Live-sync edits back to linked timeline clip if valid
  const syncLinkedClip = (
    nextProps: Record<string, unknown>,
    nextScript: string,
    nextCss = cssText
  ) => {
    if (!linkedClip) return;
    onDispatch({
      type: 'run_composition',
      clipId: linkedClip.id,
      templateId: template.id,
      props: nextProps,
      runtime: runtimeMode,
      customScript: nextScript !== template.sourceCode ? nextScript : undefined,
      customCss: nextCss !== (template.defaultCss ?? '') ? nextCss : undefined,
    });
  };

  useEffect(() => {
    if (frame >= metadata.durationInFrames) {
      setFrame(Math.max(0, metadata.durationInFrames - 1));
    }
  }, [frame, metadata.durationInFrames]);

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setFrame((f) => (f + 1) % Math.max(1, metadata.durationInFrames));
    }, 1000 / project.config.fps);
    return () => window.clearInterval(id);
  }, [playing, metadata.durationInFrames, project.config.fps]);

  useEffect(() => {
    if (runtimeMode === 'browser') return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    canvas.width = 960;
    canvas.height = 540;

    const rootStyles = getComputedStyle(document.documentElement);
    const stageBg = rootStyles.getPropertyValue('--surface-bg').trim() || '#10100F';
    const gridStroke = rootStyles.getPropertyValue('--surface-elevated').trim() || '#1F1E1B';

    ctx.fillStyle = stageBg;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.strokeStyle = gridStroke;
    ctx.lineWidth = 1;
    for (let x = 0; x < canvas.width; x += 40) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, canvas.height);
      ctx.stroke();
    }
    for (let y = 0; y < canvas.height; y += 40) {
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(canvas.width, y);
      ctx.stroke();
    }

    drawSceneNodes(ctx, evalResult.nodes, canvas.width, canvas.height);
  }, [runtimeMode, evalResult.nodes]);

  const updateSchemaField = (key: string, value: unknown) => {
    setActiveBatchRow(null);
    const next = { ...effectiveProps, [key]: value };
    setPropsObj(next);
    setPropsJson(JSON.stringify(next, null, 2));
    syncLinkedClip(next, scriptText, cssText);
  };

  const handleInsertOnTimeline = () => {
    onDispatch({
      type: 'run_composition',
      templateId: template.id,
      props: effectiveProps,
      startFrame: project.playheadFrame,
      durationFrames: metadata.durationInFrames,
      runtime: runtimeMode,
      customScript: scriptText !== template.sourceCode ? scriptText : undefined,
      customCss: cssText !== (template.defaultCss ?? '') ? cssText : undefined,
    });
    setInsertedNotice(`Inserted ${template.name} (${metadata.durationInFrames}f)`);
  };

  const handleInsertBatchSeries = () => {
    if (!parsedBatch.ok || parsedBatch.rows.length === 0) return;
    let cursor = project.playheadFrame;
    for (const row of parsedBatch.rows) {
      const rowMeta = resolveCompositionMetadata(template.id, row, project.config);
      onDispatch({
        type: 'run_composition',
        templateId: template.id,
        props: row,
        startFrame: cursor,
        durationFrames: rowMeta.durationInFrames,
        runtime: runtimeMode,
        customScript: scriptText !== template.sourceCode ? scriptText : undefined,
        customCss: cssText !== (template.defaultCss ?? '') ? cssText : undefined,
      });
      cursor += rowMeta.durationInFrames;
    }
    setInsertedNotice(`Inserted ${parsedBatch.rows.length} rows as Series`);
  };

  const activeError = runtimeMode === 'browser' ? sandboxStatus.error : evalResult.error;

  return (
    <main className="flex-1 min-h-0 flex bg-[var(--surface-bg)] overflow-hidden">
      {/* Left: Registered <Composition> Catalog */}
      <aside className="w-56 shrink-0 bg-[var(--surface-panel)] border-r border-[var(--border)] flex flex-col overflow-hidden">
        <div className="h-9 px-3 border-b border-[var(--border)] flex items-center justify-between shrink-0">
          <div className="flex items-center gap-1.5">
            <IconComps size={13} className="text-[var(--clip-comp)]" />
            <span className="text-[12px] font-semibold text-[var(--text-primary)]">
              Compositions
            </span>
          </div>
          <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
            {BUILTIN_COMPOSITIONS.length}
          </span>
        </div>

        <div className="flex-1 overflow-y-auto p-1.5 pb-2 space-y-0.5">
          {BUILTIN_COMPOSITIONS.map((item) => {
            const active = item.id === template.id;
            const isBrowser = item.runtime === 'browser';
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => handleSelectTemplate(item.id)}
                className={`w-full text-left px-2.5 py-2 rounded-[var(--r-sm)] border cut-transition ${
                  active
                    ? 'bg-[var(--surface-control)] border-[var(--accent-border)] text-[var(--text-primary)]'
                    : 'bg-transparent border-transparent text-[var(--text-secondary)] hover:bg-[var(--surface-elevated)] hover:text-[var(--text-primary)]'
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-medium truncate">{item.name}</span>
                  <span
                    title={isBrowser ? 'Browser Sandbox (React + Tailwind v4)' : 'Native 2D Canvas'}
                    className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                      isBrowser ? 'bg-[var(--accent)] opacity-90' : 'bg-[var(--clip-comp)] opacity-75'
                    }`}
                  />
                </div>
                <div className="mt-0.5 text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                  {isBrowser ? 'React' : item.category} · {item.durationFrames}f
                </div>
              </button>
            );
          })}
        </div>

        <div className="p-3 border-t border-[var(--border)] bg-[var(--surface-elevated)]/40 text-[10px] font-mono text-[var(--text-tertiary)] space-y-0.5">
          <div className="text-[var(--text-secondary)] font-sans text-[11px] font-medium">
            Calculated Metadata
          </div>
          <div className="tabular-nums">
            {metadata.width}×{metadata.height} · {metadata.fps} fps
          </div>
          <div className="tabular-nums">Duration: {metadata.durationInFrames} frames</div>
        </div>
      </aside>

      {/* Center: Deterministic Preview & Scrubber */}
      <section className="flex-1 min-w-0 flex flex-col bg-[var(--surface-bg)] overflow-hidden">
        <div className="h-9 px-3 bg-[var(--surface-panel)] border-b border-[var(--border)] flex items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2.5 min-w-0">
            <span className="text-[12px] font-semibold text-[var(--text-primary)] whitespace-nowrap">
              {template.name}
            </span>
            <span className="text-[11px] font-mono tabular-nums text-[var(--text-tertiary)] truncate">
              {runtimeMode === 'browser'
                ? activeBatchRow !== null
                  ? `React · Tailwind v4 · Row ${activeBatchRow + 1}`
                  : sandboxStatus.status === 'compiling'
                    ? 'React · Tailwind v4 · Compiling…'
                    : 'React · Tailwind v4 · Isolated Sandbox'
                : `${evalResult.nodes.length} nodes · ${
                    activeBatchRow !== null ? `Row ${activeBatchRow + 1}` : 'Hot-reload active'
                  }`}
            </span>
            {linkedClip && (
              <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--accent-tint)] border border-[var(--accent-border)] text-[10px] font-mono text-[var(--accent)]">
                <IconLink size={11} />
                <span>{linkedClip.name}</span>
                <button
                  type="button"
                  onClick={onClearLinkedClip}
                  title="Unlink from timeline clip"
                  className="ml-0.5 hover:text-[var(--text-primary)]"
                >
                  <IconUnlink size={10} />
                </button>
              </span>
            )}
          </div>

          <div className="flex items-center gap-2 shrink-0">
            {insertedNotice && (
              <button
                type="button"
                onClick={onJumpToEdit}
                className="inline-flex items-center gap-1 text-[11px] font-mono text-[var(--success)] hover:underline whitespace-nowrap"
              >
                <IconCheck size={11} />
                <span>{insertedNotice}</span>
              </button>
            )}
            <button
              type="button"
              onClick={handleInsertOnTimeline}
              className="h-6 px-2.5 rounded-[var(--r-sm)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-[11px] font-semibold cut-transition flex items-center gap-1 whitespace-nowrap"
            >
              <IconPlus size={12} />
              <span>Insert</span>
            </button>
          </div>
        </div>

        <div
          ref={stageWrapRef}
          className="flex-1 min-h-0 p-3 flex items-center justify-center overflow-hidden"
        >
          {runtimeMode === 'browser' ? (
            <div
              style={
                stageFit
                  ? { width: stageFit.w, height: stageFit.h }
                  : { aspectRatio: `${metadata.width} / ${metadata.height}` }
              }
              className={stageFit ? 'shrink-0' : 'w-full max-w-full max-h-full'}
            >
              <BrowserSandboxStage
                code={scriptText}
                css={cssText}
                frame={frame}
                props={effectiveProps}
                config={sandboxConfig}
                onStatusChange={setSandboxStatus}
                testId="code-sandbox-iframe"
                className="w-full h-full rounded-[var(--r-sm)] border border-[var(--border)] shadow-lg bg-black"
              />
            </div>
          ) : (
            <canvas
              ref={canvasRef}
              data-testid="code-preview-canvas"
              data-nodes={evalResult.nodes.length}
              className="max-w-full max-h-full aspect-video rounded-[var(--r-sm)] border border-[var(--border)] shadow-lg"
            />
          )}
        </div>

        {activeError && (
          <div
            role="alert"
            className="mx-3 mb-2 px-3 py-1.5 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--danger)]/50 text-[11px] font-mono text-[var(--danger)]"
          >
            {runtimeMode === 'browser' ? 'Sandbox error: ' : 'Script error: '}
            {activeError}
          </div>
        )}

        {/* Neutral Transport Bar */}
        <div className="h-10 px-3 bg-[var(--surface-panel)] border-t border-[var(--border)] flex items-center gap-3 shrink-0">
          <button
            type="button"
            onClick={() => setPlaying((p) => !p)}
            aria-label={playing ? 'Pause composition' : 'Play composition'}
            className={`w-7 h-7 rounded-[var(--r-sm)] border flex items-center justify-center shrink-0 cut-transition ${
              playing
                ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--accent)]'
                : 'bg-[var(--surface-control)] border-[var(--border-strong)] text-[var(--text-primary)] hover:bg-[var(--surface-control-hover)]'
            }`}
          >
            {playing ? <IconPause size={13} /> : <IconPlay size={13} />}
          </button>

          <RangeSlider
            min={0}
            max={Math.max(1, metadata.durationInFrames - 1)}
            value={frame}
            onChange={setFrame}
            ariaLabel="Composition frame scrubber"
            className="flex-1"
          />

          <span className="text-[11px] font-mono tabular-nums text-[var(--text-primary)] whitespace-nowrap shrink-0">
            {formatTimecode(frame, project.config.fps)}{' '}
            <span className="text-[var(--text-tertiary)]">· F{String(frame).padStart(3, '0')}</span>
          </span>
        </div>
      </section>

      {/* Right: Live Code / Typed Props / Data-Driven Batch Queue */}
      <aside className="w-[390px] shrink-0 bg-[var(--surface-panel)] border-l border-[var(--border)] flex flex-col min-h-0 overflow-hidden">
        <div className="h-9 px-3 border-b border-[var(--border)] flex items-center gap-4 shrink-0">
          {(
            [
              { id: 'code', label: 'Live Code' },
              { id: 'props', label: 'Props Schema' },
              { id: 'batch', label: 'Batch Data' },
            ] as const
          ).map((t) => {
            const active = rightTab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setRightTab(t.id)}
                className={`relative h-full text-[11px] font-medium cut-transition whitespace-nowrap flex items-center ${
                  active
                    ? 'text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                }`}
              >
                <span>{t.label}</span>
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute bottom-0 inset-x-0 h-[2px] bg-[var(--accent)]"
                  />
                )}
              </button>
            );
          })}
        </div>

        {rightTab === 'code' && (
          <div className="flex-1 min-h-0 flex flex-col p-3 gap-2">
            <div className="flex items-center justify-between gap-2">
              {runtimeMode === 'browser' ? (
                <div className="flex items-center gap-1">
                  {(
                    [
                      { id: 'tsx', label: 'Composition.tsx' },
                      { id: 'css', label: 'styles.css' },
                    ] as const
                  ).map((sub) => (
                    <button
                      key={sub.id}
                      type="button"
                      onClick={() => setCodeSubTab(sub.id)}
                      className={`h-6 px-2 rounded-[var(--r-sm)] text-[10px] font-mono border cut-transition ${
                        codeSubTab === sub.id
                          ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)]'
                          : 'bg-[var(--surface-control)] border-transparent text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'
                      }`}
                    >
                      {sub.label}
                    </button>
                  ))}
                </div>
              ) : (
                <span className="text-[10px] font-mono text-[var(--text-tertiary)]">
                  Remotion-compatible · Hot reload
                </span>
              )}
              <button
                type="button"
                onClick={() => {
                  const defaultCss = template.defaultCss ?? '';
                  setScriptText(template.sourceCode);
                  setCssText(defaultCss);
                  syncLinkedClip(effectiveProps, template.sourceCode, defaultCss);
                }}
                className="h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center gap-1 cut-transition shrink-0"
              >
                <IconReset size={11} />
                <span>Reset</span>
              </button>
            </div>
            <textarea
              value={runtimeMode === 'browser' && codeSubTab === 'css' ? cssText : scriptText}
              onChange={(e) => {
                const val = e.target.value;
                if (runtimeMode === 'browser') {
                  if (codeSubTab === 'css') {
                    setCssText(val);
                    syncLinkedClip(effectiveProps, scriptText, val);
                  } else {
                    setScriptText(val);
                    syncLinkedClip(effectiveProps, val, cssText);
                  }
                  return;
                }
                setScriptText(val);
                const check = evaluateCustomScript(
                  val,
                  frame,
                  effectiveProps,
                  project.config,
                  metadata.durationInFrames
                );
                if (check.ok) syncLinkedClip(effectiveProps, val, cssText);
              }}
              aria-label={
                runtimeMode === 'browser' && codeSubTab === 'css'
                  ? 'Composition custom CSS editor'
                  : 'Live composition script editor'
              }
              spellCheck={false}
              className="flex-1 p-2.5 bg-[var(--surface-bg)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] font-mono text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)] resize-none leading-relaxed"
            />
            <div className="px-2.5 py-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--border)] text-[10px] font-mono text-[var(--text-tertiary)] leading-relaxed">
              {runtimeMode === 'browser'
                ? 'Built-in: react, remotion, @remotion/{transitions,noise,paths,shapes,motion-blur,animation-utils,layout-utils}, cut/fx, motion/react, lucide-react · Tailwind v4'
                : 'Hooks: useCurrentFrame(), useVideoConfig(), interpolate(), interpolateColors(), spring(), Easing, Sequence()'}
            </div>
          </div>
        )}

        {rightTab === 'props' && (
          <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
            <div className="p-3 space-y-2 border-b border-[var(--border)] overflow-y-auto max-h-64">
              {template.propsSchema.map((field) => {
                const rawVal = effectiveProps[field.key];
                if (field.type === 'number') {
                  return (
                    <ScrubField
                      key={field.key}
                      label={field.label}
                      value={Number(rawVal ?? 0)}
                      defaultValue={Number(template.defaultProps[field.key] ?? 0)}
                      min={field.min ?? 0}
                      max={field.max ?? 100}
                      step={field.step ?? 1}
                      onChange={(v) => updateSchemaField(field.key, v)}
                    />
                  );
                }
                if (field.type === 'color') {
                  return (
                    <div key={field.key} className="flex items-center justify-between gap-2 h-6">
                      <label
                        htmlFor={`prop-${field.key}`}
                        className="text-[11px] text-[var(--text-secondary)]"
                      >
                        {field.label}
                      </label>
                      <div className="flex items-center gap-2">
                        <span className="text-[10px] font-mono text-[var(--text-primary)]">
                          {String(rawVal ?? '#ECEAE4')}
                        </span>
                        <input
                          id={`prop-${field.key}`}
                          type="color"
                          value={String(rawVal ?? '#ECEAE4')}
                          onChange={(e) => updateSchemaField(field.key, e.target.value)}
                          className="w-5 h-5 p-0 overflow-hidden rounded-[var(--r-sm)] bg-transparent border border-[var(--border-strong)] cursor-pointer [&::-webkit-color-swatch-wrapper]:p-0 [&::-webkit-color-swatch]:border-none"
                        />
                      </div>
                    </div>
                  );
                }
                return (
                  <div key={field.key} className="flex items-center gap-2">
                    <label
                      htmlFor={`prop-${field.key}`}
                      className="w-24 shrink-0 text-[11px] text-[var(--text-secondary)] truncate"
                    >
                      {field.label}
                    </label>
                    <input
                      id={`prop-${field.key}`}
                      type="text"
                      value={String(rawVal ?? '')}
                      onChange={(e) => updateSchemaField(field.key, e.target.value)}
                      className="flex-1 h-6 px-2 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)]"
                    />
                  </div>
                );
              })}
            </div>

            <div className="flex-1 min-h-0 flex flex-col p-3 gap-2">
              <div className="flex items-center justify-between">
                <span className="text-[10px] font-mono text-[var(--text-tertiary)]">
                  2-Way Synced JSON
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setActiveBatchRow(null);
                    const def = { ...template.defaultProps };
                    setPropsObj(def);
                    setPropsJson(JSON.stringify(def, null, 2));
                    syncLinkedClip(def, scriptText);
                  }}
                  className="h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center gap-1 cut-transition"
                >
                  <IconReset size={11} />
                  <span>Reset</span>
                </button>
              </div>
              <textarea
                value={propsJson}
                onChange={(e) => {
                  const val = e.target.value;
                  setActiveBatchRow(null);
                  setPropsJson(val);
                  try {
                    const obj = JSON.parse(val);
                    if (obj && typeof obj === 'object' && !Array.isArray(obj)) {
                      syncLinkedClip(obj as Record<string, unknown>, scriptText);
                    }
                  } catch {
                    // Wait until valid JSON
                  }
                }}
                aria-label="Composition JSON props"
                spellCheck={false}
                className="flex-1 p-2.5 bg-[var(--surface-bg)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] font-mono text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)] resize-none leading-relaxed"
              />
              {!parsedJson.ok && (
                <div className="px-2.5 py-1.5 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--danger)]/50 text-[10px] font-mono text-[var(--danger)]">
                  {parsedJson.error}
                </div>
              )}
            </div>
          </div>
        )}

        {rightTab === 'batch' && (
          <div className="flex-1 min-h-0 flex flex-col p-3 gap-2">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-medium text-[var(--text-primary)]">
                Data Rows ({parsedBatch.ok ? parsedBatch.rows.length : 0})
              </span>
              <button
                type="button"
                disabled={!parsedBatch.ok || parsedBatch.rows.length === 0}
                onClick={handleInsertBatchSeries}
                className="h-6 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[10px] font-medium text-[var(--text-primary)] disabled:opacity-40 flex items-center gap-1 cut-transition"
              >
                <IconLayers size={11} className="text-[var(--clip-comp)]" />
                <span>Insert Series</span>
              </button>
            </div>
            {parsedBatch.ok && (
              <div className="flex flex-wrap gap-1">
                {parsedBatch.rows.map((row, idx) => (
                  <button
                    key={idx}
                    type="button"
                    onClick={() => setActiveBatchRow(idx)}
                    className={`h-6 px-2 rounded-[var(--r-sm)] text-[10px] font-mono border cut-transition ${
                      activeBatchRow === idx
                        ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)] font-medium'
                        : 'bg-[var(--surface-control)] border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    #{idx + 1}{' '}
                    {String(row.title ?? row.headline ?? row.label ?? row.brand ?? 'Row').slice(0, 12)}
                  </button>
                ))}
              </div>
            )}
            <textarea
              value={batchText}
              onChange={(e) => setBatchText(e.target.value)}
              aria-label="Batch render data rows JSON"
              spellCheck={false}
              className="flex-1 p-2.5 bg-[var(--surface-bg)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] font-mono text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)] resize-none leading-relaxed"
            />
            {!parsedBatch.ok && (
              <div className="px-2.5 py-1.5 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--danger)]/50 text-[10px] font-mono text-[var(--danger)]">
                {parsedBatch.error}
              </div>
            )}
          </div>
        )}
      </aside>
    </main>
  );
};
