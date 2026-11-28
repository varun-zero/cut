/**
 * Optimal, zero-dependency implementation of Remotion v4's core & ecosystem packages
 * plus CUT cinema enhancements (OKLab perceptual color interpolation, FBM noise,
 * 3D cube & iris transitions). Pure TypeScript so it runs identically in both
 * the isolated browser iframe sandbox and Node.js unit tests.
 */

// ============================================================================
// 1. Easing & Core Math (Full Remotion Easing Parity)
// ============================================================================
export type EasingFunction = (t: number) => number;

export const Easing = {
  linear: (t: number): number => t,
  step0: (n: number): number => (n > 0 ? 1 : 0),
  step1: (n: number): number => (n >= 1 ? 1 : 0),
  quad: (t: number): number => t * t,
  cubic: (t: number): number => t * t * t,
  poly:
    (n: number): EasingFunction =>
    (t: number) =>
      Math.pow(t, n),
  sin: (t: number): number => 1 - Math.cos((t * Math.PI) / 2),
  circle: (t: number): number => 1 - Math.sqrt(Math.max(0, 1 - t * t)),
  exp: (t: number): number => (t <= 0 ? 0 : Math.pow(2, 10 * (t - 1))),
  ease: (t: number): number => t * t * (3 - 2 * t),
  back:
    (s = 1.70158): EasingFunction =>
    (t: number) =>
      t * t * ((s + 1) * t - s),
  elastic:
    (bounciness = 1): EasingFunction => {
      const p = Math.max(0.01, bounciness) * Math.PI;
      return (t: number) => {
        if (t <= 0 || t >= 1) return t;
        return 1 - Math.pow(Math.cos((t * Math.PI) / 2), 3) * Math.cos(t * p);
      };
    },
  bounce: (t: number): number => {
    if (t < 1 / 2.75) return 7.5625 * t * t;
    if (t < 2 / 2.75) {
      const u = t - 1.5 / 2.75;
      return 7.5625 * u * u + 0.75;
    }
    if (t < 2.5 / 2.75) {
      const u = t - 2.25 / 2.75;
      return 7.5625 * u * u + 0.9375;
    }
    const u = t - 2.625 / 2.75;
    return 7.5625 * u * u + 0.984375;
  },
  in:
    (fn: EasingFunction): EasingFunction =>
    (t: number) =>
      fn(t),
  out:
    (fn: EasingFunction): EasingFunction =>
    (t: number) =>
      1 - fn(1 - t),
  inOut:
    (fn: EasingFunction): EasingFunction =>
    (t: number) =>
      t < 0.5 ? fn(t * 2) / 2 : 1 - fn((1 - t) * 2) / 2,
  bezier: (x1: number, y1: number, x2: number, y2: number): EasingFunction => {
    return (x: number) => {
      const cx = Math.max(0, Math.min(1, x));
      let t = cx;
      for (let i = 0; i < 6; i++) {
        const mt = 1 - t;
        const bx = 3 * mt * mt * t * x1 + 3 * mt * t * t * x2 + t * t * t;
        const dbx = 3 * mt * mt * x1 + 6 * mt * t * (x2 - x1) + 3 * t * t * (1 - x2);
        if (Math.abs(dbx) < 1e-6) break;
        t = Math.max(0, Math.min(1, t - (bx - cx) / dbx));
      }
      const mt = 1 - t;
      return 3 * mt * mt * t * y1 + 3 * mt * t * t * y2 + t * t * t;
    };
  },
};

