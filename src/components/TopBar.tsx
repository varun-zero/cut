import React from 'react';
import type { KeymapPreset } from '../core/types';
import {
  WORKSPACE_PRESETS,
  type DockedToolDrawer,
  type WorkspaceId,
} from '../core/uiHelpers';
import { IconAgent, IconExport, IconKeyboard, IconSpec } from './Icons';

interface TopBarProps {
  projectName: string;
  fps: number;
  savedLabel: string;
  proxyReadyCount: number;
  totalVideoCount: number;
  activeWorkspace: WorkspaceId;
  activeDrawer: DockedToolDrawer;
  keymapPreset: KeymapPreset;
  onSelectWorkspace: (ws: WorkspaceId) => void;
  onToggleDrawer: (drawer: Exclude<DockedToolDrawer, 'none'>) => void;
  onChangeKeymap: (preset: KeymapPreset) => void;
  onOpenCommandPalette: () => void;
  onOpenExport: () => void;
}

const WORKSPACE_LIST: WorkspaceId[] = ['edit', 'motion', 'code', 'color', 'audio'];

export const TopBar: React.FC<TopBarProps> = ({
  projectName,
  fps,
  savedLabel,
  proxyReadyCount,
  totalVideoCount,
  activeWorkspace,
  activeDrawer,
  keymapPreset,
  onSelectWorkspace,
  onToggleDrawer,
  onChangeKeymap,
  onOpenCommandPalette,
  onOpenExport,
}) => {
  const isDirty = savedLabel !== 'Saved';
  const statusTooltip = `${savedLabel} · Proxies ${proxyReadyCount}/${totalVideoCount} · ${fps} fps`;

  return (
    <header className="h-9 shrink-0 bg-[var(--surface-elevated)] border-b border-[var(--border)] px-3 flex items-center justify-between gap-4 select-none">
      {/* Zone 1: Brand + Project + 6px Save State Dot */}
      <div className="flex items-center gap-2.5 min-w-0">
        <button
          type="button"
          onClick={() => onSelectWorkspace('edit')}
          className="flex items-center gap-2 rounded-[var(--r-sm)] px-1 py-0.5 text-[var(--text-primary)] whitespace-nowrap shrink-0 cut-transition hover:opacity-90"
        >
          <span
            aria-hidden="true"
            className="w-4 h-4 rounded-[2px] bg-[var(--surface-control)] border border-[var(--border-strong)] flex items-center justify-center"
          >
            <span className="w-1.5 h-1.5 bg-[var(--accent)]" />
          </span>
          <span className="text-[12px] font-bold tracking-[0.18em]">CUT</span>
        </button>

        <span className="h-3.5 w-px bg-[var(--border)] shrink-0" aria-hidden="true" />

        <div className="flex items-center gap-2 min-w-0 text-[12px]" title={statusTooltip}>
          <span className="font-medium text-[var(--text-primary)] truncate max-w-[190px]">
            {projectName}
          </span>
          <span
            role="status"
            aria-label={statusTooltip}
            className={`w-1.5 h-1.5 rounded-full shrink-0 cut-transition ${
              isDirty ? 'bg-[var(--accent)]' : 'bg-[var(--text-tertiary)]/55'
            }`}
          />
        </div>
      </div>

      {/* Zone 2: 5-Workspace Switcher */}
      <nav aria-label="Workspaces" className="flex items-center h-full gap-0.5">
        {WORKSPACE_LIST.map((id) => {
          const ws = WORKSPACE_PRESETS[id];
          const isActive = activeWorkspace === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelectWorkspace(id)}
              aria-current={isActive ? 'page' : undefined}
              className={`relative h-6 px-2.5 rounded-[var(--r-sm)] text-[11px] font-medium whitespace-nowrap shrink-0 flex items-center cut-transition ${
                isActive
                  ? 'bg-[var(--surface-control)] text-[var(--text-primary)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control)]/50'
              }`}
            >
              <span>{ws.label}</span>
              {isActive && (
                <span
                  aria-hidden="true"
                  className="absolute bottom-0 inset-x-2 h-[2px] bg-[var(--accent)]"
                />
              )}
            </button>
          );
        })}
      </nav>

      {/* Zone 3: Keymap, Compact Ctrl+K, Icon-Only Agent & Spec, Primary Export */}
      <div className="flex items-center gap-1.5 shrink-0">
        <label
          title="Keymap preset"
          className="hidden lg:flex items-center gap-1.5 h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] border border-[var(--border)] text-[11px] text-[var(--text-secondary)] hover:border-[var(--border-strong)] cut-transition"
        >
          <IconKeyboard size={13} className="text-[var(--text-tertiary)] shrink-0" />
          <span className="sr-only">Keymap preset</span>
          <select
            aria-label="Keymap preset"
            value={keymapPreset}
            onChange={(e) => onChangeKeymap(e.target.value as KeymapPreset)}
            className="bg-transparent text-[11px] font-medium text-[var(--text-primary)] outline-none cursor-pointer pr-0.5"
          >
            <option value="premiere" className="bg-[var(--surface-elevated)]">
              Premiere
            </option>
            <option value="resolve" className="bg-[var(--surface-elevated)]">
              Resolve
            </option>
            <option value="capcut" className="bg-[var(--surface-elevated)]">
              CapCut
            </option>
          </select>
        </label>

        {/* Compact Ctrl+K Badge */}
        <button
          type="button"
          onClick={onOpenCommandPalette}
          aria-label="Open Command Palette"
          title="Command Palette (Ctrl+K)"
          className="h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] border border-[var(--border)] font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center whitespace-nowrap cut-transition"
        >
          Ctrl+K
        </button>

        {/* Icon-Only Agent CLI Glyph */}
        <button
          type="button"
          onClick={() => onToggleDrawer('agent')}
          aria-label="Agent"
          aria-pressed={activeDrawer === 'agent'}
          title="Agent"
          className={`w-6 h-6 rounded-[var(--r-sm)] border flex items-center justify-center cut-transition ${
            activeDrawer === 'agent'
              ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--accent)]'
              : 'bg-[var(--surface-control)] border-[var(--border)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control-hover)]'
          }`}
        >
          <IconAgent size={13} />
        </button>

        {/* Icon-Only Architecture Spec Glyph */}
        <button
          type="button"
          onClick={() => onToggleDrawer('spec')}
          aria-label="Architecture Spec"
          aria-pressed={activeDrawer === 'spec'}
          title="Architecture Spec"
          className={`w-6 h-6 rounded-[var(--r-sm)] border flex items-center justify-center cut-transition ${
            activeDrawer === 'spec'
              ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--accent)]'
              : 'bg-[var(--surface-control)] border-[var(--border)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-control-hover)]'
          }`}
        >
          <IconSpec size={13} />
        </button>

        <span className="h-3.5 w-px bg-[var(--border)] mx-0.5 shrink-0" aria-hidden="true" />

        {/* Single Primary CTA */}
        <button
          type="button"
          onClick={onOpenExport}
          title="Export (Ctrl+M)"
          className="h-6 px-2.5 rounded-[var(--r-sm)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-[11px] font-semibold flex items-center gap-1.5 whitespace-nowrap shrink-0 cut-transition"
        >
          <IconExport size={13} />
          <span>Export</span>
        </button>
      </div>
    </header>
  );
};
