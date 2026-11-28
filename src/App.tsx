import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AgentConsole } from './components/AgentConsole';
import { CodeStudio } from './components/CodeStudio';
import { CommandPalette } from './components/CommandPalette';
import { ExportModal } from './components/ExportModal';
import { Inspector, type InspectorTab } from './components/Inspector';
import { MediaBin } from './components/MediaBin';
import { PreviewViewport } from './components/PreviewViewport';
import { SpecView } from './components/SpecView';
import { Timeline } from './components/Timeline';
import { TopBar } from './components/TopBar';
import { executeBatch, executeCommand } from './core/commands';
import { createInitialStoreState } from './core/seed';
import type {
  Command,
  CommandResult,
  EditorStoreState,
  KeymapPreset,
  MediaAsset,
} from './core/types';
import {
  WORKSPACE_PRESETS,
  type DockedToolDrawer,
  type LeftRailTab,
  type TimelineTool,
  type TrackDensity,
  type WorkspaceId,
} from './core/uiHelpers';
import { cutAudioEngine } from './engine/audio';

interface WorkspaceLayoutState {
  leftWidth: number;
  rightWidth: number;
  timelineHeight: number;
  binCollapsed: boolean;
  inspectorCollapsed: boolean;
  leftTab: LeftRailTab;
  inspectorTab: InspectorTab;
  showScopes: boolean;
  trackDensity: TrackDensity;
}

const DEFAULT_LAYOUTS: Record<WorkspaceId, WorkspaceLayoutState> = {
  edit: {
    leftWidth: WORKSPACE_PRESETS.edit.leftWidth,
    rightWidth: WORKSPACE_PRESETS.edit.rightWidth,
    timelineHeight: WORKSPACE_PRESETS.edit.timelineHeight,
    binCollapsed: false,
    inspectorCollapsed: false,
    leftTab: WORKSPACE_PRESETS.edit.defaultLeftTab,
    inspectorTab: WORKSPACE_PRESETS.edit.defaultInspectorTab,
    showScopes: WORKSPACE_PRESETS.edit.showScopesByDefault,
    trackDensity: WORKSPACE_PRESETS.edit.trackDensity,
  },
  motion: {
    leftWidth: WORKSPACE_PRESETS.motion.leftWidth,
    rightWidth: WORKSPACE_PRESETS.motion.rightWidth,
    timelineHeight: WORKSPACE_PRESETS.motion.timelineHeight,
    binCollapsed: false,
    inspectorCollapsed: false,
    leftTab: WORKSPACE_PRESETS.motion.defaultLeftTab,
    inspectorTab: WORKSPACE_PRESETS.motion.defaultInspectorTab,
    showScopes: WORKSPACE_PRESETS.motion.showScopesByDefault,
    trackDensity: WORKSPACE_PRESETS.motion.trackDensity,
  },
  code: {
    leftWidth: WORKSPACE_PRESETS.code.leftWidth,
    rightWidth: WORKSPACE_PRESETS.code.rightWidth,
    timelineHeight: WORKSPACE_PRESETS.code.timelineHeight,
    binCollapsed: false,
    inspectorCollapsed: false,
    leftTab: WORKSPACE_PRESETS.code.defaultLeftTab,
    inspectorTab: WORKSPACE_PRESETS.code.defaultInspectorTab,
    showScopes: WORKSPACE_PRESETS.code.showScopesByDefault,
    trackDensity: WORKSPACE_PRESETS.code.trackDensity,
  },
  color: {
    leftWidth: WORKSPACE_PRESETS.color.leftWidth,
    rightWidth: WORKSPACE_PRESETS.color.rightWidth,
    timelineHeight: WORKSPACE_PRESETS.color.timelineHeight,
    binCollapsed: false,
    inspectorCollapsed: false,
    leftTab: WORKSPACE_PRESETS.color.defaultLeftTab,
    inspectorTab: WORKSPACE_PRESETS.color.defaultInspectorTab,
    showScopes: WORKSPACE_PRESETS.color.showScopesByDefault,
    trackDensity: WORKSPACE_PRESETS.color.trackDensity,
  },
  audio: {
    leftWidth: WORKSPACE_PRESETS.audio.leftWidth,
    rightWidth: WORKSPACE_PRESETS.audio.rightWidth,
    timelineHeight: WORKSPACE_PRESETS.audio.timelineHeight,
    binCollapsed: false,
    inspectorCollapsed: false,
    leftTab: WORKSPACE_PRESETS.audio.defaultLeftTab,
    inspectorTab: WORKSPACE_PRESETS.audio.defaultInspectorTab,
    showScopes: WORKSPACE_PRESETS.audio.showScopesByDefault,
    trackDensity: WORKSPACE_PRESETS.audio.trackDensity,
  },
};

