import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  random,
  useCurrentFrame,
} from "cut";

interface AudiogramProps {
  showName: string;
  episodeTitle: string;
  quote: string;
  accentColor: string;
  barCount: number;
}

const AudiogramScene = (props: AudiogramProps) => {
  const frame = useCurrentFrame();
  const count = Math.max(8, Math.min(40, props.barCount || 24));
  const bars = [];
  for (let i = 0; i < count; i++) {
    const base = 0.25 + random("audiogram_" + i) * 0.55;
    const wave = 0.5 + 0.5 * Math.sin(frame * 0.28 + i * 0.55);
    const height = Math.round(28 + base * wave * 210);
    bars.push({ idx: i, height });
  }

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        padding: 72,
        justifyContent: "space-between",
      }}
    >
      <Sequence from={0} durationInFrames={120} name="ShowHeader">
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ color: props.accentColor, fontSize: 26, fontWeight: 700 }}>
            {props.showName}
          </div>
          <div style={{ color: "#EDEDED", fontSize: 44, fontWeight: 700 }}>
            {props.episodeTitle}
          </div>
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={120} name="QuoteBody">
        <div
          style={{
            padding: 36,
            borderRadius: 16,
            backgroundColor: "#141414",
            color: "#EDEDED",
            fontSize: 38,
            lineHeight: 1.4,
          }}
        >
          {props.quote}
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={120} name="WaveformBars">
        <div
          style={{
            height: 260,
            paddingLeft: 28,
            paddingRight: 28,
            borderRadius: 16,
            backgroundColor: "#141414",
            display: "flex",
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
          }}
        >
          {bars.map((b) => (
            <div
              key={b.idx}
              style={{
                width: 22,
                height: b.height,
                borderRadius: 11,
                backgroundColor: b.idx % 4 === 0 ? props.accentColor : "#5F8A6E",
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
      id="Audiogram"
      component={AudiogramScene}
      durationInFrames={120}
      fps={30}
      width={1080}
      height={1080}
      defaultProps={{
        showName: "SYSTEMS RADIO",
        episodeTitle: "Ep. 42 — Deterministic Media Engines",
        quote: "When every frame and audio sample hashes identically, video becomes testable software.",
        accentColor: "#FF5A1F",
        barCount: 24,
      }}
      schema={{
        type: "object",
        required: ["showName", "episodeTitle", "quote", "accentColor"],
        properties: {
          showName: { type: "string", minLength: 1, maxLength: 48 },
          episodeTitle: { type: "string", minLength: 1, maxLength: 80 },
          quote: { type: "string", minLength: 1, maxLength: 240 },
          accentColor: { type: "color" },
          barCount: { type: "integer", minimum: 8, maximum: 40 },
        },
      }}
    />
  </Folder>
);
