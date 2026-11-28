import type { AnimatableParam, Clip, EasingType, Keyframe } from './types';

export function clamp(val: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, val));
}

export function cubicBezier(t: number, p1x: number, p1y: number, p2x: number, p2y: number): number {
  const u = clamp(t, 0, 1);
  const cx = 3 * p1x;
  const bx = 3 * (p2x - p1x) - cx;
  const ax = 1 - cx - bx;

  const cy = 3 * p1y;
  const by = 3 * (p2y - p1y) - cy;
  const ay = 1 - cy - by;

  let s = u;
  for (let i = 0; i < 6; i++) {
    const xEst = ((ax * s + bx) * s + cx) * s - u;
    const dx = (3 * ax * s + 2 * bx) * s + cx;
    if (Math.abs(dx) < 1e-5) break;
    s = clamp(s - xEst / dx, 0, 1);
  }
  return ((ay * s + by) * s + cy) * s;
}

/** Remotion-compatible Easing utilities */
export const Easing = {
  linear: (t: number) => clamp(t, 0, 1),
  ease: (t: number) => cubicBezier(t, 0.42, 0, 0.58, 1),
  quad: (t: number) => {
    const u = clamp(t, 0, 1);
    return u * u;
  },
  cubic: (t: number) => {
    const u = clamp(t, 0, 1);
    return u * u * u;
  },
  out: (fn: (t: number) => number) => (t: number) => 1 - fn(1 - clamp(t, 0, 1)),
  inOut: (fn: (t: number) => number) => (t: number) => {
    const u = clamp(t, 0, 1);
    return u < 0.5 ? fn(u * 2) / 2 : 1 - fn((1 - u) * 2) / 2;
  },
  bezier: (x1: number, y1: number, x2: number, y2: number) => (t: number) =>
    cubicBezier(t, x1, y1, x2, y2),
};

export interface SpringOptions {
  frame: number;
  fps: number;
  delay?: number;
  durationInFrames?: number;
  from?: number;
  to?: number;
  config?: {
    damping?: number;
    stiffness?: number;
    mass?: number;
    overshootClamping?: boolean;
  };
}

export function springCurve(
  frame: number,
  fps: number,
  config: { damping?: number; stiffness?: number; mass?: number; overshootClamping?: boolean } = {}
): number {
  const damping = config.damping ?? 14;
  const stiffness = config.stiffness ?? 140;
  const mass = config.mass ?? 1;
  if (frame <= 0) return 0;
  const t = frame / Math.max(1, fps);
  const omega0 = Math.sqrt(stiffness / mass);
  const zeta = damping / (2 * Math.sqrt(stiffness * mass));

  let value: number;
  if (zeta < 1) {
    const omegaD = omega0 * Math.sqrt(1 - zeta * zeta);
    const envelope = Math.exp(-zeta * omega0 * t);
    value =
      1 -
      envelope *
        (Math.cos(omegaD * t) + ((zeta * omega0) / omegaD) * Math.sin(omegaD * t));
  } else {
    const envelope = Math.exp(-omega0 * t);
    value = 1 - envelope * (1 + omega0 * t);
  }
  return config.overshootClamping ? clamp(value, 0, 1) : value;
}

/** Remotion-compatible spring({ frame, fps, delay, durationInFrames, config }) */
export function remotionSpring(opts: SpringOptions): number {
  const delay = opts.delay ?? 0;
  const shifted = opts.frame - delay;
  if (shifted <= 0) return opts.from ?? 0;
  const effectiveFrame = opts.durationInFrames
    ? (shifted / Math.max(1, opts.durationInFrames)) * opts.fps
    : shifted;
  const raw = springCurve(effectiveFrame, opts.fps, opts.config);
  const from = opts.from ?? 0;
  const to = opts.to ?? 1;
  return from + raw * (to - from);
}

export function applyEasing(
  t: number,
  easing: EasingType | ((v: number) => number),
  cp1?: [number, number],
  cp2?: [number, number]
): number {
  const u = clamp(t, 0, 1);
  if (typeof easing === 'function') return easing(u);
  switch (easing) {
    case 'hold':
      return u >= 1 ? 1 : 0;
    case 'linear':
      return u;
    case 'ease':
      return u < 0.5 ? 2 * u * u : 1 - Math.pow(-2 * u + 2, 2) / 2;
    case 'bezier':
      return cubicBezier(u, cp1?.[0] ?? 0.22, cp1?.[1] ?? 1, cp2?.[0] ?? 0.36, cp2?.[1] ?? 1);
    case 'spring':
      return springCurve(u * 30, 30, { damping: 13, stiffness: 170 });
    default:
      return u;
  }
}

/**
 * Multi-point Remotion-compatible interpolate().
 * Supports 2+ points in inputRange/outputRange, clamp/extend/identity extrapolation,
 * and named or functional easing curves.
 */
