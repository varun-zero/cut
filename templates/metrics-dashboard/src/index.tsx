import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";

interface MetricCard {
  label: string;
  target: number;
  unit: string;
}

interface MetricsDashboardProps {
  title: string;
  period: string;
  accentColor: string;
  metrics: MetricCard[];
}

const MetricsDashboardScene = (props: MetricsDashboardProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const metrics = props.metrics || [];

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        padding: 96,
        justifyContent: "space-between",
      }}
    >
      <Sequence from={0} durationInFrames={120} name="DeckHeader">
        <div style={{ display: "flex", flexDirection: "row", justifyContent: "space-between", alignItems: "center" }}>
          <div style={{ color: "#EDEDED", fontSize: 60, fontWeight: 700 }}>
            {props.title}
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
              fontSize: 26,
              fontWeight: 700,
            }}
          >
            {props.period}
          </div>
        </div>
      </Sequence>

      <Sequence from={6} durationInFrames={114} name="KpiGrid">
        <div
          style={{
            display: "flex",
            flexDirection: "row",
            justifyContent: "space-between",
            gap: 28,
            marginBottom: 80,
          }}
        >
          {metrics.map((m, idx) => {
            const p = spring({
              frame: Math.max(0, frame - idx * 6),
              fps,
              config: { damping: 16, stiffness: 150, mass: 1 },
            });
            const value = Math.round(m.target * p);
            return (
              <div
                key={idx}
                style={{
                  width: 540,
                  height: 420,
                  padding: 40,
                  borderRadius: 16,
                  backgroundColor: "#141414",
                  display: "flex",
                  flexDirection: "column",
                  justifyContent: "space-between",
                }}
              >
                <div style={{ color: "#8F8F8F", fontSize: 28, fontWeight: 600 }}>
                  {m.label}
                </div>
                <div style={{ color: "#EDEDED", fontSize: 88, fontWeight: 700 }}>
                  {value}
                  {m.unit}
                </div>
                <div
                  style={{
                    width: Math.max(20, Math.round(440 * p)),
                    height: 10,
                    borderRadius: 5,
                    backgroundColor: idx === 0 ? props.accentColor : "#5E7A94",
                  }}
                />
              </div>
            );
          })}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Data">
    <Composition
      id="MetricsDashboard"
      component={MetricsDashboardScene}
      durationInFrames={120}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        title: "Production Pipeline KPIs",
        period: "Q4 RELEASE",
        accentColor: "#FF5A1F",
        metrics: [
          { label: "PREVIEW FPS", target: 60, unit: " fps" },
          { label: "DETERMINISM", target: 100, unit: "%" },
          { label: "BINARY SIZE", target: 32, unit: " MB" },
        ],
      }}
      schema={{
        type: "object",
        required: ["title", "period", "accentColor", "metrics"],
        properties: {
          title: { type: "string", minLength: 1, maxLength: 80 },
          period: { type: "string" },
          accentColor: { type: "color" },
          metrics: {
            type: "array",
            minItems: 1,
            maxItems: 6,
            items: {
              type: "object",
              required: ["label", "target", "unit"],
              properties: {
                label: { type: "string" },
                target: { type: "number" },
                unit: { type: "string" },
              },
            },
          },
        },
      }}
    />
  </Folder>
);
