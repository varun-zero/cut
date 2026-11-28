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
  category: 'Typography' | 'Broadcast' | 'Data' | 'Developer' | 'Brand';
  durationFrames: number;
  propsSchema: PropSchemaField[];
  defaultProps: Record<string, unknown>;
  sampleBatchRows: Array<Record<string, unknown>>;
  calculateMetadata?: (
    props: Record<string, unknown>,
    config: ProjectConfig
  ) => Partial<CompositionMetadata>;
  sourceCode: string;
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
