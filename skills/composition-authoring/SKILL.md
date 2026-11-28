---
name: cut-composition-authoring
description: Author deterministic, broadcast-grade TSX/JS motion-graphics compositions in CUT using cut-comp primitives, inline SVG, modern CSS Flexbox/Grid, rich typography, Canvas 2D, JSON Schema props, and Studio hot reload.
---

# CUT Composition Authoring Skill

## 1. Entry Structure & Registration
Export `Root` (or `RemotionRoot`) from `src/index.tsx` and register one or more `<Composition>` or `<Still>` descriptors, optionally grouped inside `<Folder name="...">`:

```tsx
import { AbsoluteFill, Composition, Folder, Sequence, spring, useCurrentFrame, useVideoConfig } from "cut";

const Hero = (props: { title: string; accentColor: string }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const s = spring({ frame, fps, config: { damping: 14, stiffness: 160, mass: 1 } });
  return (
    <AbsoluteFill style={{ backgroundColor: "#070B14", justifyContent: "center", alignItems: "center" }}>
      <Sequence from={0} durationInFrames={90} name="Headline">
        <div
          style={{
            color: props.accentColor,
            fontSize: 76,
            fontWeight: 800,
            letterSpacing: -2,
            transform: `scale(${0.92 + 0.08 * s})`,
            textShadow: "0 0 36px rgba(56, 189, 248, 0.35)",
          }}
        >
          {props.title}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Marketing">
    <Composition
      id="Hero"
      component={Hero}
      durationInFrames={90}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{ title: "CUT Studio", accentColor: "#38BDF8" }}
      schema={{
        type: "object",
        required: ["title", "accentColor"],
        properties: {
          title: { type: "string", minLength: 1, maxLength: 80 },
          accentColor: { type: "color" },
        },
      }}
    />
  </Folder>
);
```

## 2. Supported Visual, Vector & CSS Engine Features
`cut-comp` compiles TSX/JSX directly to a deterministic native Rust (`taffy` + `tiny-skia` + `resvg` + `cosmic-text`) renderer with zero headless browser overhead:

- **Inline JSX `<svg>`**: Standard React `<svg viewBox="0 0 1920 1080">` trees work directly—including `<defs>`, `<linearGradient>`, `<radialGradient>`, `<filter>` (`<feGaussianBlur>`), `<clipPath>`, `<g>`, `<path>`, `<circle>`, `<ellipse>`, `<rect>`, `<line>`, `<polyline>`, `<polygon>`, `<text>`, `strokeDasharray` / `strokeDashoffset` path-draw animations, and reusable React SVG subcomponents.
- **Modern CSS Layout**:
  - `position: "absolute"` with `inset: 0` (or `top`/`right`/`bottom`/`left`), `zIndex`, `aspectRatio`.
  - Standard CSS Flexbox: `display: "flex"` defaults to `flexDirection: "row"`; supports `flex`, `flexGrow`, `flexShrink`, `flexBasis`, `flexWrap`, `justifyContent`, `alignItems`, `alignSelf`, `placeItems`, `gap`/`rowGap`/`columnGap`, `marginInline`/`marginBlock`, `paddingInline`/`paddingBlock`.
  - CSS Grid: `display: "grid"` with `gridTemplateColumns` (including `repeat(N, 1fr)`, `minmax(...)`, `fr`, `px`, `%`) and `gap`.
- **Rich Typography & Syntax Highlighting**:
  - Real `cosmic-text` HarfBuzz shaping with full CSS font stacks (`"'JetBrains Mono', monospace"`, `"'Inter', system-ui, sans-serif"`), `fontWeight`, `fontStyle: "italic"`, `letterSpacing`, `lineHeight`, `textAlign`, `textTransform`, `textShadow`, and `whiteSpace: "nowrap" | "pre"`.
  - Inline styled `<span>`, `<strong>`, `<em>`, `<code>`, and `<br />` inside any text element render as true multi-span rich text on a single baseline—ideal for syntax-highlighted code blocks, colored keyword accents, and mixed-weight KPI callouts.
