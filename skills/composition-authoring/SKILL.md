---
name: cut-composition-authoring
description: Author deterministic TSX/JS video compositions in CUT using cut-comp primitives, hooks, taffy Flexbox, JSON Schema props, and Studio hot reload.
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
    <AbsoluteFill style={{ backgroundColor: "#0B0B0B", justifyContent: "center", alignItems: "center" }}>
      <Sequence from={0} durationInFrames={90} name="Headline">
        <div style={{ color: props.accentColor, fontSize: 72, transform: `scale(${0.9 + 0.1 * s})` }}>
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
      defaultProps={{ title: "CUT Studio", accentColor: "#FF5A1F" }}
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

## 2. Determinism Rules (Enforced by `lint_composition`)
- **NEVER** call `Date.now()`, `new Date()`, `Math.random()`, or unsandboxed `fetch()` inside render functions.
- Use `random("stable-seed")` for deterministic pseudo-random numbers and `noise2D` / `noise3D` / `noise4D` from `"cut/noise"` for coherent procedural motion.
- Use `staticFile("logo.png")` to reference assets stored under `public/`.
- Always run `lint_composition` via MCP after `write_file` to verify zero nondeterminism warnings before rendering.

## 3. Built-in Standard Modules
- `"cut"` (alias `"remotion"`): `AbsoluteFill`, `Sequence`, `Series`, `Loop`, `Freeze`, `Composition`, `Still`, `Folder`, `Img`, `Video`, `OffthreadVideo`, `Audio`, `Gif`, `Lottie`, `Canvas`, `SvgPath`, `LightLeak`, `ThreeCanvas`, `HtmlLayer`, `staticFile`, `useCurrentFrame`, `useVideoConfig`, `useCurrentScale`, `getInputProps`, `interpolate`, `interpolateColors`, `spring`, `measureSpring`, `Easing`, `random`, `delayRender`, `continueRender`, `cancelRender`.
- `"cut/transitions"`, `"cut/shapes"`, `"cut/paths"`, `"cut/noise"`, `"cut/motion-blur"`, `"cut/animation-utils"`, `"cut/layout-utils"`, `"cut/media-utils"`, `"cut/captions"`, `"cut/fonts"`, `"cut/three"`, `"cut/light-leaks"`, `"cut/sfx"`.

## 4. MCP Workflow
1. Call `list_templates` or `create_composition` (or `instantiate_template` with any of the 13 built-in templates).
2. Update source files via `write_file` (atomic & undoable).
3. Inspect schema via `get_composition_schema` and set props via `set_composition_props`.
4. Verify determinism via `lint_composition` and preview any frame via `render_still`.
5. Place directly onto the NLE timeline with `embed_composition_on_timeline` and animate `prop.<key>` with `set_keyframe`.
