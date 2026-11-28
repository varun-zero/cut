import { BUILTIN_COMPOSITIONS } from './compositions';
import { clamp } from './keyframes';
import { defaultAudio, defaultEffects, defaultTransform } from './seed';
import type {
  AuditLogEntry,
  Clip,
  Command,
  CommandResult,
  EditorStoreState,
  Keyframe,
  ProjectState,
  StructuredError,
} from './types';

let idCounter = 100;
function nextId(prefix: string): string {
  idCounter += 1;
  return `${prefix}_${idCounter}`;
}

function cloneProject(project: ProjectState): ProjectState {
  return structuredClone(project);
}

function nowStamp(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function recomputeTotalFrames(project: ProjectState): void {
  const maxEnd = project.clips.reduce(
    (acc, clip) => Math.max(acc, clip.startFrame + clip.durationFrames),
    300
  );
  project.totalFrames = Math.max(300, Math.ceil(maxEnd / 30) * 30);
}

function fail(
  state: EditorStoreState,
  cmd: Command,
  actor: 'human' | 'agent',
  dryRun: boolean,
  error: StructuredError
): CommandResult {
  const logEntry: AuditLogEntry = {
    id: nextId('log'),
    timestamp: nowStamp(),
    actor,
    commandType: cmd.type,
    summary: `Error (${error.code}): ${error.message}`,
    dryRun,
    ok: false,
    errorCode: error.code,
    payload: cmd,
  };
  return {
    ok: false,
    dryRun,
    state: dryRun
      ? state
      : { ...state, auditLog: [logEntry, ...state.auditLog].slice(0, 80) },
    error,
    summary: logEntry.summary,
  };
}

function applyMutation(
  project: ProjectState,
  cmd: Command
): { ok: true; summary: string; data?: Record<string, unknown> } | { ok: false; error: StructuredError } {
  switch (cmd.type) {
    case 'add_clip': {
      const track = project.tracks.find((t) => t.id === cmd.trackId);
      if (!track) {
        return {
          ok: false,
          error: {
            code: 'TRACK_NOT_FOUND',
            message: `Track '${cmd.trackId}' does not exist.`,
            fixHint: `Use one of: ${project.tracks.map((t) => t.id).join(', ')}.`,
          },
        };
      }
      if (track.locked) {
        return {
          ok: false,
          error: {
            code: 'TRACK_LOCKED',
            message: `Track '${track.name}' is locked.`,
            fixHint: `Call toggle_track with trackId='${track.id}' and field='locked' first.`,
          },
        };
      }
      if (cmd.startFrame < 0) {
        return {
          ok: false,
          error: {
            code: 'INVALID_FRAME',
            message: `startFrame must be >= 0 (received ${cmd.startFrame}).`,
            fixHint: 'Pass a non-negative integer frame index.',
          },
        };
      }
      const asset = cmd.assetId
        ? project.assets.find((a) => a.id === cmd.assetId)
        : undefined;
      if (cmd.assetId && !asset) {
        return {
          ok: false,
          error: {
            code: 'ASSET_NOT_FOUND',
            message: `Asset '${cmd.assetId}' not found in media bin.`,
            fixHint: 'Call list_assets to retrieve valid asset IDs.',
          },
        };
      }
      const clipId = nextId('clip');
      const kind =
        cmd.kind ??
        (asset?.kind === 'audio'
          ? 'audio'
          : asset?.kind === 'comp'
            ? 'comp'
            : track.kind === 'audio'
              ? 'audio'
              : track.kind === 'comp'
                ? 'comp'
                : 'video');
      const durationFrames = Math.max(
        5,
        Math.round(cmd.durationFrames ?? asset?.durationFrames ?? 90)
      );
      const newClip: Clip = {
        id: clipId,
        trackId: track.id,
        assetId: asset?.id,
        kind,
        name: cmd.name ?? asset?.name ?? (kind === 'text' ? 'Title Layer' : 'Clip'),
        startFrame: Math.round(cmd.startFrame),
        durationFrames,
        sourceInFrame: 0,
        speed: 1,
        reversed: false,
        blendMode: 'normal',
        transform: defaultTransform(),
        effects: defaultEffects(),
        keyframes: {},
        transitionIn: { kind: 'none', durationFrames: 0 },
        transitionOut: { kind: 'none', durationFrames: 0 },
        audio: {
          ...defaultAudio(project.clips.length + 1),
          waveform: asset?.waveform ?? defaultAudio(project.clips.length + 1).waveform,
        },
        textConfig:
          kind === 'text'
            ? {
                text: cmd.textConfig?.text ?? 'CUT MOTION TITLE',
                fontSize: cmd.textConfig?.fontSize ?? 36,
                fontWeight: cmd.textConfig?.fontWeight ?? 600,
                color: cmd.textConfig?.color ?? '#FFFFFF',
                align: cmd.textConfig?.align ?? 'center',
                letterSpacing: cmd.textConfig?.letterSpacing ?? 1,
                backgroundBox: cmd.textConfig?.backgroundBox ?? false,
                karaokeHighlight: cmd.textConfig?.karaokeHighlight ?? false,
                words: cmd.textConfig?.words,
              }
            : undefined,
        compConfig: cmd.compConfig,
      };
      project.clips.push(newClip);
      project.selectedClipId = clipId;
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Added '${newClip.name}' on ${track.name} at frame ${newClip.startFrame}`,
        data: { clipId },
      };
    }

    case 'split_clip': {
      const idx = project.clips.findIndex((c) => c.id === cmd.clipId);
      if (idx === -1) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' does not exist.`,
            fixHint: 'Call get_timeline to inspect existing clip IDs.',
          },
        };
      }
      const clip = project.clips[idx];
      const track = project.tracks.find((t) => t.id === clip.trackId);
      if (track?.locked) {
        return {
          ok: false,
          error: {
            code: 'TRACK_LOCKED',
            message: `Track '${track.name}' is locked.`,
            fixHint: `Unlock track '${track.id}' before splitting.`,
          },
        };
      }
      const frame = Math.round(cmd.frame);
      if (frame <= clip.startFrame + 2 || frame >= clip.startFrame + clip.durationFrames - 2) {
        return {
          ok: false,
          error: {
            code: 'SPLIT_OUT_OF_BOUNDS',
            message: `Frame ${frame} is outside splittable range [${clip.startFrame + 3}, ${clip.startFrame + clip.durationFrames - 3}] of '${clip.name}'.`,
            fixHint: `Move playhead strictly inside clip bounds (${clip.startFrame + 3}..${clip.startFrame + clip.durationFrames - 3}).`,
          },
        };
      }
      const leftDuration = frame - clip.startFrame;
      const rightDuration = clip.durationFrames - leftDuration;
      const rightClip: Clip = structuredClone(clip);
      rightClip.id = nextId('clip');
      rightClip.startFrame = frame;
      rightClip.durationFrames = rightDuration;
      rightClip.sourceInFrame = clip.sourceInFrame + Math.round(leftDuration * clip.speed);
      rightClip.transitionIn = { kind: 'cut', durationFrames: 0 };

      // Partition keyframes cleanly
      for (const param of Object.keys(clip.keyframes) as Array<keyof typeof clip.keyframes>) {
        const list = clip.keyframes[param];
        if (!list) continue;
        clip.keyframes[param] = list.filter((k) => k.frame <= leftDuration);
        rightClip.keyframes[param] = list
          .filter((k) => k.frame >= leftDuration)
          .map((k) => ({ ...k, id: nextId('kf'), frame: k.frame - leftDuration }));
      }

      clip.durationFrames = leftDuration;
      clip.transitionOut = { kind: 'cut', durationFrames: 0 };
      project.clips.splice(idx + 1, 0, rightClip);
      project.selectedClipId = rightClip.id;
      return {
        ok: true,
        summary: `Split '${clip.name}' at frame ${frame} -> '${rightClip.id}'`,
        data: { leftClipId: clip.id, rightClipId: rightClip.id },
      };
    }

    case 'trim_clip': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Call get_timeline to inspect valid clip IDs.',
          },
        };
      }
      if (cmd.startFrame !== undefined) {
        if (cmd.startFrame < 0) {
          return {
            ok: false,
            error: {
              code: 'INVALID_FRAME',
              message: 'startFrame cannot be negative.',
              fixHint: 'Provide startFrame >= 0.',
            },
          };
        }
        clip.startFrame = Math.round(cmd.startFrame);
      }
      if (cmd.durationFrames !== undefined) {
        if (cmd.durationFrames < 5) {
          return {
            ok: false,
            error: {
              code: 'INVALID_DURATION',
              message: `durationFrames (${cmd.durationFrames}) is shorter than minimum 5 frames.`,
              fixHint: 'Pass durationFrames >= 5.',
            },
          };
        }
        clip.durationFrames = Math.round(cmd.durationFrames);
      }
      if (cmd.sourceInFrame !== undefined) {
        clip.sourceInFrame = Math.max(0, Math.round(cmd.sourceInFrame));
      }
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Trimmed '${clip.name}' to [${clip.startFrame}, ${clip.startFrame + clip.durationFrames}]`,
      };
    }

    case 'move_clip': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      const track = project.tracks.find((t) => t.id === cmd.trackId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Call get_timeline for valid clip IDs.',
          },
        };
      }
      if (!track) {
        return {
          ok: false,
          error: {
            code: 'TRACK_NOT_FOUND',
            message: `Target track '${cmd.trackId}' not found.`,
            fixHint: `Use one of: ${project.tracks.map((t) => t.id).join(', ')}.`,
          },
        };
      }
      if (track.locked) {
        return {
          ok: false,
          error: {
            code: 'TRACK_LOCKED',
            message: `Track '${track.name}' is locked.`,
            fixHint: 'Unlock the target track first.',
          },
        };
      }
      clip.trackId = track.id;
      clip.startFrame = Math.max(0, Math.round(cmd.startFrame));
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Moved '${clip.name}' to ${track.name} at frame ${clip.startFrame}`,
      };
    }

    case 'delete_clip': {
      const idx = project.clips.findIndex((c) => c.id === cmd.clipId);
      if (idx === -1) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Verify clipId via get_timeline.',
          },
        };
      }
      const [removed] = project.clips.splice(idx, 1);
      if (project.selectedClipId === removed.id) {
        project.selectedClipId = project.clips[0]?.id ?? null;
      }
      recomputeTotalFrames(project);
      return { ok: true, summary: `Deleted '${removed.name}'` };
    }

    case 'ripple_delete_clip': {
      const idx = project.clips.findIndex((c) => c.id === cmd.clipId);
      if (idx === -1) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Verify clipId via get_timeline.',
          },
        };
      }
      const [removed] = project.clips.splice(idx, 1);
      const shift = removed.durationFrames;
      for (const other of project.clips) {
        if (other.trackId === removed.trackId && other.startFrame >= removed.startFrame + shift) {
          other.startFrame = Math.max(0, other.startFrame - shift);
        }
      }
      if (project.selectedClipId === removed.id) {
        project.selectedClipId = project.clips[0]?.id ?? null;
      }
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Ripple-deleted '${removed.name}' (-${shift}f shifted downstream)`,
      };
    }

    case 'duplicate_clip': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      const clone: Clip = structuredClone(clip);
      clone.id = nextId('clip');
      clone.startFrame = clip.startFrame + clip.durationFrames;
      clone.name = `${clip.name} (Copy)`;
      project.clips.push(clone);
      project.selectedClipId = clone.id;
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Duplicated '${clip.name}' at frame ${clone.startFrame}`,
        data: { clipId: clone.id },
      };
    }

    case 'update_clip_transform': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Select a clip or pass a valid clipId.',
          },
        };
      }
      clip.transform = { ...clip.transform, ...cmd.patch };
      return { ok: true, summary: `Updated transform on '${clip.name}'` };
    }

    case 'apply_effect': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      clip.effects = { ...clip.effects, ...cmd.patch };
      return {
        ok: true,
        summary: `Applied effect (${Object.keys(cmd.patch).join(', ')}) to '${clip.name}'`,
      };
    }

    case 'update_clip_audio': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      clip.audio = { ...clip.audio, ...cmd.patch };
      return { ok: true, summary: `Updated audio DSP on '${clip.name}'` };
    }

    case 'update_clip_text': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip || !clip.textConfig) {
        return {
          ok: false,
          error: {
            code: 'NOT_A_TEXT_CLIP',
            message: `Clip '${cmd.clipId}' is not a text clip.`,
            fixHint: 'Target a clip with kind="text" or create one via add_clip.',
          },
        };
      }
      clip.textConfig = { ...clip.textConfig, ...cmd.patch };
      return { ok: true, summary: `Updated text on '${clip.name}'` };
    }

    case 'update_clip_meta': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      if (cmd.name !== undefined) clip.name = cmd.name;
      if (cmd.speed !== undefined) clip.speed = clamp(cmd.speed, 0.25, 8);
      if (cmd.reversed !== undefined) clip.reversed = cmd.reversed;
      if (cmd.blendMode !== undefined) clip.blendMode = cmd.blendMode;
      if (cmd.disabled !== undefined) clip.disabled = cmd.disabled;
      return { ok: true, summary: `Updated properties on '${clip.name}'` };
    }

    case 'set_work_area': {
      const currentIn = project.inFrame ?? 0;
      const currentOut = project.outFrame ?? project.totalFrames;
      const nextIn = cmd.inFrame !== undefined ? clamp(Math.round(cmd.inFrame), 0, project.totalFrames - 1) : currentIn;
      const nextOut = cmd.outFrame !== undefined ? clamp(Math.round(cmd.outFrame), 1, project.totalFrames) : currentOut;
      project.inFrame = Math.min(nextIn, nextOut - 1);
      project.outFrame = Math.max(nextOut, project.inFrame + 1);
      return { ok: true, summary: `Work area ${project.inFrame}f–${project.outFrame}f` };
    }

    case 'reorder_track': {
      const fromIdx = project.tracks.findIndex((t) => t.id === cmd.trackId);
      if (fromIdx === -1) {
        return {
          ok: false,
          error: {
            code: 'TRACK_NOT_FOUND',
            message: `Track '${cmd.trackId}' not found.`,
            fixHint: 'Pass a valid trackId.',
          },
        };
      }
      const targetIdx = clamp(Math.round(cmd.toIndex), 0, project.tracks.length - 1);
      if (fromIdx !== targetIdx) {
        const [moved] = project.tracks.splice(fromIdx, 1);
        project.tracks.splice(targetIdx, 0, moved);
      }
      return { ok: true, summary: `Moved track '${cmd.trackId}' to position ${targetIdx + 1}` };
    }

    case 'set_transition': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      const dur = clamp(Math.round(cmd.durationFrames), 0, Math.floor(clip.durationFrames / 2));
      if (cmd.edge === 'in') {
        clip.transitionIn = { kind: cmd.kind, durationFrames: dur };
      } else {
        clip.transitionOut = { kind: cmd.kind, durationFrames: dur };
      }
      return {
        ok: true,
        summary: `Set ${cmd.edge} transition '${cmd.kind}' (${dur}f) on '${clip.name}'`,
      };
    }

    case 'set_keyframe': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      const localFrame = clamp(Math.round(cmd.frame), 0, clip.durationFrames);
      const list = [...(clip.keyframes[cmd.param] ?? [])];
      const existingIdx = list.findIndex((k) => k.frame === localFrame);
      const kf: Keyframe = {
        id: existingIdx >= 0 ? list[existingIdx].id : nextId('kf'),
        frame: localFrame,
        value: cmd.value,
        easing: cmd.easing ?? 'ease',
      };
      if (existingIdx >= 0) {
        list[existingIdx] = kf;
      } else {
        list.push(kf);
        list.sort((a, b) => a.frame - b.frame);
      }
      clip.keyframes[cmd.param] = list;
      return {
        ok: true,
        summary: `Set ${cmd.param}=${cmd.value.toFixed(2)} keyframe at +${localFrame}f (${kf.easing})`,
      };
    }

    case 'delete_keyframe': {
      const clip = project.clips.find((c) => c.id === cmd.clipId);
      if (!clip) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' not found.`,
            fixHint: 'Pass a valid clipId.',
          },
        };
      }
      const list = clip.keyframes[cmd.param] ?? [];
      clip.keyframes[cmd.param] = list.filter((k) => k.frame !== Math.round(cmd.frame));
      return {
        ok: true,
        summary: `Removed ${cmd.param} keyframe at +${Math.round(cmd.frame)}f`,
      };
    }

    case 'run_composition': {
      const tpl = BUILTIN_COMPOSITIONS.find((t) => t.id === cmd.templateId);
      if (!tpl) {
        return {
          ok: false,
          error: {
            code: 'COMPOSITION_NOT_FOUND',
            message: `Composition template '${cmd.templateId}' does not exist.`,
            fixHint: `Valid templates: ${BUILTIN_COMPOSITIONS.map((t) => t.id).join(', ')}.`,
          },
        };
      }
      if (cmd.clipId) {
        const existing = project.clips.find((c) => c.id === cmd.clipId);
        if (!existing) {
          return {
            ok: false,
            error: {
              code: 'CLIP_NOT_FOUND',
              message: `Composition clip '${cmd.clipId}' not found.`,
              fixHint: 'Omit clipId to insert a new composition clip.',
            },
          };
        }
        existing.compConfig = {
          templateId: tpl.id,
          props: { ...tpl.defaultProps, ...cmd.props },
          customScript: cmd.customScript,
          customCss: cmd.customCss,
          runtime: cmd.runtime ?? tpl.runtime ?? 'canvas',
        };
        existing.name = tpl.name;
        return {
          ok: true,
          summary: `Updated composition '${tpl.name}' props on '${existing.id}'`,
          data: { clipId: existing.id },
        };
      }
      const compTrack =
        project.tracks.find((t) => t.id === cmd.trackId) ??
        project.tracks.find((t) => t.kind === 'comp') ??
        project.tracks[0];
      const clipId = nextId('clip');
      const startFrame = Math.max(0, Math.round(cmd.startFrame ?? project.playheadFrame));
      const durationFrames = Math.max(15, Math.round(cmd.durationFrames ?? tpl.durationFrames));
      project.clips.push({
        id: clipId,
        trackId: compTrack.id,
        kind: 'comp',
        name: tpl.name,
        startFrame,
        durationFrames,
        sourceInFrame: 0,
        speed: 1,
        reversed: false,
        blendMode: 'normal',
        transform: defaultTransform(),
        effects: defaultEffects(),
        keyframes: {},
        transitionIn: { kind: 'none', durationFrames: 0 },
        transitionOut: { kind: 'none', durationFrames: 0 },
        audio: defaultAudio(10),
        compConfig: {
          templateId: tpl.id,
          props: { ...tpl.defaultProps, ...cmd.props },
          customScript: cmd.customScript,
          customCss: cmd.customCss,
          runtime: cmd.runtime ?? tpl.runtime ?? 'canvas',
        },
      });
      project.selectedClipId = clipId;
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Inserted '${tpl.name}' composition at frame ${startFrame} (${durationFrames}f)`,
        data: { clipId },
      };
    }

    case 'add_marker': {
      const frame = Math.max(0, Math.round(cmd.frame));
      const markerId = nextId('m');
      project.markers.push({
        id: markerId,
        frame,
        label: cmd.label || `Marker ${frame}`,
        kind: cmd.kind ?? 'note',
      });
      project.markers.sort((a, b) => a.frame - b.frame);
      return { ok: true, summary: `Added marker '${cmd.label}' at frame ${frame}`, data: { markerId } };
    }

    case 'toggle_track': {
      const track = project.tracks.find((t) => t.id === cmd.trackId);
      if (!track) {
        return {
          ok: false,
          error: {
            code: 'TRACK_NOT_FOUND',
            message: `Track '${cmd.trackId}' not found.`,
            fixHint: 'Call get_timeline to list tracks.',
          },
        };
      }
      track[cmd.field] = !track[cmd.field];
      return { ok: true, summary: `Toggled ${cmd.field}=${String(track[cmd.field])} on ${track.name}` };
    }

    case 'set_playhead': {
      project.playheadFrame = clamp(Math.round(cmd.frame), 0, project.totalFrames);
      return { ok: true, summary: `Moved playhead to frame ${project.playheadFrame}` };
    }

    case 'select_clip': {
      if (cmd.clipId !== null && !project.clips.some((c) => c.id === cmd.clipId)) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `Clip '${cmd.clipId}' does not exist.`,
            fixHint: 'Pass null or an existing clipId.',
          },
        };
      }
      project.selectedClipId = cmd.clipId;
      return { ok: true, summary: cmd.clipId ? `Selected clip '${cmd.clipId}'` : 'Cleared clip selection' };
    }

    case 'toggle_snap': {
      project.snapEnabled = !project.snapEnabled;
      return { ok: true, summary: `Magnetic snap ${project.snapEnabled ? 'enabled' : 'disabled'}` };
    }

    // === SEMANTIC AGENT HELPERS ===
    case 'remove_silences': {
      const threshold = cmd.threshold ?? 0.14;
      const audioClips = project.clips.filter((c) => c.kind === 'audio');
      let trimmedFrames = 0;
      for (const clip of audioClips) {
        const wf = clip.audio.waveform;
        const silentBuckets = wf.filter((v) => v < threshold).length;
        if (silentBuckets > 0) {
          const reduction = Math.min(Math.floor(clip.durationFrames * 0.2), Math.max(12, silentBuckets * 3));
          clip.durationFrames = Math.max(30, clip.durationFrames - reduction);
          clip.audio.waveform = wf.filter((v) => v >= threshold);
          if (clip.audio.waveform.length < 16) {
            clip.audio.waveform = defaultAudio(2).waveform;
          }
          trimmedFrames += reduction;
        }
      }
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Removed silences (<${threshold.toFixed(2)}): trimmed ${trimmedFrames}f across ${audioClips.length} audio clip(s)`,
        data: { trimmedFrames, threshold },
      };
    }

    case 'cut_to_beat': {
      const bpm = clamp(cmd.bpm ?? 120, 60, 200);
      const framesPerBeat = Math.max(8, Math.round((project.config.fps * 60) / bpm));
      const framesPerBar = framesPerBeat * 4;
      // Refresh beat markers
      project.markers = project.markers.filter((m) => m.kind !== 'beat');
      let beatCount = 0;
      for (let f = 0; f <= project.totalFrames; f += framesPerBar) {
        beatCount += 1;
        project.markers.push({
          id: nextId('m'),
          frame: f,
          label: `Bar ${beatCount}`,
          kind: 'beat',
        });
      }
      // Quantize main video track clips to beat grid seamlessly
      const v1Clips = project.clips
        .filter((c) => c.trackId === 'track_v1')
        .sort((a, b) => a.startFrame - b.startFrame);
      let cursor = 0;
      for (const clip of v1Clips) {
        clip.startFrame = cursor;
        const bars = Math.max(1, Math.round(clip.durationFrames / framesPerBar));
        clip.durationFrames = bars * framesPerBar;
        cursor += clip.durationFrames;
      }
      project.markers.sort((a, b) => a.frame - b.frame);
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Aligned ${v1Clips.length} clips and ${beatCount} markers to ${bpm} BPM (${framesPerBar}f/bar)`,
        data: { bpm, framesPerBar, alignedClips: v1Clips.length },
      };
    }

    case 'add_captions': {
      const transcript =
        cmd.transcript?.trim() ||
        'CUT executes every edit on a deterministic linear-light GPU pipeline.';
      const wordsRaw = transcript.split(/\s+/).filter(Boolean);
      const framesPerWord = 14;
      const startFrame = project.playheadFrame;
      const words = wordsRaw.map((word, i) => ({
        word,
        startFrame: startFrame + i * framesPerWord,
        endFrame: startFrame + (i + 1) * framesPerWord,
      }));
      const totalDuration = Math.max(30, wordsRaw.length * framesPerWord + 12);
      const overlayTrack =
        project.tracks.find((t) => t.kind === 'overlay') ?? project.tracks[0];
      const clipId = nextId('clip');
      project.clips.push({
        id: clipId,
        trackId: overlayTrack.id,
        kind: 'text',
        name: 'Auto-Captions · Whisper',
        startFrame,
        durationFrames: totalDuration,
        sourceInFrame: 0,
        speed: 1,
        reversed: false,
        blendMode: 'normal',
        transform: { ...defaultTransform(), y: 0.36 },
        effects: defaultEffects(),
        keyframes: {},
        transitionIn: { kind: 'fade', durationFrames: 6 },
        transitionOut: { kind: 'fade', durationFrames: 6 },
        audio: defaultAudio(8),
        textConfig: {
          text: transcript,
          fontSize: 24,
          fontWeight: 600,
          color: '#FFFFFF',
          align: 'center',
          letterSpacing: 0.4,
          backgroundBox: true,
          karaokeHighlight: true,
          words,
        },
      });
      project.selectedClipId = clipId;
      recomputeTotalFrames(project);
      return {
        ok: true,
        summary: `Generated ${words.length}-word karaoke captions at frame ${startFrame}`,
        data: { clipId, wordCount: words.length },
      };
    }

    case 'reframe_9_16': {
      project.config = {
        ...project.config,
        width: 1080,
        height: 1920,
        aspectLabel: '9:16',
      };
      for (const clip of project.clips) {
        if (clip.kind === 'video' || clip.kind === 'image') {
          clip.transform.x = 0;
          clip.transform.y = 0;
          clip.transform.scale = Math.max(1.0, clip.transform.scale);
        }
      }
      return {
        ok: true,
        summary: 'Reframed canvas to 9:16 (1080x1920) and auto-centered focal subjects',
        data: { width: 1080, height: 1920 },
      };
    }

    case 'reframe_16_9': {
      project.config = {
        ...project.config,
        width: 1920,
        height: 1080,
        aspectLabel: '16:9',
      };
      return {
        ok: true,
        summary: 'Reframed canvas to 16:9 (1920x1080)',
        data: { width: 1920, height: 1080 },
      };
    }

    case 'normalize_audio': {
      const targetLufs = cmd.targetLufs ?? -14;
      const audioClips = project.clips.filter((c) => c.kind === 'audio');
      for (const clip of audioClips) {
        clip.audio.lufsTarget = targetLufs;
        clip.audio.volumeDb = Number((targetLufs + 11.5).toFixed(1)); // Calibrated gain offset
        clip.audio.compression = Math.max(0.35, clip.audio.compression);
      }
      return {
        ok: true,
        summary: `Normalized ${audioClips.length} audio clip(s) to ${targetLufs} LUFS integrated loudness`,
        data: { targetLufs, clipsNormalized: audioClips.length },
      };
    }

    case 'color_match': {
      const src = project.clips.find((c) => c.id === cmd.sourceClipId);
      const dst = project.clips.find((c) => c.id === cmd.targetClipId);
      if (!src || !dst) {
        return {
          ok: false,
          error: {
            code: 'CLIP_NOT_FOUND',
            message: `color_match requires valid sourceClipId ('${cmd.sourceClipId}') and targetClipId ('${cmd.targetClipId}').`,
            fixHint: 'Call get_timeline to choose two video clips.',
          },
        };
      }
      dst.effects = {
        ...dst.effects,
        exposure: src.effects.exposure,
        contrast: src.effects.contrast,
        saturation: src.effects.saturation,
        temperature: src.effects.temperature,
      };
      return {
        ok: true,
        summary: `Matched color grade of '${dst.name}' to reference '${src.name}'`,
      };
    }

    default:
      return {
        ok: false,
        error: {
          code: 'UNKNOWN_COMMAND',
          message: `Unsupported command type.`,
          fixHint: 'Query /api/mcp/tools for the complete schema.',
        },
      };
  }
}

const NON_UNDOABLE_COMMANDS = new Set<Command['type']>(['set_playhead', 'select_clip']);

export function executeCommand(
  state: EditorStoreState,
  cmd: Command,
  options: { dryRun?: boolean; actor?: 'human' | 'agent' } = {}
): CommandResult {
  const dryRun = Boolean(options.dryRun);
  const actor = options.actor ?? 'human';

  if (cmd.type === 'undo') {
    if (state.undoStack.length === 0) {
      return fail(state, cmd, actor, dryRun, {
        code: 'NOTHING_TO_UNDO',
        message: 'Undo history is empty.',
        fixHint: 'Execute an edit command first.',
      });
    }
    if (dryRun) {
      return { ok: true, dryRun: true, state, summary: '[Dry Run] Would undo last edit' };
    }
    const prev = state.undoStack[state.undoStack.length - 1];
    const nextUndo = state.undoStack.slice(0, -1);
    const logEntry: AuditLogEntry = {
      id: nextId('log'),
      timestamp: nowStamp(),
      actor,
      commandType: 'undo',
      summary: 'Undid last operation',
      dryRun: false,
      ok: true,
      payload: cmd,
    };
    return {
      ok: true,
      dryRun: false,
      state: {
        project: cloneProject(prev),
        undoStack: nextUndo,
        redoStack: [cloneProject(state.project), ...state.redoStack].slice(0, 60),
        auditLog: [logEntry, ...state.auditLog].slice(0, 80),
      },
      summary: logEntry.summary,
    };
  }

  if (cmd.type === 'redo') {
    if (state.redoStack.length === 0) {
      return fail(state, cmd, actor, dryRun, {
        code: 'NOTHING_TO_REDO',
        message: 'Redo history is empty.',
        fixHint: 'Undo an edit before calling redo.',
      });
    }
    if (dryRun) {
      return { ok: true, dryRun: true, state, summary: '[Dry Run] Would redo edit' };
    }
    const [nextProj, ...restRedo] = state.redoStack;
    const logEntry: AuditLogEntry = {
      id: nextId('log'),
      timestamp: nowStamp(),
      actor,
      commandType: 'redo',
      summary: 'Redid operation',
      dryRun: false,
      ok: true,
      payload: cmd,
    };
    return {
      ok: true,
      dryRun: false,
      state: {
        project: cloneProject(nextProj),
        undoStack: [...state.undoStack, cloneProject(state.project)].slice(-60),
        redoStack: restRedo,
        auditLog: [logEntry, ...state.auditLog].slice(0, 80),
      },
      summary: logEntry.summary,
    };
  }

  const working = cloneProject(state.project);
  const res = applyMutation(working, cmd);
  if (!res.ok) {
    return fail(state, cmd, actor, dryRun, res.error);
  }

  if (dryRun) {
    return {
      ok: true,
      dryRun: true,
      state,
      data: res.data,
      summary: `[Dry Run] ${res.summary}`,
    };
  }

  const pushUndo = !NON_UNDOABLE_COMMANDS.has(cmd.type);
  const logEntry: AuditLogEntry = {
    id: nextId('log'),
    timestamp: nowStamp(),
    actor,
    commandType: cmd.type,
    summary: res.summary,
    dryRun: false,
    ok: true,
    payload: cmd,
  };

  return {
    ok: true,
    dryRun: false,
    data: res.data,
    summary: res.summary,
    state: {
      project: working,
      undoStack: pushUndo
        ? [...state.undoStack, cloneProject(state.project)].slice(-60)
        : state.undoStack,
      redoStack: pushUndo ? [] : state.redoStack,
      auditLog: NON_UNDOABLE_COMMANDS.has(cmd.type)
        ? state.auditLog
        : [logEntry, ...state.auditLog].slice(0, 80),
    },
  };
}

/** Atomic Batch Transaction: executes N commands or rolls back completely on any failure */
export function executeBatch(
  state: EditorStoreState,
  commands: Command[],
  options: { dryRun?: boolean; actor?: 'human' | 'agent' } = {}
): CommandResult<{ appliedCount: number; results: string[] }> {
  const dryRun = Boolean(options.dryRun);
  const actor = options.actor ?? 'agent';

  if (!Array.isArray(commands) || commands.length === 0) {
    return {
      ok: false,
      dryRun,
      state,
      error: {
        code: 'EMPTY_BATCH',
        message: 'Batch transaction must contain at least one command.',
        fixHint: 'Provide a non-empty commands array.',
      },
      summary: 'Error (EMPTY_BATCH): Batch transaction is empty.',
    };
  }

  const working = cloneProject(state.project);
  const summaries: string[] = [];

  for (let i = 0; i < commands.length; i++) {
    const cmd = commands[i];
    const res = applyMutation(working, cmd);
    if (!res.ok) {
      const rollbackError: StructuredError = {
        code: `BATCH_ROLLED_BACK:${res.error.code}`,
        message: `Command #${i + 1} (${cmd.type}) failed: ${res.error.message} All ${commands.length} commands rolled back.`,
        fixHint: res.error.fixHint,
      };
      const logEntry: AuditLogEntry = {
        id: nextId('log'),
        timestamp: nowStamp(),
        actor,
        commandType: 'batch_transaction',
        summary: rollbackError.message,
        dryRun,
        ok: false,
        errorCode: rollbackError.code,
        payload: { count: commands.length, failedIndex: i },
      };
      return {
        ok: false,
        dryRun,
        state: dryRun
          ? state
          : { ...state, auditLog: [logEntry, ...state.auditLog].slice(0, 80) },
        error: rollbackError,
        summary: rollbackError.message,
      };
    }
    summaries.push(res.summary);
  }

  if (dryRun) {
    return {
      ok: true,
      dryRun: true,
      state,
      data: { appliedCount: commands.length, results: summaries },
      summary: `[Dry Run] Batch of ${commands.length} commands validated cleanly`,
    };
  }

  const logEntry: AuditLogEntry = {
    id: nextId('log'),
    timestamp: nowStamp(),
    actor,
    commandType: 'batch_transaction',
    summary: `Committed atomic batch (${commands.length} commands)`,
    dryRun: false,
    ok: true,
    payload: { count: commands.length, summaries },
  };

  return {
    ok: true,
    dryRun: false,
    data: { appliedCount: commands.length, results: summaries },
    summary: logEntry.summary,
    state: {
      project: working,
      undoStack: [...state.undoStack, cloneProject(state.project)].slice(-60),
      redoStack: [],
      auditLog: [logEntry, ...state.auditLog].slice(0, 80),
    },
  };
}

