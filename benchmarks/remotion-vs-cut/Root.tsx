import React from "react";
import { Composition, registerRoot } from "remotion";
import { CoreMotion } from "./01-CoreMotion";
import { TailwindEditorial } from "./02-TailwindEditorial";
import { ThirdPartyEcosystem } from "./03-ThirdPartyEcosystem";
import { CutCinemaSuperpowers } from "./04-CutCinemaSuperpowers";

export const RemotionRoot: React.FC = () => {
  return (
    <>
      <Composition
        id="Bench01-CoreMotion"
        component={CoreMotion}
        durationInFrames={180}
        fps={30}
        width={1920}
        height={1080}
      />
      <Composition
        id="Bench02-TailwindEditorial"
        component={TailwindEditorial}
        durationInFrames={180}
        fps={30}
        width={1920}
        height={1080}
      />
      <Composition
        id="Bench03-ThirdPartyEcosystem"
        component={ThirdPartyEcosystem}
        durationInFrames={180}
        fps={30}
        width={1920}
        height={1080}
      />
      <Composition
        id="Bench04-CutCinemaSuperpowers"
        component={CutCinemaSuperpowers}
        durationInFrames={180}
        fps={30}
        width={1920}
        height={1080}
      />
    </>
  );
};

registerRoot(RemotionRoot);
export default RemotionRoot;

