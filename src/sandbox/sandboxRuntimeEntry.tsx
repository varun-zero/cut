import React, {
  Component,
  createContext,
  useContext,
  useMemo,
  type CSSProperties,
  type ErrorInfo,
  type ReactNode,
} from 'react';
import { flushSync } from 'react-dom';
import { createRoot, type Root } from 'react-dom/client';
import * as LucideIcons from 'lucide-react';
import * as MotionReact from 'motion/react';
import {
  SANDBOX_CHANNEL,
  type SandboxHostToFrameMessage,
  type SandboxVideoConfig,
} from './protocol';
import {
  AnimationUtils,
  Easing,
  evolvePath,
  fbm2D,
  fbm3D,
  fitText,
  fitTextOnNLines,
  getBoundingBox,
  getLength,
  getPointAtLength,
  getTangentAtLength,
  interpolate,
  interpolateColors,
  interpolatePath,
  linearTiming,
  makeCircle,
  makeEllipse,
  makeHeart,
  makePie,
  makePolygon,
  makeRect,
  makeStar,
  makeTriangle,
  measureSpring,
  measureText,
  noise2D,
  noise3D,
  noise4D,
  resetPath,
  reversePath,
  scalePath,
  seededRandom,
  spring,
  springTiming,
  translatePath,
  type ShapeResult,
  type TransitionTiming,
} from './remotionEcosystem';

declare global {
  interface Window {
    __CUT_SANDBOX_SESSION__?: string;
  }
}

// ---------------------------------------------------------------------------
// Deterministic Remotion + CUT Browser Context
// ---------------------------------------------------------------------------
interface FrameContextValue {
  frame: number;
  config: SandboxVideoConfig;
  props: Record<string, unknown>;
}

const FrameContext = createContext<FrameContextValue>({
  frame: 0,
  config: { width: 1920, height: 1080, fps: 30, durationInFrames: 150 },
  props: {},
});

function useCurrentFrame(): number {
  return useContext(FrameContext).frame;
}

function useVideoConfig(): SandboxVideoConfig & { id: string } {
  const cfg = useContext(FrameContext).config;
  return { id: 'BrowserSandbox', ...cfg };
}

function getInputProps<T = Record<string, unknown>>(): T {
  return useContext(FrameContext).props as T;
}

function useCurrentScale(): number {
  return 1;
}

function getRemotionEnvironment() {
  return {
    isRendering: false,
    isStudio: true,
    isPlayer: true,
    isReadOnlyStudio: false,
    isCutBrowserSandbox: true,
  };
}

function staticFile(path: string): string {
  const clean = String(path || '').replace(/^\/+/, '');
  return `/static/${clean}`;
}

let delayHandleSeq = 1;
function delayRender(_label?: string): number {
  return delayHandleSeq++;
}
function continueRender(_handle: number): void {
  // Instant resolution inside frame-locked sandbox
}
function cancelRender(_err: unknown): void {
  // No-op in live interactive preview
}
function useDelayRender() {
  return { delayRender, continueRender, cancelRender };
}

function clsx(...args: unknown[]): string {
  const out: string[] = [];
  for (const a of args) {
    if (!a) continue;
    if (typeof a === 'string' || typeof a === 'number') out.push(String(a));
    else if (Array.isArray(a)) {
      const inner = clsx(...a);
      if (inner) out.push(inner);
    } else if (typeof a === 'object') {
      for (const [k, v] of Object.entries(a as Record<string, unknown>)) {
        if (v) out.push(k);
      }
    }
  }
  return out.join(' ');
}

// ---------------------------------------------------------------------------
// Core Remotion Structural Components
// ---------------------------------------------------------------------------
const AbsoluteFill: React.FC<
  React.HTMLAttributes<HTMLDivElement> & { children?: ReactNode }
> = ({ style, className, children, ...rest }) => (
  <div
    {...rest}
    className={className}
    style={{
      position: 'absolute',
      inset: 0,
      width: '100%',
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      ...style,
    }}
  >
    {children}
  </div>
);

const Sequence: React.FC<{
  from?: number;
  durationInFrames?: number;
  layout?: 'absolute-fill' | 'none';
  style?: CSSProperties;
  className?: string;
  name?: string;
  children?: ReactNode;
}> = ({ from = 0, durationInFrames = Infinity, layout = 'absolute-fill', style, className, children }) => {
  const ctx = useContext(FrameContext);
  const localFrame = ctx.frame - from;
  if (localFrame < 0 || localFrame >= durationInFrames) return null;
  const nextVal = useMemo(
    () => ({
      ...ctx,
      frame: localFrame,
      config: {
        ...ctx.config,
        durationInFrames: Number.isFinite(durationInFrames)
          ? durationInFrames
          : ctx.config.durationInFrames,
      },
    }),
    [ctx, localFrame, durationInFrames]
  );
  const inner = <FrameContext.Provider value={nextVal}>{children}</FrameContext.Provider>;
  if (layout === 'none') return inner;
  return (
    <AbsoluteFill className={className} style={style}>
      {inner}
    </AbsoluteFill>
  );
};

const Loop: React.FC<{
  durationInFrames: number;
  times?: number;
  layout?: 'absolute-fill' | 'none';
  children?: ReactNode;
}> = ({ durationInFrames, times = Infinity, layout = 'absolute-fill', children }) => {
  const ctx = useContext(FrameContext);
  const dur = Math.max(1, durationInFrames);
  if (ctx.frame < 0 || ctx.frame >= dur * times) return null;
  const looped = ((ctx.frame % dur) + dur) % dur;
  const inner = (
    <FrameContext.Provider value={{ ...ctx, frame: looped }}>{children}</FrameContext.Provider>
  );
  return layout === 'none' ? inner : <AbsoluteFill>{inner}</AbsoluteFill>;
};

const Freeze: React.FC<{ frame: number; children?: ReactNode }> = ({ frame, children }) => {
  const ctx = useContext(FrameContext);
  return (
    <FrameContext.Provider value={{ ...ctx, frame }}>{children}</FrameContext.Provider>
  );
};

const SeriesSequence: React.FC<{
  durationInFrames: number;
  offset?: number;
  layout?: 'absolute-fill' | 'none';
  children?: ReactNode;
}> = ({ children }) => <>{children}</>;

