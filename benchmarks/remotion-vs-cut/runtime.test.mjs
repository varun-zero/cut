import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../..");
const require = createRequire(import.meta.url);
const esbuild = require(path.join(repoRoot, "node_modules/esbuild"));

function loadCutPreludeContext() {
  const runtimeRs = fs.readFileSync(
    path.join(repoRoot, "rust/crates/cut-comp/src/runtime.rs"),
    "utf8"
  );
  const startMarker = 'const PRELUDE_JS: &str = r###"';
  const startIdx = runtimeRs.indexOf(startMarker);
  assert.ok(startIdx >= 0, "PRELUDE_JS marker found");
  const codeStart = startIdx + startMarker.length;
  const endIdx = runtimeRs.indexOf('"###;', codeStart);
  assert.ok(endIdx > codeStart, "PRELUDE_JS end marker found");
  const prelude = runtimeRs.slice(codeStart, endIdx);

  const sandbox = {
    console,
    Math,
    JSON,
    Object,
    Array,
    Number,
    String,
    Boolean,
    RegExp,
    Date,
    Error,
    Proxy,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isNaN,
    isFinite,
    __cutNativeSpring: (frame, fps, _mass, _damping, _stiffness, _clamp, _dur, delay) => {
      const f = Math.max(0, frame - (delay || 0));
      return Math.min(1, 1 - Math.exp(-f / (fps * 0.22)));
    },
    __cutNativeMeasureSpring: () => 24,
    __cutNativeRandom: (seed) => {
      let h = 2166136261;
      for (let i = 0; i < seed.length; i++) {
        h ^= seed.charCodeAt(i);
        h = Math.imul(h, 16777619);
      }
      return (h >>> 0) / 4294967296;
    },
    __cutNativeNoise: () => 0.5,
    __cutNativePathOp: () => "{}",
    __cutNativeShapeOp: () => "{}",
    __cutNativeMeasureText: () => JSON.stringify({ width: 100, height: 24 }),
    __cutNativeCaptionsOp: () => "{}",
  };
  const ctx = vm.createContext(sandbox);
  vm.runInContext(prelude, ctx, { filename: "PRELUDE_JS" });
  return ctx;
}

