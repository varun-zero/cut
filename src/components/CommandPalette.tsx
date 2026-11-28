import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { Command, KeymapPreset, ProjectState } from '../core/types';

interface PaletteAction {
  id: string;
  label: string;
  category: string;
  shortcutPremiere: string;
  shortcutCapcut: string;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  project: ProjectState;
  keymapPreset: KeymapPreset;
  onClose: () => void;
  onDispatch: (cmd: Command) => void;
  onTogglePlay: () => void;
  onOpenExport: () => void;
  onSwitchTab: (tab: 'edit' | 'code' | 'agent' | 'spec') => void;
}

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  project,
  keymapPreset,
  onClose,
  onDispatch,
  onTogglePlay,
  onOpenExport,
  onSwitchTab,
}) => {
  const [query, setQuery] = useState('');
  const [activeIdx, setActiveIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      setActiveIdx(0);
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  const actions = useMemo<PaletteAction[]>(() => {
    const selectedId = project.selectedClipId;
    return [
      {
        id: 'play',
        label: 'Play / Pause Transport',
        category: 'Transport',
        shortcutPremiere: 'Space',
        shortcutCapcut: 'Space',
        run: onTogglePlay,
      },
      {
        id: 'split',
        label: 'Split Clip at Playhead',
        category: 'Timeline',
        shortcutPremiere: 'C',
        shortcutCapcut: 'Ctrl+B',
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
        shortcutPremiere: 'Shift+Del',
        shortcutCapcut: 'Del',
        run: () => selectedId && onDispatch({ type: 'ripple_delete_clip', clipId: selectedId }),
      },
      {
        id: 'dup',
        label: 'Duplicate Selected Clip',
        category: 'Timeline',
        shortcutPremiere: 'Ctrl+D',
        shortcutCapcut: 'Ctrl+D',
        run: () => selectedId && onDispatch({ type: 'duplicate_clip', clipId: selectedId }),
      },
      {
        id: 'snap',
        label: 'Toggle Magnetic Snapping',
        category: 'Timeline',
        shortcutPremiere: 'S',
        shortcutCapcut: 'N',
        run: () => onDispatch({ type: 'toggle_snap' }),
      },
      {
        id: 'marker',
        label: 'Add Marker at Playhead',
        category: 'Timeline',
        shortcutPremiere: 'M',
        shortcutCapcut: 'M',
        run: () =>
          onDispatch({
            type: 'add_marker',
            frame: project.playheadFrame,
            label: `M${project.markers.length + 1}`,
            kind: 'note',
          }),
      },
      {
        id: 'undo',
        label: 'Undo Last Command',
        category: 'History',
        shortcutPremiere: 'Ctrl+Z',
        shortcutCapcut: 'Ctrl+Z',
        run: () => onDispatch({ type: 'undo' }),
      },
      {
        id: 'redo',
        label: 'Redo Command',
        category: 'History',
        shortcutPremiere: 'Ctrl+Shift+Z',
        shortcutCapcut: 'Ctrl+Y',
        run: () => onDispatch({ type: 'redo' }),
      },
      {
        id: 'reframe-vertical',
        label: 'Agent: Reframe Canvas to 9:16 (Shorts / Reels)',
        category: 'Semantic Agent',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onDispatch({ type: 'reframe_9_16' }),
      },
      {
        id: 'reframe-wide',
        label: 'Agent: Reframe Canvas to 16:9 (Widescreen)',
        category: 'Semantic Agent',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onDispatch({ type: 'reframe_16_9' }),
      },
      {
        id: 'cut-beat',
        label: 'Agent: Cut Video Clips to 120 BPM Beat Grid',
        category: 'Semantic Agent',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onDispatch({ type: 'cut_to_beat', bpm: 120 }),
      },
      {
        id: 'silences',
        label: 'Agent: Remove Silences Across Audio Tracks',
        category: 'Semantic Agent',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onDispatch({ type: 'remove_silences' }),
      },
      {
        id: 'captions',
        label: 'Agent: Add Per-Word Karaoke Captions',
        category: 'Semantic Agent',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onDispatch({ type: 'add_captions' }),
      },
      {
        id: 'normalize',
        label: 'Agent: Normalize Audio Loudness (-14 LUFS)',
        category: 'Semantic Agent',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onDispatch({ type: 'normalize_audio', targetLufs: -14 }),
      },
      {
        id: 'workspace-code',
        label: 'Open Programmatic Composition Studio',
        category: 'Workspace',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onSwitchTab('code'),
      },
      {
        id: 'workspace-agent',
        label: 'Open Agent MCP / JSON-RPC Console',
        category: 'Workspace',
        shortcutPremiere: '',
        shortcutCapcut: '',
        run: () => onSwitchTab('agent'),
      },
      {
        id: 'export',
        label: 'Export Video / PNG / OTIO / Project JSON',
        category: 'Export',
        shortcutPremiere: 'Ctrl+M',
        shortcutCapcut: 'Ctrl+E',
        run: onOpenExport,
      },
    ];
  }, [project, onDispatch, onTogglePlay, onOpenExport, onSwitchTab]);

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
      className="fixed inset-0 z-50 bg-[var(--backdrop)] backdrop-blur-[8px] flex items-start justify-center pt-20 px-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
        className="w-full max-w-xl bg-[var(--panel)] border border-[var(--line)] rounded-[var(--r-lg)] flex flex-col overflow-hidden"
      >
        <div className="p-3 border-b border-[var(--line)] flex items-center justify-between gap-2">
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActiveIdx(0);
            }}
            placeholder="Run command..."
            aria-label="Search commands"
            className="flex-1 h-8 px-2.5 bg-[var(--raised)] border border-[var(--line)] rounded-[var(--r-md)] text-xs text-[var(--text)] placeholder:text-[var(--text-mute)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent"
          />
          <span className="text-[10px] font-mono text-[var(--text-dim)] shrink-0 px-1">
            {keymapPreset === 'premiere' ? 'Premiere' : 'CapCut'} · Esc
          </span>
        </div>

        <div className="max-h-80 overflow-y-auto p-1.5 space-y-0.5">
          {filtered.length === 0 ? (
            <div className="p-4 text-xs text-[var(--text-mute)]">No matching commands.</div>
          ) : (
            filtered.map((item, idx) => {
              const shortcut =
                keymapPreset === 'premiere' ? item.shortcutPremiere : item.shortcutCapcut;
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
                  className={`w-full px-3 py-2 rounded-[var(--r-md)] text-left flex items-center justify-between gap-3 transition-colors duration-[120ms] ${
                    isActive
                      ? 'bg-[var(--raised-2)] text-[var(--text)]'
                      : 'text-[var(--text-dim)] hover:bg-[var(--raised)] hover:text-[var(--text)]'
                  }`}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span className="text-[10px] font-mono text-[var(--text-mute)] w-24 shrink-0 truncate">
                      {item.category}
                    </span>
                    <span className="text-xs truncate">{item.label}</span>
                  </div>
                  {shortcut && (
                    <kbd className="px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--raised)] border border-[var(--line)] text-[10px] font-mono text-[var(--text-dim)] shrink-0">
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
