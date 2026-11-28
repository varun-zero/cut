import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  useCurrentFrame,
  useVideoConfig,
} from "cut";
import { noise2D } from "cut/noise";

interface MusicVisualizerProps {
  trackTitle: string;
  artist: string;
  accentColor: string;
  bands: number;
}

const MusicVisualizerScene = (props: MusicVisualizerProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const t = frame / Math.max(1, fps);
  const bands = Math.max(8, Math.min(48, props.bands || 32));
  const spectrum = [];
  for (let i = 0; i < bands; i++) {
    const n = (noise2D("spectrum", i * 0.25, t * 2.4) + 1) * 0.5;
    const pulse = 0.55 + 0.45 * Math.abs(Math.sin(t * 4.0 + i * 0.2));
    const h = Math.round(32 + n * pulse * 460);
    spectrum.push({ idx: i, height: h });
  }

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        padding: 88,
        justifyContent: "space-between",
      }}
    >
      <Sequence from={0} durationInFrames={120} name="TrackMeta">
        <div style={{ display: "flex", flexDirection: "row", justifyContent: "space-between", alignItems: "center" }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ color: "#EDEDED", fontSize: 56, fontWeight: 700 }}>
              {props.trackTitle}
            </div>
            <div style={{ color: "#8F8F8F", fontSize: 30 }}>
              {props.artist}
            </div>
          </div>
          <div
            style={{
              paddingLeft: 20,
              paddingRight: 20,
              paddingTop: 10,
              paddingBottom: 10,
              borderRadius: 8,
              backgroundColor: "#141414",
              color: props.accentColor,
              fontSize: 24,
              fontWeight: 700,
            }}
          >
            48 kHz STEREO
          </div>
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={120} name="SpectrumStage">
        <div
          style={{
            height: 620,
            padding: 36,
            borderRadius: 16,
            backgroundColor: "#141414",
            display: "flex",
            flexDirection: "row",
            alignItems: "flex-end",
            justifyContent: "space-between",
            gap: 12,
          }}
        >
          {spectrum.map((bar) => (
            <div
              key={bar.idx}
              style={{
                width: 36,
                height: bar.height,
                borderRadius: 6,
                backgroundColor: bar.height > 320 ? props.accentColor : "#5E7A94",
              }}
            />
          ))}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Audio">
    <Composition
      id="MusicVisualizer"
      component={MusicVisualizerScene}
      durationInFrames={120}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        trackTitle: "Signal Orange Nocturne",
        artist: "CUT Synth Lab",
        accentColor: "#FF5A1F",
        bands: 32,
      }}
      schema={{
        type: "object",
        required: ["trackTitle", "artist", "accentColor"],
        properties: {
          trackTitle: { type: "string", minLength: 1, maxLength: 80 },
          artist: { type: "string", minLength: 1, maxLength: 60 },
          accentColor: { type: "color" },
          bands: { type: "integer", minimum: 8, maximum: 48 },
        },
      }}
    />
  </Folder>
);
