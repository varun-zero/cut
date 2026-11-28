export interface CutPlayerSnapshot {
  project_name: string;
  width: number;
  height: number;
  fps: number;
  duration_in_frames: number;
  current_frame: number;
  in_frame: number;
  out_frame: number;
  is_playing: boolean;
  looping: boolean;
  playback_rate: number;
  volume: number;
  muted: boolean;
  show_controls: boolean;
  input_props: Record<string, unknown>;
  frame_hash: string;
  events: Array<{ type: string; [key: string]: unknown }>;
}

export interface WebCodecsExportOptions {
  codec?: "h264" | "vp9";
  width: number;
  height: number;
  fps: number;
  startFrame?: number;
  endFrame: number;
  bitrate?: number;
  onProgress?: (frame: number, totalFrames: number) => void;
}

export class WebGpuCanvasPresenter {
  constructor(canvas: HTMLCanvasElement, wgslSource: string);
  init(): Promise<boolean>;
  presentRgba(rgba: Uint8Array, width: number, height: number): void;
}

export class WebCodecsMp4Exporter {
  static isSupported(): boolean;
  static exportPlayer(
    wasmPlayer: unknown,
    wasmMuxerCtor: unknown,
    options: WebCodecsExportOptions
  ): Promise<Blob>;
}

export class CutPlayerElement extends HTMLElement {
  play(): void;
  pause(): void;
  togglePlay(): void;
  seekTo(frame: number): void;
  setPlaybackRate(rate: number): void;
  setVolume(volume: number): void;
  setMuted(muted: boolean): void;
  setInOutRange(inFrame: number, outFrame: number): void;
  setInputProps(props: Record<string, unknown>): void;
  exportMp4(options?: Partial<WebCodecsExportOptions>): Promise<Blob>;
}

export function registerCutPlayerElement(wasmModule?: unknown): void;
