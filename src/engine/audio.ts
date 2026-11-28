import type { ProjectState } from '../core/types';

/**
 * Lightweight Web Audio procedural synth & multitrack playback engine.
 * Generates subtle analog pulse ticks synced to timeline audio clips & beat grid
 * while respecting track mute/solo and clip volumeDb.
 */
class CutAudioEngine {
  private ctx: AudioContext | null = null;
  private lastBeatTriggered = -1;

  private ensureContext(): AudioContext | null {
    if (typeof window === 'undefined') return null;
    if (!this.ctx) {
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      if (!AudioCtx) return null;
      this.ctx = new AudioCtx();
    }
    if (this.ctx.state === 'suspended') {
      void this.ctx.resume();
    }
    return this.ctx;
  }

  public onPlaybackFrame(project: ProjectState, frame: number): void {
    const audioTracks = project.tracks.filter((t) => t.kind === 'audio');
    const hasSolo = audioTracks.some((t) => t.solo);
    const activeClips = project.clips.filter((c) => {
      if (c.kind !== 'audio') return false;
      const track = audioTracks.find((t) => t.id === c.trackId);
      if (!track || track.muted) return false;
      if (hasSolo && !track.solo) return false;
      return frame >= c.startFrame && frame < c.startFrame + c.durationFrames;
    });

    if (activeClips.length === 0) return;
    const framesPerBeat = Math.max(8, Math.round((project.config.fps * 60) / 120));
    const beatIndex = Math.floor(frame / framesPerBeat);
    if (beatIndex === this.lastBeatTriggered) return;
    this.lastBeatTriggered = beatIndex;

    const ctx = this.ensureContext();
    if (!ctx) return;

    const now = ctx.currentTime;
    const primary = activeClips[0];
    const gainLinear = Math.min(0.18, Math.pow(10, primary.audio.volumeDb / 20) * 0.12);
    if (gainLinear < 0.002) return;

    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    const isDownbeat = beatIndex % 4 === 0;

    osc.type = isDownbeat ? 'triangle' : 'sine';
    osc.frequency.setValueAtTime(isDownbeat ? 110 : 164.81, now);
    osc.frequency.exponentialRampToValueAtTime(isDownbeat ? 55 : 110, now + 0.14);

    gain.gain.setValueAtTime(gainLinear, now);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.16);

    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + 0.17);
  }

  public reset(): void {
    this.lastBeatTriggered = -1;
  }
}

export const cutAudioEngine = new CutAudioEngine();
