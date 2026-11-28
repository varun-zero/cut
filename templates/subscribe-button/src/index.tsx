import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  interpolateColors,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";
import { Star } from "cut/shapes";

interface SubscribeButtonProps {
  channelName: string;
  ctaLabel: string;
  subscribedLabel: string;
  accentColor: string;
  clickFrame: number;
}

const SubscribeButtonScene = (props: SubscribeButtonProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const enter = spring({
    frame,
    fps,
    config: { damping: 14, stiffness: 170, mass: 0.9 },
  });
  const clickProgress = spring({
    frame: Math.max(0, frame - props.clickFrame),
    fps,
    config: { damping: 12, stiffness: 220, mass: 0.8 },
  });
  const clicked = frame >= props.clickFrame;
  const buttonBg = interpolateColors(
    clickProgress,
    [0, 1],
    [props.accentColor, "#262626"]
  );
  const buttonText = clicked ? props.subscribedLabel : props.ctaLabel;
  const textColor = clicked ? "#EDEDED" : "#0B0B0B";
  const popScale = 0.9 + enter * 0.1 + (clicked ? Math.sin(clickProgress * Math.PI) * 0.06 : 0);

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        justifyContent: "center",
        alignItems: "center",
      }}
    >
      <Sequence from={0} durationInFrames={90} name="SubscribeCard">
        <div
          style={{
            display: "flex",
            flexDirection: "row",
            alignItems: "center",
            gap: 28,
            paddingLeft: 32,
            paddingRight: 32,
            paddingTop: 22,
            paddingBottom: 22,
            borderRadius: 16,
            backgroundColor: "#141414",
            transform: `scale(${popScale})`,
          }}
        >
          <div
            style={{
              width: 72,
              height: 72,
              borderRadius: 36,
              backgroundColor: "#1C1C1C",
              justifyContent: "center",
              alignItems: "center",
            }}
          >
            <Star
              points={5}
              innerRadius={14}
              outerRadius={28}
              fill={props.accentColor}
            />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <div style={{ color: "#EDEDED", fontSize: 36, fontWeight: 700 }}>
              {props.channelName}
            </div>
            <div style={{ color: "#8F8F8F", fontSize: 22 }}>
              Weekly systems & video engineering
            </div>
          </div>
          <div
            style={{
              marginLeft: 24,
              paddingLeft: 32,
              paddingRight: 32,
              paddingTop: 16,
              paddingBottom: 16,
              borderRadius: 10,
              backgroundColor: buttonBg,
              color: textColor,
              fontSize: 28,
              fontWeight: 700,
            }}
          >
            {buttonText}
          </div>
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Creator">
    <Composition
      id="SubscribeButton"
      component={SubscribeButtonScene}
      durationInFrames={90}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        channelName: "CUT Studio",
        ctaLabel: "Subscribe",
        subscribedLabel: "Subscribed",
        accentColor: "#FF5A1F",
        clickFrame: 35,
      }}
      schema={{
        type: "object",
        required: ["channelName", "ctaLabel", "subscribedLabel", "accentColor"],
        properties: {
          channelName: { type: "string", minLength: 1, maxLength: 48 },
          ctaLabel: { type: "string", minLength: 1, maxLength: 24 },
          subscribedLabel: { type: "string", minLength: 1, maxLength: 24 },
          accentColor: { type: "color" },
          clickFrame: { type: "integer", minimum: 5, maximum: 80 },
        },
      }}
    />
  </Folder>
);
