import { AbsoluteFill, Composition, Folder } from "cut";
import {
  TransitionSeries,
  fade,
  linearTiming,
  slide,
  springTiming,
  wipe,
} from "cut/transitions";

interface SlideSpec {
  title: string;
  subtitle: string;
  badge: string;
}

interface SlideshowProps {
  accentColor: string;
  slides: SlideSpec[];
}

const SlideCard = (props: { slide: SlideSpec; accentColor: string }) => (
  <AbsoluteFill
    style={{
      backgroundColor: "#0B0B0B",
      padding: 120,
      justifyContent: "center",
      alignItems: "flex-start",
      gap: 24,
    }}
  >
    <div
      style={{
        paddingLeft: 20,
        paddingRight: 20,
        paddingTop: 10,
        paddingBottom: 10,
        borderRadius: 8,
        backgroundColor: props.accentColor,
        color: "#0B0B0B",
        fontSize: 24,
        fontWeight: 700,
      }}
    >
      {props.slide.badge}
    </div>
    <div style={{ color: "#EDEDED", fontSize: 82, fontWeight: 700 }}>
      {props.slide.title}
    </div>
    <div style={{ color: "#8F8F8F", fontSize: 38 }}>
      {props.slide.subtitle}
    </div>
  </AbsoluteFill>
);

const SlideshowScene = (props: SlideshowProps) => {
  const slides = props.slides && props.slides.length >= 3
    ? props.slides
    : [
        { badge: "SLIDE 01", title: "Design in Code", subtitle: "Typed TSX + Flexbox layout" },
        { badge: "SLIDE 02", title: "Compose on GPU", subtitle: "Linear FP16 render pipeline" },
        { badge: "SLIDE 03", title: "Ship Everywhere", subtitle: "CLI, SDK, HTTP server, and GUI" },
      ];

  return (
    <AbsoluteFill style={{ backgroundColor: "#0B0B0B" }}>
      <TransitionSeries>
        <TransitionSeries.Sequence durationInFrames={45} name="Slide1">
          <SlideCard slide={slides[0]} accentColor={props.accentColor} />
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={slide({ direction: "from-right" })}
          timing={linearTiming({ durationInFrames: 15 })}
        />
        <TransitionSeries.Sequence durationInFrames={45} name="Slide2">
          <SlideCard slide={slides[1]} accentColor={props.accentColor} />
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={wipe({ direction: "from-left" })}
          timing={springTiming({ durationInFrames: 15 })}
        />
        <TransitionSeries.Sequence durationInFrames={45} name="Slide3">
          <SlideCard slide={slides[2]} accentColor={props.accentColor} />
        </TransitionSeries.Sequence>
        <TransitionSeries.Transition
          presentation={fade()}
          timing={linearTiming({ durationInFrames: 10 })}
        />
      </TransitionSeries>
    </AbsoluteFill>
  );
};

export const Root = () => (
  <Folder name="Marketing">
    <Composition
      id="Slideshow"
      component={SlideshowScene}
      durationInFrames={105}
      fps={30}
      width={1920}
      height={1080}
      defaultProps={{
        accentColor: "#FF5A1F",
        slides: [
          { badge: "SLIDE 01", title: "Design in Code", subtitle: "Typed TSX + Flexbox layout" },
          { badge: "SLIDE 02", title: "Compose on GPU", subtitle: "Linear FP16 render pipeline" },
          { badge: "SLIDE 03", title: "Ship Everywhere", subtitle: "CLI, SDK, HTTP server, and GUI" },
        ],
      }}
      schema={{
        type: "object",
        required: ["accentColor", "slides"],
        properties: {
          accentColor: { type: "color" },
          slides: {
            type: "array",
            minItems: 3,
            maxItems: 10,
            items: {
              type: "object",
              required: ["badge", "title", "subtitle"],
              properties: {
                badge: { type: "string" },
                title: { type: "string" },
                subtitle: { type: "string" },
              },
            },
          },
        },
      }}
    />
  </Folder>
);