- **Surfaces, Borders, Depth & Masks**:
  - Multi-layer `background` / `backgroundImage` (comma-separated `linear-gradient(...)`, `repeating-linear-gradient(...)`, `conic-gradient(...)`, and positioned `radial-gradient(circle at 20% 25%, ...)`), plus tiled `backgroundSize: "48px 48px"` for crisp architectural grids/dots.
  - Gradient typography via `backgroundClip: "text"` / `WebkitBackgroundClip: "text"` (or Tailwind `bg-gradient-to-r from-* to-* bg-clip-text text-transparent`).
  - Full CSS borders: `border: "1px solid rgba(255,255,255,0.12)"`, per-side `borderTop` / `borderRight` / `borderBottom` / `borderLeft` (solid, dashed, dotted), `borderRadius: "50%"` and per-corner radii.
  - Multi-layer `boxShadow`, frosted-glass `backdropFilter: "blur(16px)"`, `filter: "blur(...) drop-shadow(...) brightness(...) contrast(...) saturate(...)"`, `mixBlendMode`, `clipPath` (`inset(...)`, `circle(...)`, `polygon(...)`), and 2D/2.5D `transform` (`perspective(...)`, `rotateX(...)`, `rotateY(...)`, `translateZ(...)`, `scale`, `rotate`, `skew`) with `transformOrigin`.
- **Native Tailwind CSS (`className`)**: Utility classes (`flex`, `grid-cols-*`, `gap-*`, `p-*`/`px-*`/`py-*`, `w-*`/`h-*`, full Tailwind v3/v4 color palette with `/opacity` modifiers, `bg-gradient-to-*` + `from-*`/`via-*`/`to-*`, `bg-clip-text`, `backdrop-blur-*`, `drop-shadow-*`, `ring-*`, `border-*`, `rounded-*`, `shadow-*`, `text-*`, `font-*`, `tracking-*`, `leading-*`, `perspective-*`/`rotate-x-*`/`rotate-y-*`/`scale-*`/`rotate-*`/`translate-*`, and `[arbitrary]` values) compile directly to scene styles and merge cleanly with inline `style={{ ... }}`.
- **Native Cinema Superpowers (`cut/fx` — also exported on `"cut"` & `"remotion"`)**:
  - `<PostProcess bloom={0.65} chromaticAberration={2.0} vignette={0.4} grain={0.07} scanlines={0} exposure={0} contrast={1.08} saturation={1.12} temperature={0} />`: Native luminance-thresholded bloom, radial RGB chromatic aberration, optical vignette, deterministic frame-seeded film grain, scanlines, and color grade (works as a wrapper or overlay sibling).
  - `<Particles mode="ambient|bokeh|embers|snow|burst" count={64} seed="..." colors={[...]} minSize={2} maxSize={8} speed={1} glow={0.8} />`: Deterministic, frame-scrubbable native particle field with radial glow halos.
  - `<CameraRig x={0} y={0} zoom={1.05} rotation={0} shake={0.35} seed="cam">{children}</CameraRig>`: Virtual 2D/2.5D camera with deterministic handheld drift & impact shake.
  - `<KineticText text="..." by="word|char" preset="slideUp|fade|scale|typewriter|wave" stagger={3} delay={0} gradient="linear-gradient(...)" />`: One-tag spring-staggered kinetic typography with optional gradient fill.
  - `<GlowOrb />` and `<GridBackdrop />`: Instant volumetric atmosphere orbs and precision vector grids.
- **Imperative `<Canvas draw={(ctx) => ...} />`**:
  - Preserves active path across `fill()` and `stroke()`, supports `save()`/`restore()`, `translate()`/`scale()`/`rotate()`, `roundRect()`, `clearRect()`, `lineCap`, `lineJoin`, `setLineDash()`, `lineDashOffset`, `globalAlpha`, and `fillText()`.