const Series: React.FC<{ children?: ReactNode }> & { Sequence: typeof SeriesSequence } = ({
  children,
}) => {
  const items = React.Children.toArray(children);
  let cursor = 0;
  return (
    <>
      {items.map((child, idx) => {
        if (
          !React.isValidElement<{
            durationInFrames?: number;
            offset?: number;
            layout?: 'absolute-fill' | 'none';
            children?: ReactNode;
          }>(child)
        ) {
          return null;
        }
        const dur = child.props.durationInFrames ?? 60;
        const from = cursor + (child.props.offset ?? 0);
        cursor = from + dur;
        return (
          <Sequence key={idx} from={from} durationInFrames={dur} layout={child.props.layout}>
            {child.props.children}
          </Sequence>
        );
      })}
    </>
  );
};
Series.Sequence = SeriesSequence;

const Img: React.FC<React.ImgHTMLAttributes<HTMLImageElement>> = (props) => <img {...props} />;
const Video: React.FC<React.VideoHTMLAttributes<HTMLVideoElement>> = (props) => <video {...props} />;
const OffthreadVideo = Video;
const Audio: React.FC<Record<string, unknown>> = () => null;
const Composition: React.FC<{ component?: React.ComponentType<Record<string, unknown>>; defaultProps?: Record<string, unknown> }> = ({
  component: Comp,
  defaultProps,
}) => (Comp ? <Comp {...(defaultProps ?? {})} /> : null);
const Still = Composition;
const Folder: React.FC<{ children?: ReactNode }> = ({ children }) => <>{children}</>;

// ---------------------------------------------------------------------------
// @remotion/transitions — TransitionSeries + Presentations (incl. 3D Cube & Iris)
// ---------------------------------------------------------------------------
export interface TransitionPresentationProps<TProps = Record<string, unknown>> {
  children: ReactNode;
  presentationDirection: 'entering' | 'exiting';
  presentationProgress: number;
  passedProps: TProps;
}

export interface TransitionPresentation<TProps = Record<string, unknown>> {
  component: React.ComponentType<TransitionPresentationProps<TProps>>;
  props: TProps;
}

type Direction4 = 'from-left' | 'from-right' | 'from-top' | 'from-bottom';

function fade(): TransitionPresentation<Record<string, never>> {
  const FadeComp: React.FC<TransitionPresentationProps<Record<string, never>>> = ({
    children,
    presentationDirection,
    presentationProgress,
  }) => {
    const opacity =
      presentationDirection === 'entering' ? presentationProgress : 1 - presentationProgress;
    return <AbsoluteFill style={{ opacity }}>{children}</AbsoluteFill>;
  };
  return { component: FadeComp, props: {} };
}

function slide(opts?: { direction?: Direction4 }): TransitionPresentation<{ direction: Direction4 }> {
  const direction = opts?.direction ?? 'from-left';
  const SlideComp: React.FC<TransitionPresentationProps<{ direction: Direction4 }>> = ({
    children,
    presentationDirection,
    presentationProgress,
    passedProps,
  }) => {
    const p = presentationProgress;
    const entering = presentationDirection === 'entering';
    let tx = 0;
    let ty = 0;
    if (passedProps.direction === 'from-right') tx = entering ? (1 - p) * 100 : -p * 100;
    else if (passedProps.direction === 'from-left') tx = entering ? -(1 - p) * 100 : p * 100;
    else if (passedProps.direction === 'from-bottom') ty = entering ? (1 - p) * 100 : -p * 100;
    else ty = entering ? -(1 - p) * 100 : p * 100;
    return (
      <AbsoluteFill style={{ transform: `translate3d(${tx}%, ${ty}%, 0)` }}>
        {children}
      </AbsoluteFill>
    );
  };
  return { component: SlideComp, props: { direction } };
}

function wipe(opts?: { direction?: Direction4 }): TransitionPresentation<{ direction: Direction4 }> {
  const direction = opts?.direction ?? 'from-left';
  const WipeComp: React.FC<TransitionPresentationProps<{ direction: Direction4 }>> = ({
    children,
    presentationDirection,
    presentationProgress,
    passedProps,
  }) => {
    if (presentationDirection === 'exiting') return <AbsoluteFill>{children}</AbsoluteFill>;
    const pct = Math.max(0, Math.min(100, (1 - presentationProgress) * 100));
    let clipPath = `inset(0 ${pct}% 0 0)`;
    if (passedProps.direction === 'from-right') clipPath = `inset(0 0 0 ${pct}%)`;
    else if (passedProps.direction === 'from-top') clipPath = `inset(0 0 ${pct}% 0)`;
    else if (passedProps.direction === 'from-bottom') clipPath = `inset(${pct}% 0 0 0)`;
    return <AbsoluteFill style={{ clipPath }}>{children}</AbsoluteFill>;
  };
  return { component: WipeComp, props: { direction } };
}

function flip(opts?: {
  direction?: Direction4;
  perspective?: number;
}): TransitionPresentation<{ direction: Direction4; perspective: number }> {
  const direction = opts?.direction ?? 'from-left';
  const perspective = opts?.perspective ?? 1200;
  const FlipComp: React.FC<
    TransitionPresentationProps<{ direction: Direction4; perspective: number }>
  > = ({ children, presentationDirection, presentationProgress, passedProps }) => {
    const entering = presentationDirection === 'entering';
    const isVert = passedProps.direction === 'from-top' || passedProps.direction === 'from-bottom';
    const sign = passedProps.direction === 'from-right' || passedProps.direction === 'from-bottom' ? -1 : 1;
    const deg = entering ? sign * (1 - presentationProgress) * 180 : -sign * presentationProgress * 180;
    const axis = isVert ? 'rotateX' : 'rotateY';
    const visible = entering ? presentationProgress >= 0.5 : presentationProgress < 0.5;
    return (
      <AbsoluteFill
        style={{
          perspective: `${passedProps.perspective}px`,
          backfaceVisibility: 'hidden',
          opacity: visible ? 1 : 0,
          transform: `perspective(${passedProps.perspective}px) ${axis}(${deg.toFixed(2)}deg)`,
        }}
      >
        {children}
      </AbsoluteFill>
    );
  };
  return { component: FlipComp, props: { direction, perspective } };
}

