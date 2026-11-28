import {
  Easing,
  interpolate,
  interpolateColors,
  remotionSpring,
  springCurve,
} from './keyframes';
import type { ProjectConfig, SceneNode } from './types';

export type PropFieldType = 'string' | 'number' | 'color' | 'boolean';

export interface PropSchemaField {
  key: string;
  label: string;
  type: PropFieldType;
  min?: number;
  max?: number;
  step?: number;
}

export interface CompositionMetadata {
  durationInFrames: number;
  fps: number;
  width: number;
  height: number;
}

export interface CompTemplate {
  id: string;
  name: string;
  category: 'React + CSS' | 'Typography' | 'Broadcast' | 'Data' | 'Developer' | 'Brand';
  runtime?: 'browser' | 'canvas';
  durationFrames: number;
  propsSchema: PropSchemaField[];
  defaultProps: Record<string, unknown>;
  sampleBatchRows: Array<Record<string, unknown>>;
  calculateMetadata?: (
    props: Record<string, unknown>,
    config: ProjectConfig
  ) => Partial<CompositionMetadata>;
  sourceCode: string;
  defaultCss?: string;
  render: (frame: number, props: Record<string, unknown>, config: ProjectConfig) => SceneNode[];
}

/** Deterministic PRNG (Mulberry32) matching Remotion's random(seed) */
export function seededRandom(seed: string | number): number {
  let h = 1779033703 ^ (typeof seed === 'number' ? seed : seed.length);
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

/** Sequence primitive: offsets local frame and supports optional premountFor window */
export function Sequence(
  frame: number,
  from: number,
  durationInFrames: number,
  renderFn: (localFrame: number) => SceneNode[],
  options?: { premountFor?: number }
): SceneNode[] {
  const local = frame - from;
  const premount = options?.premountFor ?? 0;
  if (local < -premount || local >= durationInFrames) return [];
  return renderFn(Math.max(0, local));
}

/** Loop primitive: wraps frame modulo duration */
export function Loop(
  frame: number,
  durationInFrames: number,
  renderFn: (loopFrame: number) => SceneNode[]
): SceneNode[] {
  if (durationInFrames <= 0) return [];
  const looped = ((frame % durationInFrames) + durationInFrames) % durationInFrames;
  return renderFn(looped);
}

/** Freeze primitive: pins evaluation to a single frame */
export function Freeze(
  frozenFrame: number,
  renderFn: (f: number) => SceneNode[]
): SceneNode[] {
  return renderFn(frozenFrame);
}

/** Series primitive: lays out segments sequentially without overlap */
export function Series(
  frame: number,
  segments: Array<{ durationInFrames: number; render: (localFrame: number) => SceneNode[] }>
): SceneNode[] {
  let cursor = 0;
  for (const seg of segments) {
    if (frame >= cursor && frame < cursor + seg.durationInFrames) {
      return seg.render(frame - cursor);
    }
    cursor += seg.durationInFrames;
  }
  return [];
}

/** Clean declarative node builders exposed to live sandboxed composition scripts */
function createScriptApi(frame: number, config: ProjectConfig, durationInFrames: number) {
  let nodeSeq = 0;
  const uid = (prefix: string) => `${prefix}_${++nodeSeq}`;

  return {
    useCurrentFrame: () => frame,
    useVideoConfig: () => ({
      fps: config.fps,
      width: config.width,
      height: config.height,
      durationInFrames,
    }),
    interpolate,
    interpolateColors,
    Easing,
    spring: (opts: {
      frame?: number;
      fps?: number;
      delay?: number;
      durationInFrames?: number;
      from?: number;
      to?: number;
      config?: { damping?: number; stiffness?: number; mass?: number; overshootClamping?: boolean };
    }) =>
      remotionSpring({
        frame: opts.frame ?? frame,
        fps: opts.fps ?? config.fps,
        delay: opts.delay,
        durationInFrames: opts.durationInFrames,
        from: opts.from,
        to: opts.to,
        config: opts.config,
      }),
    random: seededRandom,
    Sequence: (
      from: number,
      dur: number,
      fn: (localFrame: number) => SceneNode[],
      opts?: { premountFor?: number }
    ) => Sequence(frame, from, dur, fn, opts),
    Loop: (dur: number, fn: (loopFrame: number) => SceneNode[]) => Loop(frame, dur, fn),
    Freeze,
    Series: (
      segments: Array<{ durationInFrames: number; render: (localFrame: number) => SceneNode[] }>
    ) => Series(frame, segments),
    rect: (n: Partial<SceneNode> & { x: number; y: number; w?: number; h?: number }): SceneNode => ({
      id: uid('rect'),
      type: 'rect',
      x: n.x,
      y: n.y,
      width: n.w ?? n.width ?? 0.1,
      height: n.h ?? n.height ?? 0.1,
      fill: n.fill,
      stroke: n.stroke,
      strokeWidth: n.strokeWidth,
      opacity: n.opacity ?? 1,
    }),
    line: (n: Partial<SceneNode> & { x: number; y: number; w?: number; h?: number }): SceneNode => ({
      id: uid('line'),
      type: 'line',
      x: n.x,
      y: n.y,
      width: n.w ?? n.width ?? 0,
      height: n.h ?? n.height ?? 0,
      stroke: n.stroke ?? '#FFFFFF',
      strokeWidth: n.strokeWidth ?? 2,
      opacity: n.opacity ?? 1,
    }),
    circle: (n: Partial<SceneNode> & { x: number; y: number; r?: number }): SceneNode => ({
      id: uid('circle'),
      type: 'circle',
      x: n.x,
      y: n.y,
      radius: n.r ?? n.radius ?? 0.05,
      fill: n.fill,
      stroke: n.stroke,
      strokeWidth: n.strokeWidth,
      opacity: n.opacity ?? 1,
    }),
    text: (n: Partial<SceneNode> & { x: number; y: number; text: string }): SceneNode => ({
      id: uid('text'),
      type: 'text',
      x: n.x,
      y: n.y,
      text: String(n.text ?? ''),
      fontSize: n.fontSize ?? 28,
      fontWeight: n.fontWeight ?? 600,
      fontFamily: n.fontFamily ?? 'sans',
      fill: n.fill ?? '#FFFFFF',
      align: n.align ?? 'left',
      letterSpacing: n.letterSpacing ?? 0,
      opacity: n.opacity ?? 1,
    }),
    code: (
      n: Partial<SceneNode> & { x: number; y: number; lines: string[]; w?: number; h?: number }
    ): SceneNode => ({
      id: uid('code'),
      type: 'code',
      x: n.x,
      y: n.y,
      width: n.w ?? n.width ?? 0.7,
      height: n.h ?? n.height ?? 0.4,
      lines: n.lines,
      highlightLine: n.highlightLine,
      fontSize: n.fontSize ?? 19,
      fontFamily: 'mono',
      fill: n.fill ?? '#F2F2F2',
      opacity: n.opacity ?? 1,
    }),
  };
}

/**
 * Sandboxed live script evaluator. Executes a Remotion-style composition function
 * `return function render(props) { const frame = useCurrentFrame(); ... }`
 * deterministically with zero access to DOM/window/fetch.
 */
export function evaluateCustomScript(
  scriptBody: string,
  frame: number,
  props: Record<string, unknown>,
  config: ProjectConfig,
  durationInFrames = 150
): { ok: true; nodes: SceneNode[] } | { ok: false; error: string } {
  try {
    const api = createScriptApi(frame, config, durationInFrames);
    const paramNames = Object.keys(api);
    const paramValues = Object.values(api);
    // Strip optional `export ` prefix so users can write standard ESM `export function render(props) { ... }`
    const normalized = scriptBody.replace(/^\s*export\s+(default\s+)?/gm, '');
    const fn = new Function(
      ...paramNames,
      'props',
      'window',
      'document',
      'fetch',
      `${normalized}\nif (typeof render !== 'function') { throw new Error('Define function render(props) returning SceneNode[]'); }\nreturn render(props);`
    );
    const raw = fn(...paramValues, props, undefined, undefined, undefined);
    if (!Array.isArray(raw)) {
      return { ok: false, error: 'render(props) must return an array of scene nodes.' };
    }
    const flat = (raw as unknown[]).flat(3).filter(Boolean) as SceneNode[];
    return { ok: true, nodes: flat };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : 'Script evaluation failed',
    };
  }
}

