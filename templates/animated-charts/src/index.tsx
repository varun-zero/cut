import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "cut";

interface ChartItem {
  label: string;
  value: number;
}

interface AnimatedChartsProps {
  title: string;
  subtitle: string;
  accentColor: string;
  bars: ChartItem[];
}

const AnimatedChartsScene = (props: AnimatedChartsProps) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const bars = props.bars || [];
  const maxVal = bars.reduce((acc, item) => Math.max(acc, item.value), 1);

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        padding: 96,
        justifyContent: "space-between",
      }}
    >
      <Sequence from={0} durationInFrames={120} name="ChartHeader">
        <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <div style={{ color: "#EDEDED", fontSize: 56, fontWeight: 700 }}>
            {props.title}
          </div>
          <div style={{ color: "#8F8F8F", fontSize: 28 }}>
            {props.subtitle}
          </div>
        </div>
      </Sequence>

      <Sequence from={8} durationInFrames={112} name="BarSeries">
        <div
          style={{
            position: "absolute",
            left: 96,
            right: 96,
            bottom: 110,
            height: 580,
            padding: 40,
            borderRadius: 16,
            backgroundColor: "#141414",
            display: "flex",
            flexDirection: "row",
            alignItems: "flex-end",
            justifyContent: "space-around",
            gap: 28,
          }}
        >
          {bars.map((item, idx) => {
            const p = spring({
              frame: Math.max(0, frame - idx * 5),
              fps,
              config: { damping: 15, stiffness: 140, mass: 1 },
            });
            const barHeight = Math.max(24, Math.round((item.value / maxVal) * 400 * p));
            const isPeak = item.value >= maxVal;
            return (
              <div
                key={idx}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  gap: 14,
                  width: 170,
                }}
              >
                <div style={{ color: "#EDEDED", fontSize: 28, fontWeight: 700 }}>
                  {Math.round(item.value * p)}
                </div>
                <div
                  style={{
                    width: 132,
                    height: barHeight,
                    borderRadius: 8,
                    backgroundColor: isPeak ? props.accentColor : "#5E7A94",
                  }}
                />
                <div style={{ color: "#8F8F8F", fontSize: 24 }}>{item.label}</div>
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
      id="AnimatedCharts"
      component={AnimatedChartsScene}
      durationInFrames={120}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        title: "Frame Render Throughput (FPS)",
        subtitle: "1080p multi-layer linear FP16 compositor benchmark",
        accentColor: "#FF5A1F",
        bars: [
          { label: "Q1", value: 48 },
          { label: "Q2", value: 64 },
          { label: "Q3", value: 86 },
          { label: "Q4", value: 120 },
        ],
      }}
      schema={{
        type: "object",
        required: ["title", "accentColor", "bars"],
        properties: {
          title: { type: "string", minLength: 1, maxLength: 80 },
          subtitle: { type: "string" },
          accentColor: { type: "color" },
          bars: {
            type: "array",
            minItems: 1,
            maxItems: 8,
            items: {
              type: "object",
              required: ["label", "value"],
              properties: {
                label: { type: "string" },
                value: { type: "number", minimum: 0 },
              },
            },
          },
        },
      }}
    />
  </Folder>
);
