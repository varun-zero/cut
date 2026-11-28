export type TrackKind = 'video' | 'overlay' | 'comp' | 'audio';

export type ClipKind =
  | 'video'
  | 'image'
  | 'text'
  | 'comp'
  | 'shape'
  | 'adjustment'
  | 'audio';

export type BlendMode =
  | 'normal'
  | 'multiply'
  | 'screen'
  | 'overlay'
  | 'add';

export type EasingType = 'linear' | 'ease' | 'bezier' | 'hold' | 'spring';

export type TransitionKind =
  | 'none'
  | 'cut'
  | 'fade'
  | 'dissolve'
  | 'wipe'
  | 'slide'
  | 'zoom'
  | 'push';

export type AnimatableParam =
  | 'x'
  | 'y'
  | 'scale'
  | 'rotation'
  | 'opacity'
  | 'volumeDb';

export type KeymapPreset = 'premiere' | 'resolve' | 'capcut';

export interface Keyframe {
  id: string;
  frame: number; // local frame relative to clip start
  value: number;
  easing: EasingType;
  cp1?: [number, number];
  cp2?: [number, number];
}

export interface ClipTransform {
  x: number; // normalized offset -1..1 (0 = center)
  y: number; // normalized offset -1..1 (0 = center)
  scale: number; // 1.0 = 100%
  rotation: number; // degrees
  opacity: number; // 0..1
  flipX: boolean;
  flipY: boolean;
  cropTop: number; // 0..0.45
  cropBottom: number;
  cropLeft: number;
  cropRight: number;
}

export interface ClipEffects {
  exposure: number; // -2..2
  contrast: number; // 0.5..2
  saturation: number; // 0..2
  temperature: number; // -1..1
  blur: number; // 0..20 px
  glow: number; // 0..1
  vignette: number; // 0..1
  grain: number; // 0..1
  glitch: number; // 0..1
  chromaKey: boolean;
  chromaTolerance: number; // 0..1
}

export interface ClipTransition {
  kind: TransitionKind;
  durationFrames: number;
}

export interface ClipAudioSettings {
  volumeDb: number; // -48..+12
  eqLow: number; // -12..+12 dB
  eqMid: number;
  eqHigh: number;
  compression: number; // 0..1
  noiseReduction: number; // 0..1
  ducking: boolean;
  lufsTarget: number; // e.g. -14
  bpm?: number;
  waveform: number[]; // normalized 0..1 envelope buckets
}

export interface TextClipConfig {
  text: string;
  fontSize: number;
  fontWeight: number;
  color: string;
  align: 'left' | 'center' | 'right';
  letterSpacing: number;
  backgroundBox: boolean;
  karaokeHighlight?: boolean;
  words?: CaptionWord[];
}

export interface CaptionWord {
  word: string;
  startFrame: number; // relative to sequence
  endFrame: number;
}

export interface CompClipConfig {
  templateId: string;
  props: Record<string, unknown>;
  customScript?: string;
  customCss?: string;
  runtime?: 'browser' | 'canvas';
}

export interface Clip {
  id: string;
  trackId: string;
  assetId?: string;
  kind: ClipKind;
  name: string;
  startFrame: number;
  durationFrames: number;
  sourceInFrame: number;
  speed: number;
  reversed: boolean;
  blendMode: BlendMode;
  transform: ClipTransform;
  effects: ClipEffects;
  keyframes: Partial<Record<AnimatableParam, Keyframe[]>>;
  transitionIn: ClipTransition;
  transitionOut: ClipTransition;
  audio: ClipAudioSettings;
  textConfig?: TextClipConfig;
  compConfig?: CompClipConfig;
  colorTag?: string;
  disabled?: boolean;
  linkedGroupId?: string;
}

export interface Track {
  id: string;
  name: string;
  kind: TrackKind;
  muted: boolean;
  solo: boolean;
  locked: boolean;
  visible: boolean;
  volumeDb: number;
}

export interface Marker {
  id: string;
  frame: number;
  label: string;
  kind: 'note' | 'beat' | 'scene';
}

export interface MediaAsset {
  id: string;
  name: string;
  kind: 'video' | 'image' | 'audio' | 'comp' | 'svg';
  src?: string;
  durationFrames: number;
  width: number;
  height: number;
  fps: number;
  bpm?: number;
  waveform?: number[];
  templateId?: string;
  defaultProps?: Record<string, unknown>;
  codec?: string;
  proxyReady?: boolean;
  bin?: string;
  tags?: string[];
}

export interface ProjectConfig {
  width: number;
  height: number;
  fps: number;
  sampleRate: number;
  aspectLabel: '16:9' | '9:16' | '1:1';
}

export interface ProjectState {
  schemaVersion: string;
  id: string;
  name: string;
  config: ProjectConfig;
  playheadFrame: number;
  totalFrames: number;
  selectedClipId: string | null;
  snapEnabled: boolean;
  tracks: Track[];
  clips: Clip[];
  markers: Marker[];
  assets: MediaAsset[];
  inFrame?: number;
  outFrame?: number;
}