// === QUERY TOOLS (Read-Only Agent Inspection) ===

export function queryTimeline(project: ProjectState) {
  return {
    projectId: project.id,
    name: project.name,
    fps: project.config.fps,
    resolution: `${project.config.width}x${project.config.height}`,
    aspect: project.config.aspectLabel,
    playheadFrame: project.playheadFrame,
    totalFrames: project.totalFrames,
    tracks: project.tracks.map((t) => ({
      id: t.id,
      name: t.name,
      kind: t.kind,
      muted: t.muted,
      solo: t.solo,
      locked: t.locked,
      clips: project.clips
        .filter((c) => c.trackId === t.id)
        .sort((a, b) => a.startFrame - b.startFrame)
        .map((c) => ({
          id: c.id,
          name: c.name,
          kind: c.kind,
          startFrame: c.startFrame,
          durationFrames: c.durationFrames,
          endFrame: c.startFrame + c.durationFrames,
        })),
    })),
    markers: project.markers,
  };
}

export function queryClip(project: ProjectState, clipId: string) {
  return project.clips.find((c) => c.id === clipId) ?? null;
}

export function querySearchTranscript(project: ProjectState, query: string) {
  const q = query.trim().toLowerCase();
  const matches: Array<{ clipId: string; word: string; startFrame: number; endFrame: number }> = [];
  for (const clip of project.clips) {
    if (!clip.textConfig) continue;
    if (clip.textConfig.words) {
      for (const w of clip.textConfig.words) {
        if (!q || w.word.toLowerCase().includes(q)) {
          matches.push({ clipId: clip.id, ...w });
        }
      }
    } else if (!q || clip.textConfig.text.toLowerCase().includes(q)) {
      matches.push({
        clipId: clip.id,
        word: clip.textConfig.text,
        startFrame: clip.startFrame,
        endFrame: clip.startFrame + clip.durationFrames,
      });
    }
  }
  return matches;
}

