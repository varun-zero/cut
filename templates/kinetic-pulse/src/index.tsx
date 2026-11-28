import React from "react";
import {
  AbsoluteFill,
  Composition,
  Easing,
  Folder,
  Sequence,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";

export interface KpiItem {
  label: string;
  value: number;
  decimals: number;
  unit: string;
  delta: string;
}

export interface ChartPoint {
  label: string;
  value: number;
}

export interface KineticPulseProps {
  brandName: string;
  productName: string;
  tagline: string;
  subtitle: string;
  url: string;
  accentColor: string;
  highlightColor: string;
  bgColor: string;
  surfaceColor: string;
  borderColor: string;
  primaryInk: string;
  secondaryInk: string;
  kpis: KpiItem[];
  chartData: ChartPoint[];
}

const DEFAULT_PROPS: KineticPulseProps = {
  brandName: "KINETIC LABS",
  productName: "PULSE ENGINE v4",
  tagline: "Deterministic Compute · Zero Overhead",
  subtitle: "Deterministic GPU Compute · 30 FPS Real-Time Telemetry",
  url: "kineticlabs.dev",
  accentColor: "#30A496",
  highlightColor: "#E0A443",
  bgColor: "#0E0E0D",
  surfaceColor: "#181816",
  borderColor: "#2C2B27",
  primaryInk: "#F2F0EA",
  secondaryInk: "#9F9B92",
  kpis: [
    { label: "P99 LATENCY", value: 12.9, decimals: 1, unit: " ms", delta: "-64%" },
    { label: "THROUGHPUT", value: 148400, decimals: 0, unit: " req/s", delta: "+4.2×" },
    { label: "AVAILABILITY", value: 99.94, decimals: 2, unit: "%", delta: "SLA LOCKED" },
  ],
  chartData: [
    { label: "T-01", value: 42.5 },
    { label: "T-02", value: 58.0 },
    { label: "T-03", value: 51.2 },
    { label: "T-04", value: 67.8 },
    { label: "T-05", value: 74.3 },
    { label: "T-06", value: 81.6 },
    { label: "T-07", value: 94.8 },
    { label: "T-08", value: 88.4 },
  ],
};

const SANS =
  "'Inter', 'SF Pro Display', 'Segoe UI', 'Helvetica Neue', Arial, sans-serif";
const MONO =
  "'JetBrains Mono', 'Fira Code', 'SF Mono', 'Consolas', 'Courier New', monospace";

function seededRandom(seed: number): number {
  let x = (seed ^ 0x9e3779b9) >>> 0;
  x = Math.imul(x ^ (x >>> 16), 0x85ebca6b) >>> 0;
  x = Math.imul(x ^ (x >>> 13), 0xc2b2ae35) >>> 0;
  return ((x ^ (x >>> 16)) >>> 0) / 4294967296;
}

function formatNumber(val: number, decimals: number): string {
  const fixed = val.toFixed(decimals);
  const parts = fixed.split(".");
  parts[0] = parts[0].replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return parts.join(".");
}

function formatSmpte(frame: number, fps: number): string {
  const totalSec = Math.floor(frame / fps);
  const ff = frame % fps;
  const ss = totalSec % 60;
  const mm = Math.floor(totalSec / 60) % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `00:${pad(mm)}:${pad(ss)}:${pad(ff)}`;
}

// ============================================================================
// PERSISTENT TELEMETRY HUD (Scenes 1–4, frames 0–495)
// ============================================================================
const TelemetryHud: React.FC<{
  frame: number;
  fps: number;
  props: KineticPulseProps;
}> = ({ frame, fps, props }) => {
  const hudOpacity = interpolate(frame, [480, 495], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  if (hudOpacity <= 0.01) return null;

  const progressPct = interpolate(frame, [0, 599], [0, 100], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const pulseDot = 0.55 + 0.45 * Math.sin((frame / 15) * Math.PI * 2);

  return (
    <AbsoluteFill style={{ pointerEvents: "none", opacity: hudOpacity }}>
      {/* Top Bar */}
      <div
        style={{
          position: "absolute",
          top: 32,
          left: 56,
          right: 56,
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          fontFamily: MONO,
          fontVariantNumeric: "tabular-nums",
          fontSize: 15,
          letterSpacing: "0.1em",
          color: props.secondaryInk,
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
          <div
            style={{
              width: 8,
              height: 8,
              borderRadius: "50%",
              backgroundColor: props.accentColor,
              opacity: pulseDot,
            }}
          />
          <span style={{ color: props.primaryInk, fontWeight: 600 }}>
            {props.brandName}
          </span>
          <span>//</span>
          <span style={{ color: props.accentColor }}>{props.productName}</span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 24 }}>
          <span>{formatSmpte(frame, fps)}</span>
          <span style={{ color: props.primaryInk }}>
            F{String(frame).padStart(3, "0")} / 600
          </span>
        </div>
      </div>

      {/* Bottom Progress Hairline */}
      <div
        style={{
          position: "absolute",
          bottom: 28,
          left: 56,
          right: 56,
          height: 2,
          backgroundColor: props.borderColor,
          overflow: "hidden",
        }}
      >
        <div
          style={{
            width: `${progressPct}%`,
            height: "100%",
            backgroundColor: props.accentColor,
          }}
        />
      </div>
    </AbsoluteFill>
  );
};

// ============================================================================
// SCENE 1 — ARCHITECTURAL GRID & KINETIC TITLE (Frames 0–120)
// ============================================================================
const Scene1Title: React.FC<{ props: KineticPulseProps }> = ({ props }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const camScale = interpolate(frame, [0, 120], [1.0, 1.04], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });

  const sceneOutOpacity = interpolate(frame, [105, 120], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const sceneOutX = interpolate(frame, [105, 120], [0, -140], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });

  const cols = 12;
  const rows = 8;

  const lines = ["ZERO-LATENCY", "PIPELINE ENGINE", "BUILT FOR SCALE."];

  const barSpring = spring({
    frame: Math.max(0, frame - 36),
    fps,
    config: { damping: 18, stiffness: 160, mass: 1 },
  });

  const subtitleOpacity = interpolate(frame, [40, 56], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        opacity: sceneOutOpacity,
        transform: `translateX(${sceneOutX}px) scale(${camScale})`,
      }}
    >
      {/* 12x8 Architectural Coordinate Grid */}
      <svg
        width={1920}
        height={1080}
        viewBox="0 0 1920 1080"
        style={{ position: "absolute", inset: 0 }}
      >
        {Array.from({ length: cols + 1 }).map((_, i) => {
          const distFromCenter = Math.abs(i - cols / 2) / (cols / 2);
          const draw = interpolate(
            frame,
            [distFromCenter * 12, distFromCenter * 12 + 16],
            [0, 1],
            { extrapolateLeft: "clamp", extrapolateRight: "clamp" }
          );
          const x = (i / cols) * 1920;
          const halfH = 540 * draw;
          return (
            <line
              key={`v-${i}`}
              x1={x}
              y1={540 - halfH}
              x2={x}
              y2={540 + halfH}
              stroke={props.borderColor}
              strokeWidth={1}
              opacity={0.7}
            />
          );
        })}
        {Array.from({ length: rows + 1 }).map((_, j) => {
          const distFromCenter = Math.abs(j - rows / 2) / (rows / 2);
          const draw = interpolate(
            frame,
            [distFromCenter * 12, distFromCenter * 12 + 16],
            [0, 1],
            { extrapolateLeft: "clamp", extrapolateRight: "clamp" }
          );
          const y = (j / rows) * 1080;
          const halfW = 960 * draw;
          return (
            <line
              key={`h-${j}`}
              x1={960 - halfW}
              y1={y}
              x2={960 + halfW}
              y2={y}
              stroke={props.borderColor}
              strokeWidth={1}
              opacity={0.7}
            />
          );
        })}
        {/* Intersection Crosshairs (+) */}
        {Array.from({ length: cols - 1 }).map((_, ci) =>
          Array.from({ length: rows - 1 }).map((__, ri) => {
            const x = ((ci + 1) / cols) * 1920;
            const y = ((ri + 1) / rows) * 1080;
            const crossOp = interpolate(frame, [18, 30], [0, 0.55], {
              extrapolateLeft: "clamp",
              extrapolateRight: "clamp",
            });
            return (
              <g key={`c-${ci}-${ri}`} opacity={crossOp}>
                <line
                  x1={x - 5}
                  y1={y}
                  x2={x + 5}
                  y2={y}
                  stroke={props.secondaryInk}
                  strokeWidth={1}
                />
                <line
                  x1={x}
                  y1={y - 5}
                  x2={x}
                  y2={y + 5}
                  stroke={props.secondaryInk}
                  strokeWidth={1}
                />
              </g>
            );
          })
        )}
      </svg>

      {/* Center Hero Reveal */}
      <AbsoluteFill
        style={{
          justifyContent: "center",
          alignItems: "center",
          padding: "0 140px",
        }}
      >
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            alignItems: "flex-start",
            width: 1240,
          }}
        >
          {lines.map((line, idx) => {
            const start = 14 + idx * 6;
            const s = spring({
              frame: Math.max(0, frame - start),
              fps,
              config: { damping: 18, stiffness: 160, mass: 1 },
            });
            const yOffset = (1 - s) * 110;
            return (
              <div
                key={line}
                style={{
                  overflow: "hidden",
                  height: 112,
                  display: "flex",
                  alignItems: "center",
                }}
              >
                <div
                  style={{
                    fontFamily: SANS,
                    fontSize: 96,
                    fontWeight: 800,
                    letterSpacing: "-0.03em",
                    lineHeight: 1.05,
                    color: idx === 2 ? props.accentColor : props.primaryInk,
                    transform: `translateY(${yOffset}px)`,
                  }}
                >
                  {line}
                </div>
              </div>
            );
          })}

          {/* Subtitle with Spring-Animated Accent Bar */}
          <div
            style={{
              marginTop: 32,
              display: "flex",
              alignItems: "center",
              gap: 20,
            }}
          >
            <div
              style={{
                width: 6,
                height: 32,
                backgroundColor: props.accentColor,
                transform: `scaleY(${barSpring})`,
                transformOrigin: "bottom",
              }}
            />
            <div
              style={{
                width: `${barSpring * 64}px`,
                height: 2,
                backgroundColor: props.accentColor,
              }}
            />
            <div
              style={{
                fontFamily: MONO,
                fontSize: 20,
                letterSpacing: "0.06em",
                color: props.secondaryInk,
                opacity: subtitleOpacity,
              }}
            >
              {props.subtitle}
            </div>
          </div>
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};

