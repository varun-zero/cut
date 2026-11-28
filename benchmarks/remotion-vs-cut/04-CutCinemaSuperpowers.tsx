import React from "react";
import {
  AbsoluteFill,
  interpolate,
  interpolateColors,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import {
  CameraRig,
  GlowOrb,
  GridBackdrop,
  KineticText,
  Particles,
  PostProcess,
} from "cut/fx";
import { loadFont } from "@remotion/google-fonts/SpaceGrotesk";
import { Cpu, Film, Sparkles } from "lucide-react";

const { fontFamily } = loadFont();

export const CutCinemaSuperpowers: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const camZoom = interpolate(frame, [0, 180], [1.0, 1.07], {
    extrapolateRight: "clamp",
  });
  const impactShake = interpolate(frame, [28, 34, 48], [0, 0.55, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const cardTilt = interpolate(frame, [0, 90, 180], [-8, 6, -4]);
  const accentHex = interpolateColors(
    frame,
    [0, 90, 180],
    ["#22d3ee", "#a855f7", "#f43f5e"],
    { colorSpace: "hsl" }
  );
  const badgePop = spring({
    frame: frame - 10,
    fps,
    config: { damping: 14, stiffness: 170 },
  });

  return (
    <PostProcess
      bloom={0.68}
      bloomThreshold={0.66}
      bloomRadius={12}
      chromaticAberration={2.0}
      vignette={0.42}
      grain={0.07}
      contrast={1.08}
      saturation={1.12}
    >
      <AbsoluteFill
        className="bg-slate-950 text-white overflow-hidden"
        style={{ fontFamily }}
      >
        <CameraRig zoom={camZoom} shake={impactShake} seed="cut-hero-cam">
          <GridBackdrop cellSize={72} color="rgba(148,163,184,0.08)" />
          <GlowOrb color={accentHex} size={760} x="24%" y="28%" opacity={0.42} pulseSpeed={0.35} />
          <GlowOrb color="#ec4899" size={620} x="78%" y="72%" opacity={0.34} pulseSpeed={0.25} />

          <Particles
            mode="bokeh"
            count={28}
            seed="hero-bokeh"
            colors={["#38bdf8", "#a855f7", "#f472b6"]}
            minSize={8}
            maxSize={22}
            glow={0.9}
          />
          <Particles
            mode="embers"
            count={48}
            seed="hero-embers"
            colors={["#38bdf8", "#f43f5e", "#fde047"]}
            minSize={1.8}
            maxSize={4.8}
            speed={1.2}
            glow={1.1}
          />

          <div className="flex flex-col items-center justify-center w-full h-full px-24 gap-10">
            <div
              className="flex flex-row items-center gap-3 px-5 py-2 rounded-full border border-white/15 bg-white/5 backdrop-blur-md"
              style={{
                opacity: badgePop,
                transform: `scale(${0.86 + badgePop * 0.14})`,
              }}
            >
              <Film size={18} color={accentHex} />
              <span className="text-sm font-semibold tracking-widest uppercase text-slate-200">
                CUT NATIVE CINEMA ENGINE · ZERO CHROME
              </span>
            </div>

            <KineticText
              text="Cinema-Grade Motion Graphics in Native Rust"
              by="word"
              preset="slideUp"
              stagger={4}
              delay={12}
              gradient="linear-gradient(90deg, #ffffff 0%, #38bdf8 48%, #f472b6 100%)"
              className="justify-center text-center text-7xl font-black tracking-tight max-w-5xl"
            />

            <div className="grid grid-cols-3 gap-6 w-full max-w-5xl">
              {[
                {
                  title: "Native Bloom & CA",
                  metric: "1-Tag PostProcess",
                  desc: "Luminance-thresholded glow, radial RGB split, film grain & vignette.",
                  icon: <Sparkles size={22} color="#38bdf8" />,
                },
                {
                  title: "Scrubbable Particles",
                  metric: "5 Physics Modes",
                  desc: "Deterministic ambient, bokeh, embers, snow & burst fields.",
                  icon: <Cpu size={22} color="#a855f7" />,
                },
                {
                  title: "3D Tilt & Conic Halo",
                  metric: "Zero Headless Chrome",
                  desc: "Perspective tilt, conic gradients & gradient typography in pure Rust.",
                  icon: <Film size={22} color="#f43f5e" />,
                },
              ].map((card, i) => (
                <div
                  key={card.title}
                  className="flex flex-col gap-3 p-6 rounded-2xl border border-white/15 bg-slate-900/70 backdrop-blur-md drop-shadow-xl"
                  style={{
                    transform: `perspective(1000px) rotateY(${cardTilt + (i - 1) * 4}deg)`,
                    backgroundImage:
                      i === 2
                        ? "conic-gradient(from 120deg, rgba(56,189,248,0.16), rgba(168,85,247,0.18), rgba(244,63,94,0.16), rgba(56,189,248,0.16))"
                        : undefined,
                  }}
                >
                  <div className="flex flex-row items-center justify-between">
                    {card.icon}
                    <span className="text-xs font-mono text-cyan-300 uppercase">
                      {card.metric}
                    </span>
                  </div>
                  <div className="text-xl font-bold text-white">{card.title}</div>
                  <div className="text-sm text-slate-300 leading-relaxed">{card.desc}</div>
                </div>
              ))}
            </div>
          </div>
        </CameraRig>
      </AbsoluteFill>
    </PostProcess>
  );
};