export function interpolate(
  input: number,
  inputRange: number[],
  outputRange: number[],
  options: {
    extrapolateLeft?: 'clamp' | 'extend' | 'identity';
    extrapolateRight?: 'clamp' | 'extend' | 'identity';
    easing?: EasingType | ((t: number) => number);
  } = {}
): number {
  if (inputRange.length < 2 || inputRange.length !== outputRange.length) {
    return outputRange[0] ?? 0;
  }

  const extLeft = options.extrapolateLeft ?? 'clamp';
  const extRight = options.extrapolateRight ?? 'clamp';

  if (input <= inputRange[0]) {
    if (extLeft === 'clamp') return outputRange[0];
    if (extLeft === 'identity') return input;
  }
  const last = inputRange.length - 1;
  if (input >= inputRange[last]) {
    if (extRight === 'clamp') return outputRange[last];
    if (extRight === 'identity') return input;
  }

  // Locate active segment
  let seg = 0;
  for (let i = 0; i < last; i++) {
    if (input >= inputRange[i] && input <= inputRange[i + 1]) {
      seg = i;
      break;
    }
    if (input > inputRange[i + 1]) seg = i;
  }
  if (input < inputRange[0]) seg = 0;

  const inMin = inputRange[seg];
  const inMax = inputRange[seg + 1];
  const outMin = outputRange[seg];
  const outMax = outputRange[seg + 1];
  const span = inMax - inMin;
  if (Math.abs(span) < 1e-9) return outMax;

  const rawProgress = (input - inMin) / span;
  const eased = options.easing
    ? applyEasing(rawProgress, options.easing)
    : rawProgress;
  return outMin + eased * (outMax - outMin);
}

function parseHexColor(hex: string): [number, number, number] {
  const clean = hex.replace('#', '').trim();
  const full =
    clean.length === 3
      ? clean
          .split('')
          .map((c) => c + c)
          .join('')
      : clean.padEnd(6, '0').slice(0, 6);
  const n = parseInt(full, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Remotion-compatible interpolateColors(input, inputRange, colorRange) */
export function interpolateColors(
  input: number,
  inputRange: number[],
  colorRange: string[]
): string {
  if (inputRange.length < 2 || inputRange.length !== colorRange.length) {
    return colorRange[0] ?? '#FFFFFF';
  }
  const r = Math.round(
    interpolate(
      input,
      inputRange,
      colorRange.map((c) => parseHexColor(c)[0])
    )
  );
  const g = Math.round(
    interpolate(
      input,
      inputRange,
      colorRange.map((c) => parseHexColor(c)[1])
    )
  );
  const b = Math.round(
    interpolate(
      input,
      inputRange,
      colorRange.map((c) => parseHexColor(c)[2])
    )
  );
  const toHex = (v: number) => clamp(v, 0, 255).toString(16).padStart(2, '0');
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

export function evaluateKeyframes(
  keyframes: Keyframe[] | undefined,
  localFrame: number,
  fallbackValue: number
): number {
  if (!keyframes || keyframes.length === 0) return fallbackValue;
  const sorted = [...keyframes].sort((a, b) => a.frame - b.frame);
  if (localFrame <= sorted[0].frame) return sorted[0].value;
  if (localFrame >= sorted[sorted.length - 1].frame) return sorted[sorted.length - 1].value;

  for (let i = 0; i < sorted.length - 1; i++) {
    const a = sorted[i];
    const b = sorted[i + 1];
    if (localFrame >= a.frame && localFrame <= b.frame) {
      const span = b.frame - a.frame;
      if (span <= 0) return b.value;
      const t = (localFrame - a.frame) / span;
      const eased = applyEasing(t, a.easing, a.cp1, a.cp2);
      return a.value + eased * (b.value - a.value);
    }
  }
  return fallbackValue;
}

export function getClipParamAtFrame(clip: Clip, param: AnimatableParam, sequenceFrame: number): number {
  const localFrame = Math.max(0, sequenceFrame - clip.startFrame);
  const base = param === 'volumeDb' ? clip.audio.volumeDb : clip.transform[param];
  return evaluateKeyframes(clip.keyframes[param], localFrame, base);
}

export function formatTimecode(frame: number, fps: number): string {
  const safeFps = Math.max(1, Math.round(fps));
  const clamped = Math.max(0, Math.floor(frame));
  const ff = clamped % safeFps;
  const totalSec = Math.floor(clamped / safeFps);
  const ss = totalSec % 60;
  const mm = Math.floor(totalSec / 60) % 60;
  const hh = Math.floor(totalSec / 3600);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(hh)}:${pad(mm)}:${pad(ss)}:${pad(ff)}`;
}