function clockWipe(opts?: {
  width?: number;
  height?: number;
}): TransitionPresentation<{ width: number; height: number }> {
  const width = opts?.width ?? 1920;
  const height = opts?.height ?? 1080;
  const ClockComp: React.FC<TransitionPresentationProps<{ width: number; height: number }>> = ({
    children,
    presentationDirection,
    presentationProgress,
  }) => {
    if (presentationDirection === 'exiting') return <AbsoluteFill>{children}</AbsoluteFill>;
    const p = Math.max(0, Math.min(1, presentationProgress));
    if (p >= 0.999) return <AbsoluteFill>{children}</AbsoluteFill>;
    if (p <= 0.001) return <AbsoluteFill style={{ opacity: 0 }}>{children}</AbsoluteFill>;
    const angle = p * Math.PI * 2;
    const pts: string[] = ['50% 50%', '50% 0%'];
    const steps = Math.max(6, Math.ceil(p * 36));
    for (let i = 1; i <= steps; i++) {
      const a = (angle * i) / steps - Math.PI / 2;
      const x = 50 + Math.cos(a) * 100;
      const y = 50 + Math.sin(a) * 100;
      pts.push(`${x.toFixed(2)}% ${y.toFixed(2)}%`);
    }
    return <AbsoluteFill style={{ clipPath: `polygon(${pts.join(', ')})` }}>{children}</AbsoluteFill>;
  };
  return { component: ClockComp, props: { width, height } };
}

// CUT-exclusive GPU 3D Cube Transition
function cube(opts?: {
  direction?: 'from-left' | 'from-right';
  perspective?: number;
}): TransitionPresentation<{ direction: 'from-left' | 'from-right'; perspective: number }> {
  const direction = opts?.direction ?? 'from-right';
  const perspective = opts?.perspective ?? 1600;
  const CubeComp: React.FC<
    TransitionPresentationProps<{ direction: 'from-left' | 'from-right'; perspective: number }>
  > = ({ children, presentationDirection, presentationProgress, passedProps }) => {
    const p = Math.max(0, Math.min(1, presentationProgress));
    const entering = presentationDirection === 'entering';
    const fromRight = passedProps.direction === 'from-right';
    const deg = entering
      ? (fromRight ? 90 : -90) * (1 - p)
      : (fromRight ? -90 : 90) * p;
    const tx = entering
      ? (fromRight ? 100 : -100) * (1 - p)
      : (fromRight ? -100 : 100) * p;
    const origin = entering
      ? fromRight
        ? 'left center'
        : 'right center'
      : fromRight
        ? 'right center'
        : 'left center';
    const shade = entering ? 0.45 + p * 0.55 : 1 - p * 0.45;
    return (
      <AbsoluteFill
        style={{
          transformOrigin: origin,
          backfaceVisibility: 'hidden',
          filter: `brightness(${shade.toFixed(3)})`,
          transform: `perspective(${passedProps.perspective}px) translateX(${tx.toFixed(2)}%) rotateY(${deg.toFixed(2)}deg)`,
        }}
      >
        {children}
      </AbsoluteFill>
    );
  };
  return { component: CubeComp, props: { direction, perspective } };
}

// CUT-exclusive Circular Iris Wipe
function iris(): TransitionPresentation<Record<string, never>> {
  const IrisComp: React.FC<TransitionPresentationProps<Record<string, never>>> = ({
    children,
    presentationDirection,
    presentationProgress,
  }) => {
    if (presentationDirection === 'exiting') return <AbsoluteFill>{children}</AbsoluteFill>;
    const r = Math.max(0, Math.min(100, presentationProgress * 85));
    return <AbsoluteFill style={{ clipPath: `circle(${r.toFixed(2)}% at 50% 50%)` }}>{children}</AbsoluteFill>;
  };
  return { component: IrisComp, props: {} };
}

function none(): TransitionPresentation<Record<string, never>> {
  const NoneComp: React.FC<TransitionPresentationProps<Record<string, never>>> = ({ children }) => (
    <AbsoluteFill>{children}</AbsoluteFill>
  );
  return { component: NoneComp, props: {} };
}

const TransitionSeriesSequence: React.FC<{
  durationInFrames: number;
  offset?: number;
  children?: ReactNode;
}> = ({ children }) => <>{children}</>;
TransitionSeriesSequence.displayName = 'TransitionSeries.Sequence';

const TransitionSeriesTransition: React.FC<{
  timing: TransitionTiming;
  presentation?: TransitionPresentation<any>;
}> = () => null;
TransitionSeriesTransition.displayName = 'TransitionSeries.Transition';

const TransitionSeriesOverlay: React.FC<{
  durationInFrames: number;
  children?: ReactNode;
}> = ({ children }) => <>{children}</>;
TransitionSeriesOverlay.displayName = 'TransitionSeries.Overlay';