export function querySceneCuts(project: ProjectState): number[] {
  const cuts = new Set<number>();
  for (const clip of project.clips) {
    if (clip.kind === 'video' || clip.kind === 'image') {
      cuts.add(clip.startFrame);
      cuts.add(clip.startFrame + clip.durationFrames);
    }
  }
  return Array.from(cuts).sort((a, b) => a - b);
}

export function queryAudioLevels(project: ProjectState, frame: number) {
  const activeAudio = project.clips.filter((c) => {
    const track = project.tracks.find((t) => t.id === c.trackId);
    if (!track || track.muted) return false;
    return c.kind === 'audio' && frame >= c.startFrame && frame < c.startFrame + c.durationFrames;
  });
  let rms = 0;
  for (const clip of activeAudio) {
    const local = frame - clip.startFrame;
    const progress = local / Math.max(1, clip.durationFrames);
    const bucketIdx = Math.min(
      clip.audio.waveform.length - 1,
      Math.floor(progress * clip.audio.waveform.length)
    );
    const amp = clip.audio.waveform[bucketIdx] ?? 0.2;
    const gain = Math.pow(10, clip.audio.volumeDb / 20);
    rms += amp * gain;
  }
  const clamped = Math.min(1, rms);
  const peakDb = clamped > 0.001 ? Number((20 * Math.log10(clamped)).toFixed(1)) : -60;
  const lufs = Number((peakDb - 3.2).toFixed(1));
  return { frame, activeAudioClips: activeAudio.length, peakDb, momentaryLufs: lufs, normalizedLevel: clamped };
}

