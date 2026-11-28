import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";

const FEATURES = [
  {
    tag: "GRID",
    title: "3-Column CSS Grid",
    desc: "Tailwind grid-cols-3, gap-6, backdrop-blur-md, and border-white/10.",
    accent: "text-cyan-400",
    bar: "bg-cyan-400",
  },
  {
    tag: "GRADIENT",
    title: "Multi-Stop Surfaces",
    desc: "bg-gradient-to-br with slate-950, indigo-950, and translucent glass cards.",
    accent: "text-violet-400",
    bar: "bg-violet-400",
  },
  {
    tag: "SYNTAX",
    title: "Multi-Span Typography",
    desc: "Inline colored <span> runs shaped on one HarfBuzz baseline.",
    accent: "text-emerald-400",
    bar: "bg-emerald-400",
  },
];

export const TailwindEditorial: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const headerSpring = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 130 },
  });

  const codeSpring = spring({
    frame: Math.max(0, frame - 24),
    fps,
    config: { damping: 18, stiffness: 120 },
  });

  return (
    <AbsoluteFill className="bg-gradient-to-br from-slate-950 via-indigo-950 to-slate-900 text-slate-50 font-sans p-20 justify-between">
      {/* Top badge & headline */}
      <div
        className="flex flex-col gap-5"
        style={{
          opacity: headerSpring,
          transform: `translateY(${interpolate(headerSpring, [0, 1], [36, 0])}px)`,
        }}
      >
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3 px-4 py-2 rounded-full bg-cyan-500/10 border border-cyan-400/30">
            <div className="w-2.5 h-2.5 rounded-full bg-cyan-400" />
            <span className="font-mono text-sm tracking-widest uppercase text-cyan-300">
              Benchmark 02 · Tailwind CSS Layout
            </span>
          </div>
          <span className="font-mono text-base text-slate-400">
            1920×1080 · Zero Browser DOM
          </span>
        </div>

        <h1 className="text-7xl font-extrabold tracking-tight text-white">
          Utility-first styling, rendered natively.
        </h1>
        <p className="text-2xl text-slate-300 max-w-5xl leading-relaxed">
          The exact same Tailwind utility classes—flex, grid, spacing, palette opacity, gradients,
          glass blur, and typography—compiled directly to scene styles.
        </p>
      </div>

      {/* 3-column Tailwind Grid */}
      <div className="grid grid-cols-3 gap-6 w-full">
        {FEATURES.map((item, idx) => {
          const pop = spring({
            frame: Math.max(0, frame - 10 - idx * 6),
            fps,
            config: { damping: 15, stiffness: 140 },
          });
          return (
            <div
              key={item.tag}
              className="flex flex-col gap-4 p-8 rounded-2xl bg-slate-900/75 backdrop-blur-md border border-white/10 shadow-2xl"
              style={{
                opacity: pop,
                transform: `translateY(${interpolate(pop, [0, 1], [32, 0])}px)`,
              }}
            >
              <div className="flex items-center justify-between">
                <span className={`font-mono text-sm font-bold tracking-widest ${item.accent}`}>
                  {item.tag}
                </span>
                <div className={`w-8 h-1.5 rounded-full ${item.bar}`} />
              </div>
              <div className="text-3xl font-bold text-white tracking-tight">{item.title}</div>
              <div className="text-lg text-slate-400 leading-relaxed">{item.desc}</div>
            </div>
          );
        })}
      </div>

      {/* Syntax-highlighted code window styled with Tailwind */}
      <div
        className="flex flex-col rounded-2xl bg-slate-950/90 border border-slate-700/60 shadow-2xl overflow-hidden"
        style={{
          opacity: codeSpring,
          transform: `translateY(${interpolate(codeSpring, [0, 1], [24, 0])}px)`,
        }}
      >
        <div className="flex items-center justify-between px-6 py-3 bg-slate-900/90 border-b border-white/10">
          <div className="flex items-center gap-2">
            <div className="w-3 h-3 rounded-full bg-rose-500" />
            <div className="w-3 h-3 rounded-full bg-amber-400" />
            <div className="w-3 h-3 rounded-full bg-emerald-400" />
          </div>
          <span className="font-mono text-sm text-slate-400">02-TailwindEditorial.tsx</span>
        </div>
        <div className="p-6 font-mono text-xl leading-relaxed">
          <div>
            <span className="text-fuchsia-400">export const </span>
            <span className="text-cyan-300">Card </span>
            <span className="text-slate-400">= () =&gt; (</span>
          </div>
          <div>
            <span className="text-slate-500">{"  <"}</span>
            <span className="text-sky-400">div </span>
            <span className="text-amber-300">className</span>
            <span className="text-slate-400">=</span>
            <span className="text-emerald-300">
              {'"grid grid-cols-3 gap-6 bg-slate-900/75 backdrop-blur-md rounded-2xl"'}
            </span>
            <span className="text-slate-500">{" />"}</span>
          </div>
          <div>
            <span className="text-slate-400">);</span>
          </div>
        </div>
      </div>
    </AbsoluteFill>
  );
};

export default TailwindEditorial;
