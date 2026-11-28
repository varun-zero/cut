import React, { useState } from 'react';
import { BUILTIN_COMPOSITIONS } from '../core/compositions';
import { evaluateKeyframes, getClipParamAtFrame } from '../core/keyframes';
import type {
  AnimatableParam,
  BlendMode,
  Command,
  EasingType,
  ProjectState,
  TransitionKind,
} from '../core/types';
import {
  IconAudio,
  IconChevronDown,
  IconChevronLeft,
  IconChevronRight,
  IconComps,
  IconMedia,
  IconPlus,
  IconReset,
  IconText,
  IconTrash,
} from './Icons';
import { ScrubField, ScrubValueInput } from './ScrubField';

export type InspectorTab = 'transform' | 'fx' | 'keyframes' | 'audio';

interface InspectorProps {
  project: ProjectState;
  width: number;
  collapsed: boolean;
  activeTab: InspectorTab;
  onChangeTab: (tab: InspectorTab) => void;
  onToggleCollapse: () => void;
  onDispatch: (cmd: Command) => void;
  onEditCompCode: (templateId: string, clipId: string) => void;
}

const BLEND_MODES: BlendMode[] = ['normal', 'multiply', 'screen', 'overlay', 'add'];
const TRANSITIONS: TransitionKind[] = ['none', 'cut', 'fade', 'dissolve', 'wipe', 'slide', 'zoom', 'push'];
const EASINGS: EasingType[] = ['linear', 'ease', 'bezier', 'spring', 'hold'];
const PARAMS: AnimatableParam[] = ['scale', 'opacity', 'x', 'y', 'rotation', 'volumeDb'];

const SectionGroup: React.FC<{
  title: string;
  defaultOpen?: boolean;
  rightSlot?: React.ReactNode;
  children: React.ReactNode;
}> = ({ title, defaultOpen = true, rightSlot, children }) => {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="border-b border-[var(--border)]">
      <div className="h-7 px-3 flex items-center justify-between gap-2 bg-[var(--surface-elevated)]/55">
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          aria-expanded={open}
          className="flex-1 flex items-center gap-1.5 text-left text-[11px] font-semibold text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
        >
          {open ? (
            <IconChevronDown size={12} className="text-[var(--text-tertiary)] shrink-0" />
          ) : (
            <IconChevronRight size={12} className="text-[var(--text-tertiary)] shrink-0" />
          )}
          <span>{title}</span>
        </button>
        {rightSlot}
      </div>
      {open && <div className="px-3 py-2.5 space-y-2">{children}</div>}
    </div>
  );
};

