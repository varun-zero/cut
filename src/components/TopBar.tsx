import React from 'react';

export type WorkspaceTab = 'edit' | 'code' | 'agent' | 'spec';

interface TopBarProps {
  activeTab: WorkspaceTab;
  onSelectTab: (tab: WorkspaceTab) => void;
  onOpenExport: () => void;
}

const TABS: Array<{ id: WorkspaceTab; label: string }> = [
  { id: 'edit', label: 'Edit' },
  { id: 'code', label: 'Code' },
  { id: 'agent', label: 'Agent' },
  { id: 'spec', label: 'Spec' },
];

export const TopBar: React.FC<TopBarProps> = ({
  activeTab,
  onSelectTab,
  onOpenExport,
}) => {
  return (
    <header className="h-11 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] px-4 flex items-center justify-between gap-8 select-none">
      {/* Zone 1: Wordmark */}
      <button
        type="button"
        onClick={() => onSelectTab('edit')}
        className="text-sm font-semibold tracking-[0.2em] text-[var(--text)] whitespace-nowrap shrink-0 rounded-[var(--r-sm)] px-1 py-0.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
      >
        CUT
      </button>

      {/* Zone 2: Borderless workspace tabs with rounded 2px --accent underline */}
      <nav aria-label="Workspace navigation" className="flex items-center gap-6 h-full">
        {TABS.map((tab) => {
          const isActive = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => onSelectTab(tab.id)}
              aria-current={isActive ? 'page' : undefined}
              className={`relative h-full px-1 text-xs font-medium transition-colors duration-[120ms] whitespace-nowrap shrink-0 flex items-center focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] rounded-[var(--r-sm)] ${
                isActive
                  ? 'text-[var(--text)]'
                  : 'text-[var(--text-dim)] hover:text-[var(--text)]'
              }`}
            >
              <span>{tab.label}</span>
              {isActive && (
                <span
                  aria-hidden="true"
                  className="absolute bottom-1.5 inset-x-0 h-0.5 rounded-[var(--r-full)] bg-[var(--accent)]"
                />
              )}
            </button>
          );
        })}
      </nav>

      {/* Zone 3: Single Primary Action */}
      <div className="flex items-center shrink-0">
        <button
          type="button"
          onClick={onOpenExport}
          className="h-7 px-3.5 bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-xs font-semibold rounded-[var(--r-md)] transition-colors duration-[120ms] whitespace-nowrap shrink-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--panel)]"
        >
          Export
        </button>
      </div>
    </header>
  );
};