const TransitionSeries: React.FC<{ children?: ReactNode }> & {
  Sequence: typeof TransitionSeriesSequence;
  Transition: typeof TransitionSeriesTransition;
  Overlay: typeof TransitionSeriesOverlay;
} = ({ children }) => {
  const { fps } = useVideoConfig();
  const globalFrame = useCurrentFrame();

  type SeqEntry = {
    from: number;
    durationInFrames: number;
    node: ReactNode;
    enterTrans?: {
      start: number;
      duration: number;
      timing: TransitionTiming;
      presentation: TransitionPresentation<any>;
    };
    exitTrans?: {
      start: number;
      duration: number;
      timing: TransitionTiming;
      presentation: TransitionPresentation<any>;
    };
  };

  const raw = React.Children.toArray(children).filter(React.isValidElement);
  const seqs: SeqEntry[] = [];
  const overlays: Array<{ from: number; duration: number; node: ReactNode }> = [];
  let cursor = 0;

  for (let i = 0; i < raw.length; i++) {
    const el = raw[i] as React.ReactElement<any>;
    if (el.type === TransitionSeriesSequence) {
      const dur = Math.max(1, el.props.durationInFrames ?? 60);
      const from = cursor + (el.props.offset ?? 0);
      seqs.push({ from, durationInFrames: dur, node: el.props.children });
      cursor = from + dur;
    } else if (el.type === TransitionSeriesTransition) {
      const timing: TransitionTiming = el.props.timing ?? linearTiming({ durationInFrames: 15 });
      const presentation: TransitionPresentation<any> = el.props.presentation ?? fade();
      const dur = Math.max(1, timing.getDurationInFrames({ fps }));
      const transStart = cursor - dur;
      cursor = transStart;
      const prev = seqs[seqs.length - 1];
      if (prev) {
        prev.exitTrans = { start: transStart, duration: dur, timing, presentation };
      }
      // Attach enterTrans to next sequence
      for (let j = i + 1; j < raw.length; j++) {
        const nextEl = raw[j] as React.ReactElement<any>;
        if (nextEl.type === TransitionSeriesSequence) {
          // Will be attached right after it's pushed via temp marker
          (nextEl as unknown as { __pendingEnter?: SeqEntry['enterTrans'] }).__pendingEnter = {
            start: transStart,
            duration: dur,
            timing,
            presentation,
          };
          break;
        }
      }
    } else if (el.type === TransitionSeriesOverlay) {
      const dur = Math.max(1, el.props.durationInFrames ?? 20);
      overlays.push({ from: Math.max(0, cursor - Math.floor(dur / 2)), duration: dur, node: el.props.children });
    }
  }

  // Link pending enter transitions
  let seqIdx = 0;
  for (let i = 0; i < raw.length; i++) {
    const el = raw[i] as React.ReactElement<any> & { __pendingEnter?: SeqEntry['enterTrans'] };
    if (el.type === TransitionSeriesSequence) {
      if (el.__pendingEnter && seqs[seqIdx]) {
        seqs[seqIdx].enterTrans = el.__pendingEnter;
      }
      seqIdx++;
    }
  }

  return (
    <AbsoluteFill>
      {seqs.map((s, idx) => {
        if (globalFrame < s.from || globalFrame >= s.from + s.durationInFrames) return null;
        let content: ReactNode = (
          <Sequence from={s.from} durationInFrames={s.durationInFrames}>
            {s.node}
          </Sequence>
        );
        if (s.enterTrans && globalFrame >= s.enterTrans.start && globalFrame < s.enterTrans.start + s.enterTrans.duration) {
          const progress = s.enterTrans.timing.getProgress({
            frame: globalFrame - s.enterTrans.start,
            fps,
          });
          const Comp = s.enterTrans.presentation.component;
          content = (
            <Comp
              presentationDirection="entering"
              presentationProgress={progress}
              passedProps={s.enterTrans.presentation.props}
            >
              {content}
            </Comp>
          );
        }
        if (s.exitTrans && globalFrame >= s.exitTrans.start && globalFrame < s.exitTrans.start + s.exitTrans.duration) {
          const progress = s.exitTrans.timing.getProgress({
            frame: globalFrame - s.exitTrans.start,
            fps,
          });
          const Comp = s.exitTrans.presentation.component;
          content = (
            <Comp
              presentationDirection="exiting"
              presentationProgress={progress}
              passedProps={s.exitTrans.presentation.props}
            >
              {content}
            </Comp>
          );
        }
        return <React.Fragment key={idx}>{content}</React.Fragment>;
      })}
      {overlays.map((ov, idx) => (
        <Sequence key={`ov_${idx}`} from={ov.from} durationInFrames={ov.duration}>
          {ov.node}
        </Sequence>
      ))}
    </AbsoluteFill>
  );
};
TransitionSeries.Sequence = TransitionSeriesSequence;
TransitionSeries.Transition = TransitionSeriesTransition;
TransitionSeries.Overlay = TransitionSeriesOverlay;

// ---------------------------------------------------------------------------
// @remotion/motion-blur — Real Temporal Supersampling (<Trail>, <CameraMotionBlur>)
// ---------------------------------------------------------------------------
const Trail: React.FC<{
  layers?: number;
  lagInFrames?: number;
  trailOpacity?: number;
  children?: ReactNode;
}> = ({ layers = 5, lagInFrames = 1, trailOpacity = 0.5, children }) => {
  const ctx = useContext(FrameContext);
  const count = Math.max(1, Math.min(16, Math.round(layers)));
  return (
    <AbsoluteFill>
      {Array.from({ length: count }, (_, idx) => {
        const rev = count - 1 - idx;
        const sampleFrame = Math.max(0, ctx.frame - rev * lagInFrames);
        const opacity = rev === 0 ? 1 : trailOpacity * (1 - rev / count);
        return (
          <AbsoluteFill key={rev} style={{ opacity }}>
            <FrameContext.Provider value={{ ...ctx, frame: sampleFrame }}>
              {children}
            </FrameContext.Provider>
          </AbsoluteFill>
        );
      })}
    </AbsoluteFill>
  );
};

const CameraMotionBlur: React.FC<{
  shutterAngle?: number;
  samples?: number;
  children?: ReactNode;
}> = ({ shutterAngle = 180, samples = 5, children }) => {
  const ctx = useContext(FrameContext);
  const count = Math.max(1, Math.min(12, Math.round(samples)));
  const shutterFrac = Math.max(0, Math.min(360, shutterAngle)) / 360;
  return (
    <AbsoluteFill>
      {Array.from({ length: count }, (_, idx) => {
        const offset = count <= 1 ? 0 : (idx / (count - 1) - 0.5) * shutterFrac;
        const sampleFrame = Math.max(0, ctx.frame + offset);
        // Exact Porter-Duff uniform blend weight: 1 / (idx + 1) yields exact equal 1/N average!
        const weight = 1 / (idx + 1);
        return (
          <AbsoluteFill key={idx} style={{ opacity: weight }}>
            <FrameContext.Provider value={{ ...ctx, frame: sampleFrame }}>
              {children}
            </FrameContext.Provider>
          </AbsoluteFill>
        );
      })}
    </AbsoluteFill>
  );
};

// ---------------------------------------------------------------------------
// @remotion/shapes — React SVG Shape Components
// ---------------------------------------------------------------------------
type CommonShapeProps = Omit<React.SVGProps<SVGSVGElement>, 'width' | 'height'> & {
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  strokeDasharray?: string | number;
  strokeDashoffset?: string | number;
  strokeLinecap?: 'butt' | 'round' | 'square';
  strokeLinejoin?: 'miter' | 'round' | 'bevel';
};

