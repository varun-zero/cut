import React, { useMemo, useRef, useState } from 'react';
import type { Clip, Command, Marker, ProjectState, Track } from '../core/types';
import {
  computeRulerStep,
  formatRulerLabel,
  type TimelineTool,
  type TrackDensity,
} from '../core/uiHelpers';
import { ContextMenu, type ContextMenuItem } from './ContextMenu';
import {
  IconChevronDown,
  IconChevronRight,
  IconComps,
  IconDuplicate,
  IconEye,
  IconEyeOff,
  IconLock,
  IconMarker,
  IconPan,
  IconRedo,
  IconRipple,
  IconRippleDelete,
  IconRoll,
  IconSearch,
  IconSelect,
  IconSlip,
  IconSnap,
  IconSpeaker,
  IconSpeakerMute,
  IconSplit,
  IconTrash,
  IconUndo,
  IconUnlock,
  IconZoomFit,
  IconZoomIn,
  IconZoomOut,
  type IconProps,
} from './Icons';
import { RangeSlider } from './RangeSlider';

interface TimelineProps {
  project: ProjectState;
  height: number;
  canUndo: boolean;
  canRedo: boolean;
  activeTool: TimelineTool;
  trackDensity: TrackDensity;
  onChangeTool: (tool: TimelineTool) => void;
  onChangeDensity: (density: TrackDensity) => void;
  onDispatch: (cmd: Command) => void;
  onEditCompCode: (templateId: string, clipId: string) => void;
}

const TRACK_HEADER_WIDTH = 192;

const TOOL_ITEMS: Array<{
  id: TimelineTool;
  label: string;
  shortcut: string;
  Icon: React.FC<IconProps>;
}> = [
  { id: 'select', label: 'Select', shortcut: 'V', Icon: IconSelect },
  { id: 'razor', label: 'Razor', shortcut: 'C', Icon: IconSplit },
  { id: 'ripple', label: 'Ripple Edit', shortcut: 'B', Icon: IconRipple },
  { id: 'slip', label: 'Slip', shortcut: 'Y', Icon: IconSlip },
  { id: 'roll', label: 'Roll', shortcut: 'N', Icon: IconRoll },
  { id: 'hand', label: 'Hand', shortcut: 'H', Icon: IconPan },
  { id: 'zoom', label: 'Zoom', shortcut: 'Z', Icon: IconSearch },
];

const MARKER_KINDS: Marker['kind'][] = ['note', 'scene', 'beat'];

function getClipTypeVar(kind: Clip['kind']): string {
  switch (kind) {
    case 'audio':
      return 'var(--clip-audio)';
    case 'comp':
      return 'var(--clip-comp)';
    case 'text':
      return 'var(--clip-text)';
    case 'adjustment':
    case 'shape':
      return 'var(--clip-effect)';
    case 'video':
    case 'image':
    default:
      return 'var(--clip-video)';
  }
}

function stripTrackPrefix(name: string): string {
  const stripped = name.replace(/^[A-Z]\d+\s+/i, '').trim();
  return stripped || name;
}

function hasCustomFx(clip: Clip): boolean {
  const e = clip.effects;
  return (
    Math.abs(e.exposure) > 0.01 ||
    Math.abs(e.contrast - 1) > 0.02 ||
    Math.abs(e.saturation - 1) > 0.02 ||
    Math.abs(e.temperature) > 0.02 ||
    e.blur > 0.1 ||
    e.glow > 0.02 ||
    e.glitch > 0.02
  );
}