// ============================================================================
// SCENE 2 — DATA-DRIVEN TELEMETRY & ANIMATED CHARTS (Frames 105–255)
// ============================================================================
const Scene2Telemetry: React.FC<{ props: KineticPulseProps }> = ({ props }) => {
  const frame = useCurrentFrame(); // local 0..150 (global 105..255)
  const { fps } = useVideoConfig();

  const enterX = interpolate(frame, [0, 15], [220, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });
  const enterScale = interpolate(frame, [0, 15], [0.97, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });
  const enterOpacity = interpolate(frame, [0, 12], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const exitOpacity = interpolate(frame, [135, 150], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const maxVal = Math.max(...props.chartData.map((d) => d.value), 100);
  const chartW = 1660;
  const chartH = 340;
  const barCount = props.chartData.length;
  const slotW = chartW / barCount;
  const barW = 110;

  // Trendline draw progress (global 140..195 -> local 35..90)
  const lineDraw = interpolate(frame, [35, 90], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });

  // Peak badge (global 195 -> local 90)
  const peakSpring = spring({
    frame: Math.max(0, frame - 90),
    fps,
    config: { damping: 16, stiffness: 170, mass: 1 },
  });

  const peakIndex = props.chartData.reduce(
    (best, cur, idx, arr) => (cur.value > arr[best].value ? idx : best),
    0
  );

  const points = props.chartData.map((d, i) => {
    const x = i * slotW + slotW / 2;
    const y = chartH - (d.value / maxVal) * (chartH - 40);
    return { x, y, ...d };
  });

  const pathD = points
    .map((p, i) => `${i === 0 ? "M" : "L"} ${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
    .join(" ");

  return (
    <AbsoluteFill
      style={{
        opacity: enterOpacity * exitOpacity,
        transform: `translateX(${enterX}px) scale(${enterScale})`,
        padding: "88px 56px 64px 56px",
        display: "flex",
        flexDirection: "column",
        gap: 28,
      }}
    >
      {/* Top Row: 3 KPI Metric Cards */}
      <div style={{ display: "flex", gap: 24, height: 220 }}>
        {props.kpis.map((kpi, idx) => {
          const s = spring({
            frame: Math.max(0, frame - (10 + idx * 5)),
            fps,
            config: { damping: 18, stiffness: 160, mass: 1 },
          });
          const countProgress = interpolate(
            frame,
            [12 + idx * 5, 52 + idx * 5],
            [0, 1],
            {
              extrapolateLeft: "clamp",
              extrapolateRight: "clamp",
              easing: Easing.out(Easing.cubic),
            }
          );
          const currentVal = kpi.value * countProgress;
          return (
            <div
              key={kpi.label}
              style={{
                flex: 1,
                backgroundColor: props.surfaceColor,
                border: `1px solid ${props.borderColor}`,
                borderRadius: 12,
                padding: "28px 32px",
                display: "flex",
                flexDirection: "column",
                justifyContent: "space-between",
                transform: `translateY(${(1 - s) * 28}px)`,
                opacity: s,
              }}
            >
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <span
                  style={{
                    fontFamily: MONO,
                    fontSize: 15,
                    letterSpacing: "0.1em",
                    color: props.secondaryInk,
                  }}
                >
                  {kpi.label}
                </span>
                <span
                  style={{
                    fontFamily: MONO,
                    fontVariantNumeric: "tabular-nums",
                    fontSize: 14,
                    fontWeight: 700,
                    color: props.accentColor,
                    backgroundColor: "rgba(48, 164, 150, 0.12)",
                    padding: "4px 10px",
                    borderRadius: 6,
                  }}
                >
                  {kpi.delta}
                </span>
              </div>

              <div
                style={{
                  fontFamily: MONO,
                  fontVariantNumeric: "tabular-nums",
                  fontSize: 58,
                  fontWeight: 700,
                  color: props.primaryInk,
                  letterSpacing: "-0.02em",
                }}
              >
                {formatNumber(currentVal, kpi.decimals)}
                <span style={{ fontSize: 28, color: props.secondaryInk }}>
                  {kpi.unit}
                </span>
              </div>
            </div>
          );
        })}
      </div>

      {/* Bottom Panel: Dual-Layer Animated Chart */}
      <div
        style={{
          flex: 1,
          backgroundColor: props.surfaceColor,
          border: `1px solid ${props.borderColor}`,
          borderRadius: 12,
          padding: "28px 40px",
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          position: "relative",
        }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <span
            style={{
              fontFamily: SANS,
              fontSize: 22,
              fontWeight: 600,
              color: props.primaryInk,
            }}
          >
            PIPELINE EFFICIENCY & THROUGHPUT DISTRIBUTION
          </span>
          <span
            style={{
              fontFamily: MONO,
              fontSize: 14,
              color: props.secondaryInk,
            }}
          >
            8-STAGE BENCHMARK // TABULAR TELEMETRY
          </span>
        </div>

        <div style={{ position: "relative", width: chartW, height: chartH + 46 }}>
          {/* Bars */}
          {points.map((p, idx) => {
            const barS = spring({
              frame: Math.max(0, frame - (18 + idx * 3)),
              fps,
              config: { damping: 17, stiffness: 155, mass: 1 },
            });
            const barH = (p.value / maxVal) * (chartH - 40) * barS;
            const isPeak = idx === peakIndex;
            return (
              <React.Fragment key={p.label}>
                <div
                  style={{
                    position: "absolute",
                    left: p.x - barW / 2,
                    bottom: 46,
                    width: barW,
                    height: Math.max(0, barH),
                    backgroundColor: isPeak
                      ? props.accentColor
                      : "rgba(242, 240, 234, 0.14)",
                    borderTop: `3px solid ${
                      isPeak ? props.highlightColor : props.accentColor
                    }`,
                    borderRadius: "4px 4px 0 0",
                  }}
                />
                <div
                  style={{
                    position: "absolute",
                    left: p.x - barW / 2,
                    bottom: 46 + Math.max(0, barH) + 8,
                    width: barW,
                    textAlign: "center",
                    fontFamily: MONO,
                    fontVariantNumeric: "tabular-nums",
                    fontSize: 15,
                    fontWeight: 600,
                    color: isPeak ? props.highlightColor : props.primaryInk,
                    opacity: barS,
                  }}
                >
                  {p.value.toFixed(1)}%
                </div>
                <div
                  style={{
                    position: "absolute",
                    left: p.x - barW / 2,
                    bottom: 12,
                    width: barW,
                    textAlign: "center",
                    fontFamily: MONO,
                    fontSize: 14,
                    color: props.secondaryInk,
                  }}
                >
                  {p.label}
                </div>
              </React.Fragment>
            );
          })}

          {/* SVG Trendline Spline */}
          <svg
            width={chartW}
            height={chartH}
            style={{ position: "absolute", left: 0, top: 0, overflow: "visible" }}
          >
            <path
              d={pathD}
              fill="none"
              stroke={props.highlightColor}
              strokeWidth={3}
              strokeDasharray={2200}
              strokeDashoffset={2200 * (1 - lineDraw)}
            />
            {points.map((p, idx) => {
              const nodeThreshold = idx / (points.length - 1);
              const nodeVis = lineDraw >= nodeThreshold ? 1 : 0;
              return (
                <circle
                  key={`node-${p.label}`}
                  cx={p.x}
                  cy={p.y}
                  r={idx === peakIndex ? 7 : 5}
                  fill={props.bgColor}
                  stroke={props.highlightColor}
                  strokeWidth={3}
                  opacity={nodeVis}
                />
              );
            })}
          </svg>

          {/* Peak Callout Badge */}
          {points[peakIndex] && (
            <div
              style={{
                position: "absolute",
                left: points[peakIndex].x - 140,
                top: Math.max(0, points[peakIndex].y - 68),
                backgroundColor: props.bgColor,
                border: `1px solid ${props.highlightColor}`,
                borderRadius: 8,
                padding: "8px 14px",
                fontFamily: MONO,
                fontVariantNumeric: "tabular-nums",
                fontSize: 14,
                fontWeight: 700,
                color: props.highlightColor,
                transform: `scale(${peakSpring})`,
                opacity: peakSpring,
                whiteSpace: "nowrap",
              }}
            >
              PEAK: {points[peakIndex].value.toFixed(1)}% EFFICIENCY
            </div>
          )}
        </div>
      </div>
    </AbsoluteFill>
  );
};

// ============================================================================
// SCENE 3 — LIVE CODE WALKTHROUGH & FOCUS SPOTLIGHT (Frames 240–375)
// ============================================================================
const CODE_LINES = [
  'import { PulseEngine, Graph } from "@kinetic/pulse";',
  "",
  "const engine = new PulseEngine({",
  '  mode: "deterministic", fp16: true, workers: 16',
  "});",
  "",
  "const dag = Graph.compile([",
  '  { stage: "ingest", zeroCopy: true },',
  '  { stage: "dispatch", target: "gpu-0" }',
  "]);",
  "await engine.execute(dag, { frameBudgetMs: 12.9 });",
  "// 100% deterministic · zero allocation overhead",
];

const Scene3Code: React.FC<{ props: KineticPulseProps }> = ({ props }) => {
  const frame = useCurrentFrame(); // local 0..135 (global 240..375)
  const { fps } = useVideoConfig();

  const enterOpacity = interpolate(frame, [0, 15], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const enterScale = interpolate(frame, [0, 15], [0.94, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });
  const exitOpacity = interpolate(frame, [120, 135], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Spotlight phases (global 295..320, 320..345, 345..370 -> local 55..80, 80..105, 105..130)
  const phase =
    frame < 55 ? 0 : frame < 80 ? 1 : frame < 105 ? 2 : 3;

  const spotlightRanges: Record<number, [number, number]> = {
    0: [-1, -1],
    1: [2, 3], // Lines 3-4 (0-indexed 2..3)
    2: [5, 7], // Lines 6-8 (0-indexed 5..7)
    3: [9, 10], // Lines 10-11 (0-indexed 9..10)
  };
  const [spotStart, spotEnd] = spotlightRanges[phase];

  const logs = [
    { label: "[OK] Schema Validated", triggerFrame: 58 },
    { label: "[OK] DAG Compiled (1.4ms)", triggerFrame: 83 },
    { label: "[OK] Zero-Copy Dispatch", triggerFrame: 108 },
  ];

  return (
    <AbsoluteFill
      style={{
        opacity: enterOpacity * exitOpacity,
        transform: `scale(${enterScale})`,
        padding: "96px 56px 72px 56px",
        display: "flex",
        flexDirection: "row",
        gap: 32,
      }}
    >
      {/* Left 62%: Code Editor Window */}
      <div
        style={{
          width: "62%",
          backgroundColor: props.surfaceColor,
          border: `1px solid ${props.borderColor}`,
          borderRadius: 12,
          overflow: "hidden",
          display: "flex",
          flexDirection: "column",
        }}
      >
        <div
          style={{
            height: 48,
            borderBottom: `1px solid ${props.borderColor}`,
            padding: "0 20px",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            fontFamily: MONO,
            fontSize: 14,
            color: props.secondaryInk,
          }}
        >
          <span>engine.ts</span>
          <span style={{ color: props.accentColor }}>TypeScript · Strict</span>
        </div>

        <div
          style={{
            padding: "28px 24px",
            display: "flex",
            flexDirection: "column",
            gap: 10,
            position: "relative",
          }}
        >
          {CODE_LINES.map((line, idx) => {
            const reveal = interpolate(
              frame,
              [10 + idx * 3.5, 16 + idx * 3.5],
              [0, 1],
              { extrapolateLeft: "clamp", extrapolateRight: "clamp" }
            );
            const isSpotlighted =
              phase === 0 || (idx >= spotStart && idx <= spotEnd);
            const lineOpacity = reveal * (isSpotlighted ? 1 : 0.35);

            const isComment = line.trim().startsWith("//");
            return (
              <div
                key={idx}
                style={{
                  display: "flex",
                  alignItems: "center",
                  height: 44,
                  padding: "0 14px",
                  borderRadius: 6,
                  backgroundColor:
                    phase > 0 && isSpotlighted
                      ? "rgba(48, 164, 150, 0.14)"
                      : "transparent",
                  borderLeft:
                    phase > 0 && isSpotlighted
                      ? `3px solid ${props.accentColor}`
                      : "3px solid transparent",
                  opacity: lineOpacity,
                  fontFamily: MONO,
                  fontVariantNumeric: "tabular-nums",
                  fontSize: 21,
                }}
              >
                <span
                  style={{
                    width: 42,
                    color: props.secondaryInk,
                    fontSize: 16,
                  }}
                >
                  {String(idx + 1).padStart(2, "0")}
                </span>
                <span
                  style={{
                    color: isComment ? props.secondaryInk : props.primaryInk,
                    whiteSpace: "pre",
                  }}
                >
                  {line}
                </span>
              </div>
            );
          })}
        </div>
      </div>

      {/* Right 34%: Live Execution Log Panel */}
      <div
        style={{
          flex: 1,
          backgroundColor: props.surfaceColor,
          border: `1px solid ${props.borderColor}`,
          borderRadius: 12,
          padding: 32,
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
        }}
      >
        <div>
          <div
            style={{
              fontFamily: MONO,
              fontSize: 14,
              letterSpacing: "0.1em",
              color: props.secondaryInk,
              marginBottom: 24,
            }}
          >
            EXECUTION TELEMETRY
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
            {logs.map((log) => {
              const s = spring({
                frame: Math.max(0, frame - log.triggerFrame),
                fps,
                config: { damping: 18, stiffness: 160, mass: 1 },
              });
              return (
                <div
                  key={log.label}
                  style={{
                    padding: "20px 22px",
                    backgroundColor: props.bgColor,
                    border: `1px solid ${
                      s > 0.5 ? props.accentColor : props.borderColor
                    }`,
                    borderRadius: 8,
                    fontFamily: MONO,
                    fontSize: 18,
                    color: s > 0.5 ? props.primaryInk : props.secondaryInk,
                    opacity: 0.25 + 0.75 * s,
                    transform: `translateX(${(1 - s) * 18}px)`,
                  }}
                >
                  {log.label}
                </div>
              );
            })}
          </div>
        </div>

        <div
          style={{
            fontFamily: MONO,
            fontVariantNumeric: "tabular-nums",
            fontSize: 15,
            color: props.accentColor,
            borderTop: `1px solid ${props.borderColor}`,
            paddingTop: 18,
          }}
        >
          STATUS: {phase === 3 ? "PIPELINE ACTIVE" : "COMPILING GRAPH..."}
        </div>
      </div>
    </AbsoluteFill>
  );
};

// ============================================================================
// SCENE 4 — SPLIT-SCREEN BEFORE/AFTER + LOWER THIRD (Frames 360–495)
// ============================================================================
const Scene4Split: React.FC<{ props: KineticPulseProps }> = ({ props }) => {
  const frame = useCurrentFrame(); // local 0..135 (global 360..495)
  const { fps } = useVideoConfig();

  const curtain = interpolate(frame, [0, 15], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: Easing.out(Easing.cubic),
  });
  const exitOpacity = interpolate(frame, [120, 135], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Divider sweeps 20% -> 80% -> 50% across local 15..105
  const dividerPct =
    frame < 15
      ? 20
      : frame < 60
      ? interpolate(frame, [15, 60], [20, 80], {
          easing: Easing.inOut(Easing.cubic),
        })
      : frame < 105
      ? interpolate(frame, [60, 105], [80, 50], {
          easing: Easing.inOut(Easing.cubic),
        })
      : 50;

  const dividerX = (dividerPct / 100) * 1920;

  // Lower-third (global 390..480 -> local 30..120)
  const ltSlide = spring({
    frame: Math.max(0, frame - 30),
    fps,
    config: { damping: 18, stiffness: 150, mass: 1 },
  });
  const ltOut = interpolate(frame, [108, 120], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const pulseOffset = (frame * 14) % 400;

  return (
    <AbsoluteFill
      style={{
        opacity: curtain * exitOpacity,
      }}
    >
      {/* Left Side: BEFORE: LEGACY CPU */}
      <AbsoluteFill style={{ backgroundColor: "#141210" }}>
        <div
          style={{
            position: "absolute",
            top: 110,
            left: 72,
            fontFamily: MONO,
            fontSize: 18,
            fontWeight: 700,
            color: props.highlightColor,
            letterSpacing: "0.08em",
          }}
        >
          BEFORE: LEGACY CPU // 142.0 ms
        </div>

        {/* Cluttered Wireframe + Bottleneck */}
        <svg width={1920} height={1080} style={{ position: "absolute", inset: 0 }}>
          {[0, 1, 2, 3, 4].map((i) => {
            const jitter = (seededRandom(frame * 13 + i) - 0.5) * 14;
            const y = 320 + i * 90 + jitter;
            return (
              <g key={i}>
                <line
                  x1={180}
                  y1={y}
                  x2={1740}
                  y2={y + (i % 2 === 0 ? 40 : -40)}
                  stroke={props.highlightColor}
                  strokeWidth={2}
                  opacity={0.45}
                  strokeDasharray="8 6"
                />
                <circle
                  cx={480 + i * 160}
                  cy={y}
                  r={14}
                  fill="#B91C1C"
                  opacity={0.85}
                />
              </g>
            );
          })}
        </svg>
      </AbsoluteFill>

      {/* Right Side: AFTER: PULSE GPU (clipped to right of divider) */}
      <AbsoluteFill
        style={{
          backgroundColor: props.bgColor,
          clipPath: `inset(0 0 0 ${dividerX}px)`,
        }}
      >
        <div
          style={{
            position: "absolute",
            top: 110,
            right: 72,
            fontFamily: MONO,
            fontSize: 18,
            fontWeight: 700,
            color: props.accentColor,
            letterSpacing: "0.08em",
          }}
        >
          AFTER: PULSE GPU // 12.9 ms
        </div>

        <svg width={1920} height={1080} style={{ position: "absolute", inset: 0 }}>
          {[0, 1, 2, 3, 4].map((i) => {
            const y = 340 + i * 80;
            return (
              <g key={i}>
                <line
                  x1={140}
                  y1={y}
                  x2={1780}
                  y2={y}
                  stroke={props.accentColor}
                  strokeWidth={2}
                  opacity={0.55}
                />
                <rect
                  x={200 + pulseOffset + i * 120}
                  y={y - 6}
                  width={48}
                  height={12}
                  rx={6}
                  fill={props.accentColor}
                />
              </g>
            );
          })}
        </svg>
      </AbsoluteFill>

      {/* Animated Vertical Divider & Handle */}
      <div
        style={{
          position: "absolute",
          left: dividerX - 1,
          top: 0,
          bottom: 0,
          width: 2,
          backgroundColor: props.primaryInk,
        }}
      >
        <div
          style={{
            position: "absolute",
            top: "50%",
            left: -26,
            width: 54,
            height: 54,
            borderRadius: "50%",
            backgroundColor: props.surfaceColor,
            border: `2px solid ${props.primaryInk}`,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontFamily: MONO,
            fontVariantNumeric: "tabular-nums",
            fontSize: 13,
            fontWeight: 700,
            color: props.primaryInk,
            transform: "translateY(-50%)",
          }}
        >
          {Math.round(dividerPct)}%
        </div>
      </div>

      {/* Broadcast-Grade Lower-Third Overlay */}
      <div
        style={{
          position: "absolute",
          left: 56,
          bottom: 76,
          display: "flex",
          alignItems: "stretch",
          backgroundColor: "rgba(24, 24, 22, 0.92)",
          border: `1px solid ${props.borderColor}`,
          borderRadius: 8,
          overflow: "hidden",
          transform: `translateX(${(1 - ltSlide) * -420}px)`,
          opacity: ltSlide * ltOut,
        }}
      >
        <div style={{ width: 6, backgroundColor: props.accentColor }} />
        <div style={{ padding: "14px 24px" }}>
          <div
            style={{
              fontFamily: MONO,
              fontSize: 13,
              fontWeight: 700,
              color: props.accentColor,
              letterSpacing: "0.12em",
            }}
          >
            BENCHMARK SUITE 04
          </div>
          <div
            style={{
              fontFamily: SANS,
              fontSize: 20,
              fontWeight: 600,
              color: props.primaryInk,
              marginTop: 4,
            }}
          >
            1080p Linear-Light Multi-Pass Composite
          </div>
        </div>
      </div>
    </AbsoluteFill>
  );
};

// ============================================================================
// SCENE 5 — GEOMETRIC LOGO ASSEMBLY & FINAL LOCKUP (Frames 480–600)
// ============================================================================
const Scene5Logo: React.FC<{ props: KineticPulseProps }> = ({ props }) => {
  const frame = useCurrentFrame(); // local 0..120 (global 480..600)
  const { fps } = useVideoConfig();

  const fadeOut = interpolate(frame, [105, 119], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // 6 Geometric Primitives flying in from radial positions (local 10..50)
  const primitives = [
    { startX: -260, startY: -180, rot: -45, x: -36, y: -36, w: 24, h: 72 },
    { startX: 260, startY: -180, rot: 45, x: 12, y: -36, w: 24, h: 72 },
    { startX: -300, startY: 0, rot: -90, x: -52, y: -12, w: 48, h: 24 },
    { startX: 300, startY: 0, rot: 90, x: 4, y: -12, w: 48, h: 24 },
    { startX: -220, startY: 220, rot: 30, x: -36, y: 18, w: 32, h: 20 },
    { startX: 220, startY: 220, rot: -30, x: 4, y: 18, w: 32, h: 20 },
  ];

  const lockupSpring = spring({
    frame: Math.max(0, frame - 45),
    fps,
    config: { damping: 18, stiffness: 150, mass: 1 },
  });

  return (
    <AbsoluteFill
      style={{
        justifyContent: "center",
        alignItems: "center",
        opacity: fadeOut,
      }}
    >
      {/* Monogram Emblem */}
      <div style={{ position: "relative", width: 160, height: 140 }}>
        {primitives.map((p, idx) => {
          const s = spring({
            frame: Math.max(0, frame - (10 + idx * 4)),
            fps,
            config: { damping: 17, stiffness: 160, mass: 1 },
          });
          const curX = interpolate(s, [0, 1], [p.startX, p.x]);
          const curY = interpolate(s, [0, 1], [p.startY, p.y]);
          const curRot = interpolate(s, [0, 1], [p.rot, 0]);
          return (
            <div
              key={idx}
              style={{
                position: "absolute",
                left: 80 + curX,
                top: 70 + curY,
                width: p.w,
                height: p.h,
                backgroundColor:
                  idx % 2 === 0 ? props.primaryInk : props.accentColor,
                borderRadius: 3,
                transform: `rotate(${curRot}deg)`,
                opacity: s,
              }}
            />
          );
        })}
      </div>

      {/* Lockup Text */}
      <div
        style={{
          marginTop: 28,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          gap: 14,
          opacity: lockupSpring,
          transform: `translateY(${(1 - lockupSpring) * 24}px)`,
        }}
      >
        <div
          style={{
            fontFamily: SANS,
            fontSize: 64,
            fontWeight: 800,
            letterSpacing: "-0.02em",
            color: props.primaryInk,
          }}
        >
          {props.productName}
        </div>
        <div
          style={{
            fontFamily: SANS,
            fontSize: 24,
            color: props.secondaryInk,
          }}
        >
          {props.tagline}
        </div>
        <div
          style={{
            marginTop: 12,
            padding: "8px 22px",
            borderRadius: 999,
            border: `1px solid ${props.accentColor}`,
            backgroundColor: "rgba(48, 164, 150, 0.12)",
            fontFamily: MONO,
            fontSize: 16,
            fontWeight: 600,
            color: props.accentColor,
          }}
        >
          {props.url}
        </div>
      </div>
    </AbsoluteFill>
  );
};

// ============================================================================
// MAIN COMPOSITION
// ============================================================================
export const KineticPulseVideo: React.FC<KineticPulseProps> = (rawProps) => {
  const props = { ...DEFAULT_PROPS, ...rawProps };
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  // Subtle deterministic radial vignette
  return (
    <AbsoluteFill style={{ backgroundColor: props.bgColor }}>
      <Sequence from={0} durationInFrames={120} name="Scene1_Title">
        <Scene1Title props={props} />
      </Sequence>

      <Sequence from={105} durationInFrames={150} name="Scene2_Telemetry">
        <Scene2Telemetry props={props} />
      </Sequence>

      <Sequence from={240} durationInFrames={135} name="Scene3_Code">
        <Scene3Code props={props} />
      </Sequence>

      <Sequence from={360} durationInFrames={135} name="Scene4_Split">
        <Scene4Split props={props} />
      </Sequence>

      <Sequence from={480} durationInFrames={120} name="Scene5_Logo">
        <Scene5Logo props={props} />
      </Sequence>

      <TelemetryHud frame={frame} fps={fps} props={props} />
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="ProductLaunch">
    <Composition
      id="KineticPulse"
      component={KineticPulseVideo}
      durationInFrames={600}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={DEFAULT_PROPS}
      schema={{
        type: "object",
        required: ["brandName", "productName", "accentColor"],
        properties: {
          brandName: { type: "string", minLength: 1, maxLength: 60 },
          productName: { type: "string", minLength: 1, maxLength: 60 },
          tagline: { type: "string", minLength: 1, maxLength: 100 },
          subtitle: { type: "string", minLength: 1, maxLength: 120 },
          url: { type: "string", minLength: 1, maxLength: 80 },
          accentColor: { type: "color" },
          highlightColor: { type: "color" },
          bgColor: { type: "color" },
        },
      }}
    />
  </Folder>
);
