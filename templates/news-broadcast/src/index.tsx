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

interface NewsBroadcastProps {
  network: string;
  headline: string;
  ticker: string;
  location: string;
  accentColor: string;
}

const NewsBroadcastScene = (props: NewsBroadcastProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const reveal = spring({
    frame,
    fps,
    config: { damping: 18, stiffness: 160, mass: 1 },
  });
  const tickerX = Math.round(interpolate(frame, [0, 120], [1800, -600]));

  return (
    <AbsoluteFill style={{ backgroundColor: "#0B0B0B" }}>
      <Sequence from={0} durationInFrames={120} name="LiveBug">
        <div
          style={{
            position: "absolute",
            left: 64,
            top: 56,
            display: "flex",
            flexDirection: "row",
            gap: 12,
            alignItems: "center",
          }}
        >
          <div
            style={{
              paddingLeft: 18,
              paddingRight: 18,
              paddingTop: 10,
              paddingBottom: 10,
              borderRadius: 8,
              backgroundColor: props.accentColor,
              color: "#0B0B0B",
              fontSize: 24,
              fontWeight: 700,
            }}
          >
            LIVE
          </div>
          <div
            style={{
              paddingLeft: 20,
              paddingRight: 20,
              paddingTop: 10,
              paddingBottom: 10,
              borderRadius: 8,
              backgroundColor: "#141414",
              color: "#EDEDED",
              fontSize: 24,
              fontWeight: 600,
            }}
          >
            {props.location}
          </div>
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={120} name="BreakingBanner">
        <div
          style={{
            position: "absolute",
            left: 64,
            right: 64,
            bottom: 136,
            borderRadius: 12,
            backgroundColor: "#141414",
            paddingLeft: 32,
            paddingRight: 32,
            paddingTop: 24,
            paddingBottom: 24,
            display: "flex",
            flexDirection: "column",
            gap: 10,
            opacity: reveal,
          }}
        >
          <div style={{ color: props.accentColor, fontSize: 22, fontWeight: 700 }}>
            {props.network} — BREAKING
          </div>
          <div style={{ color: "#EDEDED", fontSize: 48, fontWeight: 700 }}>
            {props.headline}
          </div>
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={120} name="TickerBar">
        <div
          style={{
            position: "absolute",
            left: 0,
            right: 0,
            bottom: 48,
            height: 64,
            backgroundColor: "#1C1C1C",
            overflow: "hidden",
            justifyContent: "center",
          }}
        >
          <div
            style={{
              position: "absolute",
              left: tickerX,
              top: 16,
              color: "#EDEDED",
              fontSize: 26,
              fontWeight: 600,
            }}
          >
            {props.ticker}
          </div>
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Broadcast">
    <Composition
      id="NewsBroadcast"
      component={NewsBroadcastScene}
      durationInFrames={120}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        network: "CUT NEWS",
        headline: "Local-First Video Engine Reaches Deterministic 60fps",
        ticker: "BREAKING: Parallel streaming renderer ships with zero temp files  |  MCP agents and human editors co-edit live timelines",
        location: "SAN FRANCISCO",
        accentColor: "#FF5A1F",
      }}
      schema={{
        type: "object",
        required: ["network", "headline", "ticker", "accentColor"],
        properties: {
          network: { type: "string", minLength: 1, maxLength: 32 },
          headline: { type: "string", minLength: 1, maxLength: 120 },
          ticker: { type: "string" },
          location: { type: "string" },
          accentColor: { type: "color" },
        },
      }}
    />
  </Folder>
);
