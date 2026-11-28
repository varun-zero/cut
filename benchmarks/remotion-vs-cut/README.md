# Remotion vs. CUT — 4-Composition Benchmark & Cinema Showcase

The first three compositions are written in **100% identical TSX** (`import { ... } from "remotion"`) so you can render the exact same source files in both **Remotion** and **CUT** and compare visual fidelity, render time (ms/frame), and peak memory honestly. The fourth showcases CUT's native cinema superpowers (`cut/fx`).

## The 4 Compositions

| ID | File | What It Tests |
|---|---|---|
| `Bench01-CoreMotion` | `01-CoreMotion.tsx` | Core `interpolate`, `spring`, `Easing`, `Sequence`, inline `<svg>` gradients/strokes, animated waveform, telemetry HUD. |
| `Bench02-TailwindEditorial` | `02-TailwindEditorial.tsx` | Utility-first Tailwind `className` (`grid-cols-3`, `bg-gradient-to-br`, `backdrop-blur-md`, `border-white/10`, `rounded-2xl`, `shadow-2xl`, palette opacity, inline syntax-highlighted `<span>` runs). |
| `Bench03-ThirdPartyEcosystem` | `03-ThirdPartyEcosystem.tsx` | Third-party React ecosystem (`lucide-react` icons, `clsx`, `tailwind-merge`, `@remotion/google-fonts/Inter` & `JetBrainsMono`, `React.createContext`/`useContext`/`forwardRef`, data-driven SVG area chart). |
| `Bench04-CutCinemaSuperpowers` | `04-CutCinemaSuperpowers.tsx` | Native cinema effects beyond stock Remotion: `<PostProcess>` (bloom, chromatic aberration, vignette, grain, grade), scrubbable `<Particles>` (`bokeh` + `embers`), `<CameraRig>` with impact shake, `<KineticText>` gradient typography (`bg-clip-text`), `conic-gradient`, 3D perspective tilt, and HSL `interpolateColors`. |

## Running Both Engines Side-by-Side

### Render with CUT (native Rust, zero headless Chrome)
```bash
# Bench 01–04
time cut render benchmarks/remotion-vs-cut/Root.tsx Bench01-CoreMotion out/cut-01.mp4
time cut render benchmarks/remotion-vs-cut/Root.tsx Bench02-TailwindEditorial out/cut-02.mp4
time cut render benchmarks/remotion-vs-cut/Root.tsx Bench03-ThirdPartyEcosystem out/cut-03.mp4
time cut render benchmarks/remotion-vs-cut/Root.tsx Bench04-CutCinemaSuperpowers out/cut-04.mp4
```

### Render with Remotion (Chromium + Tailwind configured)
```bash
npx remotion render benchmarks/remotion-vs-cut/Root.tsx Bench01-CoreMotion out/remotion-01.mp4
npx remotion render benchmarks/remotion-vs-cut/Root.tsx Bench02-TailwindEditorial out/remotion-02.mp4
npx remotion render benchmarks/remotion-vs-cut/Root.tsx Bench03-ThirdPartyEcosystem out/remotion-03.mp4
```

## Notes on Ecosystem & Cinema Capabilities
- **Full Remotion Parity**: `registerRoot`, `getRemotionEnvironment`, `prefetch`, `useDelayRender`, `getStaticFiles`, `IFrame`, `interpolateColors` (hex/rgba/hsl + `colorSpace: "hsl"`), plus `@remotion/transitions/*` (incl. `none`), `@remotion/shapes`, `@remotion/paths`, `@remotion/noise`, `@remotion/motion-blur`, `@remotion/animation-utils`, `@remotion/layout-utils`, `@remotion/media-utils`, `@remotion/media`, `@remotion/gif`, `@remotion/lottie`, `@remotion/preload`, `@remotion/tailwind` / `tailwind-v4`, `@remotion/zod-types`, `@remotion/captions`, `@remotion/google-fonts/<Family>`, `@remotion/three`, `@remotion/light-leaks`, and `@remotion/sfx`.
- **Native Cinema Superpowers (`cut/fx`)**: `<PostProcess />`, `<Particles />`, `<CameraRig />`, `<KineticText />`, `<GlowOrb />`, `<GridBackdrop />`, native `bg-clip-text` gradient typography, `conic-gradient(...)`, and 3D perspective/tilt CSS transforms—all deterministic with zero headless Chrome.
- **Requires `HtmlLayer` (optional Chromium backend) or Remotion**: Libraries that read live browser layout measurements (`getBoundingClientRect`, `ResizeObserver`, `window.getComputedStyle`) or rely on full browser DOM APIs (`recharts`, `framer-motion` DOM animations).