export interface StructuredError {
  code: string;
  message: string;
  fixHint: string;
}

export interface AuditLogEntry {
  id: string;
  timestamp: string;
  actor: 'human' | 'agent';
  commandType: string;
  summary: string;
  dryRun: boolean;
  ok: boolean;
  errorCode?: string;
  payload: unknown;
}

export interface EditorStoreState {
  project: ProjectState;
  undoStack: ProjectState[];
  redoStack: ProjectState[];
  auditLog: AuditLogEntry[];
}

export type Command =
  | {
      type: 'add_clip';
      trackId: string;
      assetId?: string;
      kind?: ClipKind;
      name?: string;
      startFrame: number;
      durationFrames?: number;
      textConfig?: Partial<TextClipConfig>;
      compConfig?: CompClipConfig;
    }
  | {
      type: 'split_clip';
      clipId: string;
      frame: number;
    }
  | {
      type: 'trim_clip';
      clipId: string;
      startFrame?: number;
      durationFrames?: number;
      sourceInFrame?: number;
    }
  | {
      type: 'move_clip';
      clipId: string;
      trackId: string;
      startFrame: number;
    }
  | {
      type: 'delete_clip';
      clipId: string;
    }
  | {
      type: 'ripple_delete_clip';
      clipId: string;
    }
  | {
      type: 'duplicate_clip';
      clipId: string;
    }
  | {
      type: 'update_clip_transform';
      clipId: string;
      patch: Partial<ClipTransform>;
    }
  | {
      type: 'apply_effect';
      clipId: string;
      patch: Partial<ClipEffects>;
    }
  | {
      type: 'update_clip_audio';
      clipId: string;
      patch: Partial<ClipAudioSettings>;
    }
  | {
      type: 'update_clip_text';
      clipId: string;
      patch: Partial<TextClipConfig>;
    }
  | {
      type: 'update_clip_meta';
      clipId: string;
      name?: string;
      speed?: number;
      reversed?: boolean;
      blendMode?: BlendMode;
      disabled?: boolean;
    }
  | {
      type: 'set_work_area';
      inFrame?: number;
      outFrame?: number;
    }
  | {
      type: 'reorder_track';
      trackId: string;
      toIndex: number;
    }
  | {
      type: 'set_transition';
      clipId: string;
      edge: 'in' | 'out';
      kind: TransitionKind;
      durationFrames: number;
    }
  | {
      type: 'set_keyframe';
      clipId: string;
      param: AnimatableParam;
      frame: number;
      value: number;
      easing?: EasingType;
    }
  | {
      type: 'delete_keyframe';
      clipId: string;
      param: AnimatableParam;
      frame: number;
    }
  | {
      type: 'run_composition';
      templateId: string;
      props: Record<string, unknown>;
      startFrame?: number;
      durationFrames?: number;
      clipId?: string;
      trackId?: string;
      customScript?: string;
      customCss?: string;
      runtime?: 'browser' | 'canvas';
    }
  | {
      type: 'add_marker';
      frame: number;
      label: string;
      kind?: 'note' | 'beat' | 'scene';
    }
  | {
      type: 'toggle_track';
      trackId: string;
      field: 'muted' | 'solo' | 'locked' | 'visible';
    }
  | {
      type: 'set_playhead';
      frame: number;
    }
  | {
      type: 'select_clip';
      clipId: string | null;
    }
  | {
      type: 'toggle_snap';
    }
  | {
      type: 'remove_silences';
      threshold?: number;
    }
  | {
      type: 'cut_to_beat';
      bpm?: number;
    }
  | {
      type: 'add_captions';
      transcript?: string;
    }
  | {
      type: 'reframe_9_16';
    }
  | {
      type: 'reframe_16_9';
    }
  | {
      type: 'normalize_audio';
      targetLufs?: number;
    }
  | {
      type: 'color_match';
      sourceClipId: string;
      targetClipId: string;
    }
  | {
      type: 'undo';
    }
  | {
      type: 'redo';
    };

export interface CommandResult<T = Record<string, unknown>> {
  ok: boolean;
  dryRun: boolean;
  state: EditorStoreState;
  data?: T;
  error?: StructuredError;
  summary: string;
}

export interface SceneNode {
  id: string;
  type: 'rect' | 'text' | 'line' | 'bar' | 'circle' | 'code';
  x: number; // 0..1 normalized canvas coords
  y: number;
  width?: number;
  height?: number;
  radius?: number;
  opacity?: number;
  rotation?: number;
  scale?: number;
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  text?: string;
  fontSize?: number;
  fontWeight?: number;
  fontFamily?: 'sans' | 'mono';
  align?: 'left' | 'center' | 'right';
  letterSpacing?: number;
  lines?: string[];
  highlightLine?: number;
}