function renderShapeSvg(res: ShapeResult, props: CommonShapeProps) {
  const {
    fill = 'currentColor',
    stroke,
    strokeWidth,
    strokeDasharray,
    strokeDashoffset,
    strokeLinecap,
    strokeLinejoin,
    style,
    ...svgRest
  } = props;
  const pad = strokeWidth ? Math.ceil(strokeWidth) : 0;
  return (
    <svg
      width={res.width + pad * 2}
      height={res.height + pad * 2}
      viewBox={`${-pad} ${-pad} ${res.width + pad * 2} ${res.height + pad * 2}`}
      style={{ overflow: 'visible', transformOrigin: res.transformOrigin, ...style }}
      {...svgRest}
    >
      <path
        d={res.path}
        fill={fill}
        stroke={stroke}
        strokeWidth={strokeWidth}
        strokeDasharray={strokeDasharray}
        strokeDashoffset={strokeDashoffset}
        strokeLinecap={strokeLinecap}
        strokeLinejoin={strokeLinejoin}
      />
    </svg>
  );
}

const Rect: React.FC<CommonShapeProps & { width: number; height: number; cornerRadius?: number }> = ({
  width,
  height,
  cornerRadius,
  ...rest
}) => renderShapeSvg(makeRect({ width, height, cornerRadius }), rest);

const Circle: React.FC<CommonShapeProps & { radius: number }> = ({ radius, ...rest }) =>
  renderShapeSvg(makeCircle({ radius }), rest);

const Ellipse: React.FC<CommonShapeProps & { rx: number; ry: number }> = ({ rx, ry, ...rest }) =>
  renderShapeSvg(makeEllipse({ rx, ry }), rest);

const Polygon: React.FC<CommonShapeProps & { points: number; radius: number; cornerRadius?: number }> = ({
  points,
  radius,
  cornerRadius,
  ...rest
}) => renderShapeSvg(makePolygon({ points, radius, cornerRadius }), rest);

const Star: React.FC<CommonShapeProps & { points: number; innerRadius: number; outerRadius: number }> = ({
  points,
  innerRadius,
  outerRadius,
  ...rest
}) => renderShapeSvg(makeStar({ points, innerRadius, outerRadius }), rest);

const Triangle: React.FC<
  CommonShapeProps & { length: number; direction?: 'up' | 'down' | 'left' | 'right' }
> = ({ length, direction, ...rest }) => renderShapeSvg(makeTriangle({ length, direction }), rest);

const Pie: React.FC<
  CommonShapeProps & { radius: number; progress: number; rotationOffset?: number }
> = ({ radius, progress, rotationOffset, ...rest }) =>
  renderShapeSvg(makePie({ radius, progress, rotationOffset }), rest);

const Heart: React.FC<CommonShapeProps & { height: number }> = ({ height, ...rest }) =>
  renderShapeSvg(makeHeart({ height }), rest);

