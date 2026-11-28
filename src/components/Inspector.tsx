import React, { useState } from 'react';
import { ChevronLeft, ChevronRight, Plus, Trash2 } from 'lucide-react';
import { evaluateKeyframes, getClipParamAtFrame } from '../core/keyframes';
import type {
  AnimatableParam,
  BlendMode,
  Command,
  EasingType,
  ProjectState,
  TransitionKind,
} from '../core/types';
import { RangeSlider } from './RangeSlider';

interface InspectorProps {
  project: ProjectState;
  collapsed: boolean;
  onToggleCollapse: () => void;
  onDispatch: (cmd: Command) => void;
}

type InspectorTab = 'transform' | 'fx' | 'keyframes' | 'audio';

const BLEND_MODES: BlendMode[] = ['normal', 'multiply', 'screen', 'overlay', 'add'];
const TRANSITIONS: TransitionKind[] = ['none', 'cut', 'fade', 'dissolve', 'wipe', 'slide', 'zoom', 'push'];
const EASINGS: EasingType[] = ['linear', 'ease', 'bezier', 'spring', 'hold'];
const PARAMS: AnimatableParam[] = ['scale', 'opacity', 'x', 'y', 'rotation', 'volumeDb'];

export const Inspector: React.FC<InspectorProps> = ({
  project,
  collapsed,
  onToggleCollapse,
  onDispatch,
}) => {
  const [tab, setTab] = useState<InspectorTab>('transform');
  const [kfParam, setKfParam] = useState<AnimatableParam>('scale');
  const [kfEasing, setKfEasing] = useState<EasingType>('ease');

  if (collapsed) {
    return (
      <aside className="w-10 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col items-center py-2">
        <button
          type="button"
          onClick={onToggleCollapse}
          aria-label="Expand Inspector"
          title="Expand Inspector"
          className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
        >
          <ChevronLeft className="w-4 h-4" strokeWidth={1.75} />
        </button>
      </aside>
    );
  }

  const clip = project.clips.find((c) => c.id === project.selectedClipId) ?? null;

  const renderSlider = (
    label: string,
    value: number,
    min: number,
    max: number,
    step: number,
    suffix: string,
    onChange: (val: number) => void
  ) => (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between text-[11px]">
        <label className="text-[var(--text-dim)]">{label}</label>
        <span className="font-mono tabular-nums text-[var(--text)]">
          {value.toFixed(step < 1 ? 2 : 0)}
          {suffix}
        </span>
      </div>
      <RangeSlider
        min={min}
        max={max}
        step={step}
        value={value}
        ariaLabel={label}
        onChange={onChange}
      />
    </div>
  );

  // Build SVG polyline path for Keyframe Curve Graph Editor
  const buildCurvePath = () => {
    if (!clip) return '';
    const kfs = clip.keyframes[kfParam];
    const baseVal = kfParam === 'volumeDb' ? clip.audio.volumeDb : clip.transform[kfParam];
    const samples = 48;
    const pts: Array<[number, number]> = [];
    const values: number[] = [];
    for (let i = 0; i <= samples; i++) {
      const f = (i / samples) * clip.durationFrames;
      values.push(evaluateKeyframes(kfs, f, baseVal));
    }
    const minV = Math.min(...values, baseVal) - 0.1;
    const maxV = Math.max(...values, baseVal) + 0.1;
    const span = Math.max(0.001, maxV - minV);

    for (let i = 0; i <= samples; i++) {
      const x = (i / samples) * 220;
      const y = 78 - ((values[i] - minV) / span) * 66;
      pts.push([x, y]);
    }
    return pts.map((p, i) => `${i === 0 ? 'M' : 'L'}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(' ');
  };

  return (
    <aside
      aria-label="Inspector"
      className="w-72 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col min-h-0 overflow-hidden select-none"
    >
      {/* Header: 40px, no bottom border */}
      <div className="h-10 px-3.5 flex items-center justify-between gap-2 shrink-0">
        <span className="text-xs font-semibold text-[var(--text)] truncate">
          {clip ? clip.name : 'Inspector'}
        </span>
        <button
          type="button"
          onClick={onToggleCollapse}
          aria-label="Collapse Inspector"
          title="Collapse Inspector"
          className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] shrink-0 transition-colors duration-[120ms]"
        >
          <ChevronRight className="w-3.5 h-3.5" strokeWidth={1.75} />
        </button>
      </div>

      {/* Borderless tabs with rounded 2px --accent underline */}
      <div className="px-3.5 flex items-center gap-4 shrink-0">
        {(
          [
            { id: 'transform', label: 'Motion' },
            { id: 'fx', label: 'Color' },
            { id: 'keyframes', label: 'Graph' },
            { id: 'audio', label: 'Audio' },
          ] as const
        ).map((item) => {
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setTab(item.id)}
              className={`relative h-8 text-[11px] font-medium transition-colors duration-[120ms] whitespace-nowrap ${
                active
                  ? 'text-[var(--text)]'
                  : 'text-[var(--text-dim)] hover:text-[var(--text)]'
              }`}
            >
              <span>{item.label}</span>
              {active && (
                <span
                  aria-hidden="true"
                  className="absolute bottom-0 inset-x-0 h-0.5 rounded-[var(--r-full)] bg-[var(--accent)]"
                />
              )}
            </button>
          );
        })}
      </div>

      {!clip ? (
        <div className="flex-1 flex items-center justify-center p-4 text-xs text-[var(--text-mute)]">
          Select a clip on the timeline.
        </div>
      ) : (
        <div className="flex-1 overflow-y-auto p-3.5 space-y-4">
          {tab === 'transform' && (
            <>
              {/* Text content editor when text clip selected */}
              {clip.kind === 'text' && clip.textConfig && (
                <div className="space-y-2.5 pb-3.5 border-b border-[var(--line)]">
                  <label className="text-[11px] font-medium text-[var(--text)] block">Text</label>
                  <textarea
                    rows={2}
                    value={clip.textConfig.text}
                    onChange={(e) =>
                      onDispatch({
                        type: 'update_clip_text',
                        clipId: clip.id,
                        patch: { text: e.target.value },
                      })
                    }
                    className="w-full p-2 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent resize-none"
                  />
                  {renderSlider('Font Size', clip.textConfig.fontSize, 14, 72, 1, 'px', (v) =>
                    onDispatch({
                      type: 'update_clip_text',
                      clipId: clip.id,
                      patch: { fontSize: v },
                    })
                  )}
                </div>
              )}

              {/* Transform */}
              <div className="space-y-3">
                {renderSlider('Scale', clip.transform.scale, 0.2, 3, 0.02, 'x', (v) =>
                  onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { scale: v } })
                )}
                {renderSlider('Position X', clip.transform.x, -0.8, 0.8, 0.01, '', (v) =>
                  onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { x: v } })
                )}
                {renderSlider('Position Y', clip.transform.y, -0.8, 0.8, 0.01, '', (v) =>
                  onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { y: v } })
                )}
                {renderSlider('Rotation', clip.transform.rotation, -180, 180, 1, '°', (v) =>
                  onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { rotation: v } })
                )}
                {renderSlider('Opacity', clip.transform.opacity, 0, 1, 0.02, '', (v) =>
                  onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { opacity: v } })
                )}
              </div>

              {/* Flip & Blend Mode */}
              <div className="pt-3.5 border-t border-[var(--line)] space-y-3">
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() =>
                      onDispatch({
                        type: 'update_clip_transform',
                        clipId: clip.id,
                        patch: { flipX: !clip.transform.flipX },
                      })
                    }
                    className={`h-8 rounded-[var(--r-md)] text-[11px] font-medium transition-colors duration-[120ms] ${
                      clip.transform.flipX
                        ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                        : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised-2)]'
                    }`}
                  >
                    Flip horizontal
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      onDispatch({
                        type: 'update_clip_transform',
                        clipId: clip.id,
                        patch: { flipY: !clip.transform.flipY },
                      })
                    }
                    className={`h-8 rounded-[var(--r-md)] text-[11px] font-medium transition-colors duration-[120ms] ${
                      clip.transform.flipY
                        ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                        : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised-2)]'
                    }`}
                  >
                    Flip vertical
                  </button>
                </div>

                <div className="flex items-center justify-between gap-2">
                  <label htmlFor="blend-mode-select" className="text-[11px] text-[var(--text-dim)]">
                    Blend mode
                  </label>
                  <select
                    id="blend-mode-select"
                    value={clip.blendMode}
                    onChange={(e) =>
                      onDispatch({
                        type: 'update_clip_meta',
                        clipId: clip.id,
                        blendMode: e.target.value as BlendMode,
                      })
                    }
                    className="h-7 px-2.5 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent"
                  >
                    {BLEND_MODES.map((m) => (
                      <option key={m} value={m}>
                        {m}
                      </option>
                    ))}
                  </select>
                </div>

                {renderSlider('Speed', clip.speed, 0.25, 4, 0.25, 'x', (v) =>
                  onDispatch({ type: 'update_clip_meta', clipId: clip.id, speed: v })
                )}
              </div>

              {/* Transitions */}
              <div className="pt-3.5 border-t border-[var(--line)] space-y-2">
                <span className="text-[11px] font-medium text-[var(--text)] block">Transitions</span>
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label htmlFor="trans-in" className="text-[10px] text-[var(--text-dim)] block mb-1">
                      In ({clip.transitionIn.durationFrames}f)
                    </label>
                    <select
                      id="trans-in"
                      value={clip.transitionIn.kind}
                      onChange={(e) =>
                        onDispatch({
                          type: 'set_transition',
                          clipId: clip.id,
                          edge: 'in',
                          kind: e.target.value as TransitionKind,
                          durationFrames: e.target.value === 'none' ? 0 : 15,
                        })
                      }
                      className="w-full h-7 px-2 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]"
                    >
                      {TRANSITIONS.map((t) => (
                        <option key={t} value={t}>
                          {t}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label htmlFor="trans-out" className="text-[10px] text-[var(--text-dim)] block mb-1">
                      Out ({clip.transitionOut.durationFrames}f)
                    </label>
                    <select
                      id="trans-out"
                      value={clip.transitionOut.kind}
                      onChange={(e) =>
                        onDispatch({
                          type: 'set_transition',
                          clipId: clip.id,
                          edge: 'out',
                          kind: e.target.value as TransitionKind,
                          durationFrames: e.target.value === 'none' ? 0 : 15,
                        })
                      }
                      className="w-full h-7 px-2 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]"
                    >
                      {TRANSITIONS.map((t) => (
                        <option key={t} value={t}>
                          {t}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              </div>
            </>
          )}

          {tab === 'fx' && (
            <div className="space-y-3">
              {renderSlider('Exposure', clip.effects.exposure, -1.5, 1.5, 0.05, ' EV', (v) =>
                onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { exposure: v } })
              )}
              {renderSlider('Contrast', clip.effects.contrast, 0.5, 2, 0.02, '', (v) =>
                onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { contrast: v } })
              )}
              {renderSlider('Saturation', clip.effects.saturation, 0, 2, 0.02, '', (v) =>
                onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { saturation: v } })
              )}
              {renderSlider('Temperature', clip.effects.temperature, -1, 1, 0.05, '', (v) =>
                onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { temperature: v } })
              )}
              <div className="pt-3 border-t border-[var(--line)] space-y-3">
                {renderSlider('Gaussian Blur', clip.effects.blur, 0, 16, 0.5, 'px', (v) =>
                  onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { blur: v } })
                )}
                {renderSlider('Glow', clip.effects.glow, 0, 1, 0.05, '', (v) =>
                  onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { glow: v } })
                )}
                {renderSlider('Vignette', clip.effects.vignette, 0, 1, 0.05, '', (v) =>
                  onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { vignette: v } })
                )}
                {renderSlider('Film Grain', clip.effects.grain, 0, 1, 0.05, '', (v) =>
                  onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { grain: v } })
                )}
                {renderSlider('Glitch', clip.effects.glitch, 0, 1, 0.05, '', (v) =>
                  onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { glitch: v } })
                )}
              </div>
              <button
                type="button"
                onClick={() =>
                  onDispatch({
                    type: 'apply_effect',
                    clipId: clip.id,
                    patch: {
                      exposure: 0,
                      contrast: 1,
                      saturation: 1,
                      temperature: 0,
                      blur: 0,
                      glow: 0,
                      vignette: 0.15,
                      grain: 0.05,
                      glitch: 0,
                    },
                  })
                }
                className="w-full h-8 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] font-medium text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
              >
                Reset grade
              </button>
            </div>
          )}

          {tab === 'keyframes' && (
            <div className="space-y-3">
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label htmlFor="kf-param" className="text-[10px] text-[var(--text-dim)] block mb-1">
                    Parameter
                  </label>
                  <select
                    id="kf-param"
                    value={kfParam}
                    onChange={(e) => setKfParam(e.target.value as AnimatableParam)}
                    className="w-full h-7 px-2 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]"
                  >
                    {PARAMS.map((p) => (
                      <option key={p} value={p}>
                        {p}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="kf-easing" className="text-[10px] text-[var(--text-dim)] block mb-1">
                    Curve
                  </label>
                  <select
                    id="kf-easing"
                    value={kfEasing}
                    onChange={(e) => setKfEasing(e.target.value as EasingType)}
                    className="w-full h-7 px-2 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)]"
                  >
                    {EASINGS.map((es) => (
                      <option key={es} value={es}>
                        {es}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {/* SVG Curve Graph Editor with --accent curve & --text rounded diamond keyframes */}
              <div className="bg-[var(--bg)] border border-[var(--line)] rounded-[var(--r-md)] p-2.5">
                <svg viewBox="0 0 220 90" className="w-full h-24 overflow-visible">
                  <line x1="0" y1="22" x2="220" y2="22" stroke="var(--line)" strokeWidth="1" />
                  <line x1="0" y1="50" x2="220" y2="50" stroke="var(--line)" strokeWidth="1" />
                  <line x1="0" y1="78" x2="220" y2="78" stroke="var(--line)" strokeWidth="1" />
                  <path d={buildCurvePath()} fill="none" stroke="var(--accent)" strokeWidth="2" strokeLinecap="round" />
                  {(clip.keyframes[kfParam] ?? []).map((kf) => {
                    const x = (kf.frame / Math.max(1, clip.durationFrames)) * 220;
                    return (
                      <rect
                        key={kf.id}
                        x={x - 4}
                        y={41}
                        width="8"
                        height="8"
                        rx="2"
                        fill="var(--text)"
                        transform={`rotate(45 ${x} 45)`}
                      />
                    );
                  })}
                </svg>
              </div>

              <button
                type="button"
                onClick={() => {
                  const localF = Math.max(
                    0,
                    Math.min(clip.durationFrames, project.playheadFrame - clip.startFrame)
                  );
                  const currentVal = getClipParamAtFrame(clip, kfParam, project.playheadFrame);
                  onDispatch({
                    type: 'set_keyframe',
                    clipId: clip.id,
                    param: kfParam,
                    frame: localF,
                    value: currentVal,
                    easing: kfEasing,
                  });
                }}
                className="w-full h-8 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[var(--text)] text-xs font-medium transition-colors duration-[120ms] flex items-center justify-center gap-1.5"
              >
                <Plus className="w-3.5 h-3.5 text-[var(--text-dim)]" strokeWidth={1.75} />
                <span>Add keyframe</span>
              </button>

              {/* Keyframe List */}
              <div className="space-y-1.5">
                {(clip.keyframes[kfParam] ?? []).length === 0 ? (
                  <div className="text-[11px] text-[var(--text-mute)] py-2">
                    No keyframes on {kfParam}.
                  </div>
                ) : (
                  (clip.keyframes[kfParam] ?? []).map((kf) => (
                    <div
                      key={kf.id}
                      className="h-8 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] flex items-center justify-between text-[11px] font-mono tabular-nums"
                    >
                      <span className="flex items-center gap-2 text-[var(--text-dim)]">
                        <span
                          aria-hidden="true"
                          className="w-2 h-2 rotate-45 rounded-[2px] bg-[var(--text)] inline-block shrink-0"
                        />
                        +{kf.frame}f
                      </span>
                      <span className="text-[var(--text)]">{kf.value.toFixed(2)}</span>
                      <span className="text-[var(--text-mute)]">{kf.easing}</span>
                      <button
                        type="button"
                        onClick={() =>
                          onDispatch({
                            type: 'delete_keyframe',
                            clipId: clip.id,
                            param: kfParam,
                            frame: kf.frame,
                          })
                        }
                        aria-label={`Delete keyframe at frame ${kf.frame}`}
                        className="text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
                      >
                        <Trash2 className="w-3.5 h-3.5" strokeWidth={1.75} />
                      </button>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}

          {tab === 'audio' && (
            <div className="space-y-3">
              {renderSlider('Volume', clip.audio.volumeDb, -36, 12, 0.5, ' dB', (v) =>
                onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { volumeDb: v } })
              )}
              {renderSlider('EQ Low (120Hz)', clip.audio.eqLow, -12, 12, 0.5, ' dB', (v) =>
                onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { eqLow: v } })
              )}
              {renderSlider('EQ Mid (1kHz)', clip.audio.eqMid, -12, 12, 0.5, ' dB', (v) =>
                onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { eqMid: v } })
              )}
              {renderSlider('EQ High (8kHz)', clip.audio.eqHigh, -12, 12, 0.5, ' dB', (v) =>
                onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { eqHigh: v } })
              )}
              {renderSlider('Compressor', clip.audio.compression, 0, 1, 0.05, '', (v) =>
                onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { compression: v } })
              )}
              {renderSlider('Noise Reduction', clip.audio.noiseReduction, 0, 1, 0.05, '', (v) =>
                onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { noiseReduction: v } })
              )}
              <div className="pt-3 border-t border-[var(--line)] flex items-center justify-between">
                <span className="text-[11px] text-[var(--text-dim)]">Auto ducking</span>
                <button
                  type="button"
                  onClick={() =>
                    onDispatch({
                      type: 'update_clip_audio',
                      clipId: clip.id,
                      patch: { ducking: !clip.audio.ducking },
                    })
                  }
                  className={`h-7 px-3 rounded-[var(--r-full)] text-[11px] font-medium transition-colors duration-[120ms] ${
                    clip.audio.ducking
                      ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                      : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)]'
                  }`}
                >
                  {clip.audio.ducking ? 'On' : 'Off'}
                </button>
              </div>
              <button
                type="button"
                onClick={() => onDispatch({ type: 'normalize_audio', targetLufs: -14 })}
                className="w-full h-8 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] font-medium text-[var(--text)] transition-colors duration-[120ms]"
              >
                Normalize to -14 LUFS
              </button>
            </div>
          )}
        </div>
      )}
    </aside>
  );
};