export const Inspector: React.FC<InspectorProps> = ({
  project,
  width,
  collapsed,
  activeTab,
  onChangeTab,
  onToggleCollapse,
  onDispatch,
  onEditCompCode,
}) => {
  const [kfParam, setKfParam] = useState<AnimatableParam>('scale');
  const [kfEasing, setKfEasing] = useState<EasingType>('ease');

  if (collapsed) {
    return (
      <aside
        aria-label="Inspector (collapsed)"
        className="w-9 shrink-0 bg-[var(--surface-panel)] flex flex-col items-center py-2 select-none"
      >
        <button
          type="button"
          onClick={onToggleCollapse}
          aria-label="Expand Inspector"
          title="Expand Inspector"
          className="w-7 h-7 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)] flex items-center justify-center cut-transition"
        >
          <IconChevronLeft size={14} />
        </button>
      </aside>
    );
  }

  const clip = project.clips.find((c) => c.id === project.selectedClipId) ?? null;
  const compTemplate =
    clip?.kind === 'comp' && clip.compConfig
      ? BUILTIN_COMPOSITIONS.find((c) => c.id === clip.compConfig?.templateId) ?? null
      : null;

  const localFrame = clip
    ? Math.max(0, Math.min(clip.durationFrames, project.playheadFrame - clip.startFrame))
    : 0;

  const hasKeyframeAtPlayhead = (param: AnimatableParam): boolean => {
    if (!clip) return false;
    return (clip.keyframes[param] ?? []).some((k) => Math.abs(k.frame - localFrame) <= 1);
  };

  const toggleKeyframe = (param: AnimatableParam, currentValue: number) => {
    if (!clip) return;
    const existing = (clip.keyframes[param] ?? []).find((k) => Math.abs(k.frame - localFrame) <= 1);
    if (existing) {
      onDispatch({ type: 'delete_keyframe', clipId: clip.id, param, frame: existing.frame });
    } else {
      onDispatch({
        type: 'set_keyframe',
        clipId: clip.id,
        param,
        frame: localFrame,
        value: currentValue,
        easing: kfEasing,
      });
    }
  };

  const togglePositionKeyframes = () => {
    if (!clip) return;
    const hasX = hasKeyframeAtPlayhead('x');
    const hasY = hasKeyframeAtPlayhead('y');
    if (hasX || hasY) {
      if (hasX) toggleKeyframe('x', clip.transform.x);
      if (hasY) toggleKeyframe('y', clip.transform.y);
    } else {
      toggleKeyframe('x', clip.transform.x);
      toggleKeyframe('y', clip.transform.y);
    }
  };

  const buildCurveData = () => {
    if (!clip) return { path: '', points: [] as Array<{ id: string; x: number; y: number; frame: number }> };
    const kfs = clip.keyframes[kfParam] ?? [];
    const baseVal = kfParam === 'volumeDb' ? clip.audio.volumeDb : clip.transform[kfParam];
    const samples = 56;
    const values: number[] = [];
    for (let i = 0; i <= samples; i++) {
      const f = (i / samples) * clip.durationFrames;
      values.push(evaluateKeyframes(kfs, f, baseVal));
    }
    const minV = Math.min(...values, baseVal) - 0.1;
    const maxV = Math.max(...values, baseVal) + 0.1;
    const span = Math.max(0.001, maxV - minV);

    const mapY = (v: number) => 82 - ((v - minV) / span) * 68;
    const pts: Array<[number, number]> = [];
    for (let i = 0; i <= samples; i++) {
      pts.push([(i / samples) * 240, mapY(values[i])]);
    }
    const path = pts
      .map((p, i) => `${i === 0 ? 'M' : 'L'}${p[0].toFixed(1)},${p[1].toFixed(1)}`)
      .join(' ');
    const points = kfs.map((kf) => ({
      id: kf.id,
      x: (kf.frame / Math.max(1, clip.durationFrames)) * 240,
      y: mapY(kf.value),
      frame: kf.frame,
    }));
    return { path, points };
  };

  const curveData = buildCurveData();
  const playheadCurveX = clip ? (localFrame / Math.max(1, clip.durationFrames)) * 240 : 0;

  const ClipKindIcon =
    clip?.kind === 'comp'
      ? IconComps
      : clip?.kind === 'audio'
        ? IconAudio
        : clip?.kind === 'text'
          ? IconText
          : IconMedia;

  const clipTypeColor =
    clip?.kind === 'comp'
      ? 'var(--clip-comp)'
      : clip?.kind === 'audio'
        ? 'var(--clip-audio)'
        : clip?.kind === 'text'
          ? 'var(--clip-text)'
          : 'var(--clip-video)';

  const positionKeyframed = hasKeyframeAtPlayhead('x') || hasKeyframeAtPlayhead('y');
  const positionModified =
    clip !== null && (Math.abs(clip.transform.x) > 0.004 || Math.abs(clip.transform.y) > 0.004);

  return (
    <aside
      aria-label="Inspector"
      style={{ width }}
      className="shrink-0 bg-[var(--surface-panel)] flex flex-col min-h-0 overflow-hidden select-none"
    >
      {/* Header (32px) */}
      <div className="h-8 px-3 bg-[var(--surface-elevated)] border-b border-[var(--border)] flex items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-1.5 min-w-0">
          {clip && (
            <ClipKindIcon size={13} className="shrink-0" style={{ color: clipTypeColor }} />
          )}
          <span className="text-[12px] font-semibold text-[var(--text-primary)] truncate">
            {clip ? clip.name : 'Inspector'}
          </span>
        </div>
        <button
          type="button"
          onClick={onToggleCollapse}
          aria-label="Collapse Inspector"
          title="Collapse Inspector"
          className="w-6 h-6 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)] flex items-center justify-center shrink-0 cut-transition"
        >
          <IconChevronRight size={13} />
        </button>
      </div>

      {/* Inspector Tabs (32px) */}
      <div className="h-8 px-2 bg-[var(--surface-elevated)] border-b border-[var(--border)] flex items-center gap-1 shrink-0">
        {(
          [
            { id: 'transform', label: clip?.kind === 'comp' ? 'Comp' : 'Video' },
            { id: 'fx', label: 'Color' },
            { id: 'keyframes', label: 'Graph' },
            { id: 'audio', label: 'Audio' },
          ] as const
        ).map((item) => {
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onChangeTab(item.id)}
              className={`relative h-6 px-2.5 rounded-[var(--r-sm)] text-[11px] font-medium whitespace-nowrap cut-transition ${
                active
                  ? 'bg-[var(--surface-control)] text-[var(--text-primary)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              <span>{item.label}</span>
              {active && (
                <span
                  aria-hidden="true"
                  className="absolute bottom-0 inset-x-1.5 h-[2px] rounded-[var(--r-full)] bg-[var(--accent)]"
                />
              )}
            </button>
          );
        })}
      </div>

      {!clip ? (
        <div className="flex-1 flex items-center justify-center p-6 text-center">
          <div className="text-[11px] text-[var(--text-tertiary)]">No clip selected</div>
        </div>
      ) : (
        <div className="flex-1 overflow-y-auto">
          {activeTab === 'transform' && (
            <>
              {/* Context-Aware Composition Props */}
              {clip.kind === 'comp' && clip.compConfig && compTemplate && (
                <SectionGroup
                  title={compTemplate.name}
                  rightSlot={
                    <button
                      type="button"
                      onClick={() => onEditCompCode(compTemplate.id, clip.id)}
                      title="Edit composition code"
                      className="h-5 px-2 rounded-[var(--r-sm)] bg-[var(--accent-tint)] border border-[var(--accent-border)] text-[10px] font-medium text-[var(--text-primary)] hover:bg-[var(--accent)] hover:text-[var(--on-accent)] flex items-center gap-1 cut-transition"
                    >
                      <IconComps size={11} />
                      <span>Code</span>
                    </button>
                  }
                >
                  {compTemplate.propsSchema.map((field) => {
                    const currentVal = clip.compConfig?.props[field.key] ?? compTemplate.defaultProps[field.key];
                    const updateCompProp = (val: unknown) => {
                      onDispatch({
                        type: 'run_composition',
                        clipId: clip.id,
                        templateId: compTemplate.id,
                        props: { ...(clip.compConfig?.props ?? {}), [field.key]: val },
                        customScript: clip.compConfig?.customScript,
                      });
                    };

                    if (field.type === 'number') {
                      return (
                        <ScrubField
                          key={field.key}
                          label={field.label}
                          value={Number(currentVal ?? 0)}
                          min={field.min ?? 0}
                          max={field.max ?? 100}
                          step={field.step ?? 1}
                          defaultValue={Number(compTemplate.defaultProps[field.key] ?? 0)}
                          onChange={updateCompProp}
                        />
                      );
                    }
                    if (field.type === 'color') {
                      return (
                        <div key={field.key} className="flex items-center justify-between gap-2 h-6">
                          <span className="text-[11px] text-[var(--text-secondary)] pl-5">
                            {field.label}
                          </span>
                          <div className="flex items-center gap-2">
                            <span className="text-[11px] font-mono text-[var(--text-primary)]">
                              {String(currentVal ?? '#ECEAE4')}
                            </span>
                            <input
                              type="color"
                              aria-label={field.label}
                              value={String(currentVal ?? '#ECEAE4')}
                              onChange={(e) => updateCompProp(e.target.value)}
                              className="w-5 h-5 rounded-[var(--r-sm)] border border-[var(--border-strong)] bg-transparent cursor-pointer"
                            />
                          </div>
                        </div>
                      );
                    }
                    return (
                      <div key={field.key} className="space-y-1 pl-5">
                        <label className="text-[11px] text-[var(--text-secondary)] block">
                          {field.label}
                        </label>
                        <input
                          type="text"
                          value={String(currentVal ?? '')}
                          onChange={(e) => updateCompProp(e.target.value)}
                          className="w-full h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)] text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] outline-none"
                        />
                      </div>
                    );
                  })}
                </SectionGroup>
              )}

              {/* Text Section */}
              {clip.kind === 'text' && clip.textConfig && (
                <SectionGroup title="Text">
                  <textarea
                    rows={2}
                    aria-label="Text layer content"
                    value={clip.textConfig.text}
                    onChange={(e) =>
                      onDispatch({
                        type: 'update_clip_text',
                        clipId: clip.id,
                        patch: { text: e.target.value },
                      })
                    }
                    className="w-full p-2 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[12px] text-[var(--text-primary)] focus:border-[var(--accent)] outline-none resize-none"
                  />
                  <ScrubField
                    label="Size"
                    value={clip.textConfig.fontSize}
                    min={12}
                    max={84}
                    step={1}
                    defaultValue={28}
                    suffix="px"
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_text', clipId: clip.id, patch: { fontSize: v } })
                    }
                  />
                  <ScrubField
                    label="Tracking"
                    value={clip.textConfig.letterSpacing}
                    min={-2}
                    max={12}
                    step={0.2}
                    defaultValue={0}
                    suffix="px"
                    onChange={(v) =>
                      onDispatch({
                        type: 'update_clip_text',
                        clipId: clip.id,
                        patch: { letterSpacing: v },
                      })
                    }
                  />
                </SectionGroup>
              )}

              {/* Transform Section */}
              {clip.kind !== 'audio' && (
                <SectionGroup
                  title="Transform"
                  rightSlot={
                    <button
                      type="button"
                      onClick={() =>
                        onDispatch({
                          type: 'update_clip_transform',
                          clipId: clip.id,
                          patch: { x: 0, y: 0, scale: 1, rotation: 0, flipX: false, flipY: false },
                        })
                      }
                      title="Reset Transform"
                      aria-label="Reset Transform"
                      className="w-5 h-5 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] flex items-center justify-center"
                    >
                      <IconReset size={11} />
                    </button>
                  }
                >
                  <ScrubField
                    label="Scale"
                    value={clip.transform.scale}
                    min={0.1}
                    max={3}
                    step={0.01}
                    defaultValue={1}
                    zeroPoint={1}
                    suffix="×"
                    keyframed={hasKeyframeAtPlayhead('scale')}
                    onToggleKeyframe={() => toggleKeyframe('scale', clip.transform.scale)}
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { scale: v } })
                    }
                  />

                  {/* Combined Position [X] [Y] Row */}
                  <div className="group flex items-center gap-1.5 h-6 select-none">
                    <button
                      type="button"
                      onClick={togglePositionKeyframes}
                      aria-label="Toggle keyframe for Position"
                      aria-pressed={positionKeyframed}
                      title={positionKeyframed ? 'Remove Position keyframe' : 'Keyframe Position'}
                      className="w-4 h-4 flex items-center justify-center rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] shrink-0 cut-transition"
                    >
                      <span
                        aria-hidden="true"
                        className={`w-2 h-2 rotate-45 rounded-[1px] border transition-colors duration-[80ms] ${
                          positionKeyframed
                            ? 'bg-[var(--accent)] border-[var(--accent)]'
                            : 'bg-transparent border-[var(--text-tertiary)] group-hover:border-[var(--text-secondary)]'
                        }`}
                      />
                    </button>

                    <div className="w-20 shrink-0 text-[11px] text-[var(--text-secondary)] truncate">
                      Position
                    </div>

                    <div className="flex-1 min-w-0 grid grid-cols-2 gap-1">
                      <ScrubValueInput
                        ariaLabel="Position X"
                        value={clip.transform.x}
                        min={-0.8}
                        max={0.8}
                        step={0.01}
                        onChange={(v) =>
                          onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { x: v } })
                        }
                      />
                      <ScrubValueInput
                        ariaLabel="Position Y"
                        value={clip.transform.y}
                        min={-0.8}
                        max={0.8}
                        step={0.01}
                        onChange={(v) =>
                          onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { y: v } })
                        }
                      />
                    </div>

                    <button
                      type="button"
                      disabled={!positionModified}
                      onClick={() =>
                        onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { x: 0, y: 0 } })
                      }
                      aria-label="Reset Position"
                      title={positionModified ? 'Reset Position' : undefined}
                      className={`w-4 h-4 flex items-center justify-center rounded-[var(--r-sm)] shrink-0 cut-transition ${
                        positionModified
                          ? 'text-[var(--text-tertiary)] opacity-0 group-hover:opacity-100 hover:text-[var(--text-primary)] focus-visible:opacity-100'
                          : 'opacity-0 pointer-events-none'
                      }`}
                    >
                      <IconReset size={11} />
                    </button>
                  </div>

                  <ScrubField
                    label="Rotation"
                    value={clip.transform.rotation}
                    min={-180}
                    max={180}
                    step={1}
                    defaultValue={0}
                    suffix="°"
                    keyframed={hasKeyframeAtPlayhead('rotation')}
                    onToggleKeyframe={() => toggleKeyframe('rotation', clip.transform.rotation)}
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { rotation: v } })
                    }
                  />

                  <div className="grid grid-cols-2 gap-1.5 pt-1 pl-5 pr-5">
                    <button
                      type="button"
                      onClick={() =>
                        onDispatch({
                          type: 'update_clip_transform',
                          clipId: clip.id,
                          patch: { flipX: !clip.transform.flipX },
                        })
                      }
                      aria-pressed={clip.transform.flipX}
                      className={`h-6 rounded-[var(--r-sm)] border text-[11px] cut-transition ${
                        clip.transform.flipX
                          ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)]'
                          : 'bg-[var(--surface-control)] border-[var(--border)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                      }`}
                    >
                      Flip H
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
                      aria-pressed={clip.transform.flipY}
                      className={`h-6 rounded-[var(--r-sm)] border text-[11px] cut-transition ${
                        clip.transform.flipY
                          ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)]'
                          : 'bg-[var(--surface-control)] border-[var(--border)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                      }`}
                    >
                      Flip V
                    </button>
                  </div>
                </SectionGroup>
              )}

              {/* Crop Section */}
              {(clip.kind === 'video' || clip.kind === 'image') && (
                <SectionGroup title="Crop" defaultOpen={false}>
                  <ScrubField
                    label="Top"
                    value={clip.transform.cropTop}
                    min={0}
                    max={0.45}
                    step={0.01}
                    defaultValue={0}
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { cropTop: v } })
                    }
                  />
                  <ScrubField
                    label="Bottom"
                    value={clip.transform.cropBottom}
                    min={0}
                    max={0.45}
                    step={0.01}
                    defaultValue={0}
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { cropBottom: v } })
                    }
                  />
                  <ScrubField
                    label="Left"
                    value={clip.transform.cropLeft}
                    min={0}
                    max={0.45}
                    step={0.01}
                    defaultValue={0}
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { cropLeft: v } })
                    }
                  />
                  <ScrubField
                    label="Right"
                    value={clip.transform.cropRight}
                    min={0}
                    max={0.45}
                    step={0.01}
                    defaultValue={0}
                    onChange={(v) =>
                      onDispatch({ type: 'update_clip_transform', clipId: clip.id, patch: { cropRight: v } })
                    }
                  />
                </SectionGroup>
              )}

              {/* Composite Section */}
              {clip.kind !== 'audio' && (
                <SectionGroup title="Composite">
                  <ScrubField
                    label="Opacity"
                    value={Math.round(clip.transform.opacity * 100)}
                    min={0}
                    max={100}
                    step={1}
                    defaultValue={100}
                    suffix="%"
                    keyframed={hasKeyframeAtPlayhead('opacity')}
                    onToggleKeyframe={() => toggleKeyframe('opacity', clip.transform.opacity)}
                    onChange={(v) =>
                      onDispatch({
                        type: 'update_clip_transform',
                        clipId: clip.id,
                        patch: { opacity: Number((v / 100).toFixed(2)) },
                      })
                    }
                  />
                  <div className="flex items-center justify-between gap-2 h-6 pl-5 pr-5">
                    <label htmlFor="blend-mode-select" className="text-[11px] text-[var(--text-secondary)]">
                      Blend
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
                      className="h-6 px-2 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] text-[var(--text-primary)] outline-none cursor-pointer"
                    >
                      {BLEND_MODES.map((m) => (
                        <option key={m} value={m} className="bg-[var(--surface-elevated)]">
                          {m}
                        </option>
                      ))}
                    </select>
                  </div>
                </SectionGroup>
              )}

              {/* Time Section */}
              <SectionGroup title="Time" defaultOpen={clip.kind === 'audio'}>
                <ScrubField
                  label="Speed"
                  value={clip.speed}
                  min={0.25}
                  max={4}
                  step={0.05}
                  defaultValue={1}
                  zeroPoint={1}
                  suffix="×"
                  onChange={(v) =>
                    onDispatch({ type: 'update_clip_meta', clipId: clip.id, speed: v })
                  }
                />
                <div className="grid grid-cols-2 gap-1.5 pt-1 pl-5 pr-5">
                  <div>
                    <label htmlFor="trans-in" className="text-[10px] text-[var(--text-tertiary)] block mb-1">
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
                          durationFrames: e.target.value === 'none' || e.target.value === 'cut' ? 0 : 15,
                        })
                      }
                      className="w-full h-6 px-1.5 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] text-[var(--text-primary)] outline-none"
                    >
                      {TRANSITIONS.map((t) => (
                        <option key={t} value={t} className="bg-[var(--surface-elevated)]">
                          {t}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label htmlFor="trans-out" className="text-[10px] text-[var(--text-tertiary)] block mb-1">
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
                          durationFrames: e.target.value === 'none' || e.target.value === 'cut' ? 0 : 15,
                        })
                      }
                      className="w-full h-6 px-1.5 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] text-[var(--text-primary)] outline-none"
                    >
                      {TRANSITIONS.map((t) => (
                        <option key={t} value={t} className="bg-[var(--surface-elevated)]">
                          {t}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              </SectionGroup>
            </>
          )}

          {activeTab === 'fx' && (
            <>
              <SectionGroup
                title="Color"
                rightSlot={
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
                    title="Reset Color"
                    aria-label="Reset Color"
                    className="w-5 h-5 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] flex items-center justify-center"
                  >
                    <IconReset size={11} />
                  </button>
                }
              >
                <ScrubField
                  label="Exposure"
                  value={clip.effects.exposure}
                  min={-1.5}
                  max={1.5}
                  step={0.05}
                  defaultValue={0}
                  suffix=" EV"
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { exposure: v } })
                  }
                />
                <ScrubField
                  label="Contrast"
                  value={clip.effects.contrast}
                  min={0.5}
                  max={2}
                  step={0.02}
                  defaultValue={1}
                  zeroPoint={1}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { contrast: v } })
                  }
                />
                <ScrubField
                  label="Saturation"
                  value={clip.effects.saturation}
                  min={0}
                  max={2}
                  step={0.02}
                  defaultValue={1}
                  zeroPoint={1}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { saturation: v } })
                  }
                />
                <ScrubField
                  label="Temp"
                  value={clip.effects.temperature}
                  min={-1}
                  max={1}
                  step={0.05}
                  defaultValue={0}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { temperature: v } })
                  }
                />
              </SectionGroup>

              <SectionGroup title="Optical">
                <ScrubField
                  label="Blur"
                  value={clip.effects.blur}
                  min={0}
                  max={16}
                  step={0.5}
                  defaultValue={0}
                  suffix="px"
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { blur: v } })
                  }
                />
                <ScrubField
                  label="Halation"
                  value={clip.effects.glow}
                  min={0}
                  max={1}
                  step={0.05}
                  defaultValue={0}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { glow: v } })
                  }
                />
                <ScrubField
                  label="Vignette"
                  value={clip.effects.vignette}
                  min={0}
                  max={1}
                  step={0.05}
                  defaultValue={0.15}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { vignette: v } })
                  }
                />
                <ScrubField
                  label="Grain"
                  value={clip.effects.grain}
                  min={0}
                  max={1}
                  step={0.05}
                  defaultValue={0.05}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { grain: v } })
                  }
                />
                <ScrubField
                  label="Glitch"
                  value={clip.effects.glitch}
                  min={0}
                  max={1}
                  step={0.05}
                  defaultValue={0}
                  onChange={(v) =>
                    onDispatch({ type: 'apply_effect', clipId: clip.id, patch: { glitch: v } })
                  }
                />
              </SectionGroup>
            </>
          )}

          {activeTab === 'keyframes' && (
            <div className="p-3 space-y-3">
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label htmlFor="kf-param" className="text-[10px] text-[var(--text-tertiary)] block mb-1">
                    Property
                  </label>
                  <select
                    id="kf-param"
                    value={kfParam}
                    onChange={(e) => setKfParam(e.target.value as AnimatableParam)}
                    className="w-full h-6 px-2 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] font-mono text-[var(--text-primary)] outline-none"
                  >
                    {PARAMS.map((p) => (
                      <option key={p} value={p} className="bg-[var(--surface-elevated)]">
                        {p}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label htmlFor="kf-easing" className="text-[10px] text-[var(--text-tertiary)] block mb-1">
                    Easing
                  </label>
                  <select
                    id="kf-easing"
                    value={kfEasing}
                    onChange={(e) => setKfEasing(e.target.value as EasingType)}
                    className="w-full h-6 px-2 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] text-[var(--text-primary)] outline-none"
                  >
                    {EASINGS.map((es) => (
                      <option key={es} value={es} className="bg-[var(--surface-elevated)]">
                        {es}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="flex items-center gap-1">
                {EASINGS.map((es) => (
                  <button
                    key={es}
                    type="button"
                    onClick={() => setKfEasing(es)}
                    className={`flex-1 h-6 rounded-[var(--r-sm)] border text-[10px] capitalize cut-transition ${
                      kfEasing === es
                        ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)]'
                        : 'bg-[var(--surface-control)] border-[var(--border)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    {es}
                  </button>
                ))}
              </div>

              <div className="bg-[var(--surface-bg)] border border-[var(--border)] rounded-[var(--r-sm)] p-2">
                <svg viewBox="0 0 240 94" className="w-full h-24 overflow-visible">
                  {[16, 48, 80].map((y) => (
                    <line
                      key={y}
                      x1="0"
                      y1={y}
                      x2="240"
                      y2={y}
                      stroke="var(--border)"
                      strokeWidth="1"
                    />
                  ))}
                  <line
                    x1={playheadCurveX}
                    y1="4"
                    x2={playheadCurveX}
                    y2="90"
                    stroke="var(--playhead)"
                    strokeWidth="1"
                    strokeDasharray="2 2"
                  />
                  <path
                    d={curveData.path}
                    fill="none"
                    stroke="var(--accent)"
                    strokeWidth="2"
                    strokeLinecap="round"
                  />
                  {curveData.points.map((pt) => (
                    <rect
                      key={pt.id}
                      x={pt.x - 3.5}
                      y={pt.y - 3.5}
                      width="7"
                      height="7"
                      rx="1.5"
                      fill="var(--text-primary)"
                      stroke="var(--surface-bg)"
                      strokeWidth="1"
                      transform={`rotate(45 ${pt.x} ${pt.y})`}
                    />
                  ))}
                </svg>
              </div>

              <button
                type="button"
                onClick={() => {
                  const currentVal = getClipParamAtFrame(clip, kfParam, project.playheadFrame);
                  onDispatch({
                    type: 'set_keyframe',
                    clipId: clip.id,
                    param: kfParam,
                    frame: localFrame,
                    value: currentVal,
                    easing: kfEasing,
                  });
                }}
                className="w-full h-7 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[var(--text-primary)] text-[11px] font-medium flex items-center justify-center gap-1.5 cut-transition"
              >
                <IconPlus size={13} className="text-[var(--accent)]" />
                <span>Keyframe +{localFrame}f</span>
              </button>

              <div className="space-y-1">
                {(clip.keyframes[kfParam] ?? []).length === 0 ? (
                  <div className="text-[11px] text-[var(--text-tertiary)] py-2 text-center">
                    No keyframes
                  </div>
                ) : (
                  (clip.keyframes[kfParam] ?? []).map((kf) => (
                    <div
                      key={kf.id}
                      className="h-7 px-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--border)] flex items-center justify-between text-[11px] font-mono tabular-nums"
                    >
                      <span className="flex items-center gap-1.5 text-[var(--text-secondary)]">
                        <span
                          aria-hidden="true"
                          className="w-2 h-2 rotate-45 rounded-[1px] bg-[var(--accent)] inline-block"
                        />
                        +{kf.frame}f
                      </span>
                      <span className="text-[var(--text-primary)]">{kf.value.toFixed(2)}</span>
                      <span className="text-[10px] text-[var(--text-tertiary)]">{kf.easing}</span>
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
                        className="text-[var(--text-tertiary)] hover:text-[var(--danger)] cut-transition"
                      >
                        <IconTrash size={12} />
                      </button>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}

          {activeTab === 'audio' && (
            <>
              <SectionGroup title="Level">
                <ScrubField
                  label="Gain"
                  value={clip.audio.volumeDb}
                  min={-36}
                  max={12}
                  step={0.5}
                  defaultValue={0}
                  suffix=" dB"
                  keyframed={hasKeyframeAtPlayhead('volumeDb')}
                  onToggleKeyframe={() => toggleKeyframe('volumeDb', clip.audio.volumeDb)}
                  onChange={(v) =>
                    onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { volumeDb: v } })
                  }
                />
                <ScrubField
                  label="Comp"
                  value={Math.round(clip.audio.compression * 100)}
                  min={0}
                  max={100}
                  step={5}
                  defaultValue={20}
                  suffix="%"
                  onChange={(v) =>
                    onDispatch({
                      type: 'update_clip_audio',
                      clipId: clip.id,
                      patch: { compression: v / 100 },
                    })
                  }
                />
                <ScrubField
                  label="Denoise"
                  value={Math.round(clip.audio.noiseReduction * 100)}
                  min={0}
                  max={100}
                  step={5}
                  defaultValue={10}
                  suffix="%"
                  onChange={(v) =>
                    onDispatch({
                      type: 'update_clip_audio',
                      clipId: clip.id,
                      patch: { noiseReduction: v / 100 },
                    })
                  }
                />
              </SectionGroup>

              <SectionGroup title="EQ">
                <ScrubField
                  label="Low"
                  value={clip.audio.eqLow}
                  min={-12}
                  max={12}
                  step={0.5}
                  defaultValue={0}
                  suffix=" dB"
                  onChange={(v) =>
                    onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { eqLow: v } })
                  }
                />
                <ScrubField
                  label="Mid"
                  value={clip.audio.eqMid}
                  min={-12}
                  max={12}
                  step={0.5}
                  defaultValue={0}
                  suffix=" dB"
                  onChange={(v) =>
                    onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { eqMid: v } })
                  }
                />
                <ScrubField
                  label="High"
                  value={clip.audio.eqHigh}
                  min={-12}
                  max={12}
                  step={0.5}
                  defaultValue={0}
                  suffix=" dB"
                  onChange={(v) =>
                    onDispatch({ type: 'update_clip_audio', clipId: clip.id, patch: { eqHigh: v } })
                  }
                />
              </SectionGroup>

              <SectionGroup title="Loudness">
                <div className="flex items-center justify-between pl-5 pr-5">
                  <span className="text-[11px] text-[var(--text-secondary)]">Ducking</span>
                  <button
                    type="button"
                    aria-pressed={clip.audio.ducking}
                    onClick={() =>
                      onDispatch({
                        type: 'update_clip_audio',
                        clipId: clip.id,
                        patch: { ducking: !clip.audio.ducking },
                      })
                    }
                    className={`h-6 px-2.5 rounded-[var(--r-sm)] border text-[11px] font-medium cut-transition ${
                      clip.audio.ducking
                        ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)]'
                        : 'bg-[var(--surface-control)] border-[var(--border)] text-[var(--text-secondary)]'
                    }`}
                  >
                    {clip.audio.ducking ? 'On' : 'Off'}
                  </button>
                </div>
                <button
                  type="button"
                  onClick={() => onDispatch({ type: 'normalize_audio', targetLufs: -14 })}
                  className="w-full h-7 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[11px] font-medium text-[var(--text-primary)] cut-transition"
                >
                  Normalize -14 LUFS
                </button>
              </SectionGroup>
            </>
          )}
        </div>
      )}
    </aside>
  );
};
