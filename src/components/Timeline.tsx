import React, { useMemo, useRef, useState } from 'react';
import {
  Copy,
  Eye,
  EyeOff,
  Flag,
  Lock,
  Magnet,
  Redo2,
  Scissors,
  Trash2,
  Undo2,
  Unlock,
  Volume2,
  VolumeX,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { formatTimecode } from '../core/keyframes';
import type { Clip, Command, ProjectState } from '../core/types';
import { RangeSlider } from './RangeSlider';

interface TimelineProps {
  project: ProjectState;
  canUndo: boolean;
  canRedo: boolean;
  onDispatch: (cmd: Command) => void;
}

const TRACK_HEADER_WIDTH = 168;

function getClipTypeVar(kind: Clip['kind']): string {
  switch (kind) {
    case 'audio':
      return 'var(--audio)';
    case 'comp':
      return 'var(--comp)';
    case 'text':
    case 'shape':
    case 'adjustment':
      return 'var(--overlay)';
    case 'video':
    case 'image':
    default:
      return 'var(--video)';
  }
}

export const Timeline: React.FC<TimelineProps> = ({
  project,
  canUndo,
  canRedo,
  onDispatch,
}) => {
  const [pxPerFrame, setPxPerFrame] = useState(2.2);
  const [activeSnapFrame, setActiveSnapFrame] = useState<number | null>(null);
  const [dragging, setDragging] = useState<{
    mode: 'move' | 'trim-left' | 'trim-right';
    clipId: string;
    originX: number;
    origStart: number;
    origDuration: number;
    trackId: string;
  } | null>(null);
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);

  const selectedClip = project.clips.find((c) => c.id === project.selectedClipId) ?? null;
  const totalWidth = Math.max(900, Math.ceil((project.totalFrames + 90) * pxPerFrame));

  // Snap candidates: playhead, markers, and all clip edges
  const snapFrames = useMemo(() => {
    const pts = new Set<number>([0, project.playheadFrame]);
    for (const m of project.markers) pts.add(m.frame);
    for (const c of project.clips) {
      pts.add(c.startFrame);
      pts.add(c.startFrame + c.durationFrames);
    }
    return Array.from(pts);
  }, [project.clips, project.markers, project.playheadFrame]);

  const snapIfEnabled = (frame: number): { snapped: number; hit: number | null } => {
    if (!project.snapEnabled) return { snapped: Math.max(0, Math.round(frame)), hit: null };
    const threshold = Math.max(3, Math.round(8 / pxPerFrame));
    let best = frame;
    let bestDist = threshold + 1;
    let hit: number | null = null;
    for (const pt of snapFrames) {
      const dist = Math.abs(pt - frame);
      if (dist < bestDist) {
        bestDist = dist;
        best = pt;
        hit = pt;
      }
    }
    return { snapped: Math.max(0, Math.round(best)), hit };
  };

  const handleRulerPointer = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const frame = Math.max(0, Math.min(project.totalFrames, Math.round(x / pxPerFrame)));
    onDispatch({ type: 'set_playhead', frame });
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    const deltaFrames = Math.round((e.clientX - dragging.originX) / pxPerFrame);
    if (dragging.mode === 'move') {
      const { snapped, hit } = snapIfEnabled(Math.max(0, dragging.origStart + deltaFrames));
      setActiveSnapFrame(hit);
      onDispatch({
        type: 'move_clip',
        clipId: dragging.clipId,
        trackId: dragging.trackId,
        startFrame: snapped,
      });
    } else if (dragging.mode === 'trim-right') {
      setActiveSnapFrame(null);
      const nextDur = Math.max(10, dragging.origDuration + deltaFrames);
      onDispatch({
        type: 'trim_clip',
        clipId: dragging.clipId,
        durationFrames: nextDur,
      });
    } else if (dragging.mode === 'trim-left') {
      setActiveSnapFrame(null);
      const clampedDelta = Math.min(dragging.origDuration - 10, deltaFrames);
      const nextStart = Math.max(0, dragging.origStart + clampedDelta);
      const actualDelta = nextStart - dragging.origStart;
      onDispatch({
        type: 'trim_clip',
        clipId: dragging.clipId,
        startFrame: nextStart,
        durationFrames: Math.max(10, dragging.origDuration - actualDelta),
      });
    }
  };

  const handlePointerUp = () => {
    if (dragging) setDragging(null);
    if (activeSnapFrame !== null) setActiveSnapFrame(null);
  };

  const handleSplitAtPlayhead = () => {
    const target =
      selectedClip &&
      project.playheadFrame > selectedClip.startFrame + 2 &&
      project.playheadFrame < selectedClip.startFrame + selectedClip.durationFrames - 2
        ? selectedClip
        : project.clips.find(
            (c) =>
              project.playheadFrame > c.startFrame + 2 &&
              project.playheadFrame < c.startFrame + c.durationFrames - 2
          );
    if (target) {
      onDispatch({ type: 'split_clip', clipId: target.id, frame: project.playheadFrame });
    }
  };

  const rulerTicks = useMemo(() => {
    const step = pxPerFrame >= 3 ? 15 : pxPerFrame >= 1.5 ? 30 : 60;
    const arr: number[] = [];
    for (let f = 0; f <= project.totalFrames + 60; f += step) arr.push(f);
    return arr;
  }, [project.totalFrames, pxPerFrame]);

  const getClipAssetThumb = (clip: Clip): string | undefined => {
    if (!clip.assetId) return undefined;
    return project.assets.find((a) => a.id === clip.assetId)?.src;
  };

  return (
    <section
      aria-label="Timeline"
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      className="h-68 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] overflow-hidden flex flex-col select-none"
    >
      {/* Timeline Toolbar: 40px, no bottom border */}
      <div className="h-10 px-3.5 flex items-center justify-between gap-4 shrink-0">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => onDispatch({ type: 'undo' })}
            disabled={!canUndo}
            aria-label="Undo"
            title="Undo (Ctrl+Z)"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] disabled:opacity-35 transition-colors duration-[120ms]"
          >
            <Undo2 className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={() => onDispatch({ type: 'redo' })}
            disabled={!canRedo}
            aria-label="Redo"
            title="Redo (Ctrl+Shift+Z)"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] disabled:opacity-35 transition-colors duration-[120ms]"
          >
            <Redo2 className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>

          <div className="w-px h-4 bg-[var(--line)] mx-1" />

          <button
            type="button"
            onClick={handleSplitAtPlayhead}
            aria-label="Split clip at playhead"
            title="Split / Razor at Playhead (B / C)"
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center gap-1.5 text-xs text-[var(--text)] transition-colors duration-[120ms]"
          >
            <Scissors className="w-3.5 h-3.5 text-[var(--text-dim)]" strokeWidth={1.75} />
            <span>Split</span>
          </button>

          <button
            type="button"
            disabled={!selectedClip}
            onClick={() =>
              selectedClip && onDispatch({ type: 'duplicate_clip', clipId: selectedClip.id })
            }
            aria-label="Duplicate selected clip"
            title="Duplicate Clip (Ctrl+D)"
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center gap-1.5 text-xs text-[var(--text-dim)] hover:text-[var(--text)] disabled:opacity-35 transition-colors duration-[120ms]"
          >
            <Copy className="w-3.5 h-3.5" strokeWidth={1.75} />
            <span>Duplicate</span>
          </button>

          <button
            type="button"
            disabled={!selectedClip}
            onClick={() =>
              selectedClip && onDispatch({ type: 'ripple_delete_clip', clipId: selectedClip.id })
            }
            aria-label="Ripple delete selected clip"
            title="Ripple delete (Shift+Del)"
            className={`h-7 px-2.5 rounded-[var(--r-md)] flex items-center gap-1.5 text-xs font-medium disabled:opacity-35 transition-colors duration-[120ms] ${
              selectedClip
                ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                : 'bg-[var(--raised)] text-[var(--text-dim)]'
            }`}
          >
            <Trash2 className="w-3.5 h-3.5" strokeWidth={1.75} />
            <span>Ripple</span>
          </button>

          <div className="w-px h-4 bg-[var(--line)] mx-1" />

          <button
            type="button"
            onClick={() => onDispatch({ type: 'toggle_snap' })}
            aria-label="Toggle magnetic snap"
            aria-pressed={project.snapEnabled}
            title="Magnetic snapping (S)"
            className={`h-7 px-2.5 rounded-[var(--r-md)] flex items-center gap-1.5 text-xs font-medium transition-colors duration-[120ms] ${
              project.snapEnabled
                ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                : 'bg-[var(--raised)] text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised-2)]'
            }`}
          >
            <Magnet className="w-3.5 h-3.5" strokeWidth={1.75} />
            <span>Snap</span>
          </button>

          <button
            type="button"
            onClick={() =>
              onDispatch({
                type: 'add_marker',
                frame: project.playheadFrame,
                label: `M${project.markers.length + 1}`,
                kind: 'note',
              })
            }
            aria-label="Add timeline marker"
            title="Add Marker (M)"
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center gap-1.5 text-xs text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <Flag className="w-3.5 h-3.5 text-[var(--text-dim)]" strokeWidth={1.75} />
            <span>Marker</span>
          </button>
        </div>

        {/* Right: Clip Count + Zoom */}
        <div className="flex items-center gap-3">
          <span
            data-testid="timeline-clip-count"
            className="text-[11px] font-mono tabular-nums text-[var(--text-dim)]"
          >
            {project.clips.length} clips · {project.markers.length} markers
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setPxPerFrame((z) => Math.max(0.8, Number((z - 0.4).toFixed(2))))}
              aria-label="Zoom out timeline"
              className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
            >
              <ZoomOut className="w-3.5 h-3.5" strokeWidth={1.75} />
            </button>
            <RangeSlider
              min={0.8}
              max={6}
              step={0.2}
              value={pxPerFrame}
              onChange={setPxPerFrame}
              ariaLabel="Timeline zoom"
              className="w-20"
            />
            <button
              type="button"
              onClick={() => setPxPerFrame((z) => Math.min(6, Number((z + 0.4).toFixed(2))))}
              aria-label="Zoom in timeline"
              className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
            >
              <ZoomIn className="w-3.5 h-3.5" strokeWidth={1.75} />
            </button>
          </div>
        </div>
      </div>

      {/* Multi-Track Body */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Track Headers Column (--panel) */}
        <div
          style={{ width: TRACK_HEADER_WIDTH }}
          className="shrink-0 bg-[var(--panel)] border-r border-[var(--line)] flex flex-col"
        >
          {/* Ruler Corner */}
          <div className="h-7 px-3.5 border-b border-[var(--line)] flex items-center text-[11px] font-medium text-[var(--text-dim)]">
            Tracks
          </div>
          <div className="flex-1 overflow-y-hidden">
            {project.tracks.map((track) => (
              <div
                key={track.id}
                className="h-9 px-3.5 border-b border-[var(--line)]/50 flex items-center justify-between gap-1"
              >
                <span className="text-[11px] font-normal text-[var(--text)] truncate">
                  {track.name}
                </span>
                <div className="flex items-center gap-0.5 shrink-0">
                  <button
                    type="button"
                    onClick={() =>
                      onDispatch({ type: 'toggle_track', trackId: track.id, field: 'muted' })
                    }
                    aria-label={`Mute ${track.name}`}
                    title="Mute"
                    className={`w-5 h-5 rounded-[var(--r-full)] flex items-center justify-center text-[10px] font-mono transition-colors duration-[120ms] ${
                      track.muted
                        ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                        : 'text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised)]'
                    }`}
                  >
                    {track.kind === 'audio' ? (
                      track.muted ? (
                        <VolumeX className="w-3 h-3" strokeWidth={1.75} />
                      ) : (
                        <Volume2 className="w-3 h-3" strokeWidth={1.75} />
                      )
                    ) : track.muted ? (
                      <EyeOff className="w-3 h-3" strokeWidth={1.75} />
                    ) : (
                      <Eye className="w-3 h-3" strokeWidth={1.75} />
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      onDispatch({ type: 'toggle_track', trackId: track.id, field: 'solo' })
                    }
                    aria-label={`Solo ${track.name}`}
                    title="Solo"
                    className={`w-5 h-5 rounded-[var(--r-full)] flex items-center justify-center text-[10px] font-mono transition-colors duration-[120ms] ${
                      track.solo
                        ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                        : 'text-[var(--text-dim)] hover:text-[var(--text)] hover:bg-[var(--raised)]'
                    }`}
                  >
                    S
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      onDispatch({ type: 'toggle_track', trackId: track.id, field: 'locked' })
                    }
                    aria-label={`Lock ${track.name}`}
                    title="Lock track"
                    className={`w-5 h-5 rounded-[var(--r-full)] flex items-center justify-center transition-colors duration-[120ms] ${
                      track.locked
                        ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)]'
                        : 'text-[var(--text-mute)] hover:text-[var(--text)] hover:bg-[var(--raised)]'
                    }`}
                  >
                    {track.locked ? (
                      <Lock className="w-3 h-3" strokeWidth={1.75} />
                    ) : (
                      <Unlock className="w-3 h-3" strokeWidth={1.75} />
                    )}
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* Scrollable Track Lanes + Ruler + Playhead */}
        <div ref={scrollContainerRef} className="flex-1 overflow-x-auto overflow-y-auto relative bg-[var(--panel)]">
          <div style={{ width: totalWidth }} className="relative min-h-full">
            {/* Time Ruler: ticks --text-mute, labels --text-dim, rounded diamond markers in --warm */}
            <div
              onClick={handleRulerPointer}
              className="h-7 bg-[var(--panel)] border-b border-[var(--line)] relative cursor-ew-resize"
            >
              {rulerTicks.map((frame) => (
                <div
                  key={frame}
                  style={{ left: frame * pxPerFrame }}
                  className="absolute top-1 bottom-0 border-l border-[var(--text-mute)]/40 pl-1.5 flex items-center"
                >
                  <span className="text-[9px] font-mono tabular-nums text-[var(--text-dim)]">
                    {formatTimecode(frame, project.config.fps).slice(3)}
                  </span>
                </div>
              ))}

              {/* Markers: small rounded diamonds in --text */}
              {project.markers.map((marker) => (
                <button
                  key={marker.id}
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onDispatch({ type: 'set_playhead', frame: marker.frame });
                  }}
                  title={`${marker.label} (${marker.frame}f)`}
                  aria-label={`Marker ${marker.label}`}
                  style={{ left: Math.max(7, marker.frame * pxPerFrame) }}
                  className="absolute bottom-1 -translate-x-1/2 w-2.5 h-2.5 rotate-45 rounded-[2px] bg-[var(--text)] hover:opacity-80 transition-opacity duration-[120ms]"
                />
              ))}
            </div>

            {/* Alternating Track Lanes (--panel / --lane-alt) */}
            {project.tracks.map((track, trackIdx) => {
              const clips = project.clips.filter((c) => c.trackId === track.id);
              const laneBg = trackIdx % 2 === 0 ? 'bg-[var(--panel)]' : 'bg-[var(--lane-alt)]';
              return (
                <div
                  key={track.id}
                  className={`h-9 border-b border-[var(--line)]/50 relative ${laneBg} ${
                    track.locked ? 'opacity-50' : ''
                  }`}
                >
                  {clips.map((clip) => {
                    const isSelected = clip.id === project.selectedClipId;
                    const leftPx = clip.startFrame * pxPerFrame;
                    const widthPx = Math.max(24, clip.durationFrames * pxPerFrame);
                    const thumb = getClipAssetThumb(clip);
                    const hasKeyframes = Object.values(clip.keyframes).some(
                      (arr) => arr && arr.length > 0
                    );
                    const clipColor = getClipTypeVar(clip.kind);

                    return (
                      <div
                        key={clip.id}
                        data-testid={`clip-${clip.id}`}
                        style={
                          {
                            left: leftPx,
                            width: widthPx,
                            '--clip-color': clipColor,
                          } as React.CSSProperties
                        }
                        onPointerDown={(e) => {
                          e.stopPropagation();
                          onDispatch({ type: 'select_clip', clipId: clip.id });
                          if (track.locked) return;
                          setDragging({
                            mode: 'move',
                            clipId: clip.id,
                            originX: e.clientX,
                            origStart: clip.startFrame,
                            origDuration: clip.durationFrames,
                            trackId: track.id,
                          });
                        }}
                        className={`cut-clip absolute top-1 bottom-1 overflow-hidden cursor-grab active:cursor-grabbing transition-colors duration-[120ms] ${
                          isSelected ? 'cut-clip-selected z-10' : ''
                        }`}
                      >
                        {/* Subtle thumbnail backdrop inside video clips */}
                        {thumb && (
                          <img
                            src={thumb}
                            alt=""
                            aria-hidden="true"
                            referrerPolicy="no-referrer"
                            className="absolute inset-0 w-full h-full object-cover opacity-20 pointer-events-none"
                          />
                        )}

                        {/* Waveform bars inside audio clips in type color at 70% */}
                        {clip.kind === 'audio' && (
                          <div className="absolute inset-x-1.5 bottom-0.5 top-3 flex items-end gap-[1.5px] pointer-events-none">
                            {clip.audio.waveform
                              .slice(0, Math.min(64, Math.floor(widthPx / 3)))
                              .map((amp, i) => (
                                <div
                                  key={i}
                                  className="flex-1 rounded-t-[var(--r-full)]"
                                  style={{
                                    height: `${Math.max(12, Math.round(amp * 100))}%`,
                                    backgroundColor:
                                      'color-mix(in srgb, var(--audio) 70%, transparent)',
                                  }}
                                />
                              ))}
                          </div>
                        )}

                        {/* Clip label & rounded --text keyframe diamond */}
                        <div className="relative z-10 px-2 h-full flex items-center justify-between gap-1.5 pointer-events-none">
                          <span className="text-[10px] font-medium text-[var(--text)] truncate">
                            {clip.name}
                          </span>
                          {hasKeyframes && (
                            <span
                              aria-label="Has keyframes"
                              className="w-2 h-2 rotate-45 rounded-[2px] bg-[var(--text)] shrink-0"
                            />
                          )}
                        </div>

                        {/* Left Trim Handle */}
                        <button
                          type="button"
                          aria-label={`Trim start of ${clip.name}`}
                          onPointerDown={(e) => {
                            e.stopPropagation();
                            onDispatch({ type: 'select_clip', clipId: clip.id });
                            if (track.locked) return;
                            setDragging({
                              mode: 'trim-left',
                              clipId: clip.id,
                              originX: e.clientX,
                              origStart: clip.startFrame,
                              origDuration: clip.durationFrames,
                              trackId: track.id,
                            });
                          }}
                          className="absolute left-0 top-0 bottom-0 w-1.5 cursor-col-resize hover:bg-[var(--accent)]/60 rounded-l-[var(--r-sm)] z-20 transition-colors duration-[120ms]"
                        />

                        {/* Right Trim Handle */}
                        <button
                          type="button"
                          aria-label={`Trim end of ${clip.name}`}
                          onPointerDown={(e) => {
                            e.stopPropagation();
                            onDispatch({ type: 'select_clip', clipId: clip.id });
                            if (track.locked) return;
                            setDragging({
                              mode: 'trim-right',
                              clipId: clip.id,
                              originX: e.clientX,
                              origStart: clip.startFrame,
                              origDuration: clip.durationFrames,
                              trackId: track.id,
                            });
                          }}
                          className="absolute right-0 top-0 bottom-0 w-1.5 cursor-col-resize hover:bg-[var(--accent)]/60 rounded-r-[var(--r-sm)] z-20 transition-colors duration-[120ms]"
                        />
                      </div>
                    );
                  })}
                </div>
              );
            })}

            {/* Snap Guide Line: --text-mute 1px dashed */}
            {activeSnapFrame !== null && (
              <div
                style={{ left: activeSnapFrame * pxPerFrame }}
                className="absolute top-0 bottom-0 border-l border-dashed border-[var(--text-mute)] pointer-events-none z-25"
              />
            )}

            {/* Playhead: 2px --accent line + rounded pill handle with timecode */}
            <div
              style={{ left: project.playheadFrame * pxPerFrame }}
              className="absolute top-0 bottom-0 w-0.5 bg-[var(--accent)] pointer-events-none z-30"
            >
              <div className="absolute top-0.5 left-1/2 -translate-x-1/2 px-1.5 py-0.5 rounded-[var(--r-full)] bg-[var(--accent)] text-[var(--on-accent)] font-semibold ring-2 ring-[var(--panel)] text-[9px] font-mono tabular-nums leading-none whitespace-nowrap">
                {formatTimecode(project.playheadFrame, project.config.fps).slice(3)}
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
};