export function seededRandom(seed: string | number): number {
  let h = 1779033703 ^ (typeof seed === 'number' ? Math.floor(seed * 1e6) : String(seed).length);
  if (typeof seed === 'string') {
    for (let i = 0; i < seed.length; i++) {
      h = Math.imul(h ^ seed.charCodeAt(i), 3432918353);
      h = (h << 13) | (h >>> 19);
    }
  }
  h = Math.imul(h ^ (h >>> 16), 2246822507);
  h = Math.imul(h ^ (h >>> 13), 3266489909);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

export function interpolate(
  input: number,
  inputRange: readonly number[],
  outputRange: readonly number[],
  options?: {
    extrapolateLeft?: 'extend' | 'clamp' | 'identity';
    extrapolateRight?: 'extend' | 'clamp' | 'identity';
    easing?: EasingFunction;
  }
): number {
  if (inputRange.length < 2 || inputRange.length !== outputRange.length) {
    return outputRange[0] ?? 0;
  }
  const left = options?.extrapolateLeft ?? 'extend';
  const right = options?.extrapolateRight ?? 'extend';
  const last = inputRange.length - 1;

  if (input < inputRange[0]) {
    if (left === 'clamp') return outputRange[0];
    if (left === 'identity') return input;
  }
  if (input > inputRange[last]) {
    if (right === 'clamp') return outputRange[last];
    if (right === 'identity') return input;
  }

  let idx = 0;
  for (let i = 0; i < last; i++) {
    if (input >= inputRange[i] && input <= inputRange[i + 1]) {
      idx = i;
      break;
    }
    if (input > inputRange[i + 1]) idx = i;
  }
  const inMin = inputRange[idx];
  const inMax = inputRange[idx + 1];
  const outMin = outputRange[idx];
  const outMax = outputRange[idx + 1];
  if (inMax === inMin) return outMax;
  let t = (input - inMin) / (inMax - inMin);
  if (options?.easing && t >= 0 && t <= 1) {
    t = options.easing(t);
  }
  return outMin + t * (outMax - outMin);
}

// Perceptual OKLab conversion for vivid, mud-free color transitions (CUT upgrade over RGB-only)
function srgbToLinear(c: number): number {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
}
function linearToSrgb(v: number): number {
  const c = Math.max(0, Math.min(1, v));
  const out = c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  return Math.round(Math.max(0, Math.min(255, out * 255)));
}
function rgbToOklab(r: number, g: number, b: number): [number, number, number] {
  const lr = srgbToLinear(r);
  const lg = srgbToLinear(g);
  const lb = srgbToLinear(b);
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}
function oklabToRgb(L: number, a: number, b: number): [number, number, number] {
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.291485548 * b;
  const l = l_ * l_ * l_;
  const m = m_ * m_ * m_;
  const s = s_ * s_ * s_;
  return [
    linearToSrgb(+4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    linearToSrgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    linearToSrgb(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ];
}

export function parseColor(str: string): [number, number, number, number] {
  const s = String(str || '').trim().toLowerCase();
  if (s === 'transparent') return [0, 0, 0, 0];
  if (s === 'white') return [255, 255, 255, 1];
  if (s === 'black') return [0, 0, 0, 1];
  if (s.startsWith('#')) {
    const h = s.slice(1);
    if (h.length === 3 || h.length === 4) {
      return [
        parseInt(h[0] + h[0], 16),
        parseInt(h[1] + h[1], 16),
        parseInt(h[2] + h[2], 16),
        h.length === 4 ? parseInt(h[3] + h[3], 16) / 255 : 1,
      ];
    }
    if (h.length === 6 || h.length === 8) {
      return [
        parseInt(h.slice(0, 2), 16),
        parseInt(h.slice(2, 4), 16),
        parseInt(h.slice(4, 6), 16),
        h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1,
      ];
    }
  }
  const rgbaM = s.match(
    /^rgba?\(\s*([0-9.]+)\s*[,\s]\s*([0-9.]+)\s*[,\s]\s*([0-9.]+)(?:\s*[,/]\s*([0-9.]+%?))?\s*\)$/
  );
  if (rgbaM) {
    const a =
      rgbaM[4] === undefined
        ? 1
        : rgbaM[4].endsWith('%')
          ? parseFloat(rgbaM[4]) / 100
          : parseFloat(rgbaM[4]);
    return [parseFloat(rgbaM[1]), parseFloat(rgbaM[2]), parseFloat(rgbaM[3]), Math.max(0, Math.min(1, a))];
  }
  return [255, 255, 255, 1];
}

export function interpolateColors(
  input: number,
  inputRange: readonly number[],
  outputRange: readonly string[],
  options?: { colorSpace?: 'rgb' | 'oklab' }
): string {
  if (inputRange.length < 2 || inputRange.length !== outputRange.length) {
    return outputRange[0] ?? '#ffffff';
  }
  const last = inputRange.length - 1;
  const clamped = Math.max(inputRange[0], Math.min(inputRange[last], input));
  let idx = 0;
  for (let i = 0; i < last; i++) {
    if (clamped >= inputRange[i] && clamped <= inputRange[i + 1]) {
      idx = i;
      break;
    }
  }
  const span = inputRange[idx + 1] - inputRange[idx];
  const t = span === 0 ? 0 : (clamped - inputRange[idx]) / span;
  const c0 = parseColor(outputRange[idx]);
  const c1 = parseColor(outputRange[idx + 1]);
  const a = c0[3] + (c1[3] - c0[3]) * t;

  let r: number;
  let g: number;
  let b: number;
  if (options?.colorSpace === 'oklab') {
    const lab0 = rgbToOklab(c0[0], c0[1], c0[2]);
    const lab1 = rgbToOklab(c1[0], c1[1], c1[2]);
    [r, g, b] = oklabToRgb(
      lab0[0] + (lab1[0] - lab0[0]) * t,
      lab0[1] + (lab1[1] - lab0[1]) * t,
      lab0[2] + (lab1[2] - lab0[2]) * t
    );
  } else {
    r = Math.round(c0[0] + (c1[0] - c0[0]) * t);
    g = Math.round(c0[1] + (c1[1] - c0[1]) * t);
    b = Math.round(c0[2] + (c1[2] - c0[2]) * t);
  }
  return a >= 0.999 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${Number(a.toFixed(4))})`;
}

export interface SpringConfig {
  damping?: number;
  stiffness?: number;
  mass?: number;
  overshootClamping?: boolean;
}

function evalSpringRaw(t: number, config?: SpringConfig): number {
  if (t <= 0) return 0;
  const mass = Math.max(0.05, config?.mass ?? 1);
  const damping = Math.max(0.05, config?.damping ?? 10);
  const stiffness = Math.max(0.5, config?.stiffness ?? 100);
  const clamp = Boolean(config?.overshootClamping);

  const w0 = Math.sqrt(stiffness / mass);
  const zeta = damping / (2 * Math.sqrt(stiffness * mass));
  let val: number;
  if (zeta < 1) {
    const wd = w0 * Math.sqrt(1 - zeta * zeta);
    val =
      1 -
      Math.exp(-zeta * w0 * t) *
        (Math.cos(wd * t) + ((zeta * w0) / wd) * Math.sin(wd * t));
  } else if (zeta > 1.0001) {
    const r1 = -w0 * (zeta - Math.sqrt(zeta * zeta - 1));
    const r2 = -w0 * (zeta + Math.sqrt(zeta * zeta - 1));
    const c1 = r2 / (r2 - r1);
    const c2 = -r1 / (r2 - r1);
    val = 1 - (c1 * Math.exp(r1 * t) + c2 * Math.exp(r2 * t));
  } else {
    val = 1 - Math.exp(-w0 * t) * (1 + w0 * t);
  }
  if (clamp) val = Math.max(0, Math.min(1, val));
  return val;
}

export function measureSpring(params?: {
  fps?: number;
  config?: SpringConfig;
  threshold?: number;
}): number {
  const fps = Math.max(1, params?.fps ?? 30);
  const threshold = Math.max(1e-5, params?.threshold ?? 0.005);
  const maxFrames = Math.ceil(fps * 12);
  let settledCount = 0;
  for (let f = 1; f <= maxFrames; f++) {
    const v = evalSpringRaw(f / fps, params?.config);
    if (Math.abs(1 - v) <= threshold) {
      settledCount += 1;
      if (settledCount >= 3) return Math.max(1, f - 2);
    } else {
      settledCount = 0;
    }
  }
  return Math.round(fps * 1.2);
}

export function spring(params: {
  frame: number;
  fps?: number;
  delay?: number;
  from?: number;
  to?: number;
  durationInFrames?: number;
  durationRestThreshold?: number;
  reverse?: boolean;
  config?: SpringConfig;
}): number {
  const fps = Math.max(1, params.fps ?? 30);
  const delay = params.delay ?? 0;
  const from = params.from ?? 0;
  const to = params.to ?? 1;
  const elapsed = params.frame - delay;
  if (elapsed <= 0) return params.reverse ? to : from;

  let t = elapsed / fps;
  if (params.durationInFrames && params.durationInFrames > 0) {
    const naturalFrames = measureSpring({
      fps,
      config: params.config,
      threshold: params.durationRestThreshold ?? 0.005,
    });
    const stretchedFrame = (elapsed / params.durationInFrames) * naturalFrames;
    t = stretchedFrame / fps;
  }

  let val = evalSpringRaw(t, params.config);
  if (params.reverse) val = 1 - val;
  return from + val * (to - from);
}

// ============================================================================
// 2. @remotion/noise — Deterministic 2D / 3D / 4D Simplex Noise + FBM
// ============================================================================
const PERM_CACHE = new Map<string, Uint8Array>();
const MAX_PERM_CACHE = 64;

function getPermutationTable(seed: string | number): Uint8Array {
  const key = String(seed);
  const hit = PERM_CACHE.get(key);
  if (hit) return hit;

  const p = new Uint8Array(256);
  for (let i = 0; i < 256; i++) p[i] = i;
  let state = Math.floor(seededRandom(key) * 4294967295) || 1337;
  for (let i = 255; i > 0; i--) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    const j = state % (i + 1);
    const tmp = p[i];
    p[i] = p[j];
    p[j] = tmp;
  }
  const perm = new Uint8Array(512);
  for (let i = 0; i < 512; i++) perm[i] = p[i & 255];

  if (PERM_CACHE.size >= MAX_PERM_CACHE) {
    const oldest = PERM_CACHE.keys().next().value;
    if (oldest !== undefined) PERM_CACHE.delete(oldest);
  }
  PERM_CACHE.set(key, perm);
  return perm;
}

const GRAD3: ReadonlyArray<[number, number, number]> = [
  [1, 1, 0], [-1, 1, 0], [1, -1, 0], [-1, -1, 0],
  [1, 0, 1], [-1, 0, 1], [1, 0, -1], [-1, 0, -1],
  [0, 1, 1], [0, -1, 1], [0, 1, -1], [0, -1, -1],
];

const F2 = 0.5 * (Math.sqrt(3) - 1);
const G2 = (3 - Math.sqrt(3)) / 6;

export function noise2D(seed: string | number, x: number, y: number): number {
  const perm = getPermutationTable(seed);
  const s = (x + y) * F2;
  const i = Math.floor(x + s);
  const j = Math.floor(y + s);
  const t = (i + j) * G2;
  const x0 = x - (i - t);
  const y0 = y - (j - t);
  const i1 = x0 > y0 ? 1 : 0;
  const j1 = x0 > y0 ? 0 : 1;
  const x1 = x0 - i1 + G2;
  const y1 = y0 - j1 + G2;
  const x2 = x0 - 1 + 2 * G2;
  const y2 = y0 - 1 + 2 * G2;
  const ii = i & 255;
  const jj = j & 255;

  let n0 = 0;
  let n1 = 0;
  let n2 = 0;

  let t0 = 0.5 - x0 * x0 - y0 * y0;
  if (t0 >= 0) {
    const g0 = GRAD3[perm[ii + perm[jj]] % 12];
    t0 *= t0;
    n0 = t0 * t0 * (g0[0] * x0 + g0[1] * y0);
  }
  let t1 = 0.5 - x1 * x1 - y1 * y1;
  if (t1 >= 0) {
    const g1 = GRAD3[perm[ii + i1 + perm[jj + j1]] % 12];
    t1 *= t1;
    n1 = t1 * t1 * (g1[0] * x1 + g1[1] * y1);
  }
  let t2 = 0.5 - x2 * x2 - y2 * y2;
  if (t2 >= 0) {
    const g2 = GRAD3[perm[ii + 1 + perm[jj + 1]] % 12];
    t2 *= t2;
    n2 = t2 * t2 * (g2[0] * x2 + g2[1] * y2);
  }
  return Math.max(-1, Math.min(1, 70 * (n0 + n1 + n2)));
}

const F3 = 1 / 3;
const G3 = 1 / 6;

export function noise3D(seed: string | number, x: number, y: number, z: number): number {
  const perm = getPermutationTable(seed);
  const s = (x + y + z) * F3;
  const i = Math.floor(x + s);
  const j = Math.floor(y + s);
  const k = Math.floor(z + s);
  const t = (i + j + k) * G3;
  const x0 = x - (i - t);
  const y0 = y - (j - t);
  const z0 = z - (k - t);

  let i1: number, j1: number, k1: number;
  let i2: number, j2: number, k2: number;
  if (x0 >= y0) {
    if (y0 >= z0) {
      i1 = 1; j1 = 0; k1 = 0; i2 = 1; j2 = 1; k2 = 0;
    } else if (x0 >= z0) {
      i1 = 1; j1 = 0; k1 = 0; i2 = 1; j2 = 0; k2 = 1;
    } else {
      i1 = 0; j1 = 0; k1 = 1; i2 = 1; j2 = 0; k2 = 1;
    }
  } else if (y0 < z0) {
    i1 = 0; j1 = 0; k1 = 1; i2 = 0; j2 = 1; k2 = 1;
  } else if (x0 < z0) {
    i1 = 0; j1 = 1; k1 = 0; i2 = 0; j2 = 1; k2 = 1;
  } else {
    i1 = 0; j1 = 1; k1 = 0; i2 = 1; j2 = 1; k2 = 0;
  }

  const x1 = x0 - i1 + G3;
  const y1 = y0 - j1 + G3;
  const z1 = z0 - k1 + G3;
  const x2 = x0 - i2 + 2 * G3;
  const y2 = y0 - j2 + 2 * G3;
  const z2 = z0 - k2 + 2 * G3;
  const x3 = x0 - 1 + 3 * G3;
  const y3 = y0 - 1 + 3 * G3;
  const z3 = z0 - 1 + 3 * G3;

  const ii = i & 255;
  const jj = j & 255;
  const kk = k & 255;

  let n0 = 0, n1 = 0, n2 = 0, n3 = 0;
  let t0 = 0.6 - x0 * x0 - y0 * y0 - z0 * z0;
  if (t0 >= 0) {
    const g = GRAD3[perm[ii + perm[jj + perm[kk]]] % 12];
    t0 *= t0;
    n0 = t0 * t0 * (g[0] * x0 + g[1] * y0 + g[2] * z0);
  }
  let t1 = 0.6 - x1 * x1 - y1 * y1 - z1 * z1;
  if (t1 >= 0) {
    const g = GRAD3[perm[ii + i1 + perm[jj + j1 + perm[kk + k1]]] % 12];
    t1 *= t1;
    n1 = t1 * t1 * (g[0] * x1 + g[1] * y1 + g[2] * z1);
  }
  let t2 = 0.6 - x2 * x2 - y2 * y2 - z2 * z2;
  if (t2 >= 0) {
    const g = GRAD3[perm[ii + i2 + perm[jj + j2 + perm[kk + k2]]] % 12];
    t2 *= t2;
    n2 = t2 * t2 * (g[0] * x2 + g[1] * y2 + g[2] * z2);
  }
  let t3 = 0.6 - x3 * x3 - y3 * y3 - z3 * z3;
  if (t3 >= 0) {
    const g = GRAD3[perm[ii + 1 + perm[jj + 1 + perm[kk + 1]]] % 12];
    t3 *= t3;
    n3 = t3 * t3 * (g[0] * x3 + g[1] * y3 + g[2] * z3);
  }
  return Math.max(-1, Math.min(1, 32 * (n0 + n1 + n2 + n3)));
}

export function noise4D(
  seed: string | number,
  x: number,
  y: number,
  z: number,
  w: number
): number {
  const a = noise3D(`${seed}:a`, x + w * 0.71, y - w * 0.43, z + w * 0.29);
  const b = noise3D(`${seed}:b`, y + w * 0.37, z - w * 0.61, x - w * 0.53);
  return Math.max(-1, Math.min(1, (a + b) * 0.70710678));
}

export function fbm2D(
  seed: string | number,
  x: number,
  y: number,
  octaves = 4,
  lacunarity = 2,
  gain = 0.5
): number {
  let sum = 0;
  let amp = 1;
  let freq = 1;
  let norm = 0;
  for (let i = 0; i < octaves; i++) {
    sum += amp * noise2D(seed, x * freq, y * freq);
    norm += amp;
    amp *= gain;
    freq *= lacunarity;
  }
  return norm > 0 ? sum / norm : 0;
}

export function fbm3D(
  seed: string | number,
  x: number,
  y: number,
  z: number,
  octaves = 4,
  lacunarity = 2,
  gain = 0.5
): number {
  let sum = 0;
  let amp = 1;
  let freq = 1;
  let norm = 0;
  for (let i = 0; i < octaves; i++) {
    sum += amp * noise3D(seed, x * freq, y * freq, z * freq);
    norm += amp;
    amp *= gain;
    freq *= lacunarity;
  }
  return norm > 0 ? sum / norm : 0;
}

// ============================================================================
// 3. @remotion/paths — Analytical SVG Path Engine (evolvePath, interpolatePath)
// ============================================================================
export interface Point2D {
  x: number;
  y: number;
}

interface PolySegment {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  len: number;
  cumLen: number;
}

interface FlattenedPath {
  segments: PolySegment[];
  totalLength: number;
  closed: boolean;
}

const PATH_CACHE = new Map<string, FlattenedPath>();
const MAX_PATH_CACHE = 256;

function tokenizePath(d: string): string[] {
  return d.match(/[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
}

function sampleCubic(
  x0: number, y0: number,
  x1: number, y1: number,
  x2: number, y2: number,
  x3: number, y3: number,
  steps: number,
  emit: (x: number, y: number) => void
) {
  for (let i = 1; i <= steps; i++) {
    const t = i / steps;
    const mt = 1 - t;
    const mt2 = mt * mt;
    const t2 = t * t;
    const x = mt2 * mt * x0 + 3 * mt2 * t * x1 + 3 * mt * t2 * x2 + t2 * t * x3;
    const y = mt2 * mt * y0 + 3 * mt2 * t * y1 + 3 * mt * t2 * y2 + t2 * t * y3;
    emit(x, y);
  }
}

function sampleQuad(
  x0: number, y0: number,
  x1: number, y1: number,
  x2: number, y2: number,
  steps: number,
  emit: (x: number, y: number) => void
) {
  for (let i = 1; i <= steps; i++) {
    const t = i / steps;
    const mt = 1 - t;
    const x = mt * mt * x0 + 2 * mt * t * x1 + t * t * x2;
    const y = mt * mt * y0 + 2 * mt * t * y1 + t * t * y2;
    emit(x, y);
  }
}

function sampleArc(
  x1: number, y1: number,
  rxIn: number, ryIn: number,
  phiDeg: number,
  largeArc: number,
  sweep: number,
  x2: number, y2: number,
  emit: (x: number, y: number) => void
) {
  let rx = Math.abs(rxIn);
  let ry = Math.abs(ryIn);
  if (rx < 1e-6 || ry < 1e-6 || (Math.abs(x1 - x2) < 1e-6 && Math.abs(y1 - y2) < 1e-6)) {
    emit(x2, y2);
    return;
  }
  const phi = (phiDeg * Math.PI) / 180;
  const cosP = Math.cos(phi);
  const sinP = Math.sin(phi);
  const dx2 = (x1 - x2) / 2;
  const dy2 = (y1 - y2) / 2;
  const x1p = cosP * dx2 + sinP * dy2;
  const y1p = -sinP * dx2 + cosP * dy2;

  const lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lam > 1) {
    const s = Math.sqrt(lam);
    rx *= s;
    ry *= s;
  }

  const rx2 = rx * rx;
  const ry2 = ry * ry;
  const x1p2 = x1p * x1p;
  const y1p2 = y1p * y1p;
  const num = Math.max(0, rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2);
  const den = Math.max(1e-9, rx2 * y1p2 + ry2 * x1p2);
  const coef = (largeArc === sweep ? -1 : 1) * Math.sqrt(num / den);
  const cxp = coef * ((rx * y1p) / ry);
  const cyp = coef * (-(ry * x1p) / rx);

  const cx = cosP * cxp - sinP * cyp + (x1 + x2) / 2;
  const cy = sinP * cxp + cosP * cyp + (y1 + y2) / 2;

  const angleVec = (ux: number, uy: number, vx: number, vy: number) => {
    const dot = ux * vx + uy * vy;
    const len = Math.max(1e-9, Math.hypot(ux, uy) * Math.hypot(vx, vy));
    const ang = Math.acos(Math.max(-1, Math.min(1, dot / len)));
    return ux * vy - uy * vx < 0 ? -ang : ang;
  };

  const ux = (x1p - cxp) / rx;
  const uy = (y1p - cyp) / ry;
  const vx = (-x1p - cxp) / rx;
  const vy = (-y1p - cyp) / ry;
  const theta1 = angleVec(1, 0, ux, uy);
  let dTheta = angleVec(ux, uy, vx, vy);
  if (!sweep && dTheta > 0) dTheta -= Math.PI * 2;
  else if (sweep && dTheta < 0) dTheta += Math.PI * 2;

  const steps = Math.max(8, Math.ceil((Math.abs(dTheta) / (Math.PI * 2)) * 48));
  for (let i = 1; i <= steps; i++) {
    const th = theta1 + (dTheta * i) / steps;
    const ct = Math.cos(th);
    const st = Math.sin(th);
    const px = cosP * rx * ct - sinP * ry * st + cx;
    const py = sinP * rx * ct + cosP * ry * st + cy;
    emit(px, py);
  }
}

function flattenSvgPath(d: string): FlattenedPath {
  const cached = PATH_CACHE.get(d);
  if (cached) return cached;

  const tokens = tokenizePath(d);
  const segments: PolySegment[] = [];
  let i = 0;
  let cmd = '';
  let cx = 0, cy = 0;
  let sx = 0, sy = 0;
  let lastCx = 0, lastCy = 0;
  let prevCmd = '';
  let totalLength = 0;
  let closed = false;

  const nextNum = (): number => {
    const v = parseFloat(tokens[i++] ?? '0');
    return Number.isFinite(v) ? v : 0;
  };
  const isCmd = (tok: string | undefined): boolean => Boolean(tok && /^[a-zA-Z]$/.test(tok));

  const pushLine = (nx: number, ny: number) => {
    const len = Math.hypot(nx - cx, ny - cy);
    if (len > 1e-6) {
      totalLength += len;
      segments.push({ x0: cx, y0: cy, x1: nx, y1: ny, len, cumLen: totalLength });
    }
    cx = nx;
    cy = ny;
  };

  while (i < tokens.length) {
    if (isCmd(tokens[i])) {
      cmd = tokens[i++];
    } else if (!cmd) {
      i++;
      continue;
    }

    const rel = cmd === cmd.toLowerCase();
    const C = cmd.toUpperCase();

    if (C === 'M') {
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      cx = nx;
      cy = ny;
      sx = nx;
      sy = ny;
      cmd = rel ? 'l' : 'L';
      prevCmd = 'M';
    } else if (C === 'L') {
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      pushLine(nx, ny);
      prevCmd = 'L';
    } else if (C === 'H') {
      const nx = nextNum() + (rel ? cx : 0);
      pushLine(nx, cy);
      prevCmd = 'H';
    } else if (C === 'V') {
      const ny = nextNum() + (rel ? cy : 0);
      pushLine(cx, ny);
      prevCmd = 'V';
    } else if (C === 'C') {
      const x1 = nextNum() + (rel ? cx : 0);
      const y1 = nextNum() + (rel ? cy : 0);
      const x2 = nextNum() + (rel ? cx : 0);
      const y2 = nextNum() + (rel ? cy : 0);
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      sampleCubic(cx, cy, x1, y1, x2, y2, nx, ny, 20, pushLine);
      lastCx = x2;
      lastCy = y2;
      prevCmd = 'C';
    } else if (C === 'S') {
      const x1 = prevCmd === 'C' || prevCmd === 'S' ? 2 * cx - lastCx : cx;
      const y1 = prevCmd === 'C' || prevCmd === 'S' ? 2 * cy - lastCy : cy;
      const x2 = nextNum() + (rel ? cx : 0);
      const y2 = nextNum() + (rel ? cy : 0);
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      sampleCubic(cx, cy, x1, y1, x2, y2, nx, ny, 20, pushLine);
      lastCx = x2;
      lastCy = y2;
      prevCmd = 'S';
    } else if (C === 'Q') {
      const x1 = nextNum() + (rel ? cx : 0);
      const y1 = nextNum() + (rel ? cy : 0);
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      sampleQuad(cx, cy, x1, y1, nx, ny, 16, pushLine);
      lastCx = x1;
      lastCy = y1;
      prevCmd = 'Q';
    } else if (C === 'T') {
      const x1 = prevCmd === 'Q' || prevCmd === 'T' ? 2 * cx - lastCx : cx;
      const y1 = prevCmd === 'Q' || prevCmd === 'T' ? 2 * cy - lastCy : cy;
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      sampleQuad(cx, cy, x1, y1, nx, ny, 16, pushLine);
      lastCx = x1;
      lastCy = y1;
      prevCmd = 'T';
    } else if (C === 'A') {
      const rx = nextNum();
      const ry = nextNum();
      const rot = nextNum();
      const largeArc = nextNum();
      const sweep = nextNum();
      const nx = nextNum() + (rel ? cx : 0);
      const ny = nextNum() + (rel ? cy : 0);
      sampleArc(cx, cy, rx, ry, rot, largeArc, sweep, nx, ny, pushLine);
      prevCmd = 'A';
    } else if (C === 'Z') {
      pushLine(sx, sy);
      closed = true;
      prevCmd = 'Z';
      cmd = '';
    } else {
      i++;
    }
  }

  const out: FlattenedPath = { segments, totalLength, closed };
  if (PATH_CACHE.size >= MAX_PATH_CACHE) {
    const oldest = PATH_CACHE.keys().next().value;
    if (oldest !== undefined) PATH_CACHE.delete(oldest);
  }
  PATH_CACHE.set(d, out);
  return out;
}

export function getLength(d: string): number {
  return flattenSvgPath(d).totalLength;
}

export function getPointAtLength(d: string, distance: number): Point2D {
  const fp = flattenSvgPath(d);
  if (fp.segments.length === 0) return { x: 0, y: 0 };
  const clamped = Math.max(0, Math.min(fp.totalLength, distance));
  let lo = 0;
  let hi = fp.segments.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (fp.segments[mid].cumLen < clamped) lo = mid + 1;
    else hi = mid;
  }
  const seg = fp.segments[lo];
  const prevLen = seg.cumLen - seg.len;
  const t = seg.len > 1e-9 ? (clamped - prevLen) / seg.len : 0;
  return {
    x: seg.x0 + (seg.x1 - seg.x0) * t,
    y: seg.y0 + (seg.y1 - seg.y0) * t,
  };
}

export function getTangentAtLength(d: string, distance: number): Point2D {
  const fp = flattenSvgPath(d);
  if (fp.segments.length === 0) return { x: 1, y: 0 };
  const clamped = Math.max(0, Math.min(fp.totalLength, distance));
  let lo = 0;
  let hi = fp.segments.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (fp.segments[mid].cumLen < clamped) lo = mid + 1;
    else hi = mid;
  }
  const seg = fp.segments[lo];
  const len = Math.max(1e-9, seg.len);
  return { x: (seg.x1 - seg.x0) / len, y: (seg.y1 - seg.y0) / len };
}

export function getBoundingBox(d: string): {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  width: number;
  height: number;
} {
  const fp = flattenSvgPath(d);
  if (fp.segments.length === 0) return { x1: 0, y1: 0, x2: 0, y2: 0, width: 0, height: 0 };
  let x1 = Infinity, y1 = Infinity, x2 = -Infinity, y2 = -Infinity;
  for (const s of fp.segments) {
    if (s.x0 < x1) x1 = s.x0;
    if (s.y0 < y1) y1 = s.y0;
    if (s.x0 > x2) x2 = s.x0;
    if (s.y0 > y2) y2 = s.y0;
    if (s.x1 < x1) x1 = s.x1;
    if (s.y1 < y1) y1 = s.y1;
    if (s.x1 > x2) x2 = s.x1;
    if (s.y1 > y2) y2 = s.y1;
  }
  return { x1, y1, x2, y2, width: x2 - x1, height: y2 - y1 };
}

export function evolvePath(
  progress: number,
  d: string
): { strokeDasharray: string; strokeDashoffset: number } {
  const len = Math.max(0.001, getLength(d));
  const clamped = Math.max(0, Math.min(1, progress));
  return {
    strokeDasharray: `${len.toFixed(2)} ${len.toFixed(2)}`,
    strokeDashoffset: Number((len * (1 - clamped)).toFixed(2)),
  };
}

function resamplePathPoints(d: string, count: number): { points: Point2D[]; closed: boolean } {
  const fp = flattenSvgPath(d);
  const pts: Point2D[] = [];
  for (let i = 0; i < count; i++) {
    const dist = count <= 1 ? 0 : (fp.totalLength * i) / (fp.closed ? count : count - 1);
    pts.push(getPointAtLength(d, dist));
  }
  return { points: pts, closed: fp.closed };
}

function pointsToSvgPath(points: Point2D[], closed: boolean): string {
  if (points.length === 0) return '';
  const parts: string[] = [`M ${points[0].x.toFixed(2)} ${points[0].y.toFixed(2)}`];
  for (let i = 1; i < points.length; i++) {
    parts.push(`L ${points[i].x.toFixed(2)} ${points[i].y.toFixed(2)}`);
  }
  if (closed) parts.push('Z');
  return parts.join(' ');
}

export function interpolatePath(
  progress: number,
  firstPath: string,
  secondPath: string,
  samples = 96
): string {
  const t = Math.max(0, Math.min(1, progress));
  if (t <= 0) return firstPath;
  if (t >= 1) return secondPath;
  const a = resamplePathPoints(firstPath, samples);
  const b = resamplePathPoints(secondPath, samples);
  const out: Point2D[] = new Array(samples);
  for (let i = 0; i < samples; i++) {
    out[i] = {
      x: a.points[i].x + (b.points[i].x - a.points[i].x) * t,
      y: a.points[i].y + (b.points[i].y - a.points[i].y) * t,
    };
  }
  return pointsToSvgPath(out, a.closed || b.closed);
}

export function scalePath(d: string, scaleX: number, scaleY = scaleX, samples = 96): string {
  const res = resamplePathPoints(d, samples);
  return pointsToSvgPath(
    res.points.map((p) => ({ x: p.x * scaleX, y: p.y * scaleY })),
    res.closed
  );
}

export function translatePath(d: string, tx: number, ty: number, samples = 96): string {
  const res = resamplePathPoints(d, samples);
  return pointsToSvgPath(
    res.points.map((p) => ({ x: p.x + tx, y: p.y + ty })),
    res.closed
  );
}

export function reversePath(d: string, samples = 96): string {
  const res = resamplePathPoints(d, samples);
  return pointsToSvgPath([...res.points].reverse(), res.closed);
}

export function resetPath(d: string): string {
  const box = getBoundingBox(d);
  return translatePath(d, -box.x1, -box.y1);
}

// ============================================================================
// 4. @remotion/shapes — Procedural SVG Geometry Generators
// ============================================================================
export interface ShapeResult {
  path: string;
  width: number;
  height: number;
  transformOrigin: string;
}

export function makeRect(opts: {
  width: number;
  height: number;
  cornerRadius?: number;
}): ShapeResult {
  const w = Math.max(0, opts.width);
  const h = Math.max(0, opts.height);
  const r = Math.max(0, Math.min(opts.cornerRadius ?? 0, w / 2, h / 2));
  const path =
    r <= 0
      ? `M 0 0 H ${w} V ${h} H 0 Z`
      : `M ${r} 0 H ${w - r} A ${r} ${r} 0 0 1 ${w} ${r} V ${h - r} A ${r} ${r} 0 0 1 ${w - r} ${h} H ${r} A ${r} ${r} 0 0 1 0 ${h - r} V ${r} A ${r} ${r} 0 0 1 ${r} 0 Z`;
  return { path, width: w, height: h, transformOrigin: `${w / 2}px ${h / 2}px` };
}

export function makeCircle(opts: { radius: number }): ShapeResult {
  const r = Math.max(0, opts.radius);
  const d = r * 2;
  const path = `M ${r} 0 A ${r} ${r} 0 1 0 ${r} ${d} A ${r} ${r} 0 1 0 ${r} 0 Z`;
  return { path, width: d, height: d, transformOrigin: `${r}px ${r}px` };
}

export function makeEllipse(opts: { rx: number; ry: number }): ShapeResult {
  const rx = Math.max(0, opts.rx);
  const ry = Math.max(0, opts.ry);
  const path = `M ${rx} 0 A ${rx} ${ry} 0 1 0 ${rx} ${ry * 2} A ${rx} ${ry} 0 1 0 ${rx} 0 Z`;
  return { path, width: rx * 2, height: ry * 2, transformOrigin: `${rx}px ${ry}px` };
}

export function makePolygon(opts: {
  points: number;
  radius: number;
  cornerRadius?: number;
}): ShapeResult {
  const n = Math.max(3, Math.floor(opts.points));
  const r = Math.max(1, opts.radius);
  const pts: Point2D[] = [];
  for (let i = 0; i < n; i++) {
    const a = (i * Math.PI * 2) / n - Math.PI / 2;
    pts.push({ x: r + Math.cos(a) * r, y: r + Math.sin(a) * r });
  }
  return {
    path: pointsToSvgPath(pts, true),
    width: r * 2,
    height: r * 2,
    transformOrigin: `${r}px ${r}px`,
  };
}

export function makeStar(opts: {
  points: number;
  innerRadius: number;
  outerRadius: number;
}): ShapeResult {
  const n = Math.max(3, Math.floor(opts.points));
  const outer = Math.max(1, opts.outerRadius);
  const inner = Math.max(0.5, opts.innerRadius);
  const pts: Point2D[] = [];
  for (let i = 0; i < n * 2; i++) {
    const rad = i % 2 === 0 ? outer : inner;
    const a = (i * Math.PI) / n - Math.PI / 2;
    pts.push({ x: outer + Math.cos(a) * rad, y: outer + Math.sin(a) * rad });
  }
  return {
    path: pointsToSvgPath(pts, true),
    width: outer * 2,
    height: outer * 2,
    transformOrigin: `${outer}px ${outer}px`,
  };
}

export function makeTriangle(opts: {
  length: number;
  direction?: 'up' | 'down' | 'left' | 'right';
}): ShapeResult {
  const L = Math.max(1, opts.length);
  const h = (L * Math.sqrt(3)) / 2;
  const dir = opts.direction ?? 'up';
  let pts: Point2D[];
  let width = L;
  let height = h;
  if (dir === 'down') {
    pts = [{ x: 0, y: 0 }, { x: L, y: 0 }, { x: L / 2, y: h }];
  } else if (dir === 'right') {
    width = h;
    height = L;
    pts = [{ x: 0, y: 0 }, { x: h, y: L / 2 }, { x: 0, y: L }];
  } else if (dir === 'left') {
    width = h;
    height = L;
    pts = [{ x: h, y: 0 }, { x: h, y: L }, { x: 0, y: L / 2 }];
  } else {
    pts = [{ x: L / 2, y: 0 }, { x: L, y: h }, { x: 0, y: h }];
  }
  return {
    path: pointsToSvgPath(pts, true),
    width,
    height,
    transformOrigin: `${width / 2}px ${height / 2}px`,
  };
}

export function makePie(opts: {
  radius: number;
  progress: number;
  rotationOffset?: number;
}): ShapeResult {
  const r = Math.max(1, opts.radius);
  const p = Math.max(0, Math.min(1, opts.progress));
  if (p >= 0.9999) return makeCircle({ radius: r });
  if (p <= 0.0001) {
    return { path: `M ${r} ${r} Z`, width: r * 2, height: r * 2, transformOrigin: `${r}px ${r}px` };
  }
  const start = (opts.rotationOffset ?? 0) - Math.PI / 2;
  const end = start + p * Math.PI * 2;
  const x1 = r + r * Math.cos(start);
  const y1 = r + r * Math.sin(start);
  const x2 = r + r * Math.cos(end);
  const y2 = r + r * Math.sin(end);
  const largeArc = p > 0.5 ? 1 : 0;
  const path = `M ${r} ${r} L ${x1.toFixed(2)} ${y1.toFixed(2)} A ${r} ${r} 0 ${largeArc} 1 ${x2.toFixed(2)} ${y2.toFixed(2)} Z`;
  return { path, width: r * 2, height: r * 2, transformOrigin: `${r}px ${r}px` };
}

export function makeHeart(opts: { height: number }): ShapeResult {
  const h = Math.max(2, opts.height);
  const w = h * 1.1;
  const s = h / 100;
  const path = `M ${(55 * s).toFixed(2)} ${(92 * s).toFixed(2)} C ${(20 * s).toFixed(2)} ${(68 * s).toFixed(2)} ${(4 * s).toFixed(2)} ${(44 * s).toFixed(2)} ${(4 * s).toFixed(2)} ${(28 * s).toFixed(2)} C ${(4 * s).toFixed(2)} ${(12 * s).toFixed(2)} ${(17 * s).toFixed(2)} ${(2 * s).toFixed(2)} ${(32 * s).toFixed(2)} ${(2 * s).toFixed(2)} C ${(42 * s).toFixed(2)} ${(2 * s).toFixed(2)} ${(50 * s).toFixed(2)} ${(8 * s).toFixed(2)} ${(55 * s).toFixed(2)} ${(16 * s).toFixed(2)} C ${(60 * s).toFixed(2)} ${(8 * s).toFixed(2)} ${(68 * s).toFixed(2)} ${(2 * s).toFixed(2)} ${(78 * s).toFixed(2)} ${(2 * s).toFixed(2)} C ${(93 * s).toFixed(2)} ${(2 * s).toFixed(2)} ${(106 * s).toFixed(2)} ${(12 * s).toFixed(2)} ${(106 * s).toFixed(2)} ${(28 * s).toFixed(2)} C ${(106 * s).toFixed(2)} ${(44 * s).toFixed(2)} ${(90 * s).toFixed(2)} ${(68 * s).toFixed(2)} ${(55 * s).toFixed(2)} ${(92 * s).toFixed(2)} Z`;
  return { path, width: w, height: h, transformOrigin: `${w / 2}px ${h / 2}px` };
}

// ============================================================================
// 5. @remotion/animation-utils — Typed Transform Builder & Style Interpolator
// ============================================================================
function fmtUnit(v: number | string, unit: string): string {
  return typeof v === 'number' ? `${Number(v.toFixed(4))}${unit}` : v;
}

export const AnimationUtils = {
  makeTransform: (transforms: string[]): string => transforms.filter(Boolean).join(' '),
  translate: (x: number | string, y: number | string): string =>
    `translate(${fmtUnit(x, 'px')}, ${fmtUnit(y, 'px')})`,
  translateX: (x: number | string): string => `translateX(${fmtUnit(x, 'px')})`,
  translateY: (y: number | string): string => `translateY(${fmtUnit(y, 'px')})`,
  translateZ: (z: number | string): string => `translateZ(${fmtUnit(z, 'px')})`,
  translate3d: (x: number | string, y: number | string, z: number | string): string =>
    `translate3d(${fmtUnit(x, 'px')}, ${fmtUnit(y, 'px')}, ${fmtUnit(z, 'px')})`,
  scale: (s: number): string => `scale(${Number(s.toFixed(4))})`,
  scaleX: (s: number): string => `scaleX(${Number(s.toFixed(4))})`,
  scaleY: (s: number): string => `scaleY(${Number(s.toFixed(4))})`,
  rotate: (deg: number | string): string => `rotate(${fmtUnit(deg, 'deg')})`,
  rotateX: (deg: number | string): string => `rotateX(${fmtUnit(deg, 'deg')})`,
  rotateY: (deg: number | string): string => `rotateY(${fmtUnit(deg, 'deg')})`,
  rotateZ: (deg: number | string): string => `rotateZ(${fmtUnit(deg, 'deg')})`,
  skew: (x: number | string, y: number | string = 0): string =>
    `skew(${fmtUnit(x, 'deg')}, ${fmtUnit(y, 'deg')})`,
  skewX: (deg: number | string): string => `skewX(${fmtUnit(deg, 'deg')})`,
  skewY: (deg: number | string): string => `skewY(${fmtUnit(deg, 'deg')})`,
  perspective: (px: number | string): string => `perspective(${fmtUnit(px, 'px')})`,
  interpolateStyles: (
    progress: number,
    inputRange: [number, number],
    styleA: Record<string, string | number>,
    styleB: Record<string, string | number>
  ): Record<string, string | number> => {
    const t = interpolate(progress, inputRange, [0, 1], {
      extrapolateLeft: 'clamp',
      extrapolateRight: 'clamp',
    });
    const out: Record<string, string | number> = {};
    const keys = new Set([...Object.keys(styleA), ...Object.keys(styleB)]);
    for (const k of keys) {
      const a = styleA[k];
      const b = styleB[k];
      if (typeof a === 'number' && typeof b === 'number') {
        out[k] = Number((a + (b - a) * t).toFixed(4));
      } else if (typeof a === 'string' && typeof b === 'string') {
        if ((a.startsWith('#') || a.startsWith('rgb')) && (b.startsWith('#') || b.startsWith('rgb'))) {
          out[k] = interpolateColors(t, [0, 1], [a, b], { colorSpace: 'oklab' });
        } else {
          const ma = a.match(/^(-?\d+(?:\.\d+)?)(px|%|em|rem|deg|vh|vw)$/);
          const mb = b.match(/^(-?\d+(?:\.\d+)?)(px|%|em|rem|deg|vh|vw)$/);
          if (ma && mb && ma[2] === mb[2]) {
            const v = parseFloat(ma[1]) + (parseFloat(mb[1]) - parseFloat(ma[1])) * t;
            out[k] = `${Number(v.toFixed(3))}${ma[2]}`;
          } else {
            out[k] = t < 0.5 ? a : b;
          }
        }
      } else {
        out[k] = t < 0.5 ? (a ?? b) : (b ?? a);
      }
    }
    return out;
  },
};

// ============================================================================
// 6. @remotion/layout-utils — Text Metric Measurement & Auto-Fitting
// ============================================================================
let measureCtx: CanvasRenderingContext2D | null = null;

function getMeasureContext(): CanvasRenderingContext2D | null {
  if (measureCtx) return measureCtx;
  if (typeof document !== 'undefined') {
    const c = document.createElement('canvas');
    measureCtx = c.getContext('2d');
  }
  return measureCtx;
}

export function measureText(opts: {
  text: string;
  fontFamily?: string;
  fontSize: number;
  fontWeight?: string | number;
  letterSpacing?: string | number;
  textTransform?: 'none' | 'uppercase' | 'lowercase' | 'capitalize';
}): { width: number; height: number } {
  const fontSize = Math.max(1, opts.fontSize);
  let text = String(opts.text ?? '');
  if (opts.textTransform === 'uppercase') text = text.toUpperCase();
  else if (opts.textTransform === 'lowercase') text = text.toLowerCase();

  const lsPx =
    typeof opts.letterSpacing === 'number'
      ? opts.letterSpacing
      : typeof opts.letterSpacing === 'string'
        ? parseFloat(opts.letterSpacing) || 0
        : 0;
  const extraTracking = Math.max(0, text.length - 1) * lsPx;

  const ctx = getMeasureContext();
  if (ctx) {
    const weight = opts.fontWeight ?? 400;
    const family = opts.fontFamily || 'Inter, system-ui, sans-serif';
    ctx.font = `${weight} ${fontSize}px ${family}`;
    const m = ctx.measureText(text);
    const height =
      m.actualBoundingBoxAscent && m.actualBoundingBoxDescent
        ? m.actualBoundingBoxAscent + m.actualBoundingBoxDescent
        : fontSize * 1.15;
    return { width: m.width + extraTracking, height };
  }

  // Deterministic analytical fallback when running in pure Node unit tests
  const avgCharRatio = opts.fontWeight && Number(opts.fontWeight) >= 700 ? 0.62 : 0.56;
  return {
    width: text.length * fontSize * avgCharRatio + extraTracking,
    height: fontSize * 1.15,
  };
}

export function fitText(opts: {
  text: string;
  withinWidth: number;
  fontFamily?: string;
  fontWeight?: string | number;
  letterSpacing?: string | number;
  textTransform?: 'none' | 'uppercase' | 'lowercase' | 'capitalize';
}): { fontSize: number } {
  const target = Math.max(1, opts.withinWidth);
  const probe = measureText({ ...opts, fontSize: 100 });
  if (probe.width <= 0) return { fontSize: 48 };
  const fontSize = Math.max(1, Math.floor((target / probe.width) * 100 * 10) / 10);
  return { fontSize };
}

export function fitTextOnNLines(opts: {
  text: string;
  maxLines: number;
  maxBoxWidth: number;
  fontFamily?: string;
  fontWeight?: string | number;
}): { fontSize: number; lines: string[] } {
  const words = String(opts.text ?? '').trim().split(/\s+/).filter(Boolean);
  const maxLines = Math.max(1, opts.maxLines);
  const lines: string[] = [];
  const perLine = Math.max(1, Math.ceil(words.length / maxLines));
  for (let i = 0; i < words.length; i += perLine) {
    lines.push(words.slice(i, i + perLine).join(' '));
  }
  let minSize = 512;
  for (const line of lines) {
    const fitted = fitText({
      text: line,
      withinWidth: opts.maxBoxWidth,
      fontFamily: opts.fontFamily,
      fontWeight: opts.fontWeight,
    });
    if (fitted.fontSize < minSize) minSize = fitted.fontSize;
  }
  return { fontSize: minSize, lines };
}

// ============================================================================
// 7. @remotion/transitions — Timing Solvers (Pure Math)
// ============================================================================
export interface TransitionTiming {
  getDurationInFrames: (opts: { fps: number }) => number;
  getProgress: (opts: { frame: number; fps: number }) => number;
}

export function linearTiming(opts: {
  durationInFrames: number;
  easing?: EasingFunction;
}): TransitionTiming {
  const dur = Math.max(1, Math.round(opts.durationInFrames));
  return {
    getDurationInFrames: () => dur,
    getProgress: ({ frame }) =>
      interpolate(frame, [0, dur], [0, 1], {
        extrapolateLeft: 'clamp',
        extrapolateRight: 'clamp',
        easing: opts.easing,
      }),
  };
}

export function springTiming(opts?: {
  config?: SpringConfig;
  durationInFrames?: number;
  durationRestThreshold?: number;
  reverse?: boolean;
}): TransitionTiming {
  return {
    getDurationInFrames: ({ fps }) =>
      opts?.durationInFrames && opts.durationInFrames > 0
        ? Math.round(opts.durationInFrames)
        : measureSpring({
            fps,
            config: opts?.config,
            threshold: opts?.durationRestThreshold ?? 0.005,
          }),
    getProgress: ({ frame, fps }) =>
      spring({
        frame,
        fps,
        config: opts?.config,
        durationInFrames: opts?.durationInFrames,
        durationRestThreshold: opts?.durationRestThreshold,
        reverse: opts?.reverse,
      }),
  };
}