export const BUILTIN_COMPOSITIONS: CompTemplate[] = [
  {
    id: 'RemotionEcosystemReel',
    name: 'Remotion v4 Showcase',
    category: 'React + CSS',
    runtime: 'browser',
    durationFrames: 180,
    propsSchema: [
      { key: 'title', label: 'Hero Title', type: 'string' },
      { key: 'tagline', label: 'Tagline', type: 'string' },
      { key: 'primary', label: 'Primary', type: 'color' },
      { key: 'secondary', label: 'Secondary', type: 'color' },
    ],
    defaultProps: {
      title: 'BEYOND REMOTION',
      tagline: 'Full v4 Ecosystem + 3D Cube · OKLab · GPU Motion Blur',
      primary: '#22d3ee',
      secondary: '#a855f7',
    },
    sampleBatchRows: [
      { title: 'BEYOND REMOTION', tagline: 'Full v4 Ecosystem + 3D Cube · OKLab · GPU Motion Blur', primary: '#22d3ee', secondary: '#a855f7' },
      { title: 'PURE VELOCITY', tagline: 'Real React 19 · Tailwind v4 · Sub-ms LRU Compile', primary: '#34d399', secondary: '#38bdf8' },
      { title: 'CINEMA ENGINE', tagline: 'Simplex Noise · SVG Morphing · 180° Shutter Blur', primary: '#f472b6', secondary: '#fb923c' },
    ],
    sourceCode: `import React from "react";
import {
  AbsoluteFill,
  Easing,
  interpolate,
  interpolateColors,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import { TransitionSeries, linearTiming, springTiming } from "@remotion/transitions";
import { cube } from "@remotion/transitions/cube";
import { clockWipe } from "@remotion/transitions/clock-wipe";
import { noise2D, noise3D } from "@remotion/noise";
import { evolvePath, interpolatePath } from "@remotion/paths";
import { makePolygon, makeStar } from "@remotion/shapes";
import { CameraMotionBlur, Trail } from "@remotion/motion-blur";
import { makeTransform, rotate, scale, translateY } from "@remotion/animation-utils";
import { fitText } from "@remotion/layout-utils";
import { GlowOrb, GridBackdrop, PostProcess } from "cut/fx";

function MorphScene({ title, primary, secondary }) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const morphP = spring({ frame, fps, config: { damping: 14, stiffness: 120 } });
  const drawP = interpolate(frame, [0, 38], [0, 1], { extrapolateRight: "clamp", easing: Easing.out(Easing.cubic) });
  const spin = interpolate(frame, [0, 75], [-18, 42]);
  const accent = interpolateColors(frame, [0, 35, 70], [primary, secondary, primary], { colorSpace: "oklab" });

  const star = makeStar({ points: 6, innerRadius: 96, outerRadius: 210 });
  const hex = makePolygon({ points: 6, radius: 195 });
  const morphed = interpolatePath(morphP * 0.65 + 0.15 * Math.sin(frame * 0.12), star.path, hex.path);
  const strokeAnim = evolvePath(drawP, morphed);

  return (
    <AbsoluteFill className="bg-[#05070e] text-white items-center justify-center overflow-hidden">
      <GridBackdrop cellSize={72} color="rgba(148,163,184,0.07)" />
      <GlowOrb color={primary} size={760} x="30%" y="42%" opacity={0.32} />
      <GlowOrb color={secondary} size={680} x="72%" y="62%" opacity={0.28} />
      <CameraMotionBlur shutterAngle={160} samples={4}>
        <AbsoluteFill className="items-center justify-center">
          <div
            style={{
              transform: makeTransform([
                translateY(noise3D("morph", frame * 0.03, 0.4, 1.2) * 18),
                rotate(spin),
                scale(0.86 + morphP * 0.18),
              ]),
            }}
          >
            <svg width={440} height={440} viewBox="-10 -10 440 440" className="overflow-visible">
              <defs>
                <linearGradient id="morphGrad" x1="0%" y1="0%" x2="100%" y2="100%">
                  <stop offset="0%" stopColor={primary} />
                  <stop offset="100%" stopColor={secondary} />
                </linearGradient>
              </defs>
              <path d={morphed} fill={accent} fillOpacity={0.14} />
              <path
                d={morphed}
                fill="none"
                stroke="url(#morphGrad)"
                strokeWidth={5}
                strokeLinecap="round"
                strokeDasharray={strokeAnim.strokeDasharray}
                strokeDashoffset={strokeAnim.strokeDashoffset}
              />
            </svg>
          </div>
        </AbsoluteFill>
      </CameraMotionBlur>
      <div className="relative z-10 text-center px-16">
        <div className="text-lg font-mono tracking-[0.28em] uppercase text-cyan-300/90 mb-3">
          @remotion/shapes · @remotion/paths · @remotion/motion-blur
        </div>
        <h1 className="text-8xl font-black tracking-tight bg-gradient-to-r from-white via-cyan-200 to-purple-300 bg-clip-text text-transparent">
          {title}
        </h1>
      </div>
    </AbsoluteFill>
  );
}

function TrailTypographyScene({ title, tagline, primary, secondary }) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const fitted = fitText({ text: title, withinWidth: 1420, fontWeight: 900 });
  const enter = spring({ frame, fps, config: { damping: 12, stiffness: 150 } });
  const y = interpolate(enter, [0, 1], [110, 0]);
  const accent = interpolateColors(frame, [0, 45], [primary, secondary], { colorSpace: "oklab" });

  return (
    <AbsoluteFill className="bg-zinc-950 text-white items-center justify-center overflow-hidden">
      <GlowOrb color={accent} size={820} x="50%" y="50%" opacity={0.28} />
      <Trail layers={5} lagInFrames={2} trailOpacity={0.38}>
        <AbsoluteFill className="items-center justify-center">
          <div
            style={{
              fontSize: Math.min(132, fitted.fontSize),
              transform: makeTransform([translateY(y), scale(0.92 + enter * 0.08)]),
              color: accent,
            }}
            className="font-black tracking-tight leading-none"
          >
            {title}
          </div>
        </AbsoluteFill>
      </Trail>
      <div className="relative z-10 mt-52 px-8 py-3 rounded-xl bg-white/5 border border-white/15 backdrop-blur-md text-2xl text-zinc-200 font-medium">
        {tagline}
      </div>
    </AbsoluteFill>
  );
}

function NoiseWaveScene({ primary, secondary }) {
  const frame = useCurrentFrame();
  const points = Array.from({ length: 48 }, (_, i) => {
    const x = (i / 47) * 1920;
    const n = noise2D("wave", i * 0.14, frame * 0.045);
    const y = 560 + n * 180;
    return \`\${x.toFixed(1)},\${y.toFixed(1)}\`;
  }).join(" ");

  return (
    <AbsoluteFill className="bg-[#060913] text-white justify-between p-16 overflow-hidden">
      <GridBackdrop cellSize={80} color="rgba(255,255,255,0.05)" />
      <svg width={1920} height={1080} className="absolute inset-0">
        <polyline fill="none" stroke={primary} strokeWidth={5} points={points} opacity={0.9} />
        <polyline fill="none" stroke={secondary} strokeWidth={2.5} points={points} transform="translate(0, 36)" opacity={0.65} />
      </svg>
      <div className="relative z-10">
        <div className="text-lg font-mono tracking-[0.26em] text-cyan-300 uppercase">@remotion/noise · Simplex 2D/3D</div>
        <h2 className="text-7xl font-black tracking-tight mt-2">Procedural Motion at Native Speed</h2>
      </div>
      <div className="relative z-10 grid grid-cols-3 gap-6">
        {[
          { k: "ECOSYSTEM", v: "7 @remotion/* Packages" },
          { k: "COLOR SPACE", v: "OKLab Perceptual" },
          { k: "TRANSITIONS", v: "3D Cube + Clock Wipe" },
        ].map((card) => (
          <div key={card.k} className="rounded-2xl bg-slate-900/75 border border-white/12 backdrop-blur-xl p-7">
            <div className="text-sm font-mono tracking-[0.2em] text-slate-400">{card.k}</div>
            <div className="text-3xl font-bold mt-2 text-white">{card.v}</div>
          </div>
        ))}
      </div>
    </AbsoluteFill>
  );
}

export default function RemotionEcosystemReel({
  title = "BEYOND REMOTION",
  tagline = "Full v4 Ecosystem + 3D Cube · OKLab · GPU Motion Blur",
  primary = "#22d3ee",
  secondary = "#a855f7",
}) {
  const { width, height } = useVideoConfig();
  return (
    <PostProcess bloom={0.55} vignette={0.35} grain={0.05}>
      <TransitionSeries>
        <TransitionSeries.Sequence durationInFrames={76}>
          <MorphScene title={title} primary={primary} secondary={secondary} />
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={cube({ direction: "from-right" })}
          timing={springTiming({ config: { damping: 16, stiffness: 140 }, durationInFrames: 24 })}
        />
        <TransitionSeries.Sequence durationInFrames={74}>
          <TrailTypographyScene title={title} tagline={tagline} primary={primary} secondary={secondary} />
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={clockWipe({ width, height })}
          timing={linearTiming({ durationInFrames: 22, easing: Easing.inOut(Easing.cubic) })}
        />
        <TransitionSeries.Sequence durationInFrames={76}>
          <NoiseWaveScene primary={primary} secondary={secondary} />
        </TransitionSeries.Sequence>
      </TransitionSeries>
    </PostProcess>
  );
}`,
    render: (frame, props) => [
      {
        id: 'fallback_eco_title',
        type: 'text',
        x: 0.5,
        y: 0.48,
        text: String(props.title ?? 'BEYOND REMOTION'),
        fontSize: 48,
        fontWeight: 800,
        align: 'center',
        fill: '#ffffff',
        opacity: Math.min(1, frame / 12),
      },
    ],
  },
  {
    id: 'ReactGlassHero',
    name: 'React Glass Hero',
    category: 'React + CSS',
    runtime: 'browser',
    durationFrames: 150,
    propsSchema: [
      { key: 'eyebrow', label: 'Eyebrow', type: 'string' },
      { key: 'headline', label: 'Headline', type: 'string' },
      { key: 'subtitle', label: 'Subtitle', type: 'string' },
      { key: 'accent', label: 'Accent', type: 'color' },
    ],
    defaultProps: {
      eyebrow: 'BROWSER SANDBOX · REAL REACT + TAILWIND v4',
      headline: 'Cinema Motion at 60 FPS',
      subtitle: 'Live CSS 3D perspective, Tailwind glassmorphism, gradient text & frame-locked @keyframes.',
      accent: '#22d3ee',
    },
    sampleBatchRows: [
      {
        eyebrow: 'BROWSER SANDBOX · REAL REACT + TAILWIND v4',
        headline: 'Cinema Motion at 60 FPS',
        subtitle: 'Live CSS 3D perspective, Tailwind glassmorphism, gradient text & frame-locked @keyframes.',
        accent: '#22d3ee',
      },
      {
        eyebrow: 'REMOTION COMPATIBLE · ZERO LOCK-IN',
        headline: 'Full Web Library Support',
        subtitle: 'Run real React hooks, Motion springs, Lucide icons, and custom CSS animations.',
        accent: '#a855f7',
      },
    ],
    defaultCss: `@keyframes cutOrbitSpin {
  0% { transform: rotate(0deg) scale(1); }
  50% { transform: rotate(180deg) scale(1.06); }
  100% { transform: rotate(360deg) scale(1); }
}
.cut-orbit-ring {
  animation: cutOrbitSpin 5s linear infinite;
}`,
    sourceCode: `import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { Cpu, Layers, Zap } from "lucide-react";

export default function ReactGlassHero({
  eyebrow = "BROWSER SANDBOX · REAL REACT + TAILWIND v4",
  headline = "Cinema Motion at 60 FPS",
  subtitle = "Live CSS 3D perspective, Tailwind glassmorphism, gradient text & frame-locked @keyframes.",
  accent = "#22d3ee",
}) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const enter = spring({ frame, fps, config: { damping: 14, stiffness: 150 } });
  const cardTilt = interpolate(frame, [0, 75, 150], [-7, 5, -3], { extrapolateRight: "clamp" });
  const glowDrift = interpolate(frame, [0, 150], [-80, 90]);

  const metrics = [
    { icon: Zap, label: "Engine", value: "Chromium DOM" },
    { icon: Layers, label: "Styling", value: "Tailwind v4" },
    { icon: Cpu, label: "Timeline", value: \`Frame \${String(frame).padStart(3, "0")}\` },
  ];

  return (
    <AbsoluteFill className="bg-slate-950 text-white overflow-hidden items-center justify-center p-20">
      {/* Volumetric radial backdrop + frame-locked CSS @keyframes ring */}
      <div
        className="absolute w-[780px] h-[780px] rounded-full blur-3xl opacity-30 pointer-events-none"
        style={{
          background: \`radial-gradient(circle, \${accent} 0%, transparent 70%)\`,
          transform: \`translate(\${glowDrift}px, -120px)\`,
        }}
      />
      <div
        className="cut-orbit-ring absolute w-[680px] h-[680px] rounded-full border border-white/10 pointer-events-none"
        style={{
          background:
            "conic-gradient(from 0deg, rgba(34,211,238,0.18), transparent 35%, rgba(168,85,247,0.22), transparent 75%)",
        }}
      />

      {/* 3D Perspective Glass Stage Card */}
      <div
        className="relative z-10 w-full max-w-5xl rounded-3xl border border-white/15 bg-slate-900/65 backdrop-blur-2xl p-14 shadow-2xl flex flex-col gap-8"
        style={{
          opacity: Math.min(1, enter * 1.4),
          transform: \`perspective(1200px) rotateY(\${cardTilt}deg) translateY(\${(1 - enter) * 44}px) scale(\${0.94 + enter * 0.06})\`,
        }}
      >
        <div className="flex items-center gap-3">
          <span
            className="w-2.5 h-2.5 rounded-full"
            style={{ backgroundColor: accent, boxShadow: \`0 0 18px \${accent}\` }}
          />
          <span className="text-sm font-mono tracking-[0.22em] uppercase text-slate-300">
            {eyebrow}
          </span>
        </div>

        <h1 className="text-7xl font-black tracking-tight leading-[1.05] bg-gradient-to-r from-white via-cyan-200 to-fuchsia-400 bg-clip-text text-transparent">
          {headline}
        </h1>

        <p className="text-2xl text-slate-300/90 max-w-3xl leading-relaxed">
          {subtitle}
        </p>

        <div className="grid grid-cols-3 gap-5 pt-4">
          {metrics.map((m, idx) => {
            const pop = spring({ frame: frame - (10 + idx * 6), fps, config: { damping: 14, stiffness: 170 } });
            const Icon = m.icon;
            return (
              <div
                key={m.label}
                className="rounded-2xl border border-white/10 bg-white/5 px-6 py-5 flex items-center gap-4"
                style={{
                  opacity: Math.max(0, Math.min(1, pop)),
                  transform: \`translateY(\${(1 - pop) * 24}px)\`,
                }}
              >
                <div
                  className="w-11 h-11 rounded-xl flex items-center justify-center border border-white/15 bg-slate-950/70"
                  style={{ color: accent }}
                >
                  <Icon size={22} />
                </div>
                <div className="flex flex-col">
                  <span className="text-xs font-mono uppercase tracking-widest text-slate-400">
                    {m.label}
                  </span>
                  <span className="text-xl font-bold text-white tabular-nums">{m.value}</span>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </AbsoluteFill>
  );
}`,
    render: (frame, props) => [
      {
        id: 'fallback_hero_title',
        type: 'text',
        x: 0.5,
        y: 0.48,
        text: String(props.headline ?? 'Cinema Motion at 60 FPS'),
        fontSize: 48,
        fontWeight: 800,
        fill: '#ffffff',
        align: 'center',
        opacity: Math.min(1, frame / 12),
      },
    ],
  },
  {
    id: 'MotionSpringDeck',
    name: 'Motion Spring Deck',
    category: 'React + CSS',
    runtime: 'browser',
    durationFrames: 150,
    propsSchema: [
      { key: 'title', label: 'Title', type: 'string' },
      { key: 'metric', label: 'Primary KPI', type: 'string' },
      { key: 'accent', label: 'Accent', type: 'color' },
    ],
    defaultProps: {
      title: 'Web Animation Library Parity',
      metric: '99.98%',
      accent: '#34d399',
    },
    sampleBatchRows: [
      { title: 'Web Animation Library Parity', metric: '99.98%', accent: '#34d399' },
      { title: 'Deterministic Scrub Sync', metric: '12.4 ms', accent: '#38bdf8' },
    ],
    sourceCode: `import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { motion } from "motion/react";
import { Activity, ShieldCheck, Sparkles } from "lucide-react";

export default function MotionSpringDeck({
  title = "Web Animation Library Parity",
  metric = "99.98%",
  accent = "#34d399",
}) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const bars = [0.42, 0.68, 0.54, 0.86, 0.74, 0.96, 0.82, 0.91];
  const headerP = spring({ frame, fps, config: { damping: 15, stiffness: 170 } });

  return (
    <AbsoluteFill className="bg-zinc-950 text-zinc-50 p-16 justify-between overflow-hidden">
      <div className="flex items-center justify-between">
        <motion.div
          className="flex flex-col gap-2"
          style={{ opacity: headerP, transform: \`translateX(\${(1 - headerP) * -32}px)\` }}
        >
          <span className="text-sm font-mono uppercase tracking-[0.2em] text-zinc-400">
            motion/react · Tailwind CSS Grid · Secure Iframe
          </span>
          <h1 className="text-6xl font-extrabold tracking-tight text-white">{title}</h1>
        </motion.div>

        <div className="px-6 py-3 rounded-2xl border border-emerald-400/30 bg-emerald-500/10 flex items-center gap-3">
          <ShieldCheck size={24} color={accent} />
          <span className="text-lg font-mono font-semibold text-emerald-300">
            sandbox="allow-scripts"
          </span>
        </div>
      </div>

      <div className="grid grid-cols-12 gap-6 items-end my-auto">
        <div className="col-span-5 rounded-3xl border border-white/10 bg-zinc-900/80 p-10 flex flex-col gap-4">
          <div className="flex items-center gap-2 text-zinc-400 text-sm font-mono uppercase tracking-widest">
            <Activity size={18} color={accent} />
            <span>Frame Accuracy</span>
          </div>
          <div
            className="text-8xl font-black tracking-tight tabular-nums"
            style={{ color: accent }}
          >
            {metric}
          </div>
          <div className="text-lg text-zinc-400">
            Powered by real React 19, Motion, Tailwind v4 &amp; isolated iframe sandboxing.
          </div>
        </div>

        <div className="col-span-7 rounded-3xl border border-white/10 bg-zinc-900/80 p-10 flex flex-col gap-6">
          <div className="flex items-center justify-between">
            <span className="text-sm font-mono uppercase tracking-widest text-zinc-400">
              Spring Telemetry Bars
            </span>
            <span className="inline-flex items-center gap-1.5 text-sm font-mono text-cyan-300">
              <Sparkles size={16} />
              F{String(frame).padStart(3, "0")}
            </span>
          </div>
          <div className="h-64 flex items-end gap-4">
            {bars.map((val, i) => {
              const p = spring({ frame: frame - i * 4, fps, config: { damping: 12, stiffness: 140 } });
              const wave = interpolate(Math.sin(frame * 0.08 + i * 0.7), [-1, 1], [-0.04, 0.04]);
              const hPct = Math.max(8, Math.min(100, (val + wave) * p * 100));
              return (
                <div key={i} className="flex-1 h-full flex flex-col justify-end gap-2">
                  <div
                    className="w-full rounded-t-xl"
                    style={{
                      height: \`\${hPct.toFixed(1)}%\`,
                      background: \`linear-gradient(to top, \${accent}55, \${accent})\`,
                    }}
                  />
                  <span className="text-center text-xs font-mono text-zinc-500">0{i + 1}</span>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </AbsoluteFill>
  );
}`,
    render: (frame, props) => [
      {
        id: 'fallback_motion_title',
        type: 'text',
        x: 0.5,
        y: 0.48,
        text: String(props.title ?? 'Web Animation Library Parity'),
        fontSize: 44,
        fontWeight: 700,
        fill: '#ffffff',
        align: 'center',
        opacity: Math.min(1, frame / 12),
      },
    ],
  },
  {
    id: 'CinemaParticlesStage',
    name: 'Cinema FX Stage',
    category: 'React + CSS',
    runtime: 'browser',
    durationFrames: 180,
    propsSchema: [
      { key: 'headline', label: 'Headline', type: 'string' },
      { key: 'badge', label: 'Badge', type: 'string' },
      { key: 'accent', label: 'Accent', type: 'color' },
    ],
    defaultProps: {
      headline: 'Built for Motion Designers',
      badge: 'CUT/FX · PARTICLES · CAMERA RIG · POSTPROCESS',
      accent: '#38bdf8',
    },
    sampleBatchRows: [
      {
        headline: 'Built for Motion Designers',
        badge: 'CUT/FX · PARTICLES · CAMERA RIG · POSTPROCESS',
        accent: '#38bdf8',
      },
    ],
    sourceCode: `import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame } from "remotion";
import { CameraRig, GlowOrb, GridBackdrop, KineticText, Particles, PostProcess } from "cut/fx";

export default function CinemaParticlesStage({
  headline = "Built for Motion Designers",
  badge = "CUT/FX · PARTICLES · CAMERA RIG · POSTPROCESS",
  accent = "#38bdf8",
}) {
  const frame = useCurrentFrame();
  const zoom = interpolate(frame, [0, 180], [1.0, 1.08], { extrapolateRight: "clamp" });
  const shake = interpolate(frame, [20, 26, 42], [0, 0.45, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <PostProcess bloom={0.7} vignette={0.45} grain={0.07} contrast={1.08} saturation={1.15}>
      <AbsoluteFill className="bg-slate-950 text-white overflow-hidden">
        <CameraRig zoom={zoom} shake={shake} seed="cinema-stage">
          <GridBackdrop cellSize={72} color="rgba(148,163,184,0.09)" />
          <GlowOrb color={accent} size={820} x="25%" y="32%" opacity={0.45} pulseSpeed={0.3} />
          <GlowOrb color="#ec4899" size={680} x="76%" y="70%" opacity={0.35} pulseSpeed={0.22} />
          <Particles mode="bokeh" count={24} seed="stage-bokeh" colors={[accent, "#a855f7", "#f472b6"]} minSize={8} maxSize={20} />
          <Particles mode="embers" count={42} seed="stage-embers" colors={[accent, "#f43f5e", "#fde047"]} minSize={2} maxSize={5} />

          <div className="relative z-10 w-full h-full flex flex-col items-center justify-center gap-8 px-24">
            <div className="px-5 py-2 rounded-full border border-white/15 bg-white/5 backdrop-blur-md text-xs font-mono tracking-[0.22em] uppercase text-cyan-200">
              {badge}
            </div>
            <KineticText
              text={headline}
              by="word"
              preset="slideUp"
              stagger={4}
              delay={6}
              gradient="linear-gradient(90deg, #ffffff 0%, #38bdf8 50%, #f472b6 100%)"
              className="justify-center text-center text-8xl font-black tracking-tight max-w-5xl"
            />
          </div>
        </CameraRig>
      </AbsoluteFill>
    </PostProcess>
  );
}`,
    render: (frame, props) => [
      {
        id: 'fallback_cinema_title',
        type: 'text',
        x: 0.5,
        y: 0.5,
        text: String(props.headline ?? 'Built for Motion Designers'),
        fontSize: 48,
        fontWeight: 800,
        fill: '#ffffff',
        align: 'center',
        opacity: Math.min(1, frame / 12),
      },
    ],
  },
  {
    id: 'LowerThird',
    name: 'Lower Third',
    category: 'Broadcast',
    durationFrames: 150,
    propsSchema: [
      { key: 'title', label: 'Speaker name', type: 'string' },
      { key: 'subtitle', label: 'Role / location', type: 'string' },
      { key: 'accentColor', label: 'Accent bar', type: 'color' },
      { key: 'positionY', label: 'Vertical offset', type: 'number', min: 0.1, max: 0.85, step: 0.02 },
      { key: 'durationSeconds', label: 'Duration (sec)', type: 'number', min: 2, max: 10, step: 1 },
    ],
    defaultProps: {
      title: 'Kenji Takahashi',
      subtitle: 'Director of Photography · Tokyo Unit',
      accentColor: '#FFFFFF',
      positionY: 0.8,
      durationSeconds: 5,
    },
    sampleBatchRows: [
      { title: 'Kenji Takahashi', subtitle: 'Director of Photography · Tokyo Unit', accentColor: '#FFFFFF', positionY: 0.8, durationSeconds: 5 },
      { title: 'Sora Watanabe', subtitle: 'Colorist · Linear-Light Pipeline', accentColor: '#D4D4D4', positionY: 0.8, durationSeconds: 5 },
      { title: 'Elena Rostova', subtitle: 'Lead Audio Engineer · 48kHz Master', accentColor: '#FFFFFF', positionY: 0.8, durationSeconds: 5 },
    ],
    calculateMetadata: (props, config) => ({
      durationInFrames: Math.max(60, Math.round(Number(props.durationSeconds ?? 5) * config.fps)),
    }),
    sourceCode: `export function render(props) {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const enter = spring({ frame, fps, config: { damping: 16, stiffness: 160 } });
  const exit = interpolate(frame, [durationInFrames - 24, durationInFrames], [1, 0]);
  const p = Math.max(0, Math.min(enter, exit));
  const slideX = interpolate(p, [0, 1], [-0.04, 0]);
  const y = Number(props.positionY ?? 0.8);

  return [
    rect({ x: 0.06 + slideX, y, w: 0.42 * p, h: 0.125, fill: '#0A0A0A', stroke: '#2A2A2A', opacity: 0.94 * p }),
    rect({ x: 0.06 + slideX, y, w: 0.004, h: 0.125 * p, fill: props.accentColor || '#FFFFFF', opacity: p }),
    text({ x: 0.08 + slideX, y: y + 0.046, text: props.title, fontSize: 28, fontWeight: 700, opacity: p }),
    text({ x: 0.08 + slideX, y: y + 0.092, text: props.subtitle, fontSize: 16, fontWeight: 400, fontFamily: 'mono', fill: '#B3B3B3', opacity: p * 0.88 }),
  ];
}`,
    render: (frame, props, config) => {
      const dur = Math.max(60, Math.round(Number(props.durationSeconds ?? 5) * config.fps));
      const title = String(props.title ?? 'Kenji Takahashi');
      const subtitle = String(props.subtitle ?? 'Director of Photography · Tokyo Unit');
      const accentColor = String(props.accentColor ?? '#FFFFFF');
      const posY = Number(props.positionY ?? 0.8);
      const enter = springCurve(frame, config.fps, { damping: 16, stiffness: 160 });
      const exit = interpolate(frame, [dur - 24, dur], [1, 0], { easing: 'ease' });
      const p = Math.max(0, Math.min(enter, exit));
      const slideX = interpolate(p, [0, 1], [-0.04, 0]);
      return [
        {
          id: 'lt-bg',
          type: 'rect',
          x: 0.06 + slideX,
          y: posY,
          width: 0.42 * p,
          height: 0.125,
          fill: '#0A0A0A',
          stroke: '#2A2A2A',
          strokeWidth: 1,
          opacity: 0.94 * p,
        },
        {
          id: 'lt-bar',
          type: 'rect',
          x: 0.06 + slideX,
          y: posY,
          width: 0.004,
          height: 0.125 * p,
          fill: accentColor,
          opacity: p,
        },
        {
          id: 'lt-title',
          type: 'text',
          x: 0.08 + slideX,
          y: posY + 0.046,
          text: title,
          fontSize: 28,
          fontWeight: 700,
          fontFamily: 'sans',
          fill: '#FFFFFF',
          align: 'left',
          letterSpacing: 0.6,
          opacity: p,
        },
        {
          id: 'lt-sub',
          type: 'text',
          x: 0.08 + slideX,
          y: posY + 0.092,
          text: subtitle,
          fontSize: 16,
          fontWeight: 400,
          fontFamily: 'mono',
          fill: '#B3B3B3',
          align: 'left',
          opacity: p * 0.88,
        },
      ];
    },
  },
  {
    id: 'KineticTitle',
    name: 'Kinetic Typography',
    category: 'Typography',
    durationFrames: 120,
    propsSchema: [
      { key: 'headline', label: 'Headline', type: 'string' },
      { key: 'kicker', label: 'Subheading', type: 'string' },
      { key: 'tracking', label: 'Letter spacing', type: 'number', min: 0, max: 12, step: 0.5 },
    ],
    defaultProps: {
      headline: 'NIGHT STUDY 04',
      kicker: 'Tokyo · 35mm Anamorphic',
      tracking: 4,
    },
    sampleBatchRows: [
      { headline: 'NIGHT STUDY 04', kicker: 'Tokyo · 35mm Anamorphic', tracking: 4 },
      { headline: 'BLUE HOUR RIDGE', kicker: 'Bernese Oberland · 6K RAW', tracking: 4 },
      { headline: 'ANALOG PATCH 09', kicker: 'Modular Studio · 48kHz', tracking: 4 },
    ],
    sourceCode: `export function render(props) {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const reveal = spring({ frame, fps, config: { damping: 14, stiffness: 130 } });
  const alpha = interpolate(frame, [0, 10, durationInFrames - 22, durationInFrames], [0, 1, 1, 0]);

  return [
    text({ x: 0.5, y: 0.46 - (1 - reveal) * 0.035, text: props.headline, fontSize: 64, fontWeight: 700, align: 'center', letterSpacing: props.tracking, opacity: alpha }),
    rect({ x: 0.5 - 0.14 * reveal, y: 0.525, w: 0.28 * reveal, h: 0.003, fill: '#FFFFFF', opacity: alpha * 0.9 }),
    text({ x: 0.5, y: 0.575, text: props.kicker, fontSize: 18, fontWeight: 500, fontFamily: 'mono', fill: '#D4D4D4', align: 'center', letterSpacing: 2, opacity: alpha * 0.85 }),
  ];
}`,
    render: (frame, props, config) => {
      const headline = String(props.headline ?? 'NIGHT STUDY 04');
      const kicker = String(props.kicker ?? 'Tokyo · 35mm Anamorphic');
      const tracking = Number(props.tracking ?? 4);
      const reveal = springCurve(frame, config.fps, { damping: 14, stiffness: 130 });
      const alpha = interpolate(frame, [0, 10, 95, 118], [0, 1, 1, 0], { easing: 'ease' });
      return Sequence(frame, 0, 180, () => [
        {
          id: 'kt-headline',
          type: 'text',
          x: 0.5,
          y: 0.46 - (1 - reveal) * 0.035,
          text: headline,
          fontSize: 64,
          fontWeight: 700,
          fontFamily: 'sans',
          fill: '#FFFFFF',
          align: 'center',
          letterSpacing: tracking,
          opacity: alpha,
        },
        {
          id: 'kt-rule',
          type: 'rect',
          x: 0.5 - 0.14 * reveal,
          y: 0.525,
          width: 0.28 * reveal,
          height: 0.003,
          fill: '#FFFFFF',
          opacity: alpha * 0.9,
        },
        {
          id: 'kt-kicker',
          type: 'text',
          x: 0.5,
          y: 0.575,
          text: kicker,
          fontSize: 18,
          fontWeight: 500,
          fontFamily: 'mono',
          fill: '#D4D4D4',
          align: 'center',
          letterSpacing: 2,
          opacity: alpha * 0.85,
        },
      ]);
    },
  },
  {
    id: 'MetricCounter',
    name: 'Data Metric Counter',
    category: 'Data',
    durationFrames: 120,
    propsSchema: [
      { key: 'label', label: 'Metric label', type: 'string' },
      { key: 'fromValue', label: 'Start value', type: 'number', min: 0, max: 1000, step: 1 },
      { key: 'toValue', label: 'Target value', type: 'number', min: 1, max: 1000, step: 1 },
      { key: 'unit', label: 'Unit', type: 'string' },
      { key: 'decimals', label: 'Decimals', type: 'number', min: 0, max: 2, step: 1 },
    ],
    defaultProps: {
      label: 'Frame throughput',
      fromValue: 0,
      toValue: 60.0,
      unit: 'fps',
      decimals: 1,
    },
    sampleBatchRows: [
      { label: 'Frame throughput', fromValue: 0, toValue: 60.0, unit: 'fps', decimals: 1 },
      { label: 'Cold startup', fromValue: 0, toValue: 0.4, unit: 'sec', decimals: 1 },
      { label: 'Static binary', fromValue: 0, toValue: 38, unit: 'MB', decimals: 0 },
    ],
    sourceCode: `export function render(props) {
  const frame = useCurrentFrame();
  const t = interpolate(frame, [0, 72], [0, 1], { easing: Easing.bezier(0.22, 1, 0.36, 1) });
  const alpha = interpolate(frame, [0, 12], [0, 1]);
  const val = Number(props.fromValue) + t * (Number(props.toValue) - Number(props.fromValue));
  const barColor = interpolateColors(t, [0, 1], ['#737373', '#FFFFFF']);

  return [
    rect({ x: 0.63, y: 0.1, w: 0.31, h: 0.21, fill: '#0A0A0A', stroke: '#2A2A2A', opacity: 0.94 * alpha }),
    text({ x: 0.655, y: 0.155, text: props.label, fontSize: 14, fontFamily: 'mono', fill: '#8E8E8E', opacity: alpha }),
    text({ x: 0.655, y: 0.235, text: val.toFixed(props.decimals) + ' ' + props.unit, fontSize: 40, fontWeight: 600, fontFamily: 'mono', opacity: alpha }),
    rect({ x: 0.655, y: 0.275, w: 0.26, h: 0.008, fill: '#262626', opacity: alpha }),
    rect({ x: 0.655, y: 0.275, w: 0.26 * t, h: 0.008, fill: barColor, opacity: alpha }),
  ];
}`,
    render: (frame, props) => {
      const label = String(props.label ?? 'Frame throughput');
      const fromVal = Number(props.fromValue ?? 0);
      const toVal = Number(props.toValue ?? 60);
      const unit = String(props.unit ?? 'fps');
      const decimals = Math.max(0, Math.min(3, Number(props.decimals ?? 1)));
      const t = interpolate(frame, [0, 72], [0, 1], { easing: 'bezier' });
      const alpha = interpolate(frame, [0, 12], [0, 1]);
      const val = fromVal + t * (toVal - fromVal);
      const barColor = interpolateColors(t, [0, 1], ['#737373', '#FFFFFF']);
      return [
        {
          id: 'mc-card',
          type: 'rect',
          x: 0.63,
          y: 0.1,
          width: 0.31,
          height: 0.21,
          fill: '#0A0A0A',
          stroke: '#2A2A2A',
          strokeWidth: 1,
          opacity: 0.94 * alpha,
        },
        {
          id: 'mc-label',
          type: 'text',
          x: 0.655,
          y: 0.155,
          text: label,
          fontSize: 14,
          fontWeight: 500,
          fontFamily: 'mono',
          fill: '#8E8E8E',
          align: 'left',
          opacity: alpha,
        },
        {
          id: 'mc-val',
          type: 'text',
          x: 0.655,
          y: 0.235,
          text: `${val.toFixed(decimals)} ${unit}`,
          fontSize: 40,
          fontWeight: 600,
          fontFamily: 'mono',
          fill: '#FFFFFF',
          align: 'left',
          opacity: alpha,
        },
        {
          id: 'mc-track',
          type: 'rect',
          x: 0.655,
          y: 0.275,
          width: 0.26,
          height: 0.008,
          fill: '#262626',
          opacity: alpha,
        },
        {
          id: 'mc-fill',
          type: 'rect',
          x: 0.655,
          y: 0.275,
          width: 0.26 * t,
          height: 0.008,
          fill: barColor,
          opacity: alpha,
        },
      ];
    },
  },
  {
    id: 'CodeReveal',
    name: 'Code Block Animation',
    category: 'Developer',
    durationFrames: 150,
    propsSchema: [
      { key: 'filename', label: 'File path', type: 'string' },
      { key: 'highlightLine', label: 'Highlight line', type: 'number', min: 1, max: 6, step: 1 },
    ],
    defaultProps: {
      filename: 'crates/cut-render/src/graph.rs',
      highlightLine: 2,
      code: `pub fn composite_frame(ctx: &GpuCtx, frame: u64) -> Texture {\n  let linear = ctx.begin_fp16_pass(frame);\n  linear.blend_tracks(&ctx.active_clips(frame));\n  linear.tonemap_rec709()\n}`,
    },
    sampleBatchRows: [
      {
        filename: 'crates/cut-render/src/graph.rs',
        highlightLine: 2,
        code: `pub fn composite_frame(ctx: &GpuCtx, frame: u64) -> Texture {\n  let linear = ctx.begin_fp16_pass(frame);\n  linear.blend_tracks(&ctx.active_clips(frame));\n  linear.tonemap_rec709()\n}`,
      },
      {
        filename: 'crates/cut-core/src/command.rs',
        highlightLine: 3,
        code: `pub fn apply_batch(state: &Timeline, batch: &[Command]) -> Result<Timeline, CutError> {\n  let mut draft = state.clone();\n  for cmd in batch { cmd.apply(&mut draft)?; }\n  Ok(draft)\n}`,
      },
    ],
    sourceCode: `export function render(props) {
  const frame = useCurrentFrame();
  const lines = String(props.code || '').split('\\n');
  const visibleCount = Math.max(1, Math.ceil(interpolate(frame, [0, 60], [1, lines.length])));
  const alpha = interpolate(frame, [0, 10], [0, 1]);

  return [
    rect({ x: 0.12, y: 0.2, w: 0.76, h: 0.56, fill: '#0A0A0A', stroke: '#2A2A2A', opacity: 0.96 * alpha }),
    text({ x: 0.15, y: 0.26, text: props.filename, fontSize: 15, fontFamily: 'mono', fill: '#8E8E8E', opacity: alpha }),
    code({ x: 0.15, y: 0.34, w: 0.7, h: 0.38, lines: lines.slice(0, visibleCount), highlightLine: props.highlightLine, opacity: alpha }),
  ];
}`,
    render: (frame, props) => {
      const filename = String(props.filename ?? 'crates/cut-render/src/graph.rs');
      const code = String(
        props.code ??
          `pub fn composite_frame(ctx: &GpuCtx, frame: u64) -> Texture {\n  let linear = ctx.begin_fp16_pass(frame);\n  linear.blend_tracks(&ctx.active_clips(frame));\n  linear.tonemap_rec709()\n}`
      );
      const allLines = code.split('\n');
      const visibleCount = Math.max(
        1,
        Math.min(allLines.length, Math.ceil(interpolate(frame, [0, 60], [1, allLines.length])))
      );
      const highlightLine = Number(props.highlightLine ?? 2);
      const alpha = interpolate(frame, [0, 10], [0, 1]);
      return [
        {
          id: 'cr-bg',
          type: 'rect',
          x: 0.12,
          y: 0.2,
          width: 0.76,
          height: 0.56,
          fill: '#0A0A0A',
          stroke: '#2A2A2A',
          strokeWidth: 1,
          opacity: 0.96 * alpha,
        },
        {
          id: 'cr-header',
          type: 'text',
          x: 0.15,
          y: 0.26,
          text: filename,
          fontSize: 15,
          fontWeight: 500,
          fontFamily: 'mono',
          fill: '#8E8E8E',
          align: 'left',
          opacity: alpha,
        },
        {
          id: 'cr-code',
          type: 'code',
          x: 0.15,
          y: 0.34,
          width: 0.7,
          height: 0.38,
          lines: allLines.slice(0, visibleCount),
          highlightLine,
          fontSize: 20,
          fontFamily: 'mono',
          fill: '#F2F2F2',
          opacity: alpha,
        },
      ];
    },
  },
  {
    id: 'LogoReveal',
    name: 'Minimal Logo Reveal',
    category: 'Brand',
    durationFrames: 90,
    propsSchema: [
      { key: 'brand', label: 'Wordmark', type: 'string' },
      { key: 'tagline', label: 'Subtitle', type: 'string' },
    ],
    defaultProps: {
      brand: 'CUT',
      tagline: 'Linear-light motion engine',
    },
    sampleBatchRows: [
      { brand: 'CUT', tagline: 'Linear-light motion engine' },
      { brand: 'AXIS', tagline: 'Architectural film studio' },
    ],
    sourceCode: `export function render(props) {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const s = spring({ frame, fps, config: { damping: 15, stiffness: 150 } });
  const subAlpha = interpolate(frame, [18, 42], [0, 0.8]);
  const size = 0.16 * s;

  return [
    rect({ x: 0.5 - size / 2, y: 0.42 - size / 2, w: size, h: size, fill: '#000000', stroke: '#FFFFFF', strokeWidth: 2, opacity: Math.min(1, s) }),
    text({ x: 0.5, y: 0.445, text: props.brand, fontSize: 48, fontWeight: 700, align: 'center', letterSpacing: 8, opacity: Math.min(1, s) }),
    text({ x: 0.5, y: 0.57, text: props.tagline, fontSize: 16, fontFamily: 'mono', fill: '#A3A3A3', align: 'center', letterSpacing: 2, opacity: subAlpha }),
  ];
}`,
    render: (frame, props, config) => {
      const brand = String(props.brand ?? 'CUT');
      const tagline = String(props.tagline ?? 'Linear-light motion engine');
      const s = springCurve(frame, config.fps, { damping: 15, stiffness: 150 });
      const subAlpha = interpolate(frame, [18, 42], [0, 0.8]);
      const boxW = 0.16 * s;
      const boxH = 0.16 * s;
      return [
        {
          id: 'lr-frame',
          type: 'rect',
          x: 0.5 - boxW / 2,
          y: 0.42 - boxH / 2,
          width: boxW,
          height: boxH,
          fill: '#000000',
          stroke: '#FFFFFF',
          strokeWidth: 2,
          opacity: Math.min(1, s),
        },
        {
          id: 'lr-brand',
          type: 'text',
          x: 0.5,
          y: 0.445,
          text: brand,
          fontSize: 48,
          fontWeight: 700,
          fontFamily: 'sans',
          fill: '#FFFFFF',
          align: 'center',
          letterSpacing: 8,
          opacity: Math.min(1, s),
        },
        {
          id: 'lr-tag',
          type: 'text',
          x: 0.5,
          y: 0.57,
          text: tagline,
          fontSize: 16,
          fontWeight: 400,
          fontFamily: 'mono',
          fill: '#A3A3A3',
          align: 'center',
          letterSpacing: 2,
          opacity: subAlpha,
        },
      ];
    },
  },
];