export const Timeline: React.FC<TimelineProps> = ({
  project,
  height,
  canUndo,
  canRedo,
  activeTool,
  trackDensity,
  onChangeTool,
  onChangeDensity,
  onDispatch,
  onEditCompCode,
}) => {
  const [pxPerFrame, setPxPerFrame] = useState(2.2);
  const [activeSnapFrame, setActiveSnapFrame] = useState<number | null>(null);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [targetTrackId, setTargetTrackId] = useState<string>('track_v1');
  const [collapsedTracks, setCollapsedTracks] = useState<Record<string, boolean>>({});
  const [markerKind, setMarkerKind] = useState<Marker['kind']>('note');
  const [dropTrackId, setDropTrackId] = useState<string | null>(null);
  const [draggedTrackId, setDraggedTrackId] = useState<string | null>(null);
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; items: ContextMenuItem[] } | null>(null);

  const [dragging, setDragging] = useState<{
    mode: 'move' | 'trim-left' | 'trim-right';
    clipId: string;
    originX: number;
    origStart: number;
    origDuration: number;
    trackId: string;
  } | null>(null);

  const [marquee, setMarquee] = useState<{
    startX: number;
    startY: number;
    curX: number;
    curY: number;
  } | null>(null);

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const lanesContainerRef = useRef<HTMLDivElement | null>(null);

  const selectedClip = project.clips.find((c) => c.id === project.selectedClipId) ?? null;
  const effectiveSelectedSet = useMemo(() => {
    const s = new Set(selectedIds);
    if (project.selectedClipId) s.add(project.selectedClipId);
    return s;
  }, [selectedIds, project.selectedClipId]);

  const totalWidth = Math.max(960, Math.ceil((project.totalFrames + 120) * pxPerFrame));
  const seqEndX = project.totalFrames * pxPerFrame;
  const inFrame = project.inFrame ?? 0;
  const outFrame = project.outFrame ?? project.totalFrames;

  const snapFrames = useMemo(() => {
    const pts = new Set<number>([0, project.playheadFrame, inFrame, outFrame]);
    for (const m of project.markers) pts.add(m.frame);
    for (const c of project.clips) {
      pts.add(c.startFrame);
      pts.add(c.startFrame + c.durationFrames);
    }
    return Array.from(pts);
  }, [project.clips, project.markers, project.playheadFrame, inFrame, outFrame]);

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

  const rulerStep = useMemo(
    () => computeRulerStep(pxPerFrame, project.config.fps),
    [pxPerFrame, project.config.fps]
  );

  const rulerMajorTicks = useMemo(() => {
    const arr: number[] = [];
    for (let f = 0; f <= project.totalFrames + 90; f += rulerStep.majorFrames) arr.push(f);
    return arr;
  }, [project.totalFrames, rulerStep.majorFrames]);

  const rulerMinorTicks = useMemo(() => {
    const arr: number[] = [];
    for (let f = 0; f <= project.totalFrames + 90; f += rulerStep.minorFrames) {
      if (f % rulerStep.majorFrames !== 0) arr.push(f);
    }
    return arr;
  }, [project.totalFrames, rulerStep.majorFrames, rulerStep.minorFrames]);

  const handleRulerPointer = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const frame = Math.max(0, Math.min(project.totalFrames, Math.round(x / pxPerFrame)));
    onDispatch({ type: 'set_playhead', frame });
  };

  const handleZoomToFit = () => {
    const avail = (scrollContainerRef.current?.clientWidth ?? 900) - 48;
    const next = Math.max(0.8, Math.min(6, Number((avail / Math.max(60, project.totalFrames)).toFixed(2))));
    setPxPerFrame(next);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (marquee && lanesContainerRef.current) {
      const rect = lanesContainerRef.current.getBoundingClientRect();
      setMarquee((prev) =>
        prev
          ? { ...prev, curX: e.clientX - rect.left, curY: e.clientY - rect.top }
          : null
      );
      return;
    }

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
      const { snapped, hit } = snapIfEnabled(dragging.origStart + Math.max(10, dragging.origDuration + deltaFrames));
      setActiveSnapFrame(hit);
      onDispatch({
        type: 'trim_clip',
        clipId: dragging.clipId,
        durationFrames: Math.max(10, snapped - dragging.origStart),
      });
    } else if (dragging.mode === 'trim-left') {
      const clampedDelta = Math.min(dragging.origDuration - 10, deltaFrames);
      const { snapped, hit } = snapIfEnabled(Math.max(0, dragging.origStart + clampedDelta));
      setActiveSnapFrame(hit);
      const actualDelta = snapped - dragging.origStart;
      onDispatch({
        type: 'trim_clip',
        clipId: dragging.clipId,
        startFrame: snapped,
        durationFrames: Math.max(10, dragging.origDuration - actualDelta),
      });
    }
  };

  const handlePointerUp = () => {
    if (marquee) {
      const minX = Math.min(marquee.startX, marquee.curX);
      const maxX = Math.max(marquee.startX, marquee.curX);
      if (maxX - minX > 6) {
        const startF = minX / pxPerFrame;
        const endF = maxX / pxPerFrame;
        const hits = project.clips
          .filter((c) => c.startFrame + c.durationFrames >= startF && c.startFrame <= endF)
          .map((c) => c.id);
        setSelectedIds(hits);
        if (hits[0]) onDispatch({ type: 'select_clip', clipId: hits[0] });
      }
      setMarquee(null);
    }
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

  const getClipAssetThumb = (clip: Clip): string | undefined => {
    if (!clip.assetId) return undefined;
    return project.assets.find((a) => a.id === clip.assetId)?.src;
  };

  const handleLaneDrop = (e: React.DragEvent<HTMLDivElement>, track: Track) => {
    e.preventDefault();
    setDropTrackId(null);
    if (track.locked) return;
    const raw = e.dataTransfer.getData('application/x-cut-asset');
    if (!raw) return;
    try {
      const payload = JSON.parse(raw) as {
        assetId: string;
        kind: Clip['kind'];
        name: string;
        durationFrames: number;
      };
      const rect = e.currentTarget.getBoundingClientRect();
      const dropX = e.clientX - rect.left;
      const frame = Math.max(0, Math.round(dropX / pxPerFrame));
      onDispatch({
        type: 'add_clip',
        trackId: track.id,
        assetId: payload.assetId,
        kind: track.kind === 'audio' ? 'audio' : payload.kind,
        startFrame: frame,
        durationFrames: payload.durationFrames,
      });
    } catch {
      // Ignore invalid drag data
    }
  };

  const markerColor =
    markerKind === 'beat'
      ? 'var(--warning)'
      : markerKind === 'scene'
        ? 'var(--accent)'
        : 'var(--text-secondary)';

  const cycleMarkerKind = () => {
    const idx = MARKER_KINDS.indexOf(markerKind);
    setMarkerKind(MARKER_KINDS[(idx + 1) % MARKER_KINDS.length]);
  };

  return (
    <section
      aria-label="Timeline"
      style={{ height }}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      className="shrink-0 bg-[var(--surface-panel)] overflow-hidden flex flex-col select-none"
    >
      {/* Unified Icon-Only Timeline Toolbar (36px) */}
      <div className="h-9 px-2.5 bg-[var(--surface-elevated)] border-b border-[var(--border)] flex items-center justify-between gap-2 shrink-0 overflow-x-auto">
        <div className="flex items-center gap-1.5 shrink-0">
          {/* Edit Tool Strip (Select, Razor, Ripple, Slip, Roll, Hand, Zoom) */}
          <div
            role="group"
            aria-label="Timeline edit tools"
            className="flex items-center p-0.5 rounded-[var(--r-sm)] bg-[var(--surface-bg)] border border-[var(--border)]"
          >
            {TOOL_ITEMS.map(({ id, label, shortcut, Icon }) => {
              const active = activeTool === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onChangeTool(id)}
                  aria-label={`${label} tool (${shortcut})`}
                  aria-pressed={active}
                  title={`${label} (${shortcut})`}
                  className={`w-6 h-6 rounded-[3px] flex items-center justify-center cut-transition ${
                    active
                      ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                      : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
                  }`}
                >
                  <Icon size={14} />
                </button>
              );
            })}
          </div>

          <span className="h-4 w-px bg-[var(--border)]" aria-hidden="true" />

          {/* Undo / Redo */}
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => onDispatch({ type: 'undo' })}
              disabled={!canUndo}
              aria-label="Undo"
              title="Undo (Ctrl+Z)"
              className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-30 cut-transition"
            >
              <IconUndo size={14} />
            </button>
            <button
              type="button"
              onClick={() => onDispatch({ type: 'redo' })}
              disabled={!canRedo}
              aria-label="Redo"
              title="Redo (Ctrl+Shift+Z)"
              className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-30 cut-transition"
            >
              <IconRedo size={14} />
            </button>
          </div>

          <span className="h-4 w-px bg-[var(--border)]" aria-hidden="true" />

          {/* Icon-Only Clip Actions: Split, Duplicate, Delete, Ripple Delete */}
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={handleSplitAtPlayhead}
              aria-label="Split clip at playhead"
              title="Split at playhead (C / Ctrl+B)"
              className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
            >
              <IconSplit size={14} />
            </button>
            <button
              type="button"
              disabled={!selectedClip}
              onClick={() =>
                selectedClip && onDispatch({ type: 'duplicate_clip', clipId: selectedClip.id })
              }
              aria-label="Duplicate selected clip"
              title="Duplicate clip (Ctrl+D)"
              className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-30 cut-transition"
            >
              <IconDuplicate size={14} />
            </button>
            <button
              type="button"
              disabled={!selectedClip}
              onClick={() =>
                selectedClip && onDispatch({ type: 'delete_clip', clipId: selectedClip.id })
              }
              aria-label="Delete selected clip"
              title="Delete clip (Del)"
              className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] disabled:opacity-30 cut-transition"
            >
              <IconTrash size={14} />
            </button>
            <button
              type="button"
              disabled={!selectedClip}
              onClick={() =>
                selectedClip && onDispatch({ type: 'ripple_delete_clip', clipId: selectedClip.id })
              }
              aria-label="Ripple delete selected clip"
              title="Ripple delete (Shift+Del)"
              className="w-7 h-7 rounded-[var(--r-sm)] hover:bg-[var(--danger)]/15 flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--danger)] disabled:opacity-30 cut-transition"
            >
              <IconRippleDelete size={14} />
            </button>
          </div>

          <span className="h-4 w-px bg-[var(--border)]" aria-hidden="true" />

          {/* Icon-Only Snap & Colored Marker */}
          <button
            type="button"
            onClick={() => onDispatch({ type: 'toggle_snap' })}
            aria-label="Toggle magnetic snap"
            aria-pressed={project.snapEnabled}
            title="Snap (S)"
            className={`w-7 h-7 rounded-[var(--r-sm)] border flex items-center justify-center cut-transition ${
              project.snapEnabled
                ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--accent)]'
                : 'bg-transparent border-transparent text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
            }`}
          >
            <IconSnap size={14} />
          </button>

          <div className="flex items-center rounded-[var(--r-sm)] bg-[var(--surface-bg)] border border-[var(--border)] overflow-hidden">
            <button
              type="button"
              onClick={() =>
                onDispatch({
                  type: 'add_marker',
                  frame: project.playheadFrame,
                  label: `${markerKind === 'beat' ? 'Beat' : markerKind === 'scene' ? 'Cut' : 'M'}${project.markers.length + 1}`,
                  kind: markerKind,
                })
              }
              aria-label="Add timeline marker"
              title={`Add ${markerKind} marker (M)`}
              className="w-7 h-6 hover:bg-[var(--surface-control)] flex items-center justify-center cut-transition"
              style={{ color: markerColor }}
            >
              <IconMarker size={13} />
            </button>
            <button
              type="button"
              onClick={cycleMarkerKind}
              aria-label={`Marker kind: ${markerKind}`}
              title={`Marker color: ${markerKind} (click to cycle)`}
              className="w-5 h-6 border-l border-[var(--border)] hover:bg-[var(--surface-control)] flex items-center justify-center cut-transition"
            >
              <span
                aria-hidden="true"
                className="w-2 h-2 rotate-45 rounded-[1px]"
                style={{ backgroundColor: markerColor }}
              />
            </button>
          </div>
        </div>

        {/* Right: Row Density (S/M/L), Zoom to Fit & Zoom Slider */}
        <div className="flex items-center gap-2 shrink-0">
          <div
            role="group"
            aria-label="Track height density"
            className="flex items-center p-0.5 rounded-[var(--r-sm)] bg-[var(--surface-bg)] border border-[var(--border)] text-[10px] font-mono"
          >
            {([
              { h: 28 as TrackDensity, label: 'S' },
              { h: 40 as TrackDensity, label: 'M' },
              { h: 56 as TrackDensity, label: 'L' },
            ]).map((d) => (
              <button
                key={d.h}
                type="button"
                onClick={() => onChangeDensity(d.h)}
                aria-label={`Track height ${d.h}px`}
                aria-pressed={trackDensity === d.h}
                title={`Track row height: ${d.h}px`}
                className={`w-5 h-5 rounded-[2px] flex items-center justify-center cut-transition ${
                  trackDensity === d.h
                    ? 'bg-[var(--surface-control)] text-[var(--text-primary)] font-semibold'
                    : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)]'
                }`}
              >
                {d.label}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={handleZoomToFit}
              aria-label="Zoom timeline to fit"
              title="Zoom to fit (Shift+Z)"
              className="w-6 h-6 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
            >
              <IconZoomFit size={13} />
            </button>
            <button
              type="button"
              onClick={() => setPxPerFrame((z) => Math.max(0.8, Number((z - 0.4).toFixed(2))))}
              aria-label="Zoom out timeline"
              title="Zoom out (-)"
              className="w-6 h-6 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
            >
              <IconZoomOut size={13} />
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
              title="Zoom in (+)"
              className="w-6 h-6 rounded-[var(--r-sm)] hover:bg-[var(--surface-control)] flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
            >
              <IconZoomIn size={13} />
            </button>
          </div>
        </div>
      </div>

      {/* Multi-Track Body */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Track Headers Column */}
        <div
          style={{ width: TRACK_HEADER_WIDTH }}
          className="shrink-0 bg-[var(--surface-panel)] border-r border-[var(--border)] flex flex-col"
        >
          {/* Clean Structural Corner Aligned with Ruler + Cache + Marker Lane (37px, no text clutter) */}
          <div className="h-[37px] bg-[var(--surface-elevated)] border-b border-[var(--border)] shrink-0" />

          <div className="flex-1 overflow-y-hidden">
            {project.tracks.map((track, idx) => {
              const isCollapsed = Boolean(collapsedTracks[track.id]);
              const rowH = isCollapsed ? 24 : trackDensity;
              const isTargeted = targetTrackId === track.id;
              const shortName = stripTrackPrefix(track.name);

              return (
                <div
                  key={track.id}
                  draggable
                  onDragStart={() => setDraggedTrackId(track.id)}
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={() => {
                    if (draggedTrackId && draggedTrackId !== track.id) {
                      onDispatch({ type: 'reorder_track', trackId: draggedTrackId, toIndex: idx });
                    }
                    setDraggedTrackId(null);
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setCtxMenu({
                      x: e.clientX,
                      y: e.clientY,
                      items: [
                        {
                          id: 'target',
                          label: 'Set as Target Track',
                          onSelect: () => setTargetTrackId(track.id),
                        },
                        {
                          id: 'lock',
                          label: track.locked ? 'Unlock Track' : 'Lock Track',
                          onSelect: () => onDispatch({ type: 'toggle_track', trackId: track.id, field: 'locked' }),
                        },
                        {
                          id: 'mute',
                          label: track.muted ? 'Unmute / Show Track' : 'Mute / Hide Track',
                          onSelect: () => onDispatch({ type: 'toggle_track', trackId: track.id, field: 'muted' }),
                        },
                        {
                          id: 'solo',
                          label: track.solo ? 'Unsolo Track' : 'Solo Track',
                          onSelect: () => onDispatch({ type: 'toggle_track', trackId: track.id, field: 'solo' }),
                        },
                      ],
                    });
                  }}
                  style={{ height: rowH }}
                  className="px-2 border-b border-[var(--border)]/70 flex items-center gap-1 hover:bg-[var(--surface-elevated)]/50 cut-transition"
                >
                  {/* 1. Target Patch Badge (V2 / C1 / V1 / A1 / A2) */}
                  <button
                    type="button"
                    onClick={() => setTargetTrackId(track.id)}
                    aria-label={`Target ${track.name}`}
                    aria-pressed={isTargeted}
                    title={`Target ${track.name}`}
                    className={`w-5 h-4 rounded-[2px] border text-[9px] font-mono flex items-center justify-center shrink-0 cut-transition ${
                      isTargeted
                        ? 'bg-[var(--accent-tint)] border-[var(--accent)] text-[var(--accent)] font-semibold'
                        : 'border-[var(--border)] text-[var(--text-disabled)] hover:text-[var(--text-secondary)]'
                    }`}
                  >
                    {track.name.slice(0, 2)}
                  </button>

                  {/* 2. Lock */}
                  <button
                    type="button"
                    onClick={() => onDispatch({ type: 'toggle_track', trackId: track.id, field: 'locked' })}
                    aria-label={`Lock ${track.name}`}
                    aria-pressed={track.locked}
                    title={track.locked ? 'Unlock track' : 'Lock track'}
                    className={`w-5 h-5 rounded-[var(--r-sm)] flex items-center justify-center shrink-0 cut-transition ${
                      track.locked
                        ? 'bg-[var(--surface-control)] text-[var(--warning)]'
                        : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
                    }`}
                  >
                    {track.locked ? <IconLock size={12} /> : <IconUnlock size={12} />}
                  </button>

                  {/* 3. Visibility / Mute */}
                  <button
                    type="button"
                    onClick={() => onDispatch({ type: 'toggle_track', trackId: track.id, field: 'muted' })}
                    aria-label={`Mute ${track.name}`}
                    aria-pressed={track.muted}
                    title={track.kind === 'audio' ? 'Mute audio track' : 'Toggle visibility'}
                    className={`w-5 h-5 rounded-[var(--r-sm)] flex items-center justify-center shrink-0 cut-transition ${
                      track.muted
                        ? 'bg-[var(--danger)]/20 text-[var(--danger)]'
                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
                    }`}
                  >
                    {track.kind === 'audio' ? (
                      track.muted ? <IconSpeakerMute size={12} /> : <IconSpeaker size={12} />
                    ) : track.muted ? (
                      <IconEyeOff size={12} />
                    ) : (
                      <IconEye size={12} />
                    )}
                  </button>

                  {/* 4. Solo */}
                  <button
                    type="button"
                    onClick={() => onDispatch({ type: 'toggle_track', trackId: track.id, field: 'solo' })}
                    aria-label={`Solo ${track.name}`}
                    aria-pressed={track.solo}
                    title="Solo track"
                    className={`w-5 h-5 rounded-[var(--r-sm)] flex items-center justify-center text-[10px] font-mono shrink-0 cut-transition ${
                      track.solo
                        ? 'bg-[var(--warning)]/20 text-[var(--warning)] font-semibold'
                        : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]'
                    }`}
                  >
                    S
                  </button>

                  {/* 5. Track Name (track type already shown by V1/A1/C1 badge) */}
                  <div className="flex items-center min-w-0 flex-1 pl-1">
                    <span className="text-[11px] font-medium text-[var(--text-primary)] truncate">
                      {shortName}
                    </span>
                  </div>

                  {/* 6. Collapse */}
                  <button
                    type="button"
                    onClick={() =>
                      setCollapsedTracks((prev) => ({ ...prev, [track.id]: !prev[track.id] }))
                    }
                    aria-label={isCollapsed ? `Expand ${track.name}` : `Collapse ${track.name}`}
                    className="w-4 h-4 rounded-[2px] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] flex items-center justify-center shrink-0"
                  >
                    {isCollapsed ? <IconChevronRight size={11} /> : <IconChevronDown size={11} />}
                  </button>
                </div>
              );
            })}
          </div>
        </div>

        {/* Scrollable Ruler + Marker Lane + Track Lanes + Playhead */}
        <div ref={scrollContainerRef} className="flex-1 overflow-x-auto overflow-y-auto relative bg-[var(--surface-panel)]">
          <div style={{ width: totalWidth }} className="relative min-h-full">
            {/* Sticky Ruler Group (37px = 34px Ruler w/ Top Ticks + Bottom Markers, 3px Cache Bar) */}
            <div className="sticky top-0 z-20 bg-[var(--surface-elevated)] border-b border-[var(--border)]">
              {/* Timecode Ruler (34px: top 18px ticks & labels, bottom 16px inset markers) */}
              <div
                onClick={handleRulerPointer}
                className="h-[34px] relative cursor-ew-resize overflow-hidden"
              >
                <div
                  aria-hidden="true"
                  style={{
                    left: inFrame * pxPerFrame,
                    width: Math.max(4, (outFrame - inFrame) * pxPerFrame),
                  }}
                  className="absolute top-0 h-[2px] bg-[var(--accent)]/60 pointer-events-none"
                />

                {rulerMinorTicks.map((frame) => (
                  <div
                    key={`min_${frame}`}
                    style={{ left: frame * pxPerFrame }}
                    className="absolute top-[13px] h-1.5 border-l border-[var(--border-strong)]/60 pointer-events-none"
                  />
                ))}

                {rulerMajorTicks.map((frame) => (
                  <div
                    key={`maj_${frame}`}
                    style={{ left: frame * pxPerFrame }}
                    className="absolute top-[3px] h-[16px] border-l border-[var(--text-tertiary)]/55 pl-1 flex items-center pointer-events-none"
                  >
                    <span className="text-[10px] font-mono tabular-nums text-[var(--text-secondary)] leading-none">
                      {formatRulerLabel(frame, project.config.fps, rulerStep.showFrames)}
                    </span>
                  </div>
                ))}

                {/* Diamond Markers Seated Inside Bottom Half of Ruler (Well Above Track Divider) */}
                {project.markers.map((marker) => {
                  const color =
                    marker.kind === 'beat'
                      ? 'var(--warning)'
                      : marker.kind === 'scene'
                        ? 'var(--accent)'
                        : 'var(--text-secondary)';
                  return (
                    <button
                      key={marker.id}
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onDispatch({ type: 'set_playhead', frame: marker.frame });
                      }}
                      title={`${marker.label} (${marker.kind} · ${marker.frame}f)`}
                      aria-label={`Marker ${marker.label}`}
                      style={{ left: Math.max(8, marker.frame * pxPerFrame) }}
                      className="absolute bottom-[4px] -translate-x-1/2 flex items-center justify-center group"
                    >
                      <span
                        className="w-[7px] h-[7px] rotate-45 rounded-[1px] block shrink-0"
                        style={{ backgroundColor: color }}
                      />
                    </button>
                  );
                })}
              </div>

              {/* Render Cache Indicator Bar (3px — Unified Teal) */}
              <div className="h-[3px] bg-[var(--surface-bg)] relative">
                <div
                  aria-hidden="true"
                  style={{ width: seqEndX }}
                  className="h-full bg-[var(--accent)]/50"
                />
              </div>
            </div>

            {/* Track Lanes Container */}
            <div
              ref={lanesContainerRef}
              onPointerDown={(e) => {
                if (e.button !== 0 || activeTool !== 'select') return;
                const rect = e.currentTarget.getBoundingClientRect();
                const x = e.clientX - rect.left;
                const y = e.clientY - rect.top;
                setMarquee({ startX: x, startY: y, curX: x, curY: y });
                setSelectedIds([]);
              }}
              className="relative"
            >
              <div
                aria-hidden="true"
                style={{ left: seqEndX }}
                className="absolute top-0 bottom-0 right-0 bg-[var(--surface-bg)]/55 border-l border-[var(--border-strong)] pointer-events-none z-10"
              />

              {project.tracks.map((track, trackIdx) => {
                const clips = project.clips.filter((c) => c.trackId === track.id);
                const isCollapsed = Boolean(collapsedTracks[track.id]);
                const rowH = isCollapsed ? 24 : trackDensity;
                const laneBg =
                  dropTrackId === track.id
                    ? 'bg-[var(--accent-tint)]'
                    : trackIdx % 2 === 0
                      ? 'bg-[var(--surface-panel)]'
                      : 'bg-[var(--surface-lane-alt)]';

                return (
                  <div
                    key={track.id}
                    onDragOver={(e) => {
                      if (e.dataTransfer.types.includes('application/x-cut-asset')) {
                        e.preventDefault();
                        setDropTrackId(track.id);
                      }
                    }}
                    onDragLeave={() => setDropTrackId((prev) => (prev === track.id ? null : prev))}
                    onDrop={(e) => handleLaneDrop(e, track)}
                    style={{ height: rowH }}
                    className={`border-b border-[var(--border)]/70 relative cut-transition ${laneBg} ${
                      track.locked ? 'opacity-50' : ''
                    }`}
                  >
                    {clips.map((clip) => {
                      const isSelected = effectiveSelectedSet.has(clip.id);
                      const leftPx = clip.startFrame * pxPerFrame;
                      const widthPx = Math.max(26, clip.durationFrames * pxPerFrame);
                      const thumb = getClipAssetThumb(clip);
                      const hasKeyframes = Object.values(clip.keyframes).some(
                        (arr) => arr && arr.length > 0
                      );
                      const showFx = hasCustomFx(clip);
                      const clipColor = getClipTypeVar(clip.kind);
                      const filmstripCount =
                        thumb && rowH >= 40 ? Math.max(1, Math.min(8, Math.floor(widthPx / 52))) : 0;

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
                          onDoubleClick={(e) => {
                            e.stopPropagation();
                            if (clip.kind === 'comp' && clip.compConfig) {
                              onEditCompCode(clip.compConfig.templateId, clip.id);
                            }
                          }}
                          onContextMenu={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            onDispatch({ type: 'select_clip', clipId: clip.id });
                            const items: ContextMenuItem[] = [
                              {
                                id: 'split',
                                label: 'Split at Playhead',
                                shortcut: 'C',
                                onSelect: () =>
                                  onDispatch({
                                    type: 'split_clip',
                                    clipId: clip.id,
                                    frame: project.playheadFrame,
                                  }),
                              },
                              {
                                id: 'dup',
                                label: 'Duplicate Clip',
                                shortcut: 'Ctrl+D',
                                onSelect: () => onDispatch({ type: 'duplicate_clip', clipId: clip.id }),
                              },
                              {
                                id: 'disable',
                                label: clip.disabled ? 'Enable Clip' : 'Disable Clip',
                                shortcut: 'D',
                                onSelect: () =>
                                  onDispatch({
                                    type: 'update_clip_meta',
                                    clipId: clip.id,
                                    disabled: !clip.disabled,
                                  }),
                              },
                            ];
                            if (clip.kind === 'comp' && clip.compConfig) {
                              items.push({
                                id: 'edit-code',
                                label: 'Edit Composition Code',
                                dividerAbove: true,
                                onSelect: () =>
                                  clip.compConfig &&
                                  onEditCompCode(clip.compConfig.templateId, clip.id),
                              });
                            }
                            items.push(
                              {
                                id: 'del',
                                label: 'Delete Clip',
                                shortcut: 'Del',
                                dividerAbove: true,
                                danger: true,
                                onSelect: () => onDispatch({ type: 'delete_clip', clipId: clip.id }),
                              },
                              {
                                id: 'ripple',
                                label: 'Ripple Delete',
                                shortcut: 'Shift+Del',
                                danger: true,
                                onSelect: () =>
                                  onDispatch({ type: 'ripple_delete_clip', clipId: clip.id }),
                              }
                            );
                            setCtxMenu({ x: e.clientX, y: e.clientY, items });
                          }}
                          onPointerDown={(e) => {
                            e.stopPropagation();
                            if (activeTool === 'razor') {
                              const rect = e.currentTarget.getBoundingClientRect();
                              const clickOffset = Math.round((e.clientX - rect.left) / pxPerFrame);
                              onDispatch({
                                type: 'split_clip',
                                clipId: clip.id,
                                frame: clip.startFrame + clickOffset,
                              });
                              return;
                            }
                            if (e.shiftKey || e.ctrlKey || e.metaKey) {
                              setSelectedIds((prev) =>
                                prev.includes(clip.id)
                                  ? prev.filter((id) => id !== clip.id)
                                  : [...prev, clip.id]
                              );
                            } else {
                              setSelectedIds([clip.id]);
                            }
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
                          className={`cut-clip absolute top-[2px] bottom-[2px] overflow-hidden flex flex-col ${
                            activeTool === 'razor'
                              ? 'cursor-crosshair'
                              : 'cursor-grab active:cursor-grabbing'
                          } ${isSelected ? 'cut-clip-selected z-10' : ''} ${
                            clip.disabled ? 'cut-clip-disabled' : ''
                          }`}
                        >
                          {/* Dedicated 16px Clip Header Band */}
                          <div
                            style={{
                              backgroundColor:
                                'color-mix(in srgb, var(--clip-color) 42%, var(--surface-elevated))',
                            }}
                            className="h-4 px-1.5 flex items-center justify-between gap-1 shrink-0 relative z-10 pointer-events-none"
                          >
                            <div className="flex items-center gap-1 min-w-0">
                              {clip.kind === 'comp' && (
                                <IconComps size={10} className="text-[var(--text-primary)] shrink-0" />
                              )}
                              <span className="text-[10px] font-medium text-[var(--text-primary)] truncate leading-none">
                                {clip.name}
                              </span>
                            </div>

                            <div className="flex items-center gap-1 shrink-0">
                              {showFx && widthPx > 70 && (
                                <span className="text-[8px] font-mono px-1 rounded-[2px] bg-black/35 text-[var(--text-primary)] leading-tight">
                                  fx
                                </span>
                              )}
                              {clip.speed !== 1 && (
                                <span className="text-[8px] font-mono px-1 rounded-[2px] bg-black/35 text-[var(--warning)] leading-tight">
                                  {clip.speed}×
                                </span>
                              )}
                              {hasKeyframes && (
                                <span
                                  aria-label="Has keyframes"
                                  className="w-1.5 h-1.5 rotate-45 rounded-[1px] bg-[var(--text-primary)] shrink-0"
                                />
                              )}
                            </div>
                          </div>

                          {/* Clip Body Below Header: Filmstrip / Waveform */}
                          {rowH > 24 && (
                            <div className="flex-1 min-h-0 relative overflow-hidden pointer-events-none">
                              {filmstripCount > 0 && thumb && (
                                <div className="absolute inset-0 flex opacity-45">
                                  {Array.from({ length: filmstripCount }).map((_, idx) => (
                                    <img
                                      key={idx}
                                      src={thumb}
                                      alt=""
                                      aria-hidden="true"
                                      referrerPolicy="no-referrer"
                                      className="h-full flex-1 object-cover border-r border-black/30 last:border-r-0"
                                    />
                                  ))}
                                </div>
                              )}

                              {clip.kind === 'audio' && (
                                <div className="absolute inset-x-1 bottom-0.5 top-0.5 flex items-end gap-[1.5px]">
                                  {clip.audio.waveform
                                    .slice(0, Math.min(84, Math.max(8, Math.floor(widthPx / 3))))
                                    .map((amp, i) => (
                                      <div
                                        key={i}
                                        className="flex-1 rounded-t-[1px]"
                                        style={{
                                          height: `${Math.max(14, Math.round(amp * 100))}%`,
                                          backgroundColor:
                                            'color-mix(in srgb, var(--clip-audio) 80%, var(--text-primary) 12%)',
                                        }}
                                      />
                                    ))}
                                </div>
                              )}

                              {clip.transitionIn.kind !== 'none' && clip.transitionIn.kind !== 'cut' && (
                                <div
                                  title={`In: ${clip.transitionIn.kind} (${clip.transitionIn.durationFrames}f)`}
                                  style={{
                                    width: Math.min(widthPx * 0.35, Math.max(12, clip.transitionIn.durationFrames * pxPerFrame)),
                                  }}
                                  className="absolute left-0 top-0 bottom-0 bg-gradient-to-r from-white/25 to-transparent border-r border-white/25"
                                />
                              )}
                              {clip.transitionOut.kind !== 'none' && clip.transitionOut.kind !== 'cut' && (
                                <div
                                  title={`Out: ${clip.transitionOut.kind} (${clip.transitionOut.durationFrames}f)`}
                                  style={{
                                    width: Math.min(widthPx * 0.35, Math.max(12, clip.transitionOut.durationFrames * pxPerFrame)),
                                  }}
                                  className="absolute right-0 top-0 bottom-0 bg-gradient-to-l from-white/25 to-transparent border-l border-white/25"
                                />
                              )}
                            </div>
                          )}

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
                            className="absolute left-0 top-0 bottom-0 w-1.5 cursor-col-resize hover:bg-[var(--accent)]/70 z-20 cut-transition"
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
                            className="absolute right-0 top-0 bottom-0 w-1.5 cursor-col-resize hover:bg-[var(--accent)]/70 z-20 cut-transition"
                          />
                        </div>
                      );
                    })}
                  </div>
                );
              })}

              {marquee && (
                <div
                  aria-hidden="true"
                  style={{
                    left: Math.min(marquee.startX, marquee.curX),
                    top: Math.min(marquee.startY, marquee.curY),
                    width: Math.abs(marquee.curX - marquee.startX),
                    height: Math.abs(marquee.curY - marquee.startY),
                  }}
                  className="absolute bg-[var(--accent-tint)] border border-[var(--accent)] pointer-events-none z-30"
                />
              )}
            </div>

            {activeSnapFrame !== null && (
              <div
                style={{ left: activeSnapFrame * pxPerFrame }}
                className="absolute top-0 bottom-0 border-l border-dashed border-[var(--accent)] pointer-events-none z-25"
              />
            )}

            {/* Dedicated Playhead */}
            <div
              style={{ left: project.playheadFrame * pxPerFrame }}
              className="absolute top-0 bottom-0 w-[1.5px] bg-[var(--playhead)] pointer-events-none z-30"
            >
              <div className="absolute top-0 left-1/2 -translate-x-1/2 w-2.5 h-3 bg-[var(--playhead)] rounded-t-[2px] [clip-path:polygon(0_0,100%_0,100%_62%,50%_100%,0_62%)]" />
            </div>
          </div>
        </div>
      </div>

      {/* Sequence Minimap (18px) */}
      <div
        aria-label="Sequence overview minimap"
        onClick={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          const frac = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
          onDispatch({ type: 'set_playhead', frame: Math.round(frac * project.totalFrames) });
        }}
        className="h-[18px] shrink-0 bg-[var(--surface-bg)] border-t border-[var(--border)] relative cursor-pointer overflow-hidden"
      >
        {project.clips.map((clip) => {
          const leftPct = (clip.startFrame / Math.max(1, project.totalFrames)) * 100;
          const widthPct = Math.max(0.8, (clip.durationFrames / Math.max(1, project.totalFrames)) * 100);
          const trackIdx = project.tracks.findIndex((t) => t.id === clip.trackId);
          return (
            <div
              key={`mini_${clip.id}`}
              style={{
                left: `${leftPct}%`,
                width: `${widthPct}%`,
                top: 2 + Math.max(0, trackIdx) * 3,
                backgroundColor: getClipTypeVar(clip.kind),
              }}
              className="absolute h-[2px] opacity-75 pointer-events-none"
            />
          );
        })}
        <div
          aria-hidden="true"
          style={{ left: `${(project.playheadFrame / Math.max(1, project.totalFrames)) * 100}%` }}
          className="absolute inset-y-0 w-px bg-[var(--playhead)] pointer-events-none"
        />
      </div>

      {ctxMenu && (
        <ContextMenu
          x={ctxMenu.x}
          y={ctxMenu.y}
          items={ctxMenu.items}
          onClose={() => setCtxMenu(null)}
        />
      )}
    </section>
  );
};