// ---------------------------------------------------------------------------
// CUT Cinema Superpowers (cut/fx)
// ---------------------------------------------------------------------------
const CameraRig: React.FC<{
  x?: number;
  y?: number;
  zoom?: number;
  rotation?: number;
  shake?: number;
  shakeFrequency?: number;
  seed?: string;
  origin?: string;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}> = ({
  x = 0,
  y = 0,
  zoom = 1,
  rotation = 0,
  shake = 0,
  shakeFrequency = 1,
  seed = 'camera',
  origin = 'center center',
  className,
  style,
  children,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const t = (frame / Math.max(1, fps)) * shakeFrequency;
  // Upgraded with organic Simplex noise handheld shake
  const sx = shake > 0 ? noise2D(`${seed}:x`, t * 2.4, 0.3) * shake * 26 : 0;
  const sy = shake > 0 ? noise2D(`${seed}:y`, t * 2.1, 4.7) * shake * 22 : 0;
  const sr = shake > 0 ? noise2D(`${seed}:r`, t * 1.7, 9.1) * shake * 1.8 : 0;

  return (
    <AbsoluteFill
      className={className}
      style={{
        transformOrigin: origin,
        transform: `translate3d(${(x + sx).toFixed(2)}px, ${(y + sy).toFixed(2)}px, 0) scale(${zoom.toFixed(4)}) rotate(${(rotation + sr).toFixed(3)}deg)`,
        ...style,
      }}
    >
      {children}
    </AbsoluteFill>
  );
};

const KineticText: React.FC<{
  text?: string;
  by?: 'word' | 'char';
  preset?: 'slideUp' | 'fade' | 'scale' | 'typewriter' | 'wave';
  stagger?: number;
  delay?: number;
  gradient?: string;
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}> = ({
  text,
  by = 'word',
  preset = 'slideUp',
  stagger,
  delay = 0,
  gradient,
  className,
  style,
  children,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const raw = text ?? (typeof children === 'string' ? children : '');
  const units = by === 'char' ? raw.split('') : raw.split(/\s+/).filter(Boolean);
  const step = stagger ?? (by === 'char' ? 1.5 : 3);

  return (
    <div
      className={className}
      style={{
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'baseline',
        gap: by === 'char' ? 0 : '0.28em',
        ...style,
      }}
    >
      {units.map((u, idx) => {
        const startF = delay + idx * step;
        const p =
          preset === 'typewriter'
            ? frame >= startF
              ? 1
              : 0
            : spring({ frame: frame - startF, fps, config: { damping: 14, stiffness: 180, mass: 0.8 } });
        let transform = '';
        if (preset === 'slideUp') transform = `translateY(${((1 - p) * 34).toFixed(2)}px)`;
        else if (preset === 'scale') transform = `scale(${(0.6 + p * 0.4).toFixed(4)})`;
        else if (preset === 'wave') {
          const wy = Math.sin((frame - startF) * 0.16) * 8 * p + (1 - p) * 28;
          transform = `translateY(${wy.toFixed(2)}px)`;
        }
        return (
          <span
            key={idx}
            style={{
              display: 'inline-block',
              opacity: Math.max(0, Math.min(1, p)),
              transform: transform || undefined,
              ...(gradient
                ? {
                    backgroundImage: gradient,
                    backgroundClip: 'text',
                    WebkitBackgroundClip: 'text',
                    color: 'transparent',
                  }
                : {}),
            }}
          >
            {u === ' ' ? '\u00a0' : u}
          </span>
        );
      })}
    </div>
  );
};

const GlowOrb: React.FC<{
  color?: string;
  size?: number;
  x?: string | number;
  y?: string | number;
  opacity?: number;
  pulseSpeed?: number;
  className?: string;
  style?: CSSProperties;
}> = ({
  color = '#38bdf8',
  size = 520,
  x = '50%',
  y = '50%',
  opacity = 0.42,
  pulseSpeed = 0,
  className,
  style,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const t = frame / Math.max(1, fps);
  const pulse = pulseSpeed > 0 ? 0.88 + 0.12 * Math.sin(t * pulseSpeed * Math.PI * 2) : 1;
  return (
    <div
      className={className}
      style={{
        position: 'absolute',
        left: x,
        top: y,
        width: size,
        height: size,
        borderRadius: '9999px',
        pointerEvents: 'none',
        mixBlendMode: 'screen',
        opacity,
        transform: `translate(-50%, -50%) scale(${pulse.toFixed(4)})`,
        backgroundImage: `radial-gradient(circle, ${color} 0%, rgba(0,0,0,0) 70%)`,
        ...style,
      }}
    />
  );
};

const GridBackdrop: React.FC<{
  cellSize?: number;
  color?: string;
  opacity?: number;
  className?: string;
}> = ({ cellSize = 64, color = 'rgba(255,255,255,0.08)', opacity = 1, className }) => (
  <div
    className={className}
    style={{
      position: 'absolute',
      inset: 0,
      pointerEvents: 'none',
      opacity,
      backgroundImage: `linear-gradient(to right, ${color} 1px, transparent 1px), linear-gradient(to bottom, ${color} 1px, transparent 1px)`,
      backgroundSize: `${cellSize}px ${cellSize}px`,
    }}
  />
);

const Particles: React.FC<{
  count?: number;
  seed?: string;
  mode?: 'ambient' | 'bokeh' | 'embers' | 'snow' | 'burst';
  colors?: string[];
  minSize?: number;
  maxSize?: number;
  speed?: number;
  glow?: number;
  opacity?: number;
}> = ({
  count = 42,
  seed = 'cut-particles',
  mode = 'ambient',
  colors = ['#38bdf8', '#a855f7', '#ffffff'],
  minSize = 2,
  maxSize = 8,
  speed = 1,
  glow = 0.8,
  opacity = 1,
}) => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const t = (frame / Math.max(1, fps)) * speed;
  const n = Math.min(180, Math.max(0, Math.floor(count)));
  const palette = colors.length > 0 ? colors : ['#38bdf8', '#a855f7', '#ffffff'];

  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', pointerEvents: 'none', opacity }}
    >
      {Array.from({ length: n }, (_, i) => {
        const u0 = seededRandom(`${seed}:0:${i}`);
        const u1 = seededRandom(`${seed}:1:${i}`);
        const u2 = seededRandom(`${seed}:2:${i}`);
        const u3 = seededRandom(`${seed}:3:${i}`);
        const u4 = seededRandom(`${seed}:4:${i}`);
        let r = minSize + (maxSize - minSize) * u4;
        let nx = u0;
        let ny = u1;
        let a = 0.7;

        if (mode === 'embers') {
          ny = (((u1 - t * (0.12 + u2 * 0.24)) % 1) + 1) % 1;
          nx = (((u0 + 0.03 * Math.sin(t * (1.5 + u3 * 2.2) + u4 * 6.28)) % 1) + 1) % 1;
          a = Math.min(1, ny * 3.5) * Math.min(1, (1 - ny) * 3.0) * (0.65 + 0.35 * Math.sin(t * 5 + i));
        } else if (mode === 'snow') {
          ny = (((u1 + t * (0.06 + u2 * 0.14)) % 1) + 1) % 1;
          nx = (((u0 + 0.025 * Math.sin(t * 1.4 + i)) % 1) + 1) % 1;
          a = 0.5 + 0.4 * u4;
        } else if (mode === 'bokeh') {
          r *= 2.6;
          nx = (((u0 + t * (u2 - 0.5) * 0.05) % 1) + 1) % 1;
          ny = (((u1 + t * (u3 - 0.5) * 0.05) % 1) + 1) % 1;
          a = 0.16 + 0.18 * (0.5 + 0.5 * Math.sin(t * 1.2 + i));
        } else if (mode === 'burst') {
          const ang = u0 * Math.PI * 2;
          const dist = (1 - Math.exp(-Math.max(0, t) * 2.1)) * (0.14 + u1 * 0.58);
          nx = 0.5 + Math.cos(ang) * dist;
          ny = 0.5 + Math.sin(ang) * dist + 0.06 * t * t;
          a = Math.max(0, 1 - t * 0.42);
        } else {
          nx = (((u0 + t * (u2 - 0.5) * 0.07) % 1) + 1) % 1;
          ny = (((u1 + t * (u3 - 0.5) * 0.07) % 1) + 1) % 1;
          a = 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(t * 2 + i));
        }

        const col = palette[i % palette.length];
        const cx = nx * width;
        const cy = ny * height;
        return (
          <g key={i}>
            {glow > 0.05 && (
              <circle
                cx={cx}
                cy={cy}
                r={r * (1.8 + glow * 1.8)}
                fill={col}
                opacity={Math.max(0, Math.min(1, a * glow * 0.28))}
              />
            )}
            <circle cx={cx} cy={cy} r={r} fill={col} opacity={Math.max(0, Math.min(1, a))} />
          </g>
        );
      })}
    </svg>
  );
};

const PostProcess: React.FC<{
  bloom?: number;
  vignette?: number;
  grain?: number;
  contrast?: number;
  saturation?: number;
  exposure?: number;
  chromaticAberration?: number;
  scanlines?: number;
  children?: ReactNode;
}> = ({
  bloom = 0,
  vignette = 0,
  grain = 0,
  contrast = 1,
  saturation = 1,
  exposure = 0,
  scanlines = 0,
  children,
}) => {
  const brightness = Math.pow(2, exposure * 0.35);
  const filterParts: string[] = [];
  if (Math.abs(contrast - 1) > 0.01) filterParts.push(`contrast(${contrast})`);
  if (Math.abs(saturation - 1) > 0.01) filterParts.push(`saturate(${saturation})`);
  if (Math.abs(brightness - 1) > 0.01) filterParts.push(`brightness(${brightness.toFixed(3)})`);
  if (bloom > 0.05) filterParts.push(`drop-shadow(0 0 ${Math.round(bloom * 18)}px rgba(125,211,252,0.22))`);

  return (
    <AbsoluteFill style={{ filter: filterParts.length > 0 ? filterParts.join(' ') : undefined }}>
      {children}
      {vignette > 0.01 && (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            pointerEvents: 'none',
            background: `radial-gradient(ellipse at center, transparent 42%, rgba(0,0,0,${Math.min(0.85, vignette * 0.95).toFixed(3)}) 100%)`,
          }}
        />
      )}
      {scanlines > 0.01 && (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            pointerEvents: 'none',
            opacity: Math.min(0.45, scanlines * 0.45),
            backgroundImage:
              'repeating-linear-gradient(to bottom, transparent 0px, transparent 2px, rgba(0,0,0,0.45) 2px, rgba(0,0,0,0.45) 4px)',
          }}
        />
      )}
      {grain > 0.01 && (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            pointerEvents: 'none',
            opacity: Math.min(0.22, grain * 1.4),
            mixBlendMode: 'overlay',
            backgroundImage: 'radial-gradient(rgba(255,255,255,0.45) 0.5px, transparent 0.5px)',
            backgroundSize: '4px 4px',
          }}
        />
      )}
    </AbsoluteFill>
  );
};

