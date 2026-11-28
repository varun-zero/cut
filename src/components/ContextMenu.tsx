import React, { useEffect } from 'react';

export interface ContextMenuItem {
  id: string;
  label: string;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  dividerAbove?: boolean;
  onSelect: () => void;
}

interface ContextMenuProps {
  x: number;
  y: number;
  items: ContextMenuItem[];
  onClose: () => void;
}

export const ContextMenu: React.FC<ContextMenuProps> = ({ x, y, items, onClose }) => {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    const onClick = () => onClose();
    window.addEventListener('keydown', onKey);
    window.addEventListener('pointerdown', onClick);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('pointerdown', onClick);
    };
  }, [onClose]);

  const left = Math.min(x, window.innerWidth - 220);
  const top = Math.min(y, window.innerHeight - items.length * 28 - 24);

  return (
    <div
      role="menu"
      onPointerDown={(e) => e.stopPropagation()}
      style={{ left: Math.max(8, left), top: Math.max(8, top) }}
      className="fixed z-50 w-52 py-1 rounded-[var(--r-md)] bg-[var(--surface-elevated)] border border-[var(--border-strong)] shadow-xl select-none"
    >
      {items.map((item) => (
        <React.Fragment key={item.id}>
          {item.dividerAbove && <div className="my-1 h-px bg-[var(--border)]" />}
          <button
            type="button"
            role="menuitem"
            disabled={item.disabled}
            onClick={() => {
              item.onSelect();
              onClose();
            }}
            className={`w-full h-7 px-2.5 flex items-center justify-between gap-2 text-left text-[12px] cut-transition disabled:opacity-35 ${
              item.danger
                ? 'text-[var(--danger)] hover:bg-[var(--danger)]/15'
                : 'text-[var(--text-primary)] hover:bg-[var(--surface-control-hover)]'
            }`}
          >
            <span className="truncate">{item.label}</span>
            {item.shortcut && (
              <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)] shrink-0">
                {item.shortcut}
              </span>
            )}
          </button>
        </React.Fragment>
      ))}
    </div>
  );
};
