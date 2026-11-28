import React, { useEffect, useRef, useState } from 'react';
import { clamp } from '../core/keyframes';
import { computeBipolarBar, computeScrubValue } from '../core/uiHelpers';
import { IconReset } from './Icons';

export interface ScrubValueInputProps {
  ariaLabel: string;
  value: number;
  min: number;
  max: number;
  step: number;
  zeroPoint?: number;
  suffix?: string;
  prefix?: string;
  onChange: (value: number) => void;
}

/**
 * Compact 24px scrubbable numeric value cell (used standalone or paired for X/Y Position).
 */
export const ScrubValueInput: React.FC<ScrubValueInputProps> = ({
  ariaLabel,
  value,
  min,
  max,
  step,
  zeroPoint,
  suffix = '',
  prefix = '',
  onChange,
}) => {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');
  const [scrubbing, setScrubbing] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const dragRef = useRef<{ startX: number; startValue: number; moved: boolean } | null>(null);

  const decimals = step < 1 ? Math.min(2, Math.ceil(-Math.log10(step))) : 0;
  const bar = computeBipolarBar(value, min, max, zeroPoint);

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [editing]);

  const commitDraft = () => {
    const parsed = parseFloat(draft);
    if (!Number.isNaN(parsed)) {
      const clamped = clamp(parsed, min, max);
      onChange(Number(clamped.toFixed(decimals)));
    }
    setEditing(false);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLElement>) => {
    if (editing || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { startX: e.clientX, startValue: value, moved: false };
    setScrubbing(true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLElement>) => {
    const state = dragRef.current;
    if (!state) return;
    const dx = e.clientX - state.startX;
    if (Math.abs(dx) > 2) state.moved = true;
    if (!state.moved) return;
    const next = computeScrubValue(state.startValue, dx, step, min, max, {
      shift: e.shiftKey,
      alt: e.altKey,
    });
    if (next !== value) onChange(next);
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLElement>) => {
    if (dragRef.current) {
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
      dragRef.current = null;
      setScrubbing(false);
    }
  };

  return (
    <div
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      onDoubleClick={() => {
        setDraft(value.toFixed(decimals));
        setEditing(true);
      }}
      title={`${ariaLabel} — drag to scrub (Shift: fine, Alt: coarse) · Double-click to type`}
      className={`relative flex-1 min-w-0 h-6 rounded-[var(--r-sm)] bg-[var(--surface-control)] border overflow-hidden flex items-center px-2 cursor-ew-resize cut-transition ${
        scrubbing || editing
          ? 'border-[var(--accent)]'
          : 'border-[var(--border)] hover:border-[var(--border-strong)] hover:bg-[var(--surface-control-hover)]'
      }`}
    >
      {!editing && (
        <>
          <div
            aria-hidden="true"
            className="absolute inset-y-0 bg-[var(--text-secondary)]/18 pointer-events-none"
            style={{ left: `${bar.leftPct}%`, width: `${bar.widthPct}%` }}
          />
          {bar.zeroPct !== null && (
            <div
              aria-hidden="true"
              className="absolute top-0.5 bottom-0.5 w-px bg-[var(--border-strong)] pointer-events-none"
              style={{ left: `${bar.zeroPct}%` }}
            />
          )}
        </>
      )}

      {editing ? (
        <input
          ref={inputRef}
          type="text"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commitDraft}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitDraft();
            if (e.key === 'Escape') setEditing(false);
          }}
          aria-label={ariaLabel}
          className="relative z-10 w-full bg-transparent text-right text-[11px] font-mono tabular-nums text-[var(--text-primary)] outline-none"
        />
      ) : (
        <div className="relative z-10 w-full flex items-center justify-between gap-1 pointer-events-none">
          {prefix ? (
            <span className="text-[10px] font-mono text-[var(--text-tertiary)]">{prefix}</span>
          ) : (
            <span />
          )}
          <span className="text-[11px] font-mono tabular-nums text-[var(--text-primary)]">
            {value.toFixed(decimals)}
            {suffix}
          </span>
        </div>
      )}
    </div>
  );
};

export interface ScrubFieldProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue?: number;
  zeroPoint?: number;
  suffix?: string;
  keyframed?: boolean;
  onToggleKeyframe?: () => void;
  onChange: (value: number) => void;
}

/**
 * Pro NLE compact numeric ScrubField (24px control height) with keyframe diamond & hover reset.
 */
export const ScrubField: React.FC<ScrubFieldProps> = ({
  label,
  value,
  min,
  max,
  step,
  defaultValue,
  zeroPoint,
  suffix = '',
  keyframed,
  onToggleKeyframe,
  onChange,
}) => {
  const dragRef = useRef<{ startX: number; startValue: number; moved: boolean } | null>(null);
  const isModified = defaultValue !== undefined && Math.abs(value - defaultValue) > step * 0.4;

  const handleLabelDown = (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { startX: e.clientX, startValue: value, moved: false };
  };

  const handleLabelMove = (e: React.PointerEvent<HTMLElement>) => {
    const state = dragRef.current;
    if (!state) return;
    const dx = e.clientX - state.startX;
    if (Math.abs(dx) > 2) state.moved = true;
    if (!state.moved) return;
    const next = computeScrubValue(state.startValue, dx, step, min, max, {
      shift: e.shiftKey,
      alt: e.altKey,
    });
    if (next !== value) onChange(next);
  };

  const handleLabelUp = (e: React.PointerEvent<HTMLElement>) => {
    if (dragRef.current) {
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
      dragRef.current = null;
    }
  };

  return (
    <div className="group flex items-center gap-1.5 h-6 select-none">
      {onToggleKeyframe ? (
        <button
          type="button"
          onClick={onToggleKeyframe}
          aria-label={`Toggle keyframe for ${label}`}
          aria-pressed={Boolean(keyframed)}
          title={keyframed ? `Remove ${label} keyframe` : `Keyframe ${label}`}
          className="w-4 h-4 flex items-center justify-center rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] shrink-0 cut-transition"
        >
          <span
            aria-hidden="true"
            className={`w-2 h-2 rotate-45 rounded-[1px] border transition-colors duration-[80ms] ${
              keyframed
                ? 'bg-[var(--accent)] border-[var(--accent)]'
                : 'bg-transparent border-[var(--text-tertiary)] group-hover:border-[var(--text-secondary)]'
            }`}
          />
        </button>
      ) : (
        <span className="w-4 shrink-0" aria-hidden="true" />
      )}

      <div
        onPointerDown={handleLabelDown}
        onPointerMove={handleLabelMove}
        onPointerUp={handleLabelUp}
        onPointerCancel={handleLabelUp}
        title={`${label} — drag to scrub`}
        className="w-20 shrink-0 text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-ew-resize truncate"
      >
        {label}
      </div>

      <ScrubValueInput
        ariaLabel={label}
        value={value}
        min={min}
        max={max}
        step={step}
        zeroPoint={zeroPoint}
        suffix={suffix}
        onChange={onChange}
      />

      <button
        type="button"
        disabled={!isModified}
        onClick={() => defaultValue !== undefined && onChange(defaultValue)}
        aria-label={`Reset ${label}`}
        title={isModified ? `Reset ${label}` : undefined}
        className={`w-4 h-4 flex items-center justify-center rounded-[var(--r-sm)] shrink-0 cut-transition ${
          isModified
            ? 'text-[var(--text-tertiary)] opacity-0 group-hover:opacity-100 hover:text-[var(--text-primary)] focus-visible:opacity-100'
            : 'opacity-0 pointer-events-none'
        }`}
      >
        <IconReset size={11} />
      </button>
    </div>
  );
};
