import {
  AbsoluteFill,
  Composition,
  Folder,
  LightLeak,
  Sequence,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";

interface ProductPromoProps {
  productName: string;
  tagline: string;
  featureOne: string;
  featureTwo: string;
  featureThree: string;
  accentColor: string;
}

const ProductPromoScene = (props: ProductPromoProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const heroPop = spring({
    frame,
    fps,
    config: { damping: 14, stiffness: 150, mass: 1 },
  });
  const cardShift = interpolate(frame, [20, 50], [40, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const features = [props.featureOne, props.featureTwo, props.featureThree];

  return (
    <AbsoluteFill style={{ backgroundColor: "#0B0B0B", padding: 96 }}>
      <LightLeak seed={7} hueShift={18} intensity={0.25} />

      <Sequence from={0} durationInFrames={120} name="HeroHeadline">
        <div
          style={{
            marginTop: 80,
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: 20,
            transform: `scale(${0.92 + heroPop * 0.08})`,
          }}
        >
          <div
            style={{
              width: 96,
              height: 8,
              borderRadius: 4,
              backgroundColor: props.accentColor,
            }}
          />
          <div style={{ color: "#EDEDED", fontSize: 88, fontWeight: 700 }}>
            {props.productName}
          </div>
          <div style={{ color: "#8F8F8F", fontSize: 36 }}>
            {props.tagline}
          </div>
        </div>
      </Sequence>

      <Sequence from={18} durationInFrames={102} name="FeatureCards">
        <div
          style={{
            position: "absolute",
            left: 96,
            right: 96,
            bottom: 140 - Math.round(cardShift),
            display: "flex",
            flexDirection: "row",
            justifyContent: "space-between",
            gap: 28,
          }}
        >
          {features.map((feat, idx) => (
            <div
              key={idx}
              style={{
                width: 540,
                padding: 36,
                borderRadius: 16,
                backgroundColor: "#141414",
                display: "flex",
                flexDirection: "column",
                gap: 14,
              }}
            >
              <div style={{ color: props.accentColor, fontSize: 24, fontWeight: 700 }}>
                0{idx + 1}
              </div>
              <div style={{ color: "#EDEDED", fontSize: 32, fontWeight: 600 }}>
                {feat}
              </div>
            </div>
          ))}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Marketing">
    <Composition
      id="ProductPromo"
      component={ProductPromoScene}
      durationInFrames={120}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        productName: "CUT Studio",
        tagline: "Programmable video & native NLE in one Rust binary",
        featureOne: "Linear FP16 GPU Compositor",
        featureTwo: "Deterministic TSX Engine",
        featureThree: "1:1 Agent MCP Parity",
        accentColor: "#FF5A1F",
      }}
      schema={{
        type: "object",
        required: ["productName", "tagline", "accentColor"],
        properties: {
          productName: { type: "string", minLength: 1, maxLength: 60 },
          tagline: { type: "string" },
          featureOne: { type: "string" },
          featureTwo: { type: "string" },
          featureThree: { type: "string" },
          accentColor: { type: "color" },
        },
      }}
    />
  </Folder>
);
