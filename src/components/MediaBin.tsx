import React, { useMemo, useRef, useState } from 'react';
import { BUILTIN_COMPOSITIONS } from '../core/compositions';
import { formatTimecode } from '../core/keyframes';
import type {
  ClipEffects,
  Command,
  MediaAsset,
  ProjectState,
  TransitionKind,
} from '../core/types';
import type { LeftRailTab } from '../core/uiHelpers';
import { ContextMenu, type ContextMenuItem } from './ContextMenu';
import {
  IconAudio,
  IconCaptions,
  IconChevronLeft,
  IconChevronRight,
  IconComps,
  IconEffects,
  IconFolder,
  IconGridView,
  IconImport,
  IconListView,
  IconMedia,
  IconSearch,
  IconTemplates,
  IconText,
  IconTransitions,
  type IconProps,
} from './Icons';
import { RangeSlider } from './RangeSlider';

interface MediaBinProps {
  project: ProjectState;
  width: number;
  collapsed: boolean;
  activeTab: LeftRailTab;
  onChangeTab: (tab: LeftRailTab) => void;
  onToggleCollapse: () => void;
  onDispatch: (cmd: Command) => void;
  onImportAsset: (asset: MediaAsset) => void;
  onOpenCompInCode: (templateId: string) => void;
}

const RAIL_ITEMS: Array<{
  id: LeftRailTab;
  label: string;
  Icon: React.FC<IconProps>;
}> = [
  { id: 'media', label: 'Media', Icon: IconMedia },
  { id: 'audio', label: 'Audio', Icon: IconAudio },
  { id: 'text', label: 'Text', Icon: IconText },
  { id: 'effects', label: 'Effects', Icon: IconEffects },
  { id: 'transitions', label: 'Transitions', Icon: IconTransitions },
  { id: 'captions', label: 'Captions', Icon: IconCaptions },
  { id: 'comps', label: 'Comps', Icon: IconComps },
  { id: 'templates', label: 'Presets', Icon: IconTemplates },
];

const EFFECT_LOOKS: Array<{
  id: string;
  name: string;
  meta: string;
  patch: Partial<ClipEffects>;
}> = [
  {
    id: 'look_35mm',
    name: '35mm Print',
    meta: 'Contrast 1.18 · Grain 0.14',
    patch: { exposure: 0.04, contrast: 1.18, saturation: 0.94, vignette: 0.28, grain: 0.14 },
  },
  {
    id: 'look_tungsten',
    name: 'Tungsten Night',
    meta: 'Temp +0.28 · Halation 0.22',
    patch: { exposure: -0.05, contrast: 1.12, temperature: 0.28, glow: 0.22, vignette: 0.3 },
  },
  {
    id: 'look_nordic',
    name: 'Nordic Blue',
    meta: 'Temp -0.35 · Sat 0.82',
    patch: { exposure: 0.0, contrast: 1.14, saturation: 0.82, temperature: -0.35, vignette: 0.2 },
  },
  {
    id: 'look_monochrome',
    name: 'Silver Halide B&W',
    meta: 'Sat 0.00 · Contrast 1.32',
    patch: { saturation: 0, contrast: 1.32, grain: 0.18, vignette: 0.35 },
  },
  {
    id: 'look_glitch',
    name: 'Signal Drift',
    meta: 'Glitch 0.45 · Contrast 1.20',
    patch: { glitch: 0.45, contrast: 1.2 },
  },
  {
    id: 'look_reset',
    name: 'Neutral Linear',
    meta: 'Reset clip grade',
    patch: {
      exposure: 0,
      contrast: 1,
      saturation: 1,
      temperature: 0,
      blur: 0,
      glow: 0,
      vignette: 0.1,
      grain: 0.05,
      glitch: 0,
    },
  },
];

