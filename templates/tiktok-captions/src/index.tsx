import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  Still,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";
import { createTikTokStyleCaptions, parseSrt } from "cut/captions";

interface TikTokCaptionsProps {
  headline: string;
  srt: string;
  accentColor: string;
  bgColor: string;
  x: number;
  y: number;
}

const DEFAULT_SRT = `1
00:00:00,000 --> 00:00:01,500
CUT renders native Rust video

2
00:00:01,500 --> 00:00:03,000
with deterministic frame accuracy`;

const TikTokCaptionsScene = (props: TikTokCaptionsProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const currentMs = (frame / Math.max(1, fps)) * 1000;
  const parsed = parseSrt(props.srt || DEFAULT_SRT);
  const { pages } = createTikTokStyleCaptions({
    captions: parsed.captions || [],
    combineTokensWithinMilliseconds: 1200,
  });
  const activePage =
    pages.find((p: { startMs: number; durationMs: number }) => currentMs >= p.startMs && currentMs <= p.startMs + p.durationMs) ||
    pages[0];

  const badgeScale = spring({
    frame,
    fps,
    config: { damping: 14, stiffness: 180, mass: 0.9 },
  });
  const barWidth = interpolate(frame, [0, 90], [120, 820], {
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        backgroundColor: props.bgColor || "#0B0B0B",
        padding: 72,
        justifyContent: "space-between",
        alignItems: "center",
      }}
    >
      <Sequence from={0} durationInFrames={90} name="HeaderBadge">
        <div
          style={{
            marginTop: 90,
            paddingLeft: 28,
            paddingRight: 28,
            paddingTop: 14,
            paddingBottom: 14,
            borderRadius: 12,
            backgroundColor: "#141414",
            color: "#EDEDED",
            fontSize: 34,
            fontWeight: 700,
            transform: `scale(${0.85 + badgeScale * 0.15})`,
          }}
        >
          {props.headline}
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={90} name="CaptionStage">
        <div
          style={{
            position: "absolute",
            left: props.x,
            top: props.y,
            width: 920,
            padding: 40,
            borderRadius: 16,
            backgroundColor: "#141414",
            display: "flex",
            flexDirection: "row",
            flexWrap: "wrap",
            justifyContent: "center",
            gap: 16,
          }}
        >
          {activePage && activePage.tokens
            ? activePage.tokens.map(
                (tok: { text: string; fromMs: number; toMs: number }, idx: number) => {
                  const isActive = currentMs >= tok.fromMs && currentMs <= tok.toMs;
                  return (
                    <div
                      key={idx}
                      style={{
                        paddingLeft: 18,
                        paddingRight: 18,
                        paddingTop: 10,
                        paddingBottom: 10,
                        borderRadius: 10,
                        backgroundColor: isActive ? props.accentColor : "#262626",
                        color: isActive ? "#0B0B0B" : "#EDEDED",
                        fontSize: 54,
                        fontWeight: 700,
                      }}
                    >
                      {tok.text}
                    </div>
                  );
                }
              )
            : null}
        </div>
      </Sequence>

      <Sequence from={10} durationInFrames={80} name="ProgressFooter">
        <div
          style={{
            position: "absolute",
            left: 130,
            bottom: 120,
            width: 820,
            height: 12,
            borderRadius: 6,
            backgroundColor: "#262626",
          }}
        >
          <div
            style={{
              width: Math.round(barWidth),
              height: 12,
              borderRadius: 6,
              backgroundColor: props.accentColor,
            }}
          />
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Social">
    <Composition
      id="TikTokCaptions"
      component={TikTokCaptionsScene}
      durationInFrames={90}
      fps={30}
      width={1080}
      height={1920}
      defaultProps={{
        headline: "DAILY ENGINEERING",
        srt: DEFAULT_SRT,
        accentColor: "#FF5A1F",
        bgColor: "#0B0B0B",
        x: 80,
        y: 820,
      }}
      schema={{
        type: "object",
        required: ["headline", "accentColor", "bgColor"],
        properties: {
          headline: { type: "string", minLength: 1, maxLength: 80 },
          srt: { type: "string" },
          accentColor: { type: "color" },
          bgColor: { type: "color" },
          x: { type: "number", minimum: 0, maximum: 500 },
          y: { type: "number", minimum: 100, maximum: 1500 },
        },
      }}
    />
    <Still
      id="TikTokCaptionsThumb"
      component={TikTokCaptionsScene}
      width={1080}
      height={1920}
      defaultProps={{
        headline: "DAILY ENGINEERING",
        srt: DEFAULT_SRT,
        accentColor: "#FF5A1F",
        bgColor: "#0B0B0B",
        x: 80,
        y: 820,
      }}
    />
  </Folder>
);
