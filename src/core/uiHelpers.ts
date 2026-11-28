import { clamp } from './keyframes';

export type WorkspaceId = 'edit' | 'motion' | 'code' | 'color' | 'audio';
export type TimelineTool = 'select' | 'razor' | 'ripple' | 'slip' | 'roll' | 'hand' | 'zoom';
export type TrackDensity = 28 | 40 | 56;
export type PreviewZoom = 'fit' | 0.25 | 0.5 | 1 | 2;
export type PreviewQuality = 'full' | 'half' | 'quarter';
export type DockedToolDrawer = 'none' | 'agent' | 'spec';
export type LeftRailTab =
  | 'media'
  | 'audio'
  | 'text'
  | 'effects'
  | 'transitions'
  | 'captions'
  | 'comps'
  | 'templates';

export interface WorkspaceLayoutConfig {
  id: WorkspaceId;
  label: string;
  leftWidth: number;
  rightWidth: number;
  timelineHeight: number;
  defaultLeftTab: LeftRailTab;
  defaultInspectorTab: 'transform' | 'fx' | 'keyframes' | 'audio';
  showScopesByDefault: boolean;
  trackDensity: TrackDensity;
}

export const WORKSPACE_PRESETS: Record<WorkspaceId, WorkspaceLayoutConfig> = {
  edit: {
    id: 'edit',
    label: 'Edit',
    leftWidth: 288,
    rightWidth: 296,
    timelineHeight: 276,
    defaultLeftTab: 'media',
    defaultInspectorTab: 'transform',
    showScopesByDefault: false,
    trackDensity: 40,
  },
  motion: {
    id: 'motion',
    label: 'Motion',
    leftWidth: 272,
    rightWidth: 320,
    timelineHeight: 292,
    defaultLeftTab: 'comps',
    defaultInspectorTab: 'keyframes',
    showScopesByDefault: false,
    trackDensity: 40,
  },
  code: {
    id: 'code',
    label: 'Code',
    leftWidth: 248,
    rightWidth: 392,
    timelineHeight: 224,
    defaultLeftTab: 'comps',
    defaultInspectorTab: 'transform',
    showScopesByDefault: false,
    trackDensity: 28,
  },
  color: {
    id: 'color',
    label: 'Color',
    leftWidth: 240,
    rightWidth: 324,
    timelineHeight: 220,
    defaultLeftTab: 'effects',
    defaultInspectorTab: 'fx',
    showScopesByDefault: true,
    trackDensity: 28,
  },
  audio: {
    id: 'audio',
    label: 'Audio',
    leftWidth: 264,
    rightWidth: 312,
    timelineHeight: 320,
    defaultLeftTab: 'audio',
    defaultInspectorTab: 'audio',
    showScopesByDefault: false,
    trackDensity: 56,
  },
};

/**
 * Parses a timecode (`HH:MM:SS:FF`, `MM:SS:FF`, `SS:FF`) or raw frame integer
 * into a clamped frame index. Returns `null` if input cannot be parsed.
 */
export function parseTimecodeToFrame(input: string, fps: number, maxFrame: number): number | null {
  const trimmed = input.trim();
  if (!trimmed) return null;
  const safeFps = Math.max(1, Math.round(fps));

  if (/^\d+$/.test(trimmed)) {
    return clamp(parseInt(trimmed, 10), 0, Math.max(0, maxFrame));
  }

  const parts = trimmed.split(/[:;.]/).map((p) => p.trim());
  if (parts.length < 2 || parts.length > 4 || parts.some((p) => !/^\d+$/.test(p))) {
    return null;
  }

  const nums = parts.map((p) => parseInt(p, 10));
  let hh = 0;
  let mm = 0;
  let ss = 0;
  let ff = 0;

  if (nums.length === 4) {
    [hh, mm, ss, ff] = nums;
  } else if (nums.length === 3) {
    [mm, ss, ff] = nums;
  } else {
    [ss, ff] = nums;
  }

  const totalFrames = ((hh * 3600 + mm * 60 + ss) * safeFps) + ff;
  return clamp(totalFrames, 0, Math.max(0, maxFrame));
}