const TRANSITION_PRESETS: Array<{ kind: TransitionKind; name: string; duration: number }> = [
  { kind: 'dissolve', name: 'Cross Dissolve', duration: 15 },
  { kind: 'fade', name: 'Fade to Black', duration: 18 },
  { kind: 'wipe', name: 'Linear Wipe', duration: 12 },
  { kind: 'slide', name: 'Slide', duration: 14 },
  { kind: 'zoom', name: 'Zoom', duration: 12 },
  { kind: 'push', name: 'Push', duration: 12 },
  { kind: 'cut', name: 'Cut', duration: 0 },
];

const TEXT_PRESETS: Array<{
  id: string;
  name: string;
  sample: string;
  fontSize: number;
  backgroundBox: boolean;
}> = [
  { id: 'txt_headline', name: 'Headline', sample: 'CHAPTER 01 — TOKYO', fontSize: 44, backgroundBox: false },
  { id: 'txt_lower', name: 'Lower Third', sample: 'Kenji Takahashi · Director', fontSize: 24, backgroundBox: true },
  { id: 'txt_callout', name: 'Callout', sample: '35mm Anamorphic · f/2.0', fontSize: 20, backgroundBox: true },
  { id: 'txt_minimal', name: 'Subtitle', sample: 'Shot on location in Shinjuku.', fontSize: 22, backgroundBox: false },
];

function formatAssetTooltip(asset: MediaAsset, fpsFallback: number, inUse: boolean): string {
  const parts = [
    asset.name,
    asset.codec ?? (asset.kind === 'audio' ? 'PCM 48kHz' : 'ProRes'),
  ];
  if (asset.kind !== 'audio') {
    parts.push(`${asset.width}×${asset.height}`, `${asset.fps}fps`);
    if (asset.proxyReady) parts.push('Proxy');
  } else if (asset.bpm) {
    parts.push(`${asset.bpm} BPM`);
  }
  parts.push(formatTimecode(asset.durationFrames, asset.fps || fpsFallback).slice(3));
  if (inUse) parts.push('Used');
  return `${parts.join(' · ')} — Click or drag to timeline`;
}

