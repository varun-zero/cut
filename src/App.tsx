import { useCallback, useEffect, useRef, useState } from 'react';
import { AgentConsole } from './components/AgentConsole';
import { CodeStudio } from './components/CodeStudio';
import { CommandPalette } from './components/CommandPalette';
import { ExportModal } from './components/ExportModal';
import { Inspector } from './components/Inspector';
import { MediaBin } from './components/MediaBin';
import { PreviewViewport } from './components/PreviewViewport';
import { SpecView } from './components/SpecView';
import { Timeline } from './components/Timeline';
import { TopBar, type WorkspaceTab } from './components/TopBar';
import { executeBatch, executeCommand } from './core/commands';
import { createInitialStoreState } from './core/seed';
import type {
  Command,
  CommandResult,
  EditorStoreState,
  KeymapPreset,
  MediaAsset,
} from './core/types';
import { cutAudioEngine } from './engine/audio';

export default function App() {
  const [store, setStore] = useState<EditorStoreState>(() => createInitialStoreState());
  const [activeTab, setActiveTab] = useState<WorkspaceTab>('edit');
  const [isPlaying, setIsPlaying] = useState(false);
  const [loopEnabled, setLoopEnabled] = useState(true);
  const [keymapPreset, setKeymapPreset] = useState<KeymapPreset>('premiere');
  const [binCollapsed, setBinCollapsed] = useState(false);
  const [inspectorCollapsed, setInspectorCollapsed] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [toastError, setToastError] = useState<string | null>(null);

  const storeRef = useRef(store);
  storeRef.current = store;

  // Background state sync to server /api/state/sync so external MCP/RPC calls see live GUI state
  const syncToServer = useCallback((nextState: EditorStoreState) => {
    void fetch('/api/state/sync', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(nextState),
    }).catch(() => {});
  }, []);

  const dispatchCommand = useCallback(
    (cmd: Command, actor: 'human' | 'agent' = 'human', dryRun = false): CommandResult => {
      const result = executeCommand(storeRef.current, cmd, { actor, dryRun });
      if (!dryRun) {
        setStore(result.state);
        storeRef.current = result.state;
        syncToServer(result.state);
      }
      if (!result.ok && result.error) {
        setToastError(`${result.error.message} ${result.error.fixHint}`);
      } else {
        setToastError(null);
      }
      return result;
    },
    [syncToServer]
  );

  const dispatchBatch = useCallback(
    (commands: Command[], dryRun = false): CommandResult => {
      const result = executeBatch(storeRef.current, commands, { actor: 'agent', dryRun });
      if (!dryRun) {
        setStore(result.state);
        storeRef.current = result.state;
        syncToServer(result.state);
      }
      if (!result.ok && result.error) {
        setToastError(`${result.error.message}`);
      } else {
        setToastError(null);
      }
      return result;
    },
    [syncToServer]
  );

  const handleImportAsset = useCallback((asset: MediaAsset) => {
    setStore((prev) => ({
      ...prev,
      project: {
        ...prev.project,
        assets: [asset, ...prev.project.assets],
      },
    }));
  }, []);

  // Playback loop (30fps deterministic frame clock)
  useEffect(() => {
    if (!isPlaying) {
      cutAudioEngine.reset();
      return;
    }
    const fps = storeRef.current.project.config.fps;
    const interval = window.setInterval(() => {
      setStore((prev) => {
        const nextFrame = prev.project.playheadFrame + 1;
        if (nextFrame >= prev.project.totalFrames) {
          if (loopEnabled) {
            cutAudioEngine.reset();
            return {
              ...prev,
              project: { ...prev.project, playheadFrame: 0 },
            };
          }
          setIsPlaying(false);
          return prev;
        }
        cutAudioEngine.onPlaybackFrame(prev.project, nextFrame);
        return {
          ...prev,
          project: { ...prev.project, playheadFrame: nextFrame },
        };
      });
    }, 1000 / Math.max(15, fps));
    return () => window.clearInterval(interval);
  }, [isPlaying, loopEnabled]);

  // Global keyboard shortcuts (Premiere & CapCut keymaps)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT');

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((open) => !open);
        return;
      }

      if (inInput) return;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        dispatchCommand({ type: e.shiftKey ? 'redo' : 'undo' });
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'd') {
        e.preventDefault();
        const sel = storeRef.current.project.selectedClipId;
        if (sel) dispatchCommand({ type: 'duplicate_clip', clipId: sel });
        return;
      }

      if (e.code === 'Space') {
        e.preventDefault();
        setIsPlaying((p) => !p);
      } else if (e.key === 'ArrowRight') {
        e.preventDefault();
        dispatchCommand({
          type: 'set_playhead',
          frame: Math.min(
            storeRef.current.project.totalFrames,
            storeRef.current.project.playheadFrame + (e.shiftKey ? 10 : 1)
          ),
        });
      } else if (e.key === 'ArrowLeft') {
        e.preventDefault();
        dispatchCommand({
          type: 'set_playhead',
          frame: Math.max(0, storeRef.current.project.playheadFrame - (e.shiftKey ? 10 : 1)),
        });
      } else if (
        (keymapPreset === 'premiere' && e.key.toLowerCase() === 'c') ||
        (keymapPreset === 'capcut' && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b')
      ) {
        const proj = storeRef.current.project;
        const targetClip =
          proj.clips.find(
            (c) =>
              c.id === proj.selectedClipId &&
              proj.playheadFrame > c.startFrame + 2 &&
              proj.playheadFrame < c.startFrame + c.durationFrames - 2
          ) ??
          proj.clips.find(
            (c) =>
              proj.playheadFrame > c.startFrame + 2 &&
              proj.playheadFrame < c.startFrame + c.durationFrames - 2
          );
        if (targetClip) {
          e.preventDefault();
          dispatchCommand({
            type: 'split_clip',
            clipId: targetClip.id,
            frame: proj.playheadFrame,
          });
        }
      } else if (e.key.toLowerCase() === 'm') {
        e.preventDefault();
        dispatchCommand({
          type: 'add_marker',
          frame: storeRef.current.project.playheadFrame,
          label: `M${storeRef.current.project.markers.length + 1}`,
          kind: 'note',
        });
      } else if (e.key.toLowerCase() === 's' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        dispatchCommand({ type: 'toggle_snap' });
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [dispatchCommand, keymapPreset]);

  return (
    <div className="h-screen w-screen bg-[var(--bg)] text-[var(--text)] flex flex-col p-2 gap-2 overflow-hidden">
      <TopBar
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        onOpenExport={() => setExportOpen(true)}
      />

      {toastError && (
        <div
          role="alert"
          className="px-4 py-2 bg-[var(--panel)] border border-[var(--line)] rounded-[var(--r-md)] text-xs font-mono text-[var(--text)] flex items-center justify-between gap-4 shrink-0"
        >
          <span className="truncate">{toastError}</span>
          <button
            type="button"
            onClick={() => setToastError(null)}
            className="px-2 py-0.5 rounded-[var(--r-sm)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[var(--text)] transition-colors duration-[120ms] shrink-0"
          >
            Dismiss
          </button>
        </div>
      )}

      {activeTab === 'edit' && (
        <div className="flex-1 min-h-0 flex flex-col gap-2 overflow-hidden">
          <div className="flex-1 min-h-0 flex gap-2 overflow-hidden">
            <MediaBin
              project={store.project}
              collapsed={binCollapsed}
              onToggleCollapse={() => setBinCollapsed((c) => !c)}
              onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
              onImportAsset={handleImportAsset}
            />
            <PreviewViewport
              project={store.project}
              isPlaying={isPlaying}
              loopEnabled={loopEnabled}
              keymapPreset={keymapPreset}
              onTogglePlay={() => setIsPlaying((p) => !p)}
              onToggleLoop={() => setLoopEnabled((l) => !l)}
              onChangeKeymap={setKeymapPreset}
              onOpenCommandPalette={() => setPaletteOpen(true)}
              onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
            />
            <Inspector
              project={store.project}
              collapsed={inspectorCollapsed}
              onToggleCollapse={() => setInspectorCollapsed((c) => !c)}
              onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
            />
          </div>
          <Timeline
            project={store.project}
            canUndo={store.undoStack.length > 0}
            canRedo={store.redoStack.length > 0}
            onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
          />
        </div>
      )}

      {activeTab === 'code' && (
        <CodeStudio
          project={store.project}
          onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
          onJumpToEdit={() => setActiveTab('edit')}
        />
      )}

      {activeTab === 'agent' && (
        <AgentConsole
          project={store.project}
          auditLog={store.auditLog}
          onDispatchAgent={(cmd, dryRun) => dispatchCommand(cmd, 'agent', dryRun)}
          onDispatchBatch={dispatchBatch}
        />
      )}

      {activeTab === 'spec' && <SpecView />}

      <CommandPalette
        open={paletteOpen}
        project={store.project}
        keymapPreset={keymapPreset}
        onClose={() => setPaletteOpen(false)}
        onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
        onTogglePlay={() => setIsPlaying((p) => !p)}
        onOpenExport={() => setExportOpen(true)}
        onSwitchTab={setActiveTab}
      />

      <ExportModal
        open={exportOpen}
        project={store.project}
        onClose={() => setExportOpen(false)}
      />
    </div>
  );
}