## 3. Craftsmanship Checklist for Studio-Grade Motion Graphics
1. **Build atmospheric depth**: Layer a dark rich base (`#05070D`–`#0B1020`) + `<GridBackdrop />` + `<GlowOrb />` volumetric spotlights + `<Particles mode="bokeh" />` or `<Particles mode="embers" />`, wrapped in `<PostProcess bloom={0.55} vignette={0.35} grain={0.05} />`.
2. **Use inline `<svg>` for bespoke vector graphics**: Draw crisp architectural diagrams, sparklines, glowing orbital rings, progress arcs, node graphs, and kinetic divider lines with animated `strokeDashoffset` and `<linearGradient>` strokes.
3. **Establish bold typographic hierarchy**: Pair `<KineticText>` or `bg-clip-text` gradient display titles (`72–140px`, tight negative `letterSpacing`, weight `800`) with tracked uppercase eyebrow labels (`12–14px`, `letterSpacing: 3`, `textTransform: "uppercase"`) and tabular monospace metrics (`fontFamily: "'JetBrains Mono', monospace"`).
4. **Choreograph overlapping springs & camera motion**: Drive subtle camera push-ins and beat-synced impact shakes with `<CameraRig>`, stagger entrances by `4–8` frames with `spring(...)`, and keep subtle ambient motion alive during holds.
5. **Inspect keyframes visually**: Always render key representative frames (`render_still`) across every scene transition and inspect composition balance before final export.

## 4. Determinism Rules (Enforced by `lint_composition`)
- **NEVER** call `Date.now()`, `new Date()`, `Math.random()`, or unsandboxed `fetch()` inside render functions.
- Use `random("stable-seed")` for deterministic pseudo-random numbers and `noise2D` / `noise3D` / `noise4D` from `"cut/noise"` for coherent procedural motion.
- Use `staticFile("logo.png")` to reference assets stored under `public/`.
- Always run `lint_composition` via MCP after `write_file` to verify zero nondeterminism warnings before rendering.

## 5. Built-in Standard & Ecosystem Modules
- `"cut"` (alias `"remotion"`): `AbsoluteFill`, `Sequence`, `Series`, `Loop`, `Freeze`, `Composition`, `Still`, `Folder`, `Img`, `Video`, `OffthreadVideo`, `Html5Video`, `Audio`, `Html5Audio`, `IFrame`, `Gif`, `Lottie`, `Canvas`, `SvgPath`, `LightLeak`, `ThreeCanvas`, `HtmlLayer`, `PostProcess`, `Particles`, `CameraRig`, `KineticText`, `GlowOrb`, `GridBackdrop`, `registerRoot`, `getRemotionEnvironment`, `prefetch`, `useDelayRender`, `getStaticFiles`, `staticFile`, `useCurrentFrame`, `useVideoConfig`, `useCurrentScale`, `getInputProps`, `interpolate`, `interpolateColors` (hex/rgb/rgba/hsl + `colorSpace: "hsl"`), `spring`, `measureSpring`, `Easing`, `random`, `delayRender`, `continueRender`, `cancelRender`.
- **Remotion & CUT packages**: `"cut/fx"`, `"@remotion/transitions"` (incl. `/fade`, `/slide`, `/wipe`, `/flip`, `/clock-wipe`, `/iris`, `/cube`, `/none`), `"@remotion/shapes"`, `"@remotion/paths"`, `"@remotion/noise"`, `"@remotion/motion-blur"`, `"@remotion/animation-utils"`, `"@remotion/layout-utils"`, `"@remotion/media-utils"`, `"@remotion/media"`, `"@remotion/gif"`, `"@remotion/lottie"`, `"@remotion/preload"`, `"@remotion/tailwind"`, `"@remotion/tailwind-v4"`, `"@remotion/zod-types"`, `"@remotion/captions"`, `"@remotion/google-fonts/<Family>"`, `"@remotion/three"`, `"@remotion/light-leaks"`, `"@remotion/sfx"` (plus `"cut/*"` aliases).
- **Ecosystem built-ins & `node_modules` ESM**: `"lucide-react"`, `"clsx"`, `"tailwind-merge"`, `"class-variance-authority"`, full React Context/`forwardRef`/`memo`, plus automatic `node_modules` ESM resolution for pure JS/TS packages (`d3-scale`, `d3-shape`, `culori`, etc.).

## 6. MCP Workflow
1. Call `list_templates` or `create_composition` (or `instantiate_template` with any of the 13 built-in templates).
2. Update source files via `write_file` (atomic & undoable).
3. Inspect schema via `get_composition_schema` and set props via `set_composition_props`.
4. Verify determinism via `lint_composition` and preview key frames across all scenes via `render_still`.
5. Place directly onto the NLE timeline with `embed_composition_on_timeline` and animate `prop.<key>` with `set_keyframe`.