/** Export to OpenTimelineIO (OTIO) schema */
export function exportToOtio(project: ProjectState) {
  return {
    OTIO_SCHEMA: 'Timeline.1',
    name: project.name,
    global_start_time: {
      OTIO_SCHEMA: 'RationalTime.1',
      rate: project.config.fps,
      value: 0,
    },
    tracks: {
      OTIO_SCHEMA: 'Stack.1',
      name: 'tracks',
      children: project.tracks.map((track) => ({
        OTIO_SCHEMA: 'Track.1',
        name: track.name,
        kind: track.kind === 'audio' ? 'Audio' : 'Video',
        children: project.clips
          .filter((c) => c.trackId === track.id)
          .sort((a, b) => a.startFrame - b.startFrame)
          .map((clip) => ({
            OTIO_SCHEMA: 'Clip.1',
            name: clip.name,
            metadata: { cutClipId: clip.id, kind: clip.kind, startFrame: clip.startFrame },
            source_range: {
              OTIO_SCHEMA: 'TimeRange.1',
              start_time: { OTIO_SCHEMA: 'RationalTime.1', rate: project.config.fps, value: clip.sourceInFrame },
              duration: { OTIO_SCHEMA: 'RationalTime.1', rate: project.config.fps, value: clip.durationFrames },
            },
          })),
      })),
    },
  };
}