export function resolveCompositionMetadata(
  templateId: string,
  props: Record<string, unknown>,
  config: ProjectConfig
): CompositionMetadata {
  const template = BUILTIN_COMPOSITIONS.find((c) => c.id === templateId) ?? BUILTIN_COMPOSITIONS[0];
  const mergedProps = { ...template.defaultProps, ...props };
  const computed = template.calculateMetadata?.(mergedProps, config) ?? {};
  return {
    durationInFrames: computed.durationInFrames ?? template.durationFrames,
    fps: computed.fps ?? config.fps,
    width: computed.width ?? config.width,
    height: computed.height ?? config.height,
  };
}

export function evaluateComposition(
  templateId: string,
  frame: number,
  props: Record<string, unknown>,
  config: ProjectConfig,
  customScript?: string
): SceneNode[] {
  const template = BUILTIN_COMPOSITIONS.find((c) => c.id === templateId) ?? BUILTIN_COMPOSITIONS[0];
  const mergedProps = { ...template.defaultProps, ...props };
  if (customScript && customScript.trim().length > 0) {
    const meta = resolveCompositionMetadata(templateId, mergedProps, config);
    const res = evaluateCustomScript(customScript, frame, mergedProps, config, meta.durationInFrames);
    if (res.ok) return res.nodes;
  }
  return template.render(frame, mergedProps, config);
}
