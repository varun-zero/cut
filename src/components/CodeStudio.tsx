import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Layers, Pause, Play, Plus, RotateCcw } from 'lucide-react';
import {
  BUILTIN_COMPOSITIONS,
  evaluateComposition,
  evaluateCustomScript,
  resolveCompositionMetadata,
} from '../core/compositions';
import { formatTimecode } from '../core/keyframes';
import type { Command, ProjectState } from '../core/types';
import { drawSceneNodes } from '../engine/compositor';
import { RangeSlider } from './RangeSlider';

interface CodeStudioProps {
  project: ProjectState;
  onDispatch: (cmd: Command) => void;
  onJumpToEdit: () => void;
}

type StudioRightTab = 'props' | 'code' | 'batch';

export const CodeStudio: React.FC<CodeStudioProps> = ({
  project,
  onDispatch,
  onJumpToEdit,
}) => {
  const [selectedId, setSelectedId] = useState(BUILTIN_COMPOSITIONS[0].id);
  const template = useMemo(
    () => BUILTIN_COMPOSITIONS.find((c) => c.id === selectedId) ?? BUILTIN_COMPOSITIONS[0],
    [selectedId]
  );

  const [rightTab, setRightTab] = useState<StudioRightTab>('props');
  const [propsObj, setPropsObj] = useState<Record<string, unknown>>(() => ({
    ...BUILTIN_COMPOSITIONS[0].defaultProps,
  }));
  const [propsJson, setPropsJson] = useState(() =>
    JSON.stringify(BUILTIN_COMPOSITIONS[0].defaultProps, null, 2)
  );
  const [scriptText, setScriptText] = useState(() => BUILTIN_COMPOSITIONS[0].sourceCode);
  const [batchText, setBatchText] = useState(() =>
    JSON.stringify(BUILTIN_COMPOSITIONS[0].sampleBatchRows, null, 2)
  );
  const [activeBatchRow, setActiveBatchRow] = useState<number | null>(null);
  const [frame, setFrame] = useState(28);
  const [playing, setPlaying] = useState(false);
  const [insertedNotice, setInsertedNotice] = useState<string | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const handleSelectTemplate = (id: string) => {
    const next = BUILTIN_COMPOSITIONS.find((c) => c.id === id);
    if (!next) return;
    setSelectedId(id);
    setPropsObj({ ...next.defaultProps });
    setPropsJson(JSON.stringify(next.defaultProps, null, 2));
    setScriptText(next.sourceCode);
    setBatchText(JSON.stringify(next.sampleBatchRows, null, 2));
    setActiveBatchRow(null);
    setFrame(24);
    setPlaying(false);
    setInsertedNotice(null);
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

  // Live hot-reload script evaluation (falls back gracefully with diagnostics on syntax errors)
  const evalResult = useMemo(() => {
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
  }, [scriptText, frame, effectiveProps, project.config, metadata.durationInFrames, template.id]);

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
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    canvas.width = 960;
    canvas.height = 540;

    const rootStyles = getComputedStyle(document.documentElement);
    const stageBg = rootStyles.getPropertyValue('--bg').trim() || '#0B0B0B';
    const gridStroke = rootStyles.getPropertyValue('--raised').trim() || '#1C1C1C';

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
  }, [evalResult.nodes]);

  const updateSchemaField = (key: string, value: unknown) => {
    setActiveBatchRow(null);
    const next = { ...effectiveProps, [key]: value };
    setPropsObj(next);
    setPropsJson(JSON.stringify(next, null, 2));
  };

  const handleInsertOnTimeline = () => {
    onDispatch({
      type: 'run_composition',
      templateId: template.id,
      props: effectiveProps,
      startFrame: project.playheadFrame,
      durationFrames: metadata.durationInFrames,
      customScript: scriptText !== template.sourceCode ? scriptText : undefined,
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
        customScript: scriptText !== template.sourceCode ? scriptText : undefined,
      });
      cursor += rowMeta.durationInFrames;
    }
    setInsertedNotice(`Inserted ${parsedBatch.rows.length} data rows as Series`);
  };

  return (
    <main className="flex-1 min-h-0 flex gap-2 overflow-hidden">
      {/* Left: Registered <Composition> Catalog */}
      <aside className="w-60 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col overflow-hidden">
        <div className="h-10 px-3.5 flex items-center justify-between shrink-0">
          <span className="text-xs font-semibold text-[var(--text)]">Compositions</span>
          <span className="px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--raised)] text-[11px] font-mono tabular-nums text-[var(--text-dim)]">
            {BUILTIN_COMPOSITIONS.length}
          </span>
        </div>
        <div className="flex-1 overflow-y-auto px-2.5 pb-2.5 space-y-1">
          {BUILTIN_COMPOSITIONS.map((item) => {
            const active = item.id === template.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => handleSelectTemplate(item.id)}
                className={`w-full text-left px-3 py-2 rounded-[var(--r-md)] transition-colors duration-[120ms] ${
                  active
                    ? 'bg-[var(--raised-2)] text-[var(--text)]'
                    : 'bg-transparent text-[var(--text-dim)] hover:bg-[var(--raised)] hover:text-[var(--text)]'
                }`}
              >
                <div className="text-xs font-medium">
                  {item.name}
                </div>
                <div className="mt-0.5 text-[11px] font-mono tabular-nums text-[var(--text-mute)]">
                  {item.category} · {item.durationFrames}f
                </div>
              </button>
            );
          })}
        </div>
        <div className="m-2.5 p-3 rounded-[var(--r-md)] bg-[var(--raised)] text-[11px] font-mono text-[var(--text-dim)] space-y-1">
          <div className="text-[var(--text)] font-medium">Metadata (calculated)</div>
          <div className="tabular-nums">
            {metadata.width}×{metadata.height} · {metadata.fps} fps
          </div>
          <div className="tabular-nums">Duration: {metadata.durationInFrames}f</div>
        </div>
      </aside>

      {/* Center: Deterministic Preview & Scrubber */}
      <section className="flex-1 min-w-0 flex flex-col bg-[var(--panel)] rounded-[var(--r-lg)] overflow-hidden">
        <div className="h-10 px-4 flex items-center justify-between gap-4 shrink-0">
          <div className="flex items-center gap-3 min-w-0">
            <span className="text-xs font-semibold text-[var(--text)] whitespace-nowrap">
              {template.name}
            </span>
            <span className="text-[11px] font-mono tabular-nums text-[var(--text-dim)] truncate">
              {evalResult.nodes.length} nodes ·{' '}
              {activeBatchRow !== null ? `Row ${activeBatchRow + 1}` : 'Live script'}
            </span>
          </div>
          <div className="flex items-center gap-3 shrink-0">
            {insertedNotice && (
              <button
                type="button"
                onClick={onJumpToEdit}
                className="text-[11px] font-mono text-[var(--text)] underline hover:text-[var(--text-dim)] whitespace-nowrap"
              >
                {insertedNotice} · Open timeline
              </button>
            )}
            <button
              type="button"
              onClick={handleInsertOnTimeline}
              className="h-7 px-3 rounded-[var(--r-md)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-xs font-semibold transition-colors duration-[120ms] flex items-center gap-1 whitespace-nowrap"
            >
              <Plus className="w-3.5 h-3.5" strokeWidth={1.75} />
              <span>Insert on timeline</span>
            </button>
          </div>
        </div>

        <div className="flex-1 min-h-0 mx-3 p-4 rounded-[var(--r-md)] bg-[var(--bg)] flex items-center justify-center overflow-hidden">
          <canvas
            ref={canvasRef}
            data-testid="code-preview-canvas"
            data-nodes={evalResult.nodes.length}
            className="max-w-full max-h-full aspect-video rounded-[var(--r-md)] border border-[var(--line)]"
          />
        </div>

        {/* Script error diagnostic bar if user introduces a syntax/runtime error */}
        {evalResult.error && (
          <div
            role="alert"
            className="mx-3 mt-2 px-3 py-1.5 rounded-[var(--r-md)] bg-[var(--raised)] border border-[var(--line)] text-[11px] font-mono text-[var(--text)]"
          >
            Script error: {evalResult.error}
          </div>
        )}

        {/* Local Frame Scrubber */}
        <div className="h-11 px-4 flex items-center gap-3 shrink-0">
          <button
            type="button"
            onClick={() => setPlaying((p) => !p)}
            aria-label={playing ? 'Pause composition' : 'Play composition'}
            className="w-8 h-7 rounded-[var(--r-md)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] flex items-center justify-center shrink-0 transition-colors duration-[120ms]"
          >
            {playing ? (
              <Pause className="w-3.5 h-3.5" strokeWidth={1.75} />
            ) : (
              <Play className="w-3.5 h-3.5" strokeWidth={1.75} />
            )}
          </button>
          <RangeSlider
            min={0}
            max={Math.max(1, metadata.durationInFrames - 1)}
            value={frame}
            onChange={setFrame}
            ariaLabel="Composition frame scrubber"
            className="flex-1"
          />
          <span className="text-xs font-mono tabular-nums text-[var(--text)] whitespace-nowrap shrink-0">
            {formatTimecode(frame, project.config.fps)}{' '}
            <span className="text-[var(--text-dim)]">· {String(frame).padStart(3, '0')}f</span>
          </span>
        </div>
      </section>

      {/* Right: Typed Props Schema / Live Editable Script / Data-Driven Batch Queue */}
      <aside className="w-96 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col min-h-0 overflow-hidden">
        <div className="h-10 px-3.5 flex items-center gap-5 shrink-0">
          {(
            [
              { id: 'props', label: 'Props' },
              { id: 'code', label: 'Live code' },
              { id: 'batch', label: 'Batch data' },
            ] as const
          ).map((t) => {
            const active = rightTab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setRightTab(t.id)}
                className={`relative h-full text-xs font-medium transition-colors duration-[120ms] whitespace-nowrap flex items-center ${
                  active
                    ? 'text-[var(--text)]'
                    : 'text-[var(--text-dim)] hover:text-[var(--text)]'
                }`}
              >
                <span>{t.label}</span>
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute bottom-1 inset-x-0 h-0.5 rounded-[var(--r-full)] bg-[var(--accent)]"
                  />
                )}
              </button>
            );
          })}
        </div>

        {rightTab === 'props' && (
          <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
            {/* Typed Visual Schema Controls */}
            <div className="px-3.5 py-2.5 space-y-3 overflow-y-auto max-h-72">
              {template.propsSchema.map((field) => {
                const rawVal = effectiveProps[field.key];
                if (field.type === 'number') {
                  const num = Number(rawVal ?? 0);
                  return (
                    <div key={field.key} className="space-y-1.5">
                      <div className="flex items-center justify-between text-[11px]">
                        <label htmlFor={`prop-${field.key}`} className="text-[var(--text-dim)]">
                          {field.label}
                        </label>
                        <span className="font-mono tabular-nums text-[var(--text)]">{num}</span>
                      </div>
                      <RangeSlider
                        id={`prop-${field.key}`}
                        min={field.min ?? 0}
                        max={field.max ?? 100}
                        step={field.step ?? 1}
                        value={num}
                        ariaLabel={field.label}
                        onChange={(v) => updateSchemaField(field.key, v)}
                      />
                    </div>
                  );
                }
                if (field.type === 'color') {
                  return (
                    <div key={field.key} className="flex items-center justify-between gap-2">
                      <label htmlFor={`prop-${field.key}`} className="text-[11px] text-[var(--text-dim)]">
                        {field.label}
                      </label>
                      <div className="flex items-center gap-2">
                        <span className="text-[11px] font-mono text-[var(--text)]">
                          {String(rawVal ?? '#EDEDED')}
                        </span>
                        <input
                          id={`prop-${field.key}`}
                          type="color"
                          value={String(rawVal ?? '#EDEDED')}
                          onChange={(e) => updateSchemaField(field.key, e.target.value)}
                          className="w-6 h-6 p-0 overflow-hidden rounded-[var(--r-sm)] bg-transparent border border-[var(--line)] cursor-pointer [&::-webkit-color-swatch-wrapper]:p-0 [&::-webkit-color-swatch]:border-none [&::-webkit-color-swatch]:rounded-[var(--r-sm)]"
                        />
                      </div>
                    </div>
                  );
                }
                return (
                  <div key={field.key} className="space-y-1">
                    <label htmlFor={`prop-${field.key}`} className="text-[11px] text-[var(--text-dim)] block">
                      {field.label}
                    </label>
                    <input
                      id={`prop-${field.key}`}
                      type="text"
                      value={String(rawVal ?? '')}
                      onChange={(e) => updateSchemaField(field.key, e.target.value)}
                      className="w-full h-8 px-2.5 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent"
                    />
                  </div>
                );
              })}
            </div>

            {/* 2-Way Synced Raw JSON */}
            <div className="flex-1 min-h-0 flex flex-col px-3.5 pb-3.5 pt-2">
              <div className="h-8 flex items-center justify-between">
                <span className="text-[11px] text-[var(--text-dim)]">JSON</span>
                <button
                  type="button"
                  onClick={() => {
                    setActiveBatchRow(null);
                    setPropsObj({ ...template.defaultProps });
                    setPropsJson(JSON.stringify(template.defaultProps, null, 2));
                  }}
                  className="h-6 px-2 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] flex items-center gap-1 transition-colors duration-[120ms]"
                >
                  <RotateCcw className="w-3 h-3" strokeWidth={1.75} />
                  <span>Reset</span>
                </button>
              </div>
              <textarea
                value={propsJson}
                onChange={(e) => {
                  setActiveBatchRow(null);
                  setPropsJson(e.target.value);
                }}
                aria-label="Composition JSON props"
                spellCheck={false}
                className="flex-1 p-3 bg-[var(--bg)] border border-[var(--line)] rounded-[var(--r-md)] text-xs font-mono text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent resize-none leading-relaxed"
              />
              {!parsedJson.ok && (
                <div className="mt-2 px-3 py-1.5 rounded-[var(--r-md)] bg-[var(--raised)] border border-[var(--line)] text-[11px] font-mono text-[var(--text)]">
                  {parsedJson.error}
                </div>
              )}
            </div>
          </div>
        )}

        {rightTab === 'code' && (
          <div className="flex-1 min-h-0 flex flex-col px-3.5 pb-3.5">
            <div className="h-8 flex items-center justify-between">
              <span className="text-[11px] font-mono text-[var(--text-dim)]">
                Hot reload · Sandboxed
              </span>
              <button
                type="button"
                onClick={() => setScriptText(template.sourceCode)}
                className="h-6 px-2 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] flex items-center gap-1 transition-colors duration-[120ms]"
              >
                <RotateCcw className="w-3 h-3" strokeWidth={1.75} />
                <span>Reset script</span>
              </button>
            </div>
            <textarea
              value={scriptText}
              onChange={(e) => setScriptText(e.target.value)}
              aria-label="Live composition script editor"
              spellCheck={false}
              className="flex-1 p-3 bg-[var(--bg)] border border-[var(--line)] rounded-[var(--r-md)] text-[11px] font-mono text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent resize-none leading-relaxed"
            />
            <div className="mt-2 px-2.5 py-2 rounded-[var(--r-md)] bg-[var(--raised)] text-[10px] font-mono text-[var(--text-dim)]">
              Hooks: useCurrentFrame(), useVideoConfig(), interpolate(), interpolateColors(), spring(), Easing, Sequence()
            </div>
          </div>
        )}

        {rightTab === 'batch' && (
          <div className="flex-1 min-h-0 flex flex-col px-3.5 pb-3.5">
            <div className="py-2 space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-[var(--text)]">
                  Data rows ({parsedBatch.ok ? parsedBatch.rows.length : 0})
                </span>
                <button
                  type="button"
                  disabled={!parsedBatch.ok || parsedBatch.rows.length === 0}
                  onClick={handleInsertBatchSeries}
                  className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] font-medium text-[var(--text)] disabled:opacity-40 flex items-center gap-1.5 transition-colors duration-[120ms]"
                >
                  <Layers className="w-3 h-3 text-[var(--text-dim)]" strokeWidth={1.75} />
                  <span>Insert all as Series</span>
                </button>
              </div>
              {parsedBatch.ok && (
                <div className="flex flex-wrap gap-1.5">
                  {parsedBatch.rows.map((row, idx) => (
                    <button
                      key={idx}
                      type="button"
                      onClick={() => setActiveBatchRow(idx)}
                      className={`h-6 px-2 rounded-[var(--r-sm)] text-[11px] font-mono transition-colors duration-[120ms] ${
                        activeBatchRow === idx
                          ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)] font-medium'
                          : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised-2)]'
                      }`}
                    >
                      #{idx + 1}{' '}
                      {String(row.title ?? row.headline ?? row.label ?? row.brand ?? 'Row').slice(0, 14)}
                    </button>
                  ))}
                </div>
              )}
            </div>

            <textarea
              value={batchText}
              onChange={(e) => setBatchText(e.target.value)}
              aria-label="Batch render data rows JSON"
              spellCheck={false}
              className="flex-1 p-3 bg-[var(--bg)] border border-[var(--line)] rounded-[var(--r-md)] text-[11px] font-mono text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent resize-none leading-relaxed"
            />
            {!parsedBatch.ok && (
              <div className="mt-2 px-3 py-1.5 rounded-[var(--r-md)] bg-[var(--raised)] border border-[var(--line)] text-[11px] font-mono text-[var(--text)]">
                {parsedBatch.error}
              </div>
            )}
          </div>
        )}
      </aside>
    </main>
  );
};
