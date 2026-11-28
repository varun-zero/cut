import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { Command, KeymapPreset, ProjectState } from '../core/types';
import type { DockedToolDrawer, WorkspaceId } from '../core/uiHelpers';
import { IconSearch } from './Icons';

interface PaletteAction {
  id: string;
  label: string;
  category: string;
  shortcuts: Record<KeymapPreset, string>;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  project: ProjectState;
  keymapPreset: KeymapPreset;
  onClose: () => void;
  onDispatch: (cmd: Command) => void;
  onTogglePlay: () => void;
  onToggleScopes: () => void;
  onOpenExport: () => void;
  onSelectWorkspace: (ws: WorkspaceId) => void;
  onToggleDrawer: (drawer: Exclude<DockedToolDrawer, 'none'>) => void;
}

const KEYMAP_LABELS: Record<KeymapPreset, string> = {
  premiere: 'Premiere',
  resolve: 'Resolve',
  capcut: 'CapCut',
};

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  project,
  keymapPreset,
  onClose,
  onDispatch,
  onTogglePlay,
  onToggleScopes,
  onOpenExport,
  onSelectWorkspace,
  onToggleDrawer,
}) => {
  const [query, setQuery] = useState('');
  const [activeIdx, setActiveIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      setActiveIdx(0);
      setTimeout(() => inputRef.current?.focus(), 16);
    }
  }, [open]);

  const actions = useMemo<PaletteAction[]>(() => {
    const selectedId = project.selectedClipId;
    return [
      {
        id: 'play',
        label: 'Play / Pause Transport',
        category: 'Transport',
        shortcuts: { premiere: 'Space', resolve: 'Space', capcut: 'Space' },
        run: onTogglePlay,
      },
      {
        id: 'mark-in',
        label: 'Set Work Area In Point',
        category: 'Transport',
        shortcuts: { premiere: 'I', resolve: 'I', capcut: 'I' },
        run: () => onDispatch({ type: 'set_work_area', inFrame: project.playheadFrame }),
      },
      {
        id: 'mark-out',
        label: 'Set Work Area Out Point',
        category: 'Transport',
        shortcuts: { premiere: 'O', resolve: 'O', capcut: 'O' },
        run: () => onDispatch({ type: 'set_work_area', outFrame: project.playheadFrame }),
      },
      {
        id: 'split',
        label: 'Split Clip at Playhead',
        category: 'Timeline',
        shortcuts: { premiere: 'C', resolve: 'Ctrl+B', capcut: 'Ctrl+B' },
        run: () => {
          const target =
            project.clips.find(
              (c) =>
                c.id === selectedId &&
                project.playheadFrame > c.startFrame + 2 &&
                project.playheadFrame < c.startFrame + c.durationFrames - 2
            ) ??
            project.clips.find(
              (c) =>
                project.playheadFrame > c.startFrame + 2 &&
                project.playheadFrame < c.startFrame + c.durationFrames - 2
            );
          if (target) {
            onDispatch({ type: 'split_clip', clipId: target.id, frame: project.playheadFrame });
          }
        },
      },
      {
        id: 'ripple-del',
        label: 'Ripple Delete Selected Clip',
        category: 'Timeline',
        shortcuts: { premiere: 'Shift+Del', resolve: 'Shift+Del', capcut: 'Del' },
        run: () => selectedId && onDispatch({ type: 'ripple_delete_clip', clipId: selectedId }),
      },
      {
        id: 'dup',
        label: 'Duplicate Selected Clip',
        category: 'Timeline',
        shortcuts: { premiere: 'Ctrl+D', resolve: 'Alt+Drag', capcut: 'Ctrl+D' },
        run: () => selectedId && onDispatch({ type: 'duplicate_clip', clipId: selectedId }),
      },
      {
        id: 'snap',
        label: 'Toggle Magnetic Snapping',
        category: 'Timeline',
        shortcuts: { premiere: 'S', resolve: 'N', capcut: 'N' },
        run: () => onDispatch({ type: 'toggle_snap' }),
      },
      {
        id: 'marker',
        label: 'Add Marker at Playhead',
        category: 'Timeline',
        shortcuts: { premiere: 'M', resolve: 'M', capcut: 'M' },
        run: () =>
          onDispatch({
            type: 'add_marker',
            frame: project.playheadFrame,
            label: `M${project.markers.length + 1}`,
            kind: 'note',
          }),
      },
      {
        id: 'scopes',
        label: 'Toggle RGB Parade Video Scopes',
        category: 'Viewer',
        shortcuts: { premiere: '', resolve: 'Ctrl+Shift+W', capcut: '' },
        run: onToggleScopes,
      },
      {
        id: 'undo',
        label: 'Undo Last Command',
        category: 'History',
        shortcuts: { premiere: 'Ctrl+Z', resolve: 'Ctrl+Z', capcut: 'Ctrl+Z' },
        run: () => onDispatch({ type: 'undo' }),
      },
      {
        id: 'redo',
        label: 'Redo Command',
        category: 'History',
        shortcuts: { premiere: 'Ctrl+Shift+Z', resolve: 'Ctrl+Shift+Z', capcut: 'Ctrl+Y' },
        run: () => onDispatch({ type: 'redo' }),
      },
      {
        id: 'reframe-vertical',
        label: 'Agent: Reframe Canvas to 9:16 (Shorts / Reels)',
        category: 'Agent Macro',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onDispatch({ type: 'reframe_9_16' }),
      },
      {
        id: 'reframe-wide',
        label: 'Agent: Reframe Canvas to 16:9 (Widescreen)',
        category: 'Agent Macro',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onDispatch({ type: 'reframe_16_9' }),
      },
      {
        id: 'cut-beat',
        label: 'Agent: Cut Video Clips to 120 BPM Beat Grid',
        category: 'Agent Macro',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onDispatch({ type: 'cut_to_beat', bpm: 120 }),
      },
      {
        id: 'silences',
        label: 'Agent: Remove Silences Across Audio Tracks',
        category: 'Agent Macro',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onDispatch({ type: 'remove_silences' }),
      },
      {
        id: 'captions',
        label: 'Agent: Add Per-Word Karaoke Captions',
        category: 'Agent Macro',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onDispatch({ type: 'add_captions' }),
      },
      {
        id: 'normalize',
        label: 'Agent: Normalize Audio Loudness (-14 LUFS)',
        category: 'Agent Macro',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onDispatch({ type: 'normalize_audio', targetLufs: -14 }),
      },
      {
        id: 'ws-edit',
        label: 'Switch Workspace: Edit',
        category: 'Workspace',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onSelectWorkspace('edit'),
      },
      {
        id: 'ws-motion',
        label: 'Switch Workspace: Motion & Keyframes',
        category: 'Workspace',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onSelectWorkspace('motion'),
      },
      {
        id: 'ws-code',
        label: 'Switch Workspace: Code Composition Studio',
        category: 'Workspace',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onSelectWorkspace('code'),
      },
      {
        id: 'ws-color',
        label: 'Switch Workspace: Color & Scopes',
        category: 'Workspace',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onSelectWorkspace('color'),
      },
      {
        id: 'ws-audio',
        label: 'Switch Workspace: Audio Mixer',
        category: 'Workspace',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onSelectWorkspace('audio'),
      },
      {
        id: 'drawer-agent',
        label: 'Toggle Docked Agent MCP / JSON-RPC Console',
        category: 'Tools',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onToggleDrawer('agent'),
      },
      {
        id: 'drawer-spec',
        label: 'Toggle Docked Architecture Spec Panel',
        category: 'Tools',
        shortcuts: { premiere: '', resolve: '', capcut: '' },
        run: () => onToggleDrawer('spec'),
      },
      {
        id: 'export',
        label: 'Export Video / PNG / OTIO / Project JSON',
        category: 'Export',
        shortcuts: { premiere: 'Ctrl+M', resolve: 'Shift+8', capcut: 'Ctrl+E' },
        run: onOpenExport,
      },
    ];
  }, [
    project,
    onDispatch,
    onTogglePlay,
    onToggleScopes,
    onOpenExport,
    onSelectWorkspace,
    onToggleDrawer,
  ]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return actions;
    return actions.filter(
      (a) => a.label.toLowerCase().includes(q) || a.category.toLowerCase().includes(q)
    );
  }, [actions, query]);

  if (!open) return null;

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActiveIdx((i) => (i + 1) % Math.max(1, filtered.length));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActiveIdx((i) => (i - 1 + Math.max(1, filtered.length)) % Math.max(1, filtered.length));
    } else if (e.key === 'Enter' && filtered[activeIdx]) {
      e.preventDefault();
      filtered[activeIdx].run();
      onClose();
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command Palette"
      onClick={onClose}
      className="fixed inset-0 z-50 bg-[var(--backdrop)] backdrop-blur-[6px] flex items-start justify-center pt-20 px-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
        className="w-full max-w-xl bg-[var(--surface-panel)] border border-[var(--border-strong)] rounded-[var(--r-lg)] shadow-2xl flex flex-col overflow-hidden"
      >
        <div className="px-3 py-2.5 border-b border-[var(--border)] flex items-center gap-2.5 bg-[var(--surface-elevated)]">
          <IconSearch size={14} className="text-[var(--text-tertiary)] shrink-0" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActiveIdx(0);
            }}
            placeholder="Run editing command, agent macro, or switch workspace..."
            aria-label="Search commands"
            className="flex-1 h-7 bg-transparent text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:outline-none"
          />
          <span className="text-[10px] font-mono text-[var(--text-tertiary)] shrink-0 px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)]">
            {KEYMAP_LABELS[keymapPreset]} · Esc
          </span>
        </div>

        <div className="max-h-80 overflow-y-auto p-1.5 space-y-0.5">
          {filtered.length === 0 ? (
            <div className="p-4 text-[12px] text-[var(--text-tertiary)]">No matching commands.</div>
          ) : (
            filtered.map((item, idx) => {
              const shortcut = item.shortcuts[keymapPreset];
              const isActive = idx === activeIdx;
              return (
                <button
                  key={item.id}
                  type="button"
                  onMouseEnter={() => setActiveIdx(idx)}
                  onClick={() => {
                    item.run();
                    onClose();
                  }}
                  className={`w-full px-2.5 py-1.5 rounded-[var(--r-sm)] text-left flex items-center justify-between gap-3 cut-transition ${
                    isActive
                      ? 'bg-[var(--accent-tint)] text-[var(--text-primary)]'
                      : 'text-[var(--text-secondary)] hover:bg-[var(--surface-elevated)] hover:text-[var(--text-primary)]'
                  }`}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span className="text-[10px] font-mono text-[var(--text-tertiary)] w-24 shrink-0 truncate">
                      {item.category}
                    </span>
                    <span className="text-[12px] truncate">{item.label}</span>
                  </div>
                  {shortcut && (
                    <kbd className="px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)] text-[10px] font-mono text-[var(--text-secondary)] shrink-0">
                      {shortcut}
                    </kbd>
                  )}
                </button>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
