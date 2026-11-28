import React from "react";
import {
  AbsoluteFill,
  Easing,
  Sequence,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";

const METRICS = [
  { label: "PIPELINE", value: "WGPU", accent: "#22d3ee" },
  { label: "BROWSER", value: "0 MB", accent: "#34d399" },
  { label: "LICENSE", value: "APACHE", accent: "#a78bfa" },
];

export const CoreMotion: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();

  const heroProgress = spring({
    frame,
    fps,
    config: { damping: 14, stiffness: 120, mass: 0.9 },
  });

  const titleY = interpolate(heroProgress, [0, 1], [56, 0]);
  const titleOpacity = interpolate(frame, [0, 18], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const ringProgress = interpolate(frame, [8, 70], [0, 1], {
    easing: Easing.out(Easing.cubic),
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const sweepAngle = interpolate(frame, [0, 180], [0, 360]);
  const dashOffset = interpolate(ringProgress, [0, 1], [691, 0]);

  const wavePoints: string[] = [];
  for (let i = 0; i <= 40; i++) {
    const x = 60 + i * 16;
    const phase = frame * 0.14 + i * 0.35;
    const env = Math.sin((i / 40) * Math.PI);
    const y = 140 + Math.sin(phase) * 48 * env + Math.cos(phase * 0.5) * 18 * env;
    wavePoints.push(`${i === 0 ? "M" : "L"} ${x.toFixed(1)} ${y.toFixed(1)}`);
  }
  const wavePath = wavePoints.join(" ");

  return (
    <AbsoluteFill
      style={{
        background:
          "radial-gradient(circle at 75% 30%, rgba(34,211,238,0.16), rgba(6,10,20,0) 50%), radial-gradient(circle at 20% 80%, rgba(168,85,247,0.14), rgba(6,10,20,0) 48%), #050814",
        color: "#f8fafc",
        fontFamily: "Inter, DejaVu Sans, sans-serif",
        padding: 96,
        justifyContent: "space-between",
      }}
    >
      {/* Subtle architectural coordinate grid */}
      <svg
        viewBox={`0 0 ${width} ${height}`}
        width="100%"
        height="100%"
        style={{ position: "absolute", inset: 0, opacity: 0.12 }}
      >
        <defs>
          <linearGradient id="accentBeam" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor="#22d3ee" />
            <stop offset="50%" stopColor="#818cf8" />
            <stop offset="100%" stopColor="#34d399" />
          </linearGradient>
        </defs>
        <line x1="96" y1="0" x2="96" y2={height} stroke="#94a3b8" strokeWidth="1" />
        <line x1={width - 96} y1="0" x2={width - 96} y2={height} stroke="#94a3b8" strokeWidth="1" />
        <line x1="0" y1="120" x2={width} y2="120" stroke="#94a3b8" strokeWidth="1" />
        <line x1="0" y1={height - 120} x2={width} y2={height - 120} stroke="#94a3b8" strokeWidth="1" />
      </svg>

      {/* Top header */}
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
          <div
            style={{
              width: 12,
              height: 12,
              borderRadius: "50%",
              backgroundColor: "#22d3ee",
              boxShadow: "0 0 18px rgba(34,211,238,0.85)",
            }}
          />
          <span
            style={{
              fontFamily: "'JetBrains Mono', monospace",
              fontSize: 20,
              letterSpacing: "0.14em",
              color: "#94a3b8",
              textTransform: "uppercase",
            }}
          >
            BENCHMARK 01 / CORE MOTION ENGINE
          </span>
        </div>
        <div
          style={{
            fontFamily: "'JetBrains Mono', monospace",
            fontSize: 20,
            color: "#38bdf8",
            padding: "8px 16px",
            borderRadius: 999,
            border: "1px solid rgba(56,189,248,0.35)",
            backgroundColor: "rgba(15,23,42,0.65)",
          }}
        >
          {`F ${String(frame).padStart(3, "0")} / 180`}
        </div>
      </div>

      {/* Main split showcase */}
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 64 }}>
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 24,
            maxWidth: 880,
            opacity: titleOpacity,
            transform: `translateY(${titleY}px)`,
          }}
        >
          <div
            style={{
              fontSize: 82,
              fontWeight: 800,
              lineHeight: 1.03,
              letterSpacing: "-0.03em",
              color: "#f8fafc",
            }}
          >
            Deterministic frames at native GPU speed.
          </div>
          <div
            style={{
              fontSize: 28,
              lineHeight: 1.45,
              color: "#94a3b8",
            }}
          >
            Pure spring physics, cubic easing, animated SVG strokes, and sequenced telemetry—zero
            browser dependencies.
          </div>

          <Sequence from={18} layout="none">
            <div style={{ display: "flex", gap: 20, marginTop: 12 }}>
              {METRICS.map((m, i) => {
                const cardPop = spring({
                  frame: Math.max(0, frame - 18 - i * 6),
                  fps,
                  config: { damping: 15, stiffness: 150 },
                });
                return (
                  <div
                    key={m.label}
                    style={{
                      flex: 1,
                      padding: "22px 26px",
                      borderRadius: 16,
                      backgroundColor: "rgba(15,23,42,0.78)",
                      border: "1px solid rgba(148,163,184,0.18)",
                      borderTop: `3px solid ${m.accent}`,
                      transform: `translateY(${interpolate(cardPop, [0, 1], [28, 0])}px)`,
                      opacity: cardPop,
                    }}
                  >
                    <div
                      style={{
                        fontFamily: "'JetBrains Mono', monospace",
                        fontSize: 16,
                        letterSpacing: "0.1em",
                        color: "#94a3b8",
                      }}
                    >
                      {m.label}
                    </div>
                    <div
                      style={{
                        fontSize: 36,
                        fontWeight: 800,
                        color: "#f8fafc",
                        marginTop: 8,
                      }}
                    >
                      {m.value}
                    </div>
                  </div>
                );
              })}
            </div>
          </Sequence>
        </div>

        {/* Animated SVG Orbital Gauge + Signal Wave */}
        <div
          style={{
            width: 560,
            padding: 36,
            borderRadius: 24,
            backgroundColor: "rgba(15,23,42,0.72)",
            border: "1px solid rgba(148,163,184,0.18)",
            boxShadow: "0 24px 60px rgba(0,0,0,0.5)",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: 24,
          }}
        >
          <svg viewBox="0 0 280 280" width={260} height={260}>
            <defs>
              <linearGradient id="ringGrad" x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" stopColor="#22d3ee" />
                <stop offset="100%" stopColor="#a855f7" />
              </linearGradient>
            </defs>
            <circle cx="140" cy="140" r="110" fill="none" stroke="#1e293b" strokeWidth="14" />
            <circle
              cx="140"
              cy="140"
              r="110"
              fill="none"
              stroke="url(#ringGrad)"
              strokeWidth="14"
              strokeLinecap="round"
              strokeDasharray="691"
              strokeDashoffset={dashOffset}
              transform="rotate(-90 140 140)"
            />
            <g transform={`rotate(${sweepAngle} 140 140)`}>
              <circle cx="140" cy="30" r="9" fill="#f8fafc" stroke="#22d3ee" strokeWidth="4" />
            </g>
            <text
              x="140"
              y="134"
              textAnchor="middle"
              fill="#f8fafc"
              fontSize="44"
              fontWeight="800"
            >
              {`${Math.round(ringProgress * 100)}%`}
            </text>
            <text
              x="140"
              y="168"
              textAnchor="middle"
              fill="#94a3b8"
              fontSize="16"
              letterSpacing="2"
            >
              SYNC LOCK
            </text>
          </svg>

          <svg viewBox="0 0 760 220" width="100%" height={140}>
            <defs>
              <linearGradient id="waveStroke" x1="0%" y1="0%" x2="100%" y2="0%">
                <stop offset="0%" stopColor="#22d3ee" />
                <stop offset="50%" stopColor="#818cf8" />
                <stop offset="100%" stopColor="#34d399" />
              </linearGradient>
            </defs>
            <line x1="40" y1="140" x2="720" y2="140" stroke="#1e293b" strokeWidth="2" />
            <path
              d={wavePath}
              fill="none"
              stroke="url(#waveStroke)"
              strokeWidth="5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </div>
      </div>

      {/* Footer progress rail */}
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div
          style={{
            height: 6,
            width: "100%",
            borderRadius: 999,
            backgroundColor: "rgba(148,163,184,0.16)",
            overflow: "hidden",
          }}
        >
          <div
            style={{
              height: "100%",
              width: `${(frame / 180) * 100}%`,
              backgroundImage: "linear-gradient(90deg, #22d3ee, #818cf8, #34d399)",
              borderRadius: 999,
            }}
          />
        </div>
      </div>
    </AbsoluteFill>
  );
};

export default CoreMotion;