/** Adaptive compact ruler label (`0:00`, `0:02`, `1:15`, or `0:00:15` when zoomed close). */
export function formatRulerLabel(frame: number, fps: number, showFrames = false): string {
  const safeFps = Math.max(1, Math.round(fps));
  const clamped = Math.max(0, Math.floor(frame));
  const ff = clamped % safeFps;
  const totalSec = Math.floor(clamped / safeFps);
  const ss = totalSec % 60;
  const mm = Math.floor(totalSec / 60);
  const pad = (n: number) => String(n).padStart(2, '0');
  if (showFrames && ff > 0) {
    return `${mm}:${pad(ss)}:${pad(ff)}`;
  }
  return `${mm}:${pad(ss)}`;
}

/** Chooses major & minor ruler intervals so labels have >= 76px breathing room and never collide. */
export function computeRulerStep(
  pxPerFrame: number,
  fps: number
): { majorFrames: number; minorFrames: number; showFrames: boolean } {
  const safeFps = Math.max(1, Math.round(fps));
  const candidates = [
    Math.max(5, Math.round(safeFps / 2)),
    safeFps,
    safeFps * 2,
    safeFps * 5,
    safeFps * 10,
    safeFps * 15,
    safeFps * 30,
  ];
  const minMajorPx = 78;
  const majorFrames =
    candidates.find((f) => f * pxPerFrame >= minMajorPx) ?? candidates[candidates.length - 1];
  const minorDivisor = majorFrames >= safeFps * 5 ? 5 : 4;
  const minorFrames = Math.max(1, Math.round(majorFrames / minorDivisor));
  return {
    majorFrames,
    minorFrames,
    showFrames: majorFrames < safeFps,
  };
}

/** Computes next ScrubField value from horizontal pixel delta with Shift (fine) / Alt (coarse). */
export function computeScrubValue(
  originValue: number,
  deltaPx: number,
  step: number,
  min: number,
  max: number,
  modifiers: { shift?: boolean; alt?: boolean } = {}
): number {
  const span = Math.max(1e-6, max - min);
  // Base sensitivity: 180px covers full span (or minimum 1 step per 4px for fine ranges)
  const basePerPx = Math.max(step / 4, span / 220);
  const mult = modifiers.shift ? 0.15 : modifiers.alt ? 4 : 1;
  const raw = originValue + deltaPx * basePerPx * mult;
  const quantized = Math.round(raw / step) * step;
  const decimals = step < 1 ? Math.min(4, Math.ceil(-Math.log10(step))) : 0;
  return Number(clamp(quantized, min, max).toFixed(decimals));
}

/** Computes fill bar geometry for both unipolar (`0..max`) and bipolar (`-max..+max`) ScrubFields. */
export function computeBipolarBar(
  value: number,
  min: number,
  max: number,
  zeroPoint?: number
): { leftPct: number; widthPct: number; zeroPct: number | null } {
  const span = Math.max(1e-6, max - min);
  const norm = clamp((value - min) / span, 0, 1);
  const isBipolar = min < 0 && max > 0;
  const anchor = zeroPoint !== undefined ? zeroPoint : isBipolar ? 0 : min;
  const anchorNorm = clamp((anchor - min) / span, 0, 1);

  if (anchorNorm > 0.001 && anchorNorm < 0.999) {
    const left = Math.min(anchorNorm, norm) * 100;
    const width = Math.abs(norm - anchorNorm) * 100;
    return { leftPct: left, widthPct: width, zeroPct: anchorNorm * 100 };
  }
  return { leftPct: 0, widthPct: norm * 100, zeroPct: null };
}

/** Maps linear normalized meter level (0..1) to segmented dB readout (-60..0 dB). */
export function normalizedLevelToDb(level: number): number {
  const clamped = clamp(level, 0, 1);
  if (clamped <= 0.001) return -60;
  return Number((20 * Math.log10(clamped)).toFixed(1));
}
