import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";

interface LowerThirdProps {
  speakerName: string;
  speakerTitle: string;
  accentColor: string;
  x: number;
  y: number;
}

const LowerThirdScene = (props: LowerThirdProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const enter = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 160, mass: 1 },
  });
  const exit = interpolate(frame, [70, 88], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const opacity = Math.min(1, enter) * exit;
  const slideX = interpolate(enter, [0, 1], [-80, 0]);

  return (
    <AbsoluteFill style={{ backgroundColor: "#0B0B0B" }}>
      <Sequence from={0} durationInFrames={90} name="LowerThirdBar">
        <div
          style={{
            position: "absolute",
            left: props.x + Math.round(slideX),
            top: props.y,
            display: "flex",
            flexDirection: "row",
            alignItems: "center",
            gap: 20,
            opacity,
          }}
        >
          <div
            style={{
              width: 10,
              height: 112,
              borderRadius: 5,
              backgroundColor: props.accentColor,
            }}
          />
          <div
            style={{
              paddingLeft: 28,
              paddingRight: 44,
              paddingTop: 20,
              paddingBottom: 20,
              borderRadius: 12,
              backgroundColor: "#141414",
              display: "flex",
              flexDirection: "column",
              gap: 8,
            }}
          >
            <div style={{ color: "#EDEDED", fontSize: 44, fontWeight: 700 }}>
              {props.speakerName}
            </div>
            <div style={{ color: "#8F8F8F", fontSize: 26, fontWeight: 500 }}>
              {props.speakerTitle}
            </div>
          </div>
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Broadcast">
    <Composition
      id="LowerThirds"
      component={LowerThirdScene}
      durationInFrames={90}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        speakerName: "Alex Rivera",
        speakerTitle: "Principal Systems Architect",
        accentColor: "#FF5A1F",
        x: 96,
        y: 840,
      }}
      schema={{
        type: "object",
        required: ["speakerName", "speakerTitle", "accentColor"],
        properties: {
          speakerName: { type: "string", minLength: 1, maxLength: 60 },
          speakerTitle: { type: "string", minLength: 1, maxLength: 80 },
          accentColor: { type: "color" },
          x: { type: "number", minimum: 0, maximum: 1200 },
          y: { type: "number", minimum: 0, maximum: 920 },
        },
      }}
    />
  </Folder>
);