export const MediaBin: React.FC<MediaBinProps> = ({
  project,
  width,
  collapsed,
  activeTab,
  onChangeTab,
  onToggleCollapse,
  onDispatch,
  onImportAsset,
  onOpenCompInCode,
}) => {
  const [search, setSearch] = useState('');
  const [viewMode, setViewMode] = useState<'grid' | 'list'>('grid');
  const [thumbScale, setThumbScale] = useState(1);
  const [sortBy, setSortBy] = useState<'name' | 'duration' | 'bin'>('name');
  const [selectedBin, setSelectedBin] = useState<string>('All');
  const [scrubProgress, setScrubProgress] = useState<Record<string, number>>({});
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; items: ContextMenuItem[] } | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const usedAssetIds = useMemo(
    () => new Set(project.clips.map((c) => c.assetId).filter(Boolean)),
    [project.clips]
  );

  const bins = useMemo(() => {
    const set = new Set<string>(['All']);
    for (const a of project.assets) {
      if (a.kind !== 'audio' && a.bin) set.add(a.bin);
    }
    return Array.from(set);
  }, [project.assets]);

  const videoAssets = useMemo(() => {
    const q = search.trim().toLowerCase();
    return project.assets
      .filter((a) => {
        if (a.kind !== 'video' && a.kind !== 'image') return false;
        if (selectedBin !== 'All' && a.bin !== selectedBin) return false;
        if (!q) return true;
        return (
          a.name.toLowerCase().includes(q) ||
          (a.codec ?? '').toLowerCase().includes(q) ||
          (a.tags ?? []).some((t) => t.toLowerCase().includes(q))
        );
      })
      .sort((a, b) => {
        if (sortBy === 'duration') return b.durationFrames - a.durationFrames;
        if (sortBy === 'bin') return (a.bin ?? '').localeCompare(b.bin ?? '');
        return a.name.localeCompare(b.name);
      });
  }, [project.assets, search, selectedBin, sortBy]);

  const audioAssets = useMemo(() => {
    const q = search.trim().toLowerCase();
    return project.assets.filter(
      (a) =>
        a.kind === 'audio' &&
        (!q || a.name.toLowerCase().includes(q) || (a.tags ?? []).some((t) => t.toLowerCase().includes(q)))
    );
  }, [project.assets, search]);

  const filteredComps = useMemo(() => {
    const q = search.trim().toLowerCase();
    return BUILTIN_COMPOSITIONS.filter(
      (c) =>
        !q || c.name.toLowerCase().includes(q) || c.category.toLowerCase().includes(q)
    );
  }, [search]);

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const url = URL.createObjectURL(file);
    const isAudio = file.type.startsWith('audio/');
    onImportAsset({
      id: `asset_upload_${Date.now()}`,
      name: file.name,
      kind: isAudio ? 'audio' : 'image',
      src: isAudio ? undefined : url,
      durationFrames: 120,
      width: 1920,
      height: 1080,
      fps: project.config.fps,
      codec: isAudio ? 'PCM 48kHz' : 'Imported Media',
      proxyReady: true,
      bin: isAudio ? 'Audio' : 'Imports',
      tags: ['imported'],
    });
    e.target.value = '';
  };

  const handleDragAsset = (e: React.DragEvent, asset: MediaAsset) => {
    e.dataTransfer.setData(
      'application/x-cut-asset',
      JSON.stringify({
        assetId: asset.id,
        kind: asset.kind,
        name: asset.name,
        durationFrames: Math.min(180, asset.durationFrames),
      })
    );
    e.dataTransfer.effectAllowed = 'copy';
  };

  const selectedClipId = project.selectedClipId;
  const activeRailLabel = RAIL_ITEMS.find((r) => r.id === activeTab)?.label ?? 'Media';

  return (
    <aside
      aria-label="Asset & Tool Browser"
      style={{ width: collapsed ? 36 : width }}
      className="shrink-0 bg-[var(--surface-panel)] flex min-h-0 overflow-hidden select-none"
    >
      {/* Icon-Only Left Rail (36px wide, tooltips on hover only) */}
      <nav
        aria-label="Tool categories"
        className="w-9 shrink-0 bg-[var(--surface-elevated)] border-r border-[var(--border)] py-1.5 flex flex-col items-center gap-0.5"
      >
        {collapsed && (
          <button
            type="button"
            onClick={onToggleCollapse}
            aria-label="Expand browser drawer"
            title="Expand panel"
            className="w-7 h-7 mb-0.5 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)] flex items-center justify-center cut-transition"
          >
            <IconChevronRight size={14} />
          </button>
        )}

        <div className="flex flex-col items-center gap-0.5 w-full">
          {RAIL_ITEMS.map(({ id, label, Icon }) => {
            const active = activeTab === id && !collapsed;
            return (
              <button
                key={id}
                type="button"
                onClick={() => {
                  if (collapsed) onToggleCollapse();
                  onChangeTab(id);
                }}
                aria-label={label}
                aria-pressed={active}
                title={label}
                className={`relative w-7 h-7 rounded-[var(--r-sm)] flex items-center justify-center cut-transition ${
                  active
                    ? 'bg-[var(--surface-control)] text-[var(--text-primary)]'
                    : 'text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]/50'
                }`}
              >
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute -left-1 top-1 bottom-1 w-[2px] rounded-r-[var(--r-full)] bg-[var(--accent)]"
                  />
                )}
                <Icon size={15} />
              </button>
            );
          })}
        </div>
      </nav>

      {/* Main Drawer Content */}
      {!collapsed && (
        <div className="flex-1 min-w-0 flex flex-col min-h-0 overflow-hidden">
          <input
            ref={fileInputRef}
            type="file"
            accept="image/*,audio/*,video/*"
            className="hidden"
            onChange={handleFileChange}
          />

          {/* Compact Search / View / Bin Toolbar (collapse chevron integrated into top row) */}
          {(activeTab === 'media' || activeTab === 'audio' || activeTab === 'comps' || activeTab === 'templates') ? (
            <div className="p-2 border-b border-[var(--border)] space-y-1.5 shrink-0 bg-[var(--surface-elevated)]/40">
              <div className="flex items-center gap-1">
                <div className="relative flex items-center flex-1 min-w-0">
                  <IconSearch
                    size={13}
                    className="text-[var(--text-tertiary)] absolute left-2 pointer-events-none"
                  />
                  <input
                    type="text"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder={`Search ${activeRailLabel.toLowerCase()}...`}
                    aria-label={`Search ${activeRailLabel}`}
                    className="w-full h-6 pl-7 pr-2 bg-[var(--surface-control)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)] outline-none"
                  />
                </div>

                {activeTab === 'media' && (
                  <>
                    <button
                      type="button"
                      onClick={() => setViewMode(viewMode === 'grid' ? 'list' : 'grid')}
                      aria-label={viewMode === 'grid' ? 'Switch to list view' : 'Switch to grid view'}
                      title={viewMode === 'grid' ? 'List view' : 'Grid view'}
                      className="w-6 h-6 rounded-[var(--r-sm)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)] flex items-center justify-center shrink-0 cut-transition"
                    >
                      {viewMode === 'grid' ? <IconListView size={13} /> : <IconGridView size={13} />}
                    </button>
                    <button
                      type="button"
                      onClick={() => fileInputRef.current?.click()}
                      aria-label="Import local media"
                      title="Import media"
                      className="w-6 h-6 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center shrink-0 cut-transition"
                    >
                      <IconImport size={13} />
                    </button>
                  </>
                )}

                <button
                  type="button"
                  onClick={onToggleCollapse}
                  aria-label="Collapse browser drawer"
                  title="Collapse panel"
                  className="w-6 h-6 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)] flex items-center justify-center shrink-0 cut-transition"
                >
                  <IconChevronLeft size={13} />
                </button>
              </div>

              {activeTab === 'media' && (
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1 overflow-x-auto min-w-0">
                    <IconFolder size={12} className="text-[var(--text-tertiary)] shrink-0" />
                    {bins.map((bin) => (
                      <button
                        key={bin}
                        type="button"
                        onClick={() => setSelectedBin(bin)}
                        className={`h-5 px-1.5 rounded-[var(--r-sm)] text-[10px] whitespace-nowrap cut-transition ${
                          selectedBin === bin
                            ? 'bg-[var(--surface-control)] text-[var(--text-primary)] font-medium'
                            : 'text-[var(--text-tertiary)] hover:text-[var(--text-secondary)]'
                        }`}
                      >
                        {bin}
                      </button>
                    ))}
                  </div>

                  <select
                    aria-label="Sort media"
                    value={sortBy}
                    onChange={(e) => setSortBy(e.target.value as 'name' | 'duration' | 'bin')}
                    className="h-5 px-1 bg-transparent text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] outline-none cursor-pointer shrink-0"
                  >
                    <option value="name" className="bg-[var(--surface-elevated)]">
                      Name
                    </option>
                    <option value="duration" className="bg-[var(--surface-elevated)]">
                      Duration
                    </option>
                    <option value="bin" className="bg-[var(--surface-elevated)]">
                      Bin
                    </option>
                  </select>
                </div>
              )}
            </div>
          ) : (
            <div className="h-7 px-2 border-b border-[var(--border)] bg-[var(--surface-elevated)]/40 flex items-center justify-end shrink-0">
              <button
                type="button"
                onClick={onToggleCollapse}
                aria-label="Collapse browser drawer"
                title="Collapse panel"
                className="w-6 h-6 rounded-[var(--r-sm)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)] flex items-center justify-center cut-transition"
              >
                <IconChevronLeft size={13} />
              </button>
            </div>
          )}

          {/* Drawer Scroll Area (extra 8px bottom padding -> pb-4) */}
          <div className="flex-1 overflow-y-auto p-2 pb-4 space-y-2">
            {/* MEDIA */}
            {activeTab === 'media' && (
              <>
                {videoAssets.length === 0 ? (
                  <div className="h-36 border border-dashed border-[var(--border-strong)] rounded-[var(--r-md)] flex flex-col items-center justify-center text-center p-4 gap-2">
                    <IconMedia size={18} className="text-[var(--text-tertiary)]" />
                    <button
                      type="button"
                      onClick={() => fileInputRef.current?.click()}
                      className="h-6 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[11px] text-[var(--text-primary)]"
                    >
                      Import
                    </button>
                  </div>
                ) : viewMode === 'grid' ? (
                  <div
                    className="grid gap-1.5"
                    style={{
                      gridTemplateColumns: thumbScale <= 0.9 ? 'repeat(2, minmax(0, 1fr))' : '1fr',
                    }}
                  >
                    {videoAssets.map((asset) => {
                      const inUse = usedAssetIds.has(asset.id);
                      const scrubPct = scrubProgress[asset.id] ?? null;
                      const scrubFrame =
                        scrubPct !== null ? Math.round(scrubPct * asset.durationFrames) : null;
                      const tooltip = formatAssetTooltip(asset, project.config.fps, inUse);
                      return (
                        <div
                          key={asset.id}
                          role="button"
                          tabIndex={0}
                          draggable
                          title={tooltip}
                          aria-label={`Insert ${asset.name}`}
                          onClick={() =>
                            onDispatch({
                              type: 'add_clip',
                              trackId: 'track_v1',
                              assetId: asset.id,
                              startFrame: project.playheadFrame,
                              durationFrames: 120,
                            })
                          }
                          onKeyDown={(e) => {
                            if (e.key === 'Enter' || e.key === ' ') {
                              e.preventDefault();
                              onDispatch({
                                type: 'add_clip',
                                trackId: 'track_v1',
                                assetId: asset.id,
                                startFrame: project.playheadFrame,
                                durationFrames: 120,
                              });
                            }
                          }}
                          onDragStart={(e) => handleDragAsset(e, asset)}
                          onContextMenu={(e) => {
                            e.preventDefault();
                            setCtxMenu({
                              x: e.clientX,
                              y: e.clientY,
                              items: [
                                {
                                  id: 'insert',
                                  label: 'Insert at Playhead',
                                  shortcut: 'Enter',
                                  onSelect: () =>
                                    onDispatch({
                                      type: 'add_clip',
                                      trackId: 'track_v1',
                                      assetId: asset.id,
                                      startFrame: project.playheadFrame,
                                      durationFrames: 120,
                                    }),
                                },
                                {
                                  id: 'insert-v2',
                                  label: 'Insert on V2',
                                  onSelect: () =>
                                    onDispatch({
                                      type: 'add_clip',
                                      trackId: 'track_v2',
                                      assetId: asset.id,
                                      startFrame: project.playheadFrame,
                                      durationFrames: 90,
                                    }),
                                },
                              ],
                            });
                          }}
                          className="group rounded-[var(--r-sm)] p-1 hover:bg-[var(--surface-elevated)] cut-transition cursor-pointer active:cursor-grabbing outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent)]"
                        >
                          <div
                            onMouseMove={(e) => {
                              const rect = e.currentTarget.getBoundingClientRect();
                              const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
                              setScrubProgress((prev) => ({ ...prev, [asset.id]: pct }));
                            }}
                            onMouseLeave={() =>
                              setScrubProgress((prev) => {
                                const next = { ...prev };
                                delete next[asset.id];
                                return next;
                              })
                            }
                            className="relative aspect-video bg-[var(--surface-bg)] rounded-[var(--r-sm)] overflow-hidden border border-[var(--border)] group-hover:border-[var(--border-strong)]"
                          >
                            {asset.src ? (
                              <img
                                src={asset.src}
                                alt={asset.name}
                                referrerPolicy="no-referrer"
                                style={
                                  scrubPct !== null
                                    ? {
                                        transform: `scale(1.06) translateX(${((scrubPct - 0.5) * -10).toFixed(1)}px)`,
                                      }
                                    : undefined
                                }
                                className="w-full h-full object-cover transition-transform duration-[80ms]"
                              />
                            ) : (
                              <div className="w-full h-full flex items-center justify-center text-[var(--text-tertiary)]">
                                <IconMedia size={16} />
                              </div>
                            )}

                            {/* Hover Scrub Indicator Line */}
                            {scrubPct !== null && (
                              <div
                                aria-hidden="true"
                                style={{ left: `${scrubPct * 100}%` }}
                                className="absolute inset-y-0 w-px bg-[var(--playhead)] pointer-events-none"
                              />
                            )}

                            {/* Corner Duration Stamp Only */}
                            <span className="absolute right-1 bottom-1 px-1 py-px rounded-[2px] bg-black/70 text-[10px] font-mono tabular-nums text-[var(--text-primary)] leading-tight pointer-events-none">
                              {scrubFrame !== null
                                ? formatTimecode(scrubFrame, asset.fps).slice(3)
                                : formatTimecode(asset.durationFrames, asset.fps).slice(3)}
                            </span>
                          </div>

                          {/* Single-Line Filename + 4px Used Dot */}
                          <div className="mt-1 px-0.5 flex items-center justify-between gap-1.5">
                            <span className="text-[11px] font-medium text-[var(--text-primary)] truncate">
                              {asset.name}
                            </span>
                            {inUse && (
                              <span
                                aria-label="Used in timeline"
                                className="w-1 h-1 rounded-full bg-[var(--accent)]/70 shrink-0"
                              />
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                ) : (
                  <div className="divide-y divide-[var(--border)]">
                    {videoAssets.map((asset) => {
                      const inUse = usedAssetIds.has(asset.id);
                      const tooltip = formatAssetTooltip(asset, project.config.fps, inUse);
                      return (
                        <div
                          key={asset.id}
                          role="button"
                          tabIndex={0}
                          draggable
                          title={tooltip}
                          aria-label={`Insert ${asset.name}`}
                          onClick={() =>
                            onDispatch({
                              type: 'add_clip',
                              trackId: 'track_v1',
                              assetId: asset.id,
                              startFrame: project.playheadFrame,
                              durationFrames: 120,
                            })
                          }
                          onKeyDown={(e) => {
                            if (e.key === 'Enter' || e.key === ' ') {
                              e.preventDefault();
                              onDispatch({
                                type: 'add_clip',
                                trackId: 'track_v1',
                                assetId: asset.id,
                                startFrame: project.playheadFrame,
                                durationFrames: 120,
                              });
                            }
                          }}
                          onDragStart={(e) => handleDragAsset(e, asset)}
                          className="py-1.5 px-1 flex items-center justify-between gap-2 hover:bg-[var(--surface-elevated)] rounded-[var(--r-sm)] cursor-pointer cut-transition"
                        >
                          <div className="flex items-center gap-2 min-w-0">
                            <div className="w-10 h-6 rounded-[2px] bg-[var(--surface-bg)] overflow-hidden shrink-0 border border-[var(--border)]">
                              {asset.src && (
                                <img
                                  src={asset.src}
                                  alt={asset.name}
                                  referrerPolicy="no-referrer"
                                  className="w-full h-full object-cover"
                                />
                              )}
                            </div>
                            <span className="text-[11px] font-medium text-[var(--text-primary)] truncate">
                              {asset.name}
                            </span>
                          </div>
                          <div className="flex items-center gap-1.5 shrink-0">
                            {inUse && (
                              <span
                                aria-label="Used in timeline"
                                className="w-1 h-1 rounded-full bg-[var(--accent)]/70"
                              />
                            )}
                            <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                              {formatTimecode(asset.durationFrames, asset.fps).slice(3)}
                            </span>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </>
            )}

            {/* AUDIO */}
            {activeTab === 'audio' &&
              audioAssets.map((asset) => {
                const inUse = usedAssetIds.has(asset.id);
                const tooltip = formatAssetTooltip(asset, project.config.fps, inUse);
                return (
                  <div
                    key={asset.id}
                    role="button"
                    tabIndex={0}
                    draggable
                    title={tooltip}
                    aria-label={`Insert ${asset.name}`}
                    onClick={() =>
                      onDispatch({
                        type: 'add_clip',
                        trackId: 'track_a1',
                        assetId: asset.id,
                        kind: 'audio',
                        startFrame: project.playheadFrame,
                        durationFrames: 180,
                      })
                    }
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        onDispatch({
                          type: 'add_clip',
                          trackId: 'track_a1',
                          assetId: asset.id,
                          kind: 'audio',
                          startFrame: project.playheadFrame,
                          durationFrames: 180,
                        });
                      }
                    }}
                    onDragStart={(e) => handleDragAsset(e, asset)}
                    className="p-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] hover:bg-[var(--surface-control)] border border-[var(--border)] space-y-1.5 cut-transition cursor-pointer"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 min-w-0">
                        <IconAudio size={13} className="text-[var(--clip-audio)] shrink-0" />
                        <span className="text-[11px] font-medium text-[var(--text-primary)] truncate">
                          {asset.name}
                        </span>
                      </div>
                      <div className="flex items-center gap-1.5 shrink-0">
                        {inUse && (
                          <span
                            aria-label="Used in timeline"
                            className="w-1 h-1 rounded-full bg-[var(--accent)]/70"
                          />
                        )}
                        <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                          {formatTimecode(asset.durationFrames, asset.fps).slice(3)}
                        </span>
                      </div>
                    </div>
                    <div className="h-5 flex items-end gap-[1.5px] bg-[var(--surface-bg)] rounded-[2px] px-1 py-0.5">
                      {(asset.waveform ?? []).slice(0, 44).map((amp, i) => (
                        <div
                          key={i}
                          className="flex-1 rounded-t-[1px]"
                          style={{
                            height: `${Math.max(14, Math.round(amp * 100))}%`,
                            backgroundColor: 'color-mix(in srgb, var(--clip-audio) 75%, transparent)',
                          }}
                        />
                      ))}
                    </div>
                  </div>
                );
              })}

            {/* TEXT */}
            {activeTab === 'text' && (
              <div className="space-y-1.5">
                {TEXT_PRESETS.map((preset) => (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() =>
                      onDispatch({
                        type: 'add_clip',
                        trackId: 'track_v2',
                        kind: 'text',
                        name: preset.name,
                        startFrame: project.playheadFrame,
                        durationFrames: 90,
                        textConfig: {
                          text: preset.sample,
                          fontSize: preset.fontSize,
                          backgroundBox: preset.backgroundBox,
                        },
                      })
                    }
                    className="w-full p-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] hover:bg-[var(--surface-control)] border border-[var(--border)] text-left space-y-0.5 cut-transition"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11px] font-medium text-[var(--text-primary)]">
                        {preset.name}
                      </span>
                      <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                        {preset.fontSize}px
                      </span>
                    </div>
                    <div className="text-[10px] text-[var(--text-secondary)] truncate">
                      {preset.sample}
                    </div>
                  </button>
                ))}
              </div>
            )}

            {/* EFFECTS */}
            {activeTab === 'effects' && (
              <div className="space-y-1.5">
                {EFFECT_LOOKS.map((look) => (
                  <button
                    key={look.id}
                    type="button"
                    disabled={!selectedClipId}
                    title={look.meta}
                    onClick={() =>
                      selectedClipId &&
                      onDispatch({
                        type: 'apply_effect',
                        clipId: selectedClipId,
                        patch: look.patch,
                      })
                    }
                    className="w-full px-2.5 py-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] hover:bg-[var(--surface-control)] border border-[var(--border)] text-left disabled:opacity-40 cut-transition"
                  >
                    <div className="text-[11px] font-medium text-[var(--text-primary)]">{look.name}</div>
                  </button>
                ))}
              </div>
            )}

            {/* TRANSITIONS */}
            {activeTab === 'transitions' && (
              <div className="space-y-1.5">
                {TRANSITION_PRESETS.map((tr) => (
                  <div
                    key={tr.kind}
                    className="px-2 py-1.5 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--border)] flex items-center justify-between gap-2"
                  >
                    <div className="flex items-center gap-1.5 min-w-0">
                      <span className="text-[11px] font-medium text-[var(--text-primary)] truncate">
                        {tr.name}
                      </span>
                      {tr.duration > 0 && (
                        <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                          {tr.duration}f
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        disabled={!selectedClipId}
                        onClick={() =>
                          selectedClipId &&
                          onDispatch({
                            type: 'set_transition',
                            clipId: selectedClipId,
                            edge: 'in',
                            kind: tr.kind,
                            durationFrames: tr.duration,
                          })
                        }
                        className="h-5 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[10px] text-[var(--text-primary)] disabled:opacity-35"
                      >
                        In
                      </button>
                      <button
                        type="button"
                        disabled={!selectedClipId}
                        onClick={() =>
                          selectedClipId &&
                          onDispatch({
                            type: 'set_transition',
                            clipId: selectedClipId,
                            edge: 'out',
                            kind: tr.kind,
                            durationFrames: tr.duration,
                          })
                        }
                        className="h-5 px-1.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[10px] text-[var(--text-primary)] disabled:opacity-35"
                      >
                        Out
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}

            {/* CAPTIONS */}
            {activeTab === 'captions' && (
              <div className="space-y-2">
                <button
                  type="button"
                  onClick={() => onDispatch({ type: 'add_captions' })}
                  className="w-full h-7 rounded-[var(--r-sm)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-[11px] font-semibold cut-transition"
                >
                  Generate Captions
                </button>
              </div>
            )}

            {/* COMPS & TEMPLATES */}
            {(activeTab === 'comps' || activeTab === 'templates') &&
              filteredComps.map((comp) => (
                <div
                  key={comp.id}
                  className="p-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] hover:bg-[var(--surface-control)] border border-[var(--border)] space-y-1.5 cut-transition"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5 min-w-0">
                      <IconComps size={13} className="text-[var(--clip-comp)] shrink-0" />
                      <span className="text-[11px] font-medium text-[var(--text-primary)] truncate">
                        {comp.name}
                      </span>
                    </div>
                    <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)] shrink-0">
                      {comp.durationFrames}f
                    </span>
                  </div>
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="text-[10px] text-[var(--text-tertiary)]">
                      {comp.category}
                    </span>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => onOpenCompInCode(comp.id)}
                        className="h-5 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
                      >
                        Code
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          onDispatch({
                            type: 'run_composition',
                            templateId: comp.id,
                            props: comp.defaultProps,
                            startFrame: project.playheadFrame,
                            durationFrames: comp.durationFrames,
                          })
                        }
                        aria-label={`Insert ${comp.name} composition`}
                        className="h-5 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--accent)] text-[var(--text-primary)] hover:text-[var(--on-accent)] text-[10px] font-medium cut-transition"
                      >
                        Insert
                      </button>
                    </div>
                  </div>
                </div>
              ))}
          </div>

          {/* Compact Bin Footer with Unlabeled Thumbnail Scale Slider */}
          {activeTab === 'media' && viewMode === 'grid' && (
            <div className="h-7 px-2.5 border-t border-[var(--border)] bg-[var(--surface-elevated)]/60 flex items-center justify-end shrink-0">
              <RangeSlider
                min={0.75}
                max={1.35}
                step={0.15}
                value={thumbScale}
                onChange={setThumbScale}
                ariaLabel="Thumbnail size"
                className="w-24"
              />
            </div>
          )}
        </div>
      )}

      {ctxMenu && (
        <ContextMenu
          x={ctxMenu.x}
          y={ctxMenu.y}
          items={ctxMenu.items}
          onClose={() => setCtxMenu(null)}
        />
      )}
    </aside>
  );
};
