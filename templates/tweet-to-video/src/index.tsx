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

interface TweetToVideoProps {
  author: string;
  handle: string;
  body: string;
  likes: number;
  reposts: number;
  accentColor: string;
}

const TweetToVideoScene = (props: TweetToVideoProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const enter = spring({
    frame,
    fps,
    config: { damping: 16, stiffness: 170, mass: 1 },
  });
  const countProgress = interpolate(frame, [10, 75], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const currentLikes = Math.round(props.likes * countProgress);
  const currentReposts = Math.round(props.reposts * countProgress);

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        justifyContent: "center",
        alignItems: "center",
        padding: 72,
      }}
    >
      <Sequence from={0} durationInFrames={90} name="SocialPostCard">
        <div
          style={{
            width: 920,
            padding: 48,
            borderRadius: 16,
            backgroundColor: "#141414",
            display: "flex",
            flexDirection: "column",
            gap: 28,
            transform: `scale(${0.92 + enter * 0.08})`,
          }}
        >
          <div style={{ display: "flex", flexDirection: "row", alignItems: "center", gap: 20 }}>
            <div
              style={{
                width: 72,
                height: 72,
                borderRadius: 36,
                backgroundColor: props.accentColor,
                justifyContent: "center",
                alignItems: "center",
                color: "#0B0B0B",
                fontSize: 32,
                fontWeight: 700,
              }}
            >
              {(props.author || "C").slice(0, 1)}
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <div style={{ color: "#EDEDED", fontSize: 34, fontWeight: 700 }}>
                {props.author}
              </div>
              <div style={{ color: "#8F8F8F", fontSize: 24 }}>
                {props.handle}
              </div>
            </div>
          </div>

          <div style={{ color: "#EDEDED", fontSize: 40, lineHeight: 1.35 }}>
            {props.body}
          </div>

          <div style={{ display: "flex", flexDirection: "row", gap: 48, paddingTop: 12 }}>
            <div style={{ color: props.accentColor, fontSize: 26, fontWeight: 700 }}>
              {currentLikes} Likes
            </div>
            <div style={{ color: "#8F8F8F", fontSize: 26, fontWeight: 600 }}>
              {currentReposts} Reposts
            </div>
          </div>
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Social">
    <Composition
      id="TweetToVideo"
      component={TweetToVideoScene}
      durationInFrames={90}
      fps={30}
      width={1080}
      height={1080}
      defaultProps={{
        author: "CUT Engineering",
        handle: "@cut_video",
        body: "Render TSX compositions and native timelines in one deterministic Rust binary with full MCP parity.",
        likes: 4820,
        reposts: 912,
        accentColor: "#FF5A1F",
      }}
      schema={{
        type: "object",
        required: ["author", "handle", "body", "accentColor"],
        properties: {
          author: { type: "string", minLength: 1, maxLength: 60 },
          handle: { type: "string", minLength: 1, maxLength: 40 },
          body: { type: "string", minLength: 1, maxLength: 280 },
          likes: { type: "integer", minimum: 0 },
          reposts: { type: "integer", minimum: 0 },
          accentColor: { type: "color" },
        },
      }}
    />
  </Folder>
);
