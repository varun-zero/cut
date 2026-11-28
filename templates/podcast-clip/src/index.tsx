import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  useCurrentFrame,
  useVideoConfig,
} from "cut";
import { createTikTokStyleCaptions, parseSrt } from "cut/captions";

interface PodcastClipProps {
  hostName: string;
  guestName: string;
  episodeLabel: string;
  srt: string;
  accentColor: string;
}

const DEFAULT_PODCAST_SRT = `1
00:00:00,000 --> 00:00:01,500
How do you keep renders deterministic

2
00:00:01,500 --> 00:00:03,000
Pure Rust audio and GPU graphs`;

const PodcastClipScene = (props: PodcastClipProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const ms = (frame / Math.max(1, fps)) * 1000;
  const hostSpeaking = ms < 1500;
  const parsed = parseSrt(props.srt || DEFAULT_PODCAST_SRT);
  const { pages } = createTikTokStyleCaptions({
    captions: parsed.captions || [],
    combineTokensWithinMilliseconds: 1500,
  });
  const activePage =
    pages.find((p: { startMs: number; durationMs: number }) => ms >= p.startMs && ms <= p.startMs + p.durationMs) ||
    pages[0];

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        padding: 56,
        justifyContent: "space-between",
      }}
    >
      <Sequence from={0} durationInFrames={90} name="EpisodeTag">
        <div
          style={{
            paddingLeft: 22,
            paddingRight: 22,
            paddingTop: 12,
            paddingBottom: 12,
            borderRadius: 10,
            backgroundColor: "#141414",
            color: "#8F8F8F",
            fontSize: 28,
            fontWeight: 600,
          }}
        >
          {props.episodeLabel}
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={90} name="SplitSpeakers">
        <div style={{ display: "flex", flexDirection: "column", gap: 28 }}>
          <div
            style={{
              height: 540,
              borderRadius: 16,
              backgroundColor: hostSpeaking ? "#1C1C1C" : "#141414",
              padding: 36,
              justifyContent: "flex-end",
            }}
          >
            <div style={{ color: hostSpeaking ? props.accentColor : "#8F8F8F", fontSize: 34, fontWeight: 700 }}>
              {props.hostName}
            </div>
          </div>

          <div
            style={{
              height: 540,
              borderRadius: 16,
              backgroundColor: !hostSpeaking ? "#1C1C1C" : "#141414",
              padding: 36,
              justifyContent: "flex-end",
            }}
          >
            <div style={{ color: !hostSpeaking ? props.accentColor : "#8F8F8F", fontSize: 34, fontWeight: 700 }}>
              {props.guestName}
            </div>
          </div>
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={90} name="CaptionOverlay">
        <div
          style={{
            padding: 32,
            borderRadius: 16,
            backgroundColor: "#141414",
            display: "flex",
            flexDirection: "row",
            flexWrap: "wrap",
            justifyContent: "center",
            gap: 12,
          }}
        >
          {activePage && activePage.tokens
            ? activePage.tokens.map((tok: { text: string; fromMs: number; toMs: number }, idx: number) => {
                const hi = ms >= tok.fromMs && ms <= tok.toMs;
                return (
                  <div
                    key={idx}
                    style={{
                      paddingLeft: 14,
                      paddingRight: 14,
                      paddingTop: 8,
                      paddingBottom: 8,
                      borderRadius: 8,
                      backgroundColor: hi ? props.accentColor : "#262626",
                      color: hi ? "#0B0B0B" : "#EDEDED",
                      fontSize: 42,
                      fontWeight: 700,
                    }}
                  >
                    {tok.text}
                  </div>
                );
              })
            : null}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Audio">
    <Composition
      id="PodcastClip"
      component={PodcastClipScene}
      durationInFrames={90}
      fps={30}
      width={1080}
      height={1920}
      defaultProps={{
        hostName: "Maya Lin (Host)",
        guestName: "Devon Park (Guest)",
        episodeLabel: "BUILD LOGS PODCAST — EP 18",
        srt: DEFAULT_PODCAST_SRT,
        accentColor: "#FF5A1F",
      }}
      schema={{
        type: "object",
        required: ["hostName", "guestName", "accentColor"],
        properties: {
          hostName: { type: "string", minLength: 1, maxLength: 60 },
          guestName: { type: "string", minLength: 1, maxLength: 60 },
          episodeLabel: { type: "string" },
          srt: { type: "string" },
          accentColor: { type: "color" },
        },
      }}
    />
  </Folder>
);