// ---------------------------------------------------------------------------
// Complete Remotion v4 Ecosystem + CUT Module Registry
// ---------------------------------------------------------------------------
const RemotionAndCutExports = {
  AbsoluteFill,
  Sequence,
  Series,
  Loop,
  Freeze,
  Img,
  Video,
  OffthreadVideo,
  Audio,
  Composition,
  Still,
  Folder,
  staticFile,
  delayRender,
  continueRender,
  cancelRender,
  useDelayRender,
  useCurrentFrame,
  useVideoConfig,
  useCurrentScale,
  getInputProps,
  getRemotionEnvironment,
  interpolate,
  interpolateColors,
  spring,
  measureSpring,
  Easing,
  random: seededRandom,
  // CUT cinema helpers also available directly
  CameraRig,
  KineticText,
  Particles,
  PostProcess,
  GlowOrb,
  GridBackdrop,
};

const CutFxExports = {
  CameraRig,
  KineticText,
  Particles,
  PostProcess,
  GlowOrb,
  GridBackdrop,
  Trail,
  CameraMotionBlur,
};

const TransitionsExports = {
  TransitionSeries,
  linearTiming,
  springTiming,
  fade,
  slide,
  wipe,
  flip,
  clockWipe,
  cube,
  iris,
  none,
};

const NoiseExports = {
  noise2D,
  noise3D,
  noise4D,
  fbm2D,
  fbm3D,
};

const PathsExports = {
  getLength,
  getPointAtLength,
  getTangentAtLength,
  getBoundingBox,
  evolvePath,
  interpolatePath,
  scalePath,
  translatePath,
  reversePath,
  resetPath,
};

const ShapesExports = {
  makeRect,
  makeCircle,
  makeEllipse,
  makePolygon,
  makeStar,
  makeTriangle,
  makePie,
  makeHeart,
  Rect,
  Circle,
  Ellipse,
  Polygon,
  Star,
  Triangle,
  Pie,
  Heart,
};

const MotionBlurExports = {
  Trail,
  CameraMotionBlur,
};

const LayoutUtilsExports = {
  measureText,
  fitText,
  fitTextOnNLines,
};

const MODULE_REGISTRY: Record<string, unknown> = {
  react: React,
  'react/jsx-runtime': {
    jsx: React.createElement,
    jsxs: React.createElement,
    Fragment: React.Fragment,
  },
  'react-dom': { flushSync },
  'react-dom/client': { createRoot },
  remotion: RemotionAndCutExports,
  cut: RemotionAndCutExports,
  'cut/fx': CutFxExports,
  '@remotion/transitions': TransitionsExports,
  '@remotion/transitions/fade': { fade },
  '@remotion/transitions/slide': { slide },
  '@remotion/transitions/wipe': { wipe },
  '@remotion/transitions/flip': { flip },
  '@remotion/transitions/clock-wipe': { clockWipe },
  '@remotion/transitions/cube': { cube },
  '@remotion/transitions/iris': { iris },
  '@remotion/transitions/none': { none },
  '@remotion/noise': NoiseExports,
  '@remotion/paths': PathsExports,
  '@remotion/shapes': ShapesExports,
  '@remotion/motion-blur': MotionBlurExports,
  '@remotion/animation-utils': AnimationUtils,
  '@remotion/layout-utils': LayoutUtilsExports,
  'lucide-react': LucideIcons,
  'motion/react': MotionReact,
  'framer-motion': MotionReact,
  clsx: Object.assign(clsx, { clsx, default: clsx }),
};

function sandboxRequire(spec: string): unknown {
  if (Object.prototype.hasOwnProperty.call(MODULE_REGISTRY, spec)) {
    return MODULE_REGISTRY[spec];
  }
  if (spec.startsWith('@remotion/google-fonts/')) {
    const raw = spec.slice('@remotion/google-fonts/'.length);
    const family = raw.replace(/([a-z])([A-Z])/g, '$1 $2');
    return {
      fontFamily: family,
      loadFont: () => ({
        fontFamily: family,
        waitUntilDone: () => Promise.resolve({ fontFamily: family }),
      }),
    };
  }
  throw new Error(
    `Module "${spec}" is not available in the browser sandbox. Built-in modules: react, remotion, @remotion/{transitions,noise,paths,shapes,motion-blur,animation-utils,layout-utils,google-fonts/*}, cut/fx, motion/react, lucide-react, clsx.`
  );
}

// ---------------------------------------------------------------------------
// Error Boundary & Stage Scaling Shell
// ---------------------------------------------------------------------------
class SandboxErrorBoundary extends Component<
  { onError: (msg: string) => void; resetKey: number; children?: ReactNode },
  { error: string | null }
> {
  state: { error: string | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error: error?.message || 'Composition render failed' };
  }

  componentDidUpdate(prevProps: { resetKey: number }) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error) {
      this.setState({ error: null });
    }
  }

  componentDidCatch(error: Error, _info: ErrorInfo) {
    this.props.onError(error?.message || 'Composition render failed');
  }

  render() {
    if (this.state.error) {
      return (
        <div
          style={{
            position: 'absolute',
            inset: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 32,
            background: 'rgba(12, 12, 14, 0.92)',
            color: '#f87171',
            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
            fontSize: 22,
          }}
        >
          Runtime error: {this.state.error}
        </div>
      );
    }
    return this.props.children;
  }
}