const STORAGE_KEY = 'cut.workspaceLayouts.v1';

function loadSavedLayouts(): Record<WorkspaceId, WorkspaceLayoutState> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_LAYOUTS;
    const parsed = JSON.parse(raw) as Partial<Record<WorkspaceId, Partial<WorkspaceLayoutState>>>;
    const merged = { ...DEFAULT_LAYOUTS };
    (Object.keys(DEFAULT_LAYOUTS) as WorkspaceId[]).forEach((k) => {
      if (parsed[k]) {
        merged[k] = { ...DEFAULT_LAYOUTS[k], ...parsed[k] };
      }
    });
    return merged;
  } catch {
    return DEFAULT_LAYOUTS;
  }
}

export default function App() {
  const [store, setStore] = useState<EditorStoreState>(() => createInitialStoreState());
  const [activeWorkspace, setActiveWorkspace] = useState<WorkspaceId>('edit');
  const [activeDrawer, setActiveDrawer] = useState<DockedToolDrawer>('none');
  const [layouts, setLayouts] = useState<Record<WorkspaceId, WorkspaceLayoutState>>(loadSavedLayouts);
  const [drawerWidth, setDrawerWidth] = useState(344);
  const [isPlaying, setIsPlaying] = useState(false);
  const [playbackRate, setPlaybackRate] = useState(1);
  const [loopEnabled, setLoopEnabled] = useState(true);
  const [keymapPreset, setKeymapPreset] = useState<KeymapPreset>('premiere');
  const [activeTool, setActiveTool] = useState<TimelineTool>('select');
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [savedLabel, setSavedLabel] = useState('Saved');
  const [toastError, setToastError] = useState<string | null>(null);
  const [draggingSplitter, setDraggingSplitter] = useState<
    'left' | 'right' | 'timeline' | 'drawer' | null
  >(null);
  const [editingComp, setEditingComp] = useState<{
    templateId: string;
    clipId: string | null;
  } | null>(null);

  const storeRef = useRef(store);
  storeRef.current = store;

  const currentLayout = layouts[activeWorkspace];

  const updateCurrentLayout = useCallback(
    (patch: Partial<WorkspaceLayoutState>) => {
      setLayouts((prev) => {
        const next = {
          ...prev,
          [activeWorkspace]: { ...prev[activeWorkspace], ...patch },
        };
        try {
          window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
        } catch {
          // Ignore storage quota errors
        }
        return next;
      });
    },
    [activeWorkspace]
  );

  // Background state sync to server /api/state/sync so external MCP/RPC calls see live GUI state
  const syncToServer = useCallback((nextState: EditorStoreState) => {
    setSavedLabel('Saving...');
    void fetch('/api/state/sync', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(nextState),
    })
      .then(() => setSavedLabel('Saved'))
      .catch(() => setSavedLabel('Saved locally'));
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

  const handleTogglePlay = useCallback(() => {
    setIsPlaying((p) => {
      if (!p && playbackRate === 0) setPlaybackRate(1);
      return !p;
    });
  }, [playbackRate]);

  // JKL Shuttle control (-1 reverse, 0 stop, +1 forward; repeated press steps 1x -> 2x -> 4x)
  const handleShuttle = useCallback(
    (dir: -1 | 0 | 1) => {
      if (dir === 0) {
        setIsPlaying(false);
        setPlaybackRate(1);
        return;
      }
      setPlaybackRate((prev) => {
        if (!isPlaying) return dir;
        if (Math.sign(prev) !== dir) return dir;
        const mag = Math.abs(prev);
        const nextMag = mag < 2 ? 2 : 4;
        return dir * nextMag;
      });
      setIsPlaying(true);
    },
    [isPlaying]
  );

  // Playback loop (deterministic frame clock with JKL shuttle rate & work-area loop)
  useEffect(() => {
    if (!isPlaying) {
      cutAudioEngine.reset();
      return;
    }
    const fps = storeRef.current.project.config.fps;
    const step = playbackRate === 0 ? 1 : Math.sign(playbackRate);
    const speedMag = Math.max(1, Math.abs(playbackRate));
    const interval = window.setInterval(() => {
      setStore((prev) => {
        const inPt = prev.project.inFrame ?? 0;
        const outPt = prev.project.outFrame ?? prev.project.totalFrames;
        const nextFrame = prev.project.playheadFrame + step;

        if (step > 0 && nextFrame >= outPt) {
          if (loopEnabled) {
            cutAudioEngine.reset();
            return { ...prev, project: { ...prev.project, playheadFrame: inPt } };
          }
          setIsPlaying(false);
          return prev;
        }
        if (step < 0 && nextFrame < inPt) {
          if (loopEnabled) {
            cutAudioEngine.reset();
            return {
              ...prev,
              project: { ...prev.project, playheadFrame: Math.max(inPt, outPt - 1) },
            };
          }
          setIsPlaying(false);
          return prev;
        }

        if (step > 0 && speedMag === 1) {
          cutAudioEngine.onPlaybackFrame(prev.project, nextFrame);
        }
        return {
          ...prev,
          project: {
            ...prev.project,
            playheadFrame: Math.max(0, Math.min(prev.project.totalFrames, nextFrame)),
          },
        };
      });
    }, 1000 / Math.max(15, fps * speedMag));
    return () => window.clearInterval(interval);
  }, [isPlaying, playbackRate, loopEnabled]);

  // Global keyboard shortcuts (Premiere / Resolve / CapCut + JKL + I/O + Tool hotkeys)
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

      const key = e.key.toLowerCase();

      if ((e.ctrlKey || e.metaKey) && key === 'z') {
        e.preventDefault();
        dispatchCommand({ type: e.shiftKey ? 'redo' : 'undo' });
        return;
      }

      if ((e.ctrlKey || e.metaKey) && key === 'y') {
        e.preventDefault();
        dispatchCommand({ type: 'redo' });
        return;
      }

      if ((e.ctrlKey || e.metaKey) && key === 'd') {
        e.preventDefault();
        const sel = storeRef.current.project.selectedClipId;
        if (sel) dispatchCommand({ type: 'duplicate_clip', clipId: sel });
        return;
      }

      if ((e.ctrlKey || e.metaKey) && (key === 'm' || key === 'e')) {
        e.preventDefault();
        setExportOpen(true);
        return;
      }

      if (e.code === 'Space') {
        e.preventDefault();
        handleTogglePlay();
      } else if (key === 'j' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        handleShuttle(-1);
      } else if (key === 'k' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        handleShuttle(0);
      } else if (key === 'l' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        handleShuttle(1);
      } else if (key === 'i' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        dispatchCommand({
          type: 'set_work_area',
          inFrame: storeRef.current.project.playheadFrame,
        });
      } else if (key === 'o' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        dispatchCommand({
          type: 'set_work_area',
          outFrame: storeRef.current.project.playheadFrame,
        });
      } else if (e.key === 'Home') {
        e.preventDefault();
        dispatchCommand({ type: 'set_playhead', frame: storeRef.current.project.inFrame ?? 0 });
      } else if (e.key === 'End') {
        e.preventDefault();
        dispatchCommand({
          type: 'set_playhead',
          frame: storeRef.current.project.outFrame ?? storeRef.current.project.totalFrames,
        });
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
      } else if (e.key === 'Delete' || e.key === 'Backspace') {
        const sel = storeRef.current.project.selectedClipId;
        if (sel) {
          e.preventDefault();
          dispatchCommand({
            type: e.shiftKey || keymapPreset === 'capcut' ? 'ripple_delete_clip' : 'delete_clip',
            clipId: sel,
          });
        }
      } else if (
        (keymapPreset === 'premiere' && key === 'c' && !e.ctrlKey && !e.metaKey) ||
        ((keymapPreset === 'capcut' || keymapPreset === 'resolve') &&
          (e.ctrlKey || e.metaKey) &&
          key === 'b')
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
        } else if (key === 'c') {
          setActiveTool('razor');
        }
      } else if (key === 'v' && !e.ctrlKey && !e.metaKey) {
        setActiveTool('select');
      } else if (key === 'b' && !e.ctrlKey && !e.metaKey) {
        setActiveTool('ripple');
      } else if (key === 'y' && !e.ctrlKey && !e.metaKey) {
        setActiveTool('slip');
      } else if (key === 'n' && !e.ctrlKey && !e.metaKey) {
        if (keymapPreset === 'resolve' || keymapPreset === 'capcut') {
          e.preventDefault();
          dispatchCommand({ type: 'toggle_snap' });
        } else {
          setActiveTool('roll');
        }
      } else if (key === 'h' && !e.ctrlKey && !e.metaKey) {
        setActiveTool('hand');
      } else if (key === 'z' && !e.ctrlKey && !e.metaKey) {
        setActiveTool('zoom');
      } else if (key === 'm' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        dispatchCommand({
          type: 'add_marker',
          frame: storeRef.current.project.playheadFrame,
          label: `M${storeRef.current.project.markers.length + 1}`,
          kind: 'note',
        });
      } else if (key === 's' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        dispatchCommand({ type: 'toggle_snap' });
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [dispatchCommand, handleShuttle, handleTogglePlay, keymapPreset]);

  // Docked panel splitter drag handlers
  const startSplitterDrag = (
    kind: 'left' | 'right' | 'timeline' | 'drawer',
    e: React.PointerEvent
  ) => {
    e.preventDefault();
    setDraggingSplitter(kind);
    const startX = e.clientX;
    const startY = e.clientY;
    const initLeft = currentLayout.leftWidth;
    const initRight = currentLayout.rightWidth;
    const initTimeline = currentLayout.timelineHeight;
    const initDrawer = drawerWidth;

    const onMove = (ev: PointerEvent) => {
      if (kind === 'left') {
        const next = Math.max(210, Math.min(420, initLeft + (ev.clientX - startX)));
        updateCurrentLayout({ leftWidth: next, binCollapsed: false });
      } else if (kind === 'right') {
        const next = Math.max(240, Math.min(440, initRight - (ev.clientX - startX)));
        updateCurrentLayout({ rightWidth: next, inspectorCollapsed: false });
      } else if (kind === 'timeline') {
        const maxH = Math.max(220, window.innerHeight - 280);
        const next = Math.max(180, Math.min(maxH, initTimeline - (ev.clientY - startY)));
        updateCurrentLayout({ timelineHeight: next });
      } else if (kind === 'drawer') {
        const next = Math.max(300, Math.min(540, initDrawer - (ev.clientX - startX)));
        setDrawerWidth(next);
      }
    };

    const onUp = () => {
      setDraggingSplitter(null);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };

    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  const handleOpenCompInCode = useCallback((templateId: string, clipId?: string) => {
    setEditingComp({ templateId, clipId: clipId ?? null });
    setActiveWorkspace('code');
  }, []);

  const handleToggleDrawer = useCallback((drawer: Exclude<DockedToolDrawer, 'none'>) => {
    setActiveDrawer((prev) => (prev === drawer ? 'none' : drawer));
  }, []);

  const videoStats = useMemo(() => {
    const videos = store.project.assets.filter((a) => a.kind === 'video');
    return {
      total: videos.length,
      proxyReady: videos.filter((a) => a.proxyReady).length,
    };
  }, [store.project.assets]);

  return (
    <div className="h-screen w-screen bg-[var(--surface-bg)] text-[var(--text-primary)] flex flex-col overflow-hidden">
      <TopBar
        projectName={store.project.name}
        fps={store.project.config.fps}
        savedLabel={savedLabel}
        proxyReadyCount={videoStats.proxyReady}
        totalVideoCount={videoStats.total}
        activeWorkspace={activeWorkspace}
        activeDrawer={activeDrawer}
        keymapPreset={keymapPreset}
        onSelectWorkspace={setActiveWorkspace}
        onToggleDrawer={handleToggleDrawer}
        onChangeKeymap={setKeymapPreset}
        onOpenCommandPalette={() => setPaletteOpen(true)}
        onOpenExport={() => setExportOpen(true)}
      />

      {toastError && (
        <div
          role="alert"
          className="px-3 py-1.5 bg-[var(--surface-elevated)] border-b border-[var(--danger)]/50 text-[11px] font-mono text-[var(--text-primary)] flex items-center justify-between gap-4 shrink-0"
        >
          <span className="truncate text-[var(--danger)]">{toastError}</span>
          <button
            type="button"
            onClick={() => setToastError(null)}
            className="px-2 py-0.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[var(--text-primary)] cut-transition shrink-0"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Main Docked Workbench + Optional Right Tool Drawer (Agent / Spec) */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Primary Workspace Stack */}
        <div className="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
          {activeWorkspace === 'code' ? (
            <CodeStudio
              project={store.project}
              initialTemplateId={editingComp?.templateId}
              linkedClipId={editingComp?.clipId}
              onClearLinkedClip={() =>
                setEditingComp((prev) => (prev ? { ...prev, clipId: null } : null))
              }
              onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
              onJumpToEdit={() => setActiveWorkspace('edit')}
            />
          ) : (
            <div className="flex-1 min-h-0 flex overflow-hidden">
              <MediaBin
                project={store.project}
                width={currentLayout.leftWidth}
                collapsed={currentLayout.binCollapsed}
                activeTab={currentLayout.leftTab}
                onChangeTab={(tab) => updateCurrentLayout({ leftTab: tab, binCollapsed: false })}
                onToggleCollapse={() =>
                  updateCurrentLayout({ binCollapsed: !currentLayout.binCollapsed })
                }
                onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
                onImportAsset={handleImportAsset}
                onOpenCompInCode={(templateId) => handleOpenCompInCode(templateId)}
              />

              {!currentLayout.binCollapsed && (
                <div
                  role="separator"
                  aria-orientation="vertical"
                  aria-label="Resize left panel"
                  data-dragging={draggingSplitter === 'left'}
                  onPointerDown={(e) => startSplitterDrag('left', e)}
                  className="cut-splitter-v"
                />
              )}

              <PreviewViewport
                project={store.project}
                isPlaying={isPlaying}
                playbackRate={playbackRate}
                loopEnabled={loopEnabled}
                showScopes={currentLayout.showScopes}
                onToggleScopes={() =>
                  updateCurrentLayout({ showScopes: !currentLayout.showScopes })
                }
                onTogglePlay={handleTogglePlay}
                onShuttle={handleShuttle}
                onToggleLoop={() => setLoopEnabled((l) => !l)}
                onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
              />

              {!currentLayout.inspectorCollapsed && (
                <div
                  role="separator"
                  aria-orientation="vertical"
                  aria-label="Resize inspector panel"
                  data-dragging={draggingSplitter === 'right'}
                  onPointerDown={(e) => startSplitterDrag('right', e)}
                  className="cut-splitter-v"
                />
              )}

              <Inspector
                project={store.project}
                width={currentLayout.rightWidth}
                collapsed={currentLayout.inspectorCollapsed}
                activeTab={currentLayout.inspectorTab}
                onChangeTab={(tab) =>
                  updateCurrentLayout({ inspectorTab: tab, inspectorCollapsed: false })
                }
                onToggleCollapse={() =>
                  updateCurrentLayout({ inspectorCollapsed: !currentLayout.inspectorCollapsed })
                }
                onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
                onEditCompCode={(templateId, clipId) => handleOpenCompInCode(templateId, clipId)}
              />
            </div>
          )}

          {/* Horizontal Resizable Splitter */}
          <div
            role="separator"
            aria-orientation="horizontal"
            aria-label="Resize timeline height"
            data-dragging={draggingSplitter === 'timeline'}
            onPointerDown={(e) => startSplitterDrag('timeline', e)}
            className="cut-splitter-h"
          />

          {/* Docked Timeline (Always reachable across Edit, Motion, Code, Color, Audio) */}
          <Timeline
            project={store.project}
            height={currentLayout.timelineHeight}
            canUndo={store.undoStack.length > 0}
            canRedo={store.redoStack.length > 0}
            activeTool={activeTool}
            trackDensity={currentLayout.trackDensity}
            onChangeTool={setActiveTool}
            onChangeDensity={(d) => updateCurrentLayout({ trackDensity: d })}
            onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
            onEditCompCode={(templateId, clipId) => handleOpenCompInCode(templateId, clipId)}
          />
        </div>

        {/* Optional Right Docked Tool Drawer (Agent MCP / Spec) */}
        {activeDrawer !== 'none' && (
          <>
            <div
              role="separator"
              aria-orientation="vertical"
              aria-label="Resize tool drawer"
              data-dragging={draggingSplitter === 'drawer'}
              onPointerDown={(e) => startSplitterDrag('drawer', e)}
              className="cut-splitter-v"
            />
            {activeDrawer === 'agent' && (
              <AgentConsole
                project={store.project}
                auditLog={store.auditLog}
                width={drawerWidth}
                onClose={() => setActiveDrawer('none')}
                onDispatchAgent={(cmd, dryRun) => dispatchCommand(cmd, 'agent', dryRun)}
                onDispatchBatch={dispatchBatch}
              />
            )}
            {activeDrawer === 'spec' && (
              <SpecView width={drawerWidth} onClose={() => setActiveDrawer('none')} />
            )}
          </>
        )}
      </div>

      <CommandPalette
        open={paletteOpen}
        project={store.project}
        keymapPreset={keymapPreset}
        onClose={() => setPaletteOpen(false)}
        onDispatch={(cmd) => dispatchCommand(cmd, 'human')}
        onTogglePlay={handleTogglePlay}
        onToggleScopes={() => updateCurrentLayout({ showScopes: !currentLayout.showScopes })}
        onOpenExport={() => setExportOpen(true)}
        onSelectWorkspace={setActiveWorkspace}
        onToggleDrawer={handleToggleDrawer}
      />

      <ExportModal
        open={exportOpen}
        project={store.project}
        onClose={() => setExportOpen(false)}
      />
    </div>
  );
}
