export interface JsBundleOptions {
  entryPath: string;
  virtualFilesJson?: string;
}

export interface JsBundleHandle {
  bundleId: string;
  entryPath: string;
  fingerprint: string;
}

export interface JsCompositionMeta {
  id: string;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  defaultPropsJson: string;
  schemaJson?: string;
  folder?: string;
  isStill: boolean;
}

export interface JsSelectedComposition {
  id: string;
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  propsJson: string;
  defaultPropsJson: string;
  schemaJson?: string;
  folder?: string;
  isStill: boolean;
}

export interface JsRenderStillOptions {
  bundleId: string;
  compositionId?: string;
  inputPropsJson?: string;
  frame?: number;
  outputPath: string;
  imageFormat?: string;
  scale?: number;
}

export interface JsRenderStillResult {
  outputPath: string;
  width: number;
  height: number;
  frame: number;
  format: string;
  outputSha256: string;
}

export interface JsRenderMediaOptions {
  bundleId: string;
  compositionId?: string;
  inputPropsJson?: string;
  outputPath: string;
  codec?: string;
  crf?: number;
  concurrency?: number;
  scale?: number;
  muted?: boolean;
}

export interface JsRenderMediaResult {
  compositionId: string;
  outputPath: string;
  codec: string;
  framesRendered: number;
  width: number;
  height: number;
  fps: number;
  outputSha256: string;
}

export function bundle(options: JsBundleOptions): JsBundleHandle;
export function getCompositions(bundleId: string, inputPropsJson?: string): JsCompositionMeta[];
export function selectComposition(
  bundleId: string,
  compositionId?: string,
  inputPropsJson?: string
): JsSelectedComposition;
export function renderStill(options: JsRenderStillOptions): JsRenderStillResult;
export function renderMedia(options: JsRenderMediaOptions): JsRenderMediaResult;
export function planDistributedRender(requestJson: string): string;
export function dropBundle(bundleId: string): boolean;
