import {
  AbsoluteFill,
  Composition,
  Folder,
  Sequence,
  interpolate,
  useCurrentFrame,
} from "cut";

interface CodeWalkthroughProps {
  filename: string;
  caption: string;
  accentColor: string;
  lines: string[];
}

const CodeWalkthroughScene = (props: CodeWalkthroughProps) => {
  const frame = useCurrentFrame();
  const lines = props.lines || [];
  const activeLine = Math.min(lines.length - 1, Math.floor(frame / 18));
  const revealCount = Math.min(lines.length, Math.max(1, Math.floor(frame / 6) + 1));
  const cursorOpacity = interpolate(frame % 16, [0, 8, 16], [1, 0.2, 1]);

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#0B0B0B",
        padding: 84,
        justifyContent: "space-between",
      }}
    >
      <Sequence from={0} durationInFrames={120} name="EditorWindow">
        <div
          style={{
            position: "absolute",
            left: 84,
            top: 84,
            right: 84,
            bottom: 180,
            borderRadius: 16,
            backgroundColor: "#141414",
            padding: 36,
            display: "flex",
            flexDirection: "column",
            gap: 18,
          }}
        >
          <div
            style={{
              display: "flex",
              flexDirection: "row",
              justifyContent: "space-between",
              alignItems: "center",
              paddingBottom: 16,
            }}
          >
            <div style={{ color: "#EDEDED", fontSize: 28, fontWeight: 700 }}>
              {props.filename}
            </div>
            <div
              style={{
                paddingLeft: 14,
                paddingRight: 14,
                paddingTop: 6,
                paddingBottom: 6,
                borderRadius: 8,
                backgroundColor: "#262626",
                color: props.accentColor,
                fontSize: 20,
              }}
            >
              Line {activeLine + 1}
            </div>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            {lines.slice(0, revealCount).map((line, idx) => {
              const isFocus = idx === activeLine;
              return (
                <div
                  key={idx}
                  style={{
                    display: "flex",
                    flexDirection: "row",
                    alignItems: "center",
                    gap: 20,
                    paddingLeft: 16,
                    paddingRight: 16,
                    paddingTop: 10,
                    paddingBottom: 10,
                    borderRadius: 8,
                    backgroundColor: isFocus ? "#262626" : "#1C1C1C",
                    opacity: isFocus ? 1 : 0.72,
                  }}
                >
                  <div style={{ width: 42, color: "#5A5A5A", fontSize: 24 }}>
                    {idx + 1}
                  </div>
                  <div style={{ color: "#EDEDED", fontSize: 26, fontWeight: 500 }}>
                    {line}
                  </div>
                  {isFocus ? (
                    <div
                      style={{
                        width: 10,
                        height: 28,
                        backgroundColor: props.accentColor,
                        opacity: cursorOpacity,
                      }}
                    />
                  ) : null}
                </div>
              );
            })}
          </div>
        </div>
      </Sequence>

      <Sequence from={0} durationInFrames={120} name="CaptionFooter">
        <div
          style={{
            position: "absolute",
            left: 84,
            bottom: 72,
            color: "#8F8F8F",
            fontSize: 30,
          }}
        >
          {props.caption}
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Developer">
    <Composition
      id="CodeWalkthrough"
      component={CodeWalkthroughScene}
      durationInFrames={120}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        filename: "src/pipeline.rs",
        caption: "Zero-copy deterministic frame pipeline in Rust",
        accentColor: "#FF5A1F",
        lines: [
          "let bus = CommandBus::new(timeline);",
          "let compiled = CompiledComposition::from_virtual_files(...)?;",
          "let frame = render_compiled_frame(&compiled, &params, &mut fonts, &mut cache, None)?;",
          "let digest = rgba_hash(&frame.image);",
          "assert_eq!(digest, expected_hash);",
        ],
      }}
      schema={{
        type: "object",
        required: ["filename", "accentColor", "lines"],
        properties: {
          filename: { type: "string", minLength: 1, maxLength: 80 },
          caption: { type: "string" },
          accentColor: { type: "color" },
          lines: {
            type: "array",
            minItems: 1,
            maxItems: 16,
            items: { type: "string" },
          },
        },
      }}
    />
  </Folder>
);
