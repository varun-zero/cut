import React, { useRef, useState } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Code2,
  Film,
  Music,
  Plus,
  Type,
  Upload,
} from 'lucide-react';
import { BUILTIN_COMPOSITIONS } from '../core/compositions';
import { formatTimecode } from '../core/keyframes';
import type { Command, MediaAsset, ProjectState } from '../core/types';

interface MediaBinProps {
  project: ProjectState;
  collapsed: boolean;
  onToggleCollapse: () => void;
  onDispatch: (cmd: Command) => void;
  onImportAsset: (asset: MediaAsset) => void;
}

type BinSection = 'media' | 'comps' | 'audio';

export const MediaBin: React.FC<MediaBinProps> = ({
  project,
  collapsed,
  onToggleCollapse,
  onDispatch,
  onImportAsset,
}) => {
  const [section, setSection] = useState<BinSection>('media');
  const [search, setSearch] = useState('');
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  if (collapsed) {
    return (
      <aside className="w-10 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col items-center py-2">
        <button
          type="button"
          onClick={onToggleCollapse}
          aria-label="Expand Media Bin"
          title="Expand Media Bin"
          className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
        >
          <ChevronRight className="w-4 h-4" strokeWidth={1.75} />
        </button>
      </aside>
    );
  }

  const videoAssets = project.assets.filter(
    (a) =>
      (a.kind === 'video' || a.kind === 'image') &&
      a.name.toLowerCase().includes(search.toLowerCase())
  );
  const audioAssets = project.assets.filter(
    (a) => a.kind === 'audio' && a.name.toLowerCase().includes(search.toLowerCase())
  );
  const filteredComps = BUILTIN_COMPOSITIONS.filter((c) =>
    c.name.toLowerCase().includes(search.toLowerCase())
  );

  const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const url = URL.createObjectURL(file);
    const isAudio = file.type.startsWith('audio/');
    const newAsset: MediaAsset = {
      id: `asset_upload_${Date.now()}`,
      name: file.name,
      kind: isAudio ? 'audio' : 'image',
      src: isAudio ? undefined : url,
      durationFrames: 120,
      width: 1920,
      height: 1080,
      fps: project.config.fps,
    };
    onImportAsset(newAsset);
    e.target.value = '';
  };

  return (
    <aside
      aria-label="Media Bin"
      className="w-64 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col min-h-0 overflow-hidden select-none"
    >
      {/* Header: 40px, no bottom border */}
      <div className="h-10 px-3 flex items-center justify-between shrink-0">
        <span className="text-xs font-semibold text-[var(--text)]">Media</span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            aria-label="Import local media"
            title="Import local media"
            className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] flex items-center gap-1 transition-colors duration-[120ms]"
          >
            <Upload className="w-3.5 h-3.5" strokeWidth={1.75} />
            <span>Import</span>
          </button>
          <button
            type="button"
            onClick={onToggleCollapse}
            aria-label="Collapse Media Bin"
            title="Collapse Media Bin"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <ChevronLeft className="w-3.5 h-3.5" strokeWidth={1.75} />
          </button>
          <input
            ref={fileInputRef}
            type="file"
            accept="image/*,audio/*,video/*"
            className="hidden"
            onChange={handleFileChange}
          />
        </div>
      </div>

      {/* Section tabs: borderless with rounded 2px --accent underline */}
      <div className="px-3 flex items-center gap-4 shrink-0">
        {(
          [
            { id: 'media', label: 'Footage' },
            { id: 'comps', label: 'Comps' },
            { id: 'audio', label: 'Audio' },
          ] as const
        ).map((tab) => {
          const active = section === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => setSection(tab.id)}
              className={`relative h-8 text-[11px] font-medium transition-colors duration-[120ms] whitespace-nowrap ${
                active
                  ? 'text-[var(--text)]'
                  : 'text-[var(--text-dim)] hover:text-[var(--text)]'
              }`}
            >
              <span>{tab.label}</span>
              {active && (
                <span
                  aria-hidden="true"
                  className="absolute bottom-0 inset-x-0 h-0.5 rounded-[var(--r-full)] bg-[var(--accent)]"
                />
              )}
            </button>
          );
        })}
      </div>

      {/* Search & Quick Add Text */}
      <div className="px-3 py-2.5 flex items-center gap-1.5 shrink-0">
        <input
          type="text"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Filter..."
          aria-label="Filter media bin"
          className="flex-1 min-w-0 h-8 px-2.5 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] placeholder:text-[var(--text-mute)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent transition-colors duration-[120ms]"
        />
        <button
          type="button"
          onClick={() =>
            onDispatch({
              type: 'add_clip',
              trackId: 'track_v2',
              kind: 'text',
              name: 'Title Layer',
              startFrame: project.playheadFrame,
              durationFrames: 90,
              textConfig: { text: 'NEW TITLE', fontSize: 38, backgroundBox: false },
            })
          }
          title="Add Text Overlay at Playhead"
          aria-label="Add Text Overlay"
          className="h-8 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[var(--text-dim)] hover:text-[var(--text)] flex items-center gap-1 text-[11px] shrink-0 transition-colors duration-[120ms]"
        >
          <Type className="w-3.5 h-3.5" strokeWidth={1.75} />
          <span>Text</span>
        </button>
      </div>

      {/* Asset List */}
      <div className="flex-1 overflow-y-auto px-3 pb-3 space-y-2.5">
        {section === 'media' &&
          videoAssets.map((asset) => (
            <div
              key={asset.id}
              className="group p-1.5 rounded-[var(--r-md)] hover:bg-[var(--raised)] transition-colors duration-[120ms] space-y-1.5"
            >
              <div className="relative aspect-video bg-[var(--bg)] rounded-[var(--r-md)] overflow-hidden border border-[var(--line)]">
                {asset.src ? (
                  <img
                    src={asset.src}
                    alt={asset.name}
                    referrerPolicy="no-referrer"
                    className="w-full h-full object-cover"
                  />
                ) : (
                  <div className="w-full h-full flex items-center justify-center text-[var(--text-mute)]">
                    <Film className="w-4 h-4" strokeWidth={1.75} />
                  </div>
                )}
                <button
                  type="button"
                  onClick={() =>
                    onDispatch({
                      type: 'add_clip',
                      trackId: 'track_v1',
                      assetId: asset.id,
                      startFrame: project.playheadFrame,
                      durationFrames: 120,
                    })
                  }
                  aria-label={`Insert ${asset.name}`}
                  title="Insert at playhead"
                  className="absolute bottom-1.5 right-1.5 h-6 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)]/90 text-[var(--text)] group-hover:bg-[var(--accent)] group-hover:text-[var(--on-accent)] hover:bg-[var(--accent-hover)] text-[11px] font-semibold flex items-center gap-1 transition-colors duration-[120ms]"
                >
                  <Plus className="w-3 h-3" strokeWidth={1.75} />
                  <span>Insert</span>
                </button>
              </div>
              <div className="flex items-center justify-between gap-2 px-0.5">
                <span className="text-[11px] text-[var(--text)] truncate">{asset.name}</span>
                <span className="text-[10px] font-mono tabular-nums text-[var(--text-dim)] shrink-0">
                  {formatTimecode(asset.durationFrames, asset.fps).slice(3)}
                </span>
              </div>
            </div>
          ))}

        {section === 'comps' &&
          filteredComps.map((comp) => (
            <div
              key={comp.id}
              className="p-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-between gap-2 transition-colors duration-[120ms]"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-1.5">
                  <Code2 className="w-3.5 h-3.5 text-[var(--comp)] shrink-0" strokeWidth={1.75} />
                  <span className="text-xs font-medium text-[var(--text)] truncate">{comp.name}</span>
                </div>
                <div className="mt-1 text-[10px] font-mono tabular-nums text-[var(--text-dim)]">
                  {comp.category} · {comp.durationFrames}f
                </div>
              </div>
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
                className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised-2)] text-[var(--text)] hover:bg-[var(--accent)] hover:text-[var(--on-accent)] text-[11px] font-medium shrink-0 transition-colors duration-[120ms]"
              >
                Insert
              </button>
            </div>
          ))}

        {section === 'audio' &&
          audioAssets.map((asset) => (
            <div
              key={asset.id}
              className="p-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] space-y-2 transition-colors duration-[120ms]"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 min-w-0">
                  <Music className="w-3.5 h-3.5 text-[var(--audio)] shrink-0" strokeWidth={1.75} />
                  <span className="text-xs text-[var(--text)] truncate">{asset.name}</span>
                </div>
                <button
                  type="button"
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
                  aria-label={`Insert ${asset.name}`}
                  className="h-6 px-2.5 rounded-[var(--r-md)] bg-[var(--raised-2)] text-[var(--text)] hover:bg-[var(--accent)] hover:text-[var(--on-accent)] text-[11px] font-medium shrink-0 transition-colors duration-[120ms]"
                >
                  Insert
                </button>
              </div>
              {/* Compact waveform preview */}
              <div className="h-5 flex items-end gap-[2px] bg-[var(--bg)] rounded-[var(--r-sm)] p-1">
                {(asset.waveform ?? []).slice(0, 40).map((amp, i) => (
                  <div
                    key={i}
                    className="flex-1 rounded-t-[var(--r-full)]"
                    style={{
                      height: `${Math.max(12, Math.round(amp * 100))}%`,
                      backgroundColor: 'color-mix(in srgb, var(--audio) 70%, transparent)',
                    }}
                  />
                ))}
              </div>
              <div className="text-[10px] font-mono tabular-nums text-[var(--text-dim)]">
                {asset.bpm ? `${asset.bpm} BPM · ` : ''}
                {formatTimecode(asset.durationFrames, asset.fps).slice(3)}
              </div>
            </div>
          ))}
      </div>
    </aside>
  );
};