// ---------------------------------------------------------------------------
// Frame-Synchronized Web Animations API (WAAPI / CSS @keyframes) Scrubber
// ---------------------------------------------------------------------------
function syncWebAnimationsToFrame(frame: number, fps: number): number {
  if (typeof document.getAnimations !== 'function') return 0;
  const timeMs = (frame / Math.max(1, fps)) * 1000;
  const animations = document.getAnimations();
  for (let i = 0; i < animations.length; i++) {
    const anim = animations[i];
    try {
      anim.pause();
      anim.currentTime = timeMs;
    } catch {
      // Ignore read-only/finished animations
    }
  }
  return animations.length;
}

// ---------------------------------------------------------------------------
// Host <-> Sandbox Controller
// ---------------------------------------------------------------------------
const sessionId = window.__CUT_SANDBOX_SESSION__ || '';
const stageEl = document.getElementById('cut-stage') as HTMLDivElement | null;
const twStyleEl = document.getElementById('cut-tailwind-css') as HTMLStyleElement | null;
const customStyleEl = document.getElementById('cut-custom-css') as HTMLStyleElement | null;

let reactRoot: Root | null = null;
let activeComponent: React.ComponentType<Record<string, unknown>> | null = null;
let activeComponentName = 'Composition';
let activeTransparent = false;
let mountCounter = 0;

function postToHost(payload: Record<string, unknown>) {
  window.parent.postMessage(
    {
      channel: SANDBOX_CHANNEL,
      sessionId,
      ...payload,
    },
    '*'
  );
}

function updateStageScale(config: SandboxVideoConfig) {
  if (!stageEl) return;
  const vw = Math.max(1, window.innerWidth);
  const vh = Math.max(1, window.innerHeight);
  const scale = Math.min(vw / Math.max(1, config.width), vh / Math.max(1, config.height));
  stageEl.style.width = `${config.width}px`;
  stageEl.style.height = `${config.height}px`;
  stageEl.style.transform = `translate(-50%, -50%) scale(${scale})`;
}

let lastConfig: SandboxVideoConfig = { width: 1920, height: 1080, fps: 30, durationInFrames: 150 };
window.addEventListener('resize', () => updateStageScale(lastConfig));

function renderCompositionFrame(
  frame: number,
  props: Record<string, unknown>,
  config: SandboxVideoConfig,
  isMount: boolean
) {
  if (!stageEl || !activeComponent) return;
  const t0 = performance.now();
  lastConfig = config;
  updateStageScale(config);
  document.documentElement.style.background = activeTransparent ? 'transparent' : '#09090b';
  document.body.style.background = activeTransparent ? 'transparent' : '#09090b';

  if (!reactRoot) {
    reactRoot = createRoot(stageEl);
  }
  const Comp = activeComponent;
  try {
    flushSync(() => {
      reactRoot!.render(
        <SandboxErrorBoundary
          resetKey={mountCounter}
          onError={(message) => postToHost({ type: 'ERROR', phase: 'render', message })}
        >
          <FrameContext.Provider value={{ frame, config, props }}>
            <Comp {...props} />
          </FrameContext.Provider>
        </SandboxErrorBoundary>
      );
    });
    const animCount = syncWebAnimationsToFrame(frame, config.fps);
    const renderMs = Number((performance.now() - t0).toFixed(2));
    if (isMount) {
      postToHost({
        type: 'MOUNTED',
        componentName: activeComponentName,
        frame,
        renderMs,
        animCount,
      });
    } else {
      postToHost({
        type: 'FRAME_RENDERED',
        frame,
        renderMs,
        animCount,
      });
    }
  } catch (err) {
    postToHost({
      type: 'ERROR',
      phase: 'render',
      message: err instanceof Error ? err.message : String(err),
    });
  }
}

function mountCompiledUserCode(msg: Extract<SandboxHostToFrameMessage, { type: 'MOUNT' }>) {
  try {
    if (twStyleEl) twStyleEl.textContent = msg.tailwindCss || '';
    if (customStyleEl) customStyleEl.textContent = msg.customCss || '';
    activeTransparent = Boolean(msg.transparent);
    mountCounter += 1;

    const moduleObj: { exports: Record<string, unknown> } = { exports: {} };
    // Defense-in-depth: shadow network APIs in user module scope (in addition to CSP connect-src 'none')
    const factory = new Function(
      'exports',
      'module',
      'require',
      'React',
      'fetch',
      'XMLHttpRequest',
      'WebSocket',
      'EventSource',
      msg.compiledJs
    );
    factory(
      moduleObj.exports,
      moduleObj,
      sandboxRequire,
      React,
      undefined,
      undefined,
      undefined,
      undefined
    );

    const exp = moduleObj.exports as Record<string, unknown>;
    let candidate: unknown =
      (typeof exp === 'function' ? exp : null) ||
      exp.default ||
      exp.Composition ||
      exp.Main ||
      exp.RemotionRoot;
    if (typeof candidate !== 'function' && exp && typeof exp === 'object') {
      for (const value of Object.values(exp)) {
        if (typeof value === 'function') {
          candidate = value;
          break;
        }
      }
    }
    if (typeof candidate !== 'function') {
      throw new Error(
        'Export a React component (e.g. `export default function MyComp(props) { ... }`).'
      );
    }

    activeComponent = candidate as React.ComponentType<Record<string, unknown>>;
    activeComponentName = activeComponent.displayName || activeComponent.name || 'Composition';
    renderCompositionFrame(msg.frame, msg.props || {}, msg.config, true);
  } catch (err) {
    postToHost({
      type: 'ERROR',
      phase: 'mount',
      message: err instanceof Error ? err.message : String(err),
    });
  }
}

window.addEventListener('message', (event: MessageEvent) => {
  const data = event.data as SandboxHostToFrameMessage | undefined;
  if (!data || typeof data !== 'object') return;
  if (data.channel !== SANDBOX_CHANNEL || data.sessionId !== sessionId) return;

  if (data.type === 'MOUNT') {
    mountCompiledUserCode(data);
  } else if (data.type === 'SEEK_FRAME') {
    renderCompositionFrame(data.frame, data.props || {}, data.config, false);
  }
});

window.addEventListener('error', (event: ErrorEvent) => {
  postToHost({
    type: 'ERROR',
    phase: 'runtime',
    message: event.message || 'Unhandled sandbox runtime error',
  });
});

postToHost({ type: 'READY' });