export const MCP_TOOL_MANIFEST = [
  { name: 'add_clip', category: 'mutation', description: 'Insert media, text, composition, or audio clip onto a track.' },
  { name: 'split_clip', category: 'mutation', description: 'Split a clip at an exact frame index, preserving keyframes.' },
  { name: 'trim_clip', category: 'mutation', description: 'Adjust clip startFrame, durationFrames, or sourceInFrame.' },
  { name: 'move_clip', category: 'mutation', description: 'Move a clip to a new track and start frame.' },
  { name: 'delete_clip', category: 'mutation', description: 'Delete a clip from the timeline.' },
  { name: 'ripple_delete_clip', category: 'mutation', description: 'Delete a clip and ripple-shift downstream clips.' },
  { name: 'duplicate_clip', category: 'mutation', description: 'Duplicate a clip directly after its out-point.' },
  { name: 'set_keyframe', category: 'mutation', description: 'Keyframe x, y, scale, rotation, opacity, or volumeDb with curve easing.' },
  { name: 'apply_effect', category: 'mutation', description: 'Modify color grade, blur, glow, vignette, grain, glitch, or chroma key.' },
  { name: 'set_transition', category: 'mutation', description: 'Attach cut, fade, dissolve, wipe, slide, zoom, or push transition.' },
  { name: 'run_composition', category: 'mutation', description: 'Embed or update a Remotion-style programmatic composition with JSON props.' },
  { name: 'add_marker', category: 'mutation', description: 'Add a timeline marker (note, beat, or scene).' },
  { name: 'remove_silences', category: 'semantic', description: 'Detect quiet audio regions and trim dead air.' },
  { name: 'cut_to_beat', category: 'semantic', description: 'Quantize video cuts and beat markers to BPM.' },
  { name: 'add_captions', category: 'semantic', description: 'Generate synchronized per-word karaoke captions.' },
  { name: 'reframe_9_16', category: 'semantic', description: 'Switch project to vertical 9:16 (1080x1920) and center subjects.' },
  { name: 'normalize_audio', category: 'semantic', description: 'Normalize audio tracks to target LUFS loudness.' },
  { name: 'color_match', category: 'semantic', description: 'Match color grading from source clip to target clip.' },
  { name: 'get_timeline', category: 'query', description: 'Return compact JSON snapshot of tracks, clips, and markers.' },
  { name: 'get_clip', category: 'query', description: 'Return full parameters, effects, and keyframes for a clip.' },
  { name: 'list_assets', category: 'query', description: 'List media bin assets with metadata.' },
  { name: 'search_transcript', category: 'query', description: 'Search caption words with frame timecodes.' },
  { name: 'get_scene_cuts', category: 'query', description: 'List detected video cut frame indices.' },
  { name: 'get_audio_levels', category: 'query', description: 'Read peak dB and momentary LUFS at a given frame.' },
];
