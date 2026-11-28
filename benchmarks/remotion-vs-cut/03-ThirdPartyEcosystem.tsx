import React, { createContext, forwardRef, useContext } from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { loadFont as loadInter } from "@remotion/google-fonts/Inter";
import { loadFont as loadMono } from "@remotion/google-fonts/JetBrainsMono";
import { clsx } from "clsx";
import { twMerge } from "tailwind-merge";
import {
  CheckCircle2,
  Cpu,
  GitBranch,
  Layers,
  Terminal,
  TrendingUp,
  Zap,
} from "lucide-react";

const { fontFamily: sansFamily } = loadInter();
const { fontFamily: monoFamily } = loadMono();

const cn = (...inputs: Array<string | false | null | undefined>) => twMerge(clsx(inputs));

const ThemeContext = createContext({
  accentHex: "#22d3ee",
  surfaceClass: "bg-slate-900/80 border border-white/10",
});

const MetricPill = forwardRef<
  HTMLDivElement,
  { label: string; value: string; active?: boolean; icon: React.ReactNode }
>(({ label, value, active, icon }, _ref) => {
  const theme = useContext(ThemeContext);
  return (
    <div
      className={cn(
        "flex items-center justify-between p-6 rounded-2xl shadow-xl",
        theme.surfaceClass,
        active && "border-cyan-400/60 bg-cyan-950/40"
      )}
    >
      <div className="flex items-center gap-4">
        <div className="p-3 rounded-xl bg-slate-800/90 border border-white/10">{icon}</div>
        <div className="flex flex-col">
          <span className="text-sm uppercase tracking-wider text-slate-400">{label}</span>
          <span className="text-3xl font-bold text-white">{value}</span>
        </div>
      </div>
      <CheckCircle2 size={24} className={active ? "text-cyan-400" : "text-emerald-400"} />
    </div>
  );
});

const SERIES = [18, 26, 31, 44, 52, 68, 74, 89, 96];

export const ThirdPartyEcosystem: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const reveal = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 120 },
  });

  const activeIdx = Math.min(2, Math.floor(frame / 60));

  const chartPts = SERIES.map((v, i) => {
    const x = 40 + i * 95;
    const animV = v * interpolate(frame, [10 + i * 4, 34 + i * 4], [0, 1], {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
    });
    const y = 260 - animV * 2.2;
    return { x, y, v: Math.round(animV) };
  });

  const lineD = chartPts
    .map((pt, i) => `${i === 0 ? "M" : "L"} ${pt.x.toFixed(1)} ${pt.y.toFixed(1)}`)
    .join(" ");
  const areaD = `${lineD} L ${chartPts[chartPts.length - 1].x.toFixed(1)} 260 L 40 260 Z`;

  return (
    <ThemeContext.Provider
      value={{
        accentHex: "#22d3ee",
        surfaceClass: "bg-slate-900/80 backdrop-blur-md border border-white/10",
      }}
    >
      <AbsoluteFill
        className="bg-gradient-to-br from-slate-950 via-slate-900 to-indigo-950 text-white p-20 justify-between"
        style={{ fontFamily: sansFamily }}
      >
        {/* Header with Lucide icons + clsx/twMerge */}
        <div
          className="flex items-center justify-between"
          style={{
            opacity: reveal,
            transform: `translateY(${interpolate(reveal, [0, 1], [24, 0])}px)`,
          }}
        >
          <div className="flex items-center gap-4">
            <div className="p-3 rounded-2xl bg-cyan-500/15 border border-cyan-400/40">
              <Zap size={32} className="text-cyan-400" />
            </div>
            <div className="flex flex-col">
              <span
                className="text-sm uppercase tracking-widest text-cyan-300"
                style={{ fontFamily: monoFamily }}
              >
                Benchmark 03 · Third-Party React Ecosystem
              </span>
              <h1 className="text-5xl font-extrabold tracking-tight text-white">
                lucide-react + clsx + twMerge + Google Fonts + Context
              </h1>
            </div>
          </div>

          <div
            className="flex items-center gap-3 px-5 py-3 rounded-xl bg-slate-900/80 border border-white/10"
            style={{ fontFamily: monoFamily }}
          >
            <Terminal size={20} className="text-emerald-400" />
            <span className="text-base text-slate-200">MCP / JSON-RPC READY</span>
          </div>
        </div>

        {/* Content row: Lucide Metric Cards + Data Chart */}
        <div className="grid grid-cols-2 gap-8 w-full items-stretch">
          <div className="flex flex-col gap-5">
            <MetricPill
              label="Native Render"
              value="12.9 ms/frame"
              active={activeIdx === 0}
              icon={<Cpu size={28} className="text-cyan-400" />}
            />
            <MetricPill
              label="Scene Compositor"
              value="WGPU + Resvg"
              active={activeIdx === 1}
              icon={<Layers size={28} className="text-violet-400" />}
            />
            <MetricPill
              label="Git-Diffable Project"
              value="Atomic Rollback"
              active={activeIdx === 2}
              icon={<GitBranch size={28} className="text-emerald-400" />}
            />
          </div>

          <div className="flex flex-col justify-between p-8 rounded-2xl bg-slate-900/80 border border-white/10 shadow-2xl">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-3">
                <TrendingUp size={26} className="text-cyan-400" />
                <span className="text-2xl font-bold text-white">Throughput Index</span>
              </div>
              <span
                className="px-3 py-1 rounded-full bg-emerald-500/15 text-emerald-300 text-sm font-bold"
                style={{ fontFamily: monoFamily }}
              >
                +96% GPU UTIL
              </span>
            </div>

            <svg viewBox="0 0 840 300" width="100%" height={280}>
              <defs>
                <linearGradient id="areaFill" x1="0%" y1="0%" x2="0%" y2="100%">
                  <stop offset="0%" stopColor="#22d3ee" stopOpacity="0.45" />
                  <stop offset="100%" stopColor="#22d3ee" stopOpacity="0.02" />
                </linearGradient>
              </defs>
              <line x1="40" y1="60" x2="800" y2="60" stroke="#1e293b" strokeWidth="1" />
              <line x1="40" y1="160" x2="800" y2="160" stroke="#1e293b" strokeWidth="1" />
              <line x1="40" y1="260" x2="800" y2="260" stroke="#334155" strokeWidth="2" />
              <path d={areaD} fill="url(#areaFill)" />
              <path
                d={lineD}
                fill="none"
                stroke="#22d3ee"
                strokeWidth="4"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
              {chartPts.map((pt, idx) => (
                <circle
                  key={idx}
                  cx={pt.x}
                  cy={pt.y}
                  r="6"
                  fill="#0f172a"
                  stroke="#22d3ee"
                  strokeWidth="3"
                />
              ))}
            </svg>
          </div>
        </div>

        {/* Footer */}
        <div
          className="flex items-center justify-between text-slate-400 text-lg"
          style={{ fontFamily: monoFamily }}
        >
          <span>Imports verified: lucide-react · clsx · tailwind-merge · @remotion/google-fonts/*</span>
          <span className="text-cyan-400">{`FRAME ${String(frame).padStart(3, "0")} / 180`}</span>
        </div>
      </AbsoluteFill>
    </ThemeContext.Provider>
  );
};

export default ThirdPartyEcosystem;