function registerTsxModule(ctx, modPath, source, depMap = {}) {
  const transformed = esbuild.transformSync(source, {
    loader: "tsx",
    jsx: "transform",
    jsxFactory: "__cutCreateElement",
    jsxFragment: "__cutFragment",
    format: "cjs",
    target: "es2022",
  });
  // Rewrite CJS require(...) calls to __cutRequire(...) just like oxc lowering in transpile.rs.
  const cjs = transformed.code.replace(/\brequire\(/g, "__cutRequire(");
  ctx.__cutRegisterModule(modPath, cjs, depMap);
}

test("Tailwind utility resolver handles layout, palette opacity, gradients, blur, borders, and inline overrides", () => {
  const ctx = loadCutPreludeContext();
  const st = ctx.__cutTailwindToStyle(
    "flex flex-col grid-cols-3 gap-6 p-8 rounded-2xl bg-gradient-to-br from-slate-950 via-indigo-950 to-slate-900 backdrop-blur-md border border-white/10 shadow-2xl text-cyan-400 text-3xl font-extrabold tracking-tight uppercase"
  );
  assert.equal(st.gridTemplateColumns, "repeat(3, 1fr)");
  assert.equal(st.gap, 24);
  assert.equal(st.padding, 32);
  assert.equal(st.borderRadius, 16);
  assert.equal(
    st.backgroundImage,
    "linear-gradient(135deg, #020617, #1e1b4b, #0f172a)"
  );
  assert.equal(st.backdropFilter, "blur(12px)");
  assert.equal(st.borderWidth, 1);
  assert.equal(st.borderColor, "rgba(255,255,255,0.1)");
  assert.equal(st.color, "#22d3ee");
  assert.equal(st.fontSize, 30);
  assert.equal(st.fontWeight, 800);
  assert.equal(st.letterSpacing, "-0.025em");
  assert.equal(st.textTransform, "uppercase");

  const merged = ctx.__cutMergePropsStyle(
    { className: "bg-rose-500 p-4", style: { backgroundColor: "#10b981" } },
    null
  );
  assert.equal(merged.backgroundColor, "#10b981");
  assert.equal(merged.padding, 16);
});

test("Ecosystem shims (lucide-react, clsx, tailwind-merge, google-fonts subpath, React Context) work cleanly", () => {
  const ctx = loadCutPreludeContext();
  const src = `
    import React, { createContext, useContext, forwardRef } from "react";
    import { AbsoluteFill } from "remotion";
    import { loadFont } from "@remotion/google-fonts/JetBrainsMono";
    import { clsx } from "clsx";
    import { twMerge } from "tailwind-merge";
    import { Zap, CustomIconFallback } from "lucide-react";

    const { fontFamily } = loadFont();
    const ThemeCtx = createContext("default");

    const Pill = forwardRef((props, _ref) => {
      const t = useContext(ThemeCtx);
      const cls = twMerge(clsx("p-2 bg-red-500 rounded-xl", true && "bg-emerald-500 p-6"));
      return (
        <div className={cls} data-theme={t}>
          <Zap size={28} className="text-cyan-400" />
          <CustomIconFallback size={20} color="#f59e0b" />
          <span>{t}</span>
        </div>
      );
    });

    export default function App() {
      return (
        <ThemeCtx.Provider value="neon-cyan">
          <AbsoluteFill className="bg-slate-950" style={{ fontFamily }}>
            <Pill />
          </AbsoluteFill>
        </ThemeCtx.Provider>
      );
    }
  `;
  registerTsxModule(ctx, "app.tsx", src);
  const res = ctx.__cutEvaluateFrame("app.tsx", null, 0, {}, null, 5000, 1.0);
  assert.equal(res.ok, true, res.error ? res.error.message : "");
  assert.equal(res.root.style.fontFamily, "JetBrains Mono");
  const pill = res.root.children[0];
  assert.equal(pill.style.backgroundColor, "#10b981");
  assert.equal(pill.style.padding, 24);
  assert.equal(pill.children[0].kind, "svg");
  assert.ok(
    pill.children[0].svgDoc.xml.includes('stroke="#22d3ee"'),
    "Lucide Zap resolved text-cyan-400 into SVG stroke"
  );
  assert.equal(pill.children[1].kind, "svg");
  assert.ok(
    pill.children[1].svgDoc.xml.includes('stroke="#f59e0b"'),
    "Unknown Lucide icon fell back via Proxy cleanly"
  );
  assert.equal(pill.children[2].text, "neon-cyan");
});

test("All 4 Remotion-vs-CUT benchmark compositions register and evaluate across frames without errors", () => {
  const ctx = loadCutPreludeContext();
  const files = [
    "01-CoreMotion.tsx",
    "02-TailwindEditorial.tsx",
    "03-ThirdPartyEcosystem.tsx",
    "04-CutCinemaSuperpowers.tsx",
    "Root.tsx",
  ];
  for (const f of files) {
    const src = fs.readFileSync(path.join(__dirname, f), "utf8");
    const depMap =
      f === "Root.tsx"
        ? {
            "./01-CoreMotion": "01-CoreMotion.tsx",
            "./02-TailwindEditorial": "02-TailwindEditorial.tsx",
            "./03-ThirdPartyEcosystem": "03-ThirdPartyEcosystem.tsx",
            "./04-CutCinemaSuperpowers": "04-CutCinemaSuperpowers.tsx",
          }
        : {};
    registerTsxModule(ctx, f, src, depMap);
  }

  const list = ctx.__cutListCompositions("Root.tsx", {});
  assert.equal(list.ok, true, list.error ? list.error.message : "");
  assert.deepEqual(
    Array.from(list.compositions, (c) => c.id),
    [
      "Bench01-CoreMotion",
      "Bench02-TailwindEditorial",
      "Bench03-ThirdPartyEcosystem",
      "Bench04-CutCinemaSuperpowers",
    ]
  );

  for (const id of [
    "Bench01-CoreMotion",
    "Bench02-TailwindEditorial",
    "Bench03-ThirdPartyEcosystem",
    "Bench04-CutCinemaSuperpowers",
  ]) {
    const ev = ctx.__cutEvaluateFrame("Root.tsx", id, 45, {}, null, 5000, 1.0);
    assert.equal(ev.ok, true, `${id} failed: ${ev.error ? ev.error.message : ""}`);
    assert.ok(ev.root, `${id} produced a scene root`);
    assert.equal(ev.runtimeWarnings.length, 0, `${id} had zero nondeterminism warnings`);
  }

  // Spot-check Bench02 Tailwind + richSpans code block
  const ev2 = ctx.__cutEvaluateFrame(
    "Root.tsx",
    "Bench02-TailwindEditorial",
    45,
    {},
    null,
    5000,
    1.0
  );
  assert.equal(
    ev2.root.style.backgroundImage,
    "linear-gradient(135deg, #020617, #1e1b4b, #0f172a)"
  );
  const gridNode = ev2.root.children[1];
  assert.equal(gridNode.style.display, "grid");
  assert.equal(gridNode.style.gridTemplateColumns, "repeat(3, 1fr)");

  // Spot-check Bench03 Google Fonts + Lucide SVG + Context
  const ev3 = ctx.__cutEvaluateFrame(
    "Root.tsx",
    "Bench03-ThirdPartyEcosystem",
    45,
    {},
    null,
    5000,
    1.0
  );
  assert.equal(ev3.root.style.fontFamily, "Inter");
  const serialized3 = JSON.stringify(ev3.root);
  assert.ok(serialized3.includes('"kind":"svg"'), "Bench03 contains Lucide & chart SVGs");
  assert.ok(serialized3.includes('stroke=\\"#22d3ee\\"'), "Bench03 Lucide icons resolved cyan stroke");

  // Spot-check Bench04 Cinema Superpowers (PostProcess, Particles, CameraRig, KineticText gradient, conic-gradient, 3D tilt)
  const ev4 = ctx.__cutEvaluateFrame(
    "Root.tsx",
    "Bench04-CutCinemaSuperpowers",
    34,
    {},
    null,
    5000,
    1.0
  );
  assert.equal(ev4.ok, true, ev4.error ? ev4.error.message : "");
  assert.equal(ev4.root.kind, "post_process");
  assert.equal(ev4.root.postProcess.bloomStrength, 0.68);
  assert.equal(ev4.root.postProcess.chromaticAberration, 2.0);
  assert.equal(ev4.root.postProcess.vignette, 0.42);
  assert.equal(ev4.root.postProcess.grain, 0.07);
  assert.equal(ev4.root.postProcess.seed, 34);
  const serialized4 = JSON.stringify(ev4.root);
  assert.ok(serialized4.includes('"kind":"particles"'), "Bench04 includes native Particles nodes");
  assert.ok(serialized4.includes('"backgroundClip":"text"'), "Bench04 KineticText uses gradient backgroundClip: text");
  assert.ok(serialized4.includes("conic-gradient("), "Bench04 uses conic-gradient card halo");
  assert.ok(serialized4.includes("perspective(1000px)"), "Bench04 uses 3D perspective tilt");
});

test("registerRoot, interpolateColors (hex/rgba/hsl), bg-clip-text/drop-shadow/ring/3D Tailwind, and all @remotion/* packages work", () => {
  const ctx = loadCutPreludeContext();
  const src = `
    import React from "react";
    import {
      AbsoluteFill,
      Composition,
      IFrame,
      getRemotionEnvironment,
      getStaticFiles,
      interpolateColors,
      prefetch,
      registerRoot,
      useCurrentFrame,
      useDelayRender,
    } from "remotion";
    import { Gif } from "@remotion/gif";
    import { Lottie, getLottieMetadata } from "@remotion/lottie";
    import { Video, Html5Audio } from "@remotion/media";
    import { preloadVideo } from "@remotion/preload";
    import { enableTailwind } from "@remotion/tailwind-v4";
    import { zColor, zTextarea } from "@remotion/zod-types";
    import { none } from "@remotion/transitions/none";

    const env = getRemotionEnvironment();
    const twCfg = enableTailwind({ content: ["./src/**/*.tsx"] });
    const colorSchema = zColor().default("#38bdf8");
    const textSchema = zTextarea().default("hello");
    const meta = getLottieMetadata({ fr: 60, ip: 0, op: 120, w: 640, h: 360 });
    const pre = prefetch("clip.mp4");
    preloadVideo("clip.mp4");

    const Showcase: React.FC = () => {
      const frame = useCurrentFrame();
      useDelayRender();
      const rgbMid = interpolateColors(0.5, [0, 1], ["#f00", "rgba(0, 0, 255, 0.5)"]);
      const hslMid = interpolateColors(0.5, [0, 1], ["hsl(0, 100%, 50%)", "hsl(120, 100%, 50%)"], { colorSpace: "hsl" });
      return (
        <AbsoluteFill className="bg-slate-950 p-6 ring-2 drop-shadow-xl perspective-[1200] rotate-y-12">
          <h1 className="bg-gradient-to-r from-cyan-400 to-fuchsia-500 bg-clip-text text-transparent text-5xl font-black">
            {env.isCutNative ? "NATIVE" : "OTHER"} {colorSchema.parse(undefined)} {textSchema.parse(undefined)} {meta.width} {none().name} {getStaticFiles().length} {Object.keys(twCfg).length}
          </h1>
          <div data-rgb={rgbMid} data-hsl={hslMid} style={{ color: rgbMid, backgroundColor: hslMid, WebkitBackgroundClip: "text" }}>
            {rgbMid} | {hslMid} | {frame} | {typeof pre.free}
          </div>
          <Gif src="anim.gif" />
          <Lottie animationData={{ fr: 30, ip: 0, op: 60 }} />
          <Video src="demo.mp4" />
          <Html5Audio src="track.mp3" />
          <IFrame src="https://example.com" />
        </AbsoluteFill>
      );
    };

    // Pure registerRoot entry with NO default or RemotionRoot export (standard Remotion src/index.ts pattern)
    const OnlyRegistered = () => (
      <Composition id="RegisteredOnly" component={Showcase} durationInFrames={60} fps={30} width={1280} height={720} />
    );
    registerRoot(OnlyRegistered);
  `;
  registerTsxModule(ctx, "index.tsx", src);

  const list = ctx.__cutListCompositions("index.tsx", {});
  assert.equal(list.ok, true, list.error ? list.error.message : "");
  assert.deepEqual(Array.from(list.compositions, (c) => c.id), ["RegisteredOnly"]);

  // Verify registerRoot survives across multiple frame evaluations (module cache persists!)
  for (const frame of [0, 15, 30]) {
    const ev = ctx.__cutEvaluateFrame("index.tsx", "RegisteredOnly", frame, {}, null, 5000, 1.0);
    assert.equal(ev.ok, true, `frame ${frame} failed: ${ev.error ? ev.error.message : ""}`);
    assert.ok(ev.root.style.filter.includes("drop-shadow("), "Tailwind drop-shadow-xl applied");
    assert.ok(ev.root.style.boxShadow.includes("0 0 0 2px"), "Tailwind ring-2 applied");
    assert.ok(ev.root.style.transform.includes("perspective(1200px)"), "Tailwind perspective applied");
    assert.ok(ev.root.style.transform.includes("rotateY(12deg)"), "Tailwind rotate-y-12 applied");

    const h1 = ev.root.children[0];
    assert.equal(h1.style.backgroundClip, "text");
    assert.equal(h1.style.color, "rgba(0,0,0,0)");
    assert.ok(h1.text.includes("NATIVE #38bdf8 hello 640 none 0 1"), `unexpected h1 text: ${h1.text}`);

    const colorsNode = ev.root.children[1];
    assert.equal(colorsNode.style.backgroundClip, "text", "WebkitBackgroundClip normalized to backgroundClip");
    assert.equal(colorsNode.style.color, "rgba(128, 0, 128, 0.75)");
    assert.equal(colorsNode.style.backgroundColor, "rgb(255, 255, 0)");
  }
});

