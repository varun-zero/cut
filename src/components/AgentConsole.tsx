import React, { useState } from 'react';
import {
  MCP_TOOL_MANIFEST,
  queryAudioLevels,
  querySceneCuts,
  querySearchTranscript,
  queryTimeline,
} from '../core/commands';
import type {
  AuditLogEntry,
  Command,
  CommandResult,
  ProjectState,
} from '../core/types';
import { IconAgent, IconClose, IconPlay, IconReset, IconUndo } from './Icons';

interface AgentConsoleProps {
  project: ProjectState;
  auditLog: AuditLogEntry[];
  width?: number;
  onClose?: () => void;
  onDispatchAgent: (cmd: Command, dryRun?: boolean) => CommandResult;
  onDispatchBatch: (commands: Command[], dryRun?: boolean) => CommandResult;
}

const DEFAULT_BATCH_JSON = JSON.stringify(
  [
    { type: 'add_marker', frame: 90, label: 'Agent Cue', kind: 'note' },
    {
      type: 'apply_effect',
      clipId: 'clip_v1_tokyo',
      patch: { contrast: 1.18, saturation: 0.92 },
    },
  ],
  null,
  2
);

const ROLLBACK_DEMO_JSON = JSON.stringify(
  [
    { type: 'add_marker', frame: 120, label: 'Should Roll Back', kind: 'note' },
    { type: 'split_clip', clipId: 'clip_does_not_exist', frame: 45 },
  ],
  null,
  2
);

type DrawerTab = 'macros' | 'batch' | 'output' | 'audit' | 'mcp';

export const AgentConsole: React.FC<AgentConsoleProps> = ({
  project,
  auditLog,
  width = 380,
  onClose,
  onDispatchAgent,
  onDispatchBatch,
}) => {
  const [tab, setTab] = useState<DrawerTab>('macros');
  const [batchJson, setBatchJson] = useState(DEFAULT_BATCH_JSON);
  const [dryRun, setDryRun] = useState(false);
  const [rpcOutput, setRpcOutput] = useState<string>(() =>
    JSON.stringify(
      {
        protocol: 'mcp-cut-v1',
        endpoint: '/api/rpc',
        ready: true,
        toolsRegistered: MCP_TOOL_MANIFEST.length,
      },
      null,
      2
    )
  );

  const runSemantic = (cmd: Command) => {
    const res = onDispatchAgent(cmd, dryRun);
    setRpcOutput(
      JSON.stringify(
        {
          jsonrpc: '2.0',
          method: 'tools/call',
          params: { name: cmd.type, dry_run: dryRun },
          result: {
            ok: res.ok,
            dryRun: res.dryRun,
            summary: res.summary,
            data: res.data,
            error: res.error,
          },
        },
        null,
        2
      )
    );
  };

  const runQuery = (name: string) => {
    let payload: unknown;
    switch (name) {
      case 'get_timeline':
        payload = queryTimeline(project);
        break;
      case 'list_assets':
        payload = project.assets;
        break;
      case 'search_transcript':
        payload = querySearchTranscript(project, 'GPU');
        break;
      case 'get_scene_cuts':
        payload = { cuts: querySceneCuts(project) };
        break;
      case 'get_audio_levels':
        payload = queryAudioLevels(project, project.playheadFrame);
        break;
    }
    setTab('output');
    setRpcOutput(
      JSON.stringify({ jsonrpc: '2.0', method: `query/${name}`, result: payload }, null, 2)
    );
  };

  const handleExecuteBatch = () => {
    try {
      const parsed = JSON.parse(batchJson);
      if (!Array.isArray(parsed)) {
        setTab('output');
        setRpcOutput(
          JSON.stringify(
            {
              ok: false,
              error: {
                code: 'INVALID_BATCH_PAYLOAD',
                message: 'Batch input must be a JSON array of Command objects.',
                fixHint: 'Wrap commands in [ { "type": "..." } ].',
              },
            },
            null,
            2
          )
        );
        return;
      }
      const res = onDispatchBatch(parsed as Command[], dryRun);
      setTab('output');
      setRpcOutput(
        JSON.stringify(
          {
            jsonrpc: '2.0',
            method: 'command/batch',
            dryRun,
            result: {
              ok: res.ok,
              summary: res.summary,
              data: res.data,
              error: res.error,
            },
          },
          null,
          2
        )
      );
    } catch (e) {
      setTab('output');
      setRpcOutput(
        JSON.stringify(
          {
            ok: false,
            error: {
              code: 'JSON_PARSE_ERROR',
              message: e instanceof Error ? e.message : 'Invalid JSON',
              fixHint: 'Check commas and double quotes in the JSON payload.',
            },
          },
          null,
          2
        )
      );
    }
  };

  const videoClips = project.clips.filter((c) => c.kind === 'video');

  return (
    <aside
      style={{ width }}
      aria-label="Agent MCP Console"
      className="shrink-0 bg-[var(--surface-panel)] border-l border-[var(--border)] flex flex-col min-h-0 overflow-hidden"
    >
      {/* Header */}
      <div className="h-9 px-3 bg-[var(--surface-elevated)] border-b border-[var(--border)] flex items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-1.5 min-w-0">
          <IconAgent size={13} className="text-[var(--accent)] shrink-0" />
          <span className="text-[12px] font-semibold text-[var(--text-primary)] truncate">
            Agent
          </span>
          <span className="text-[10px] font-mono text-[var(--text-tertiary)] shrink-0">
            /api/rpc
          </span>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <label className="flex items-center gap-1 text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer">
            <input
              type="checkbox"
              checked={dryRun}
              onChange={(e) => setDryRun(e.target.checked)}
              className="rounded-[var(--r-sm)]"
            />
            <span>Dry run</span>
          </label>
          <button
            type="button"
            onClick={() => runSemantic({ type: 'undo' })}
            title="Undo last agent command"
            className="w-6 h-6 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center justify-center cut-transition"
          >
            <IconUndo size={12} />
          </button>
          {onClose && (
            <button
              type="button"
              onClick={onClose}
              aria-label="Close Agent panel"
              className="w-6 h-6 rounded-[var(--r-sm)] text-[var(--text-secondary)] hover:bg-[var(--surface-control)] hover:text-[var(--text-primary)] flex items-center justify-center cut-transition"
            >
              <IconClose size={13} />
            </button>
          )}
        </div>
      </div>

      {/* Tabs */}
      <div className="h-8 px-2.5 border-b border-[var(--border)] flex items-center gap-3.5 shrink-0">
        {(
          [
            { id: 'macros', label: 'Macros' },
            { id: 'batch', label: 'Batch' },
            { id: 'output', label: 'Result' },
            { id: 'audit', label: `Audit (${auditLog.length})` },
            { id: 'mcp', label: `MCP (${MCP_TOOL_MANIFEST.length})` },
          ] as const
        ).map((t) => {
          const active = tab === t.id;
          return (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={`relative h-full text-[11px] font-medium whitespace-nowrap flex items-center cut-transition ${
                active
                  ? 'text-[var(--text-primary)]'
                  : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              <span>{t.label}</span>
              {active && (
                <span
                  aria-hidden="true"
                  className="absolute bottom-0 inset-x-0 h-[2px] bg-[var(--accent)]"
                />
              )}
            </button>
          );
        })}
      </div>

      {/* Body */}
      <div className="flex-1 min-h-0 overflow-y-auto p-3 flex flex-col gap-3">
        {tab === 'macros' && (
          <>
            <div className="space-y-1.5">
              <div className="text-[10px] font-mono uppercase tracking-wider text-[var(--text-tertiary)]">
                Semantic Macros (Live Co-Editing)
              </div>
              <div className="grid grid-cols-1 gap-1">
                <button
                  type="button"
                  onClick={() => runSemantic({ type: 'reframe_9_16' })}
                  className={`h-7 px-2.5 rounded-[var(--r-sm)] border text-left text-[11px] cut-transition flex items-center justify-between ${
                    project.config.aspectLabel === '9:16'
                      ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)] font-medium'
                      : 'bg-[var(--surface-control)] border-transparent hover:bg-[var(--surface-control-hover)] text-[var(--text-primary)]'
                  }`}
                >
                  <span>Reframe 9:16</span>
                  <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                    1080×1920
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => runSemantic({ type: 'reframe_16_9' })}
                  className={`h-7 px-2.5 rounded-[var(--r-sm)] border text-left text-[11px] cut-transition flex items-center justify-between ${
                    project.config.aspectLabel === '16:9'
                      ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--text-primary)] font-medium'
                      : 'bg-[var(--surface-control)] border-transparent hover:bg-[var(--surface-control-hover)] text-[var(--text-primary)]'
                  }`}
                >
                  <span>Reframe 16:9</span>
                  <span className="text-[10px] font-mono tabular-nums text-[var(--text-tertiary)]">
                    1920×1080
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => runSemantic({ type: 'cut_to_beat', bpm: 120 })}
                  className="h-7 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-left text-[11px] text-[var(--text-primary)] flex items-center justify-between cut-transition"
                >
                  <span>Cut to beat</span>
                  <span className="text-[10px] font-mono text-[var(--text-tertiary)]">120 BPM</span>
                </button>
                <button
                  type="button"
                  onClick={() => runSemantic({ type: 'remove_silences', threshold: 0.14 })}
                  className="h-7 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-left text-[11px] text-[var(--text-primary)] flex items-center justify-between cut-transition"
                >
                  <span>Remove silences</span>
                  <span className="text-[10px] font-mono text-[var(--text-tertiary)]">Ripple</span>
                </button>
                <button
                  type="button"
                  onClick={() => runSemantic({ type: 'add_captions' })}
                  className="h-7 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-left text-[11px] text-[var(--text-primary)] flex items-center justify-between cut-transition"
                >
                  <span>Add captions</span>
                  <span className="text-[10px] font-mono text-[var(--text-tertiary)]">Karaoke</span>
                </button>
                <button
                  type="button"
                  onClick={() => runSemantic({ type: 'normalize_audio', targetLufs: -14 })}
                  className="h-7 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-left text-[11px] text-[var(--text-primary)] flex items-center justify-between cut-transition"
                >
                  <span>Normalize audio</span>
                  <span className="text-[10px] font-mono text-[var(--text-tertiary)]">-14 LUFS</span>
                </button>
                <button
                  type="button"
                  disabled={videoClips.length < 2}
                  onClick={() =>
                    videoClips.length >= 2 &&
                    runSemantic({
                      type: 'color_match',
                      sourceClipId: videoClips[0].id,
                      targetClipId: videoClips[1].id,
                    })
                  }
                  className="h-7 px-2.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-left text-[11px] text-[var(--text-primary)] flex items-center justify-between disabled:opacity-40 cut-transition"
                >
                  <span>Color match A → B</span>
                  <span className="text-[10px] font-mono text-[var(--text-tertiary)]">Grade</span>
                </button>
              </div>
            </div>

            <div className="pt-2.5 border-t border-[var(--border)] space-y-1.5">
              <div className="text-[10px] font-mono uppercase tracking-wider text-[var(--text-tertiary)]">
                Read-Only Queries
              </div>
              <div className="grid grid-cols-2 gap-1">
                {[
                  'get_timeline',
                  'list_assets',
                  'search_transcript',
                  'get_scene_cuts',
                  'get_audio_levels',
                ].map((q) => (
                  <button
                    key={q}
                    type="button"
                    onClick={() => runQuery(q)}
                    className="h-7 px-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] hover:bg-[var(--surface-control)] border border-[var(--border)] text-left text-[10px] font-mono text-[var(--text-secondary)] hover:text-[var(--text-primary)] truncate cut-transition"
                  >
                    {q}()
                  </button>
                ))}
              </div>
            </div>

            <div className="pt-2.5 border-t border-[var(--border)] flex-1 min-h-0 flex flex-col gap-1">
              <div className="text-[10px] font-mono uppercase tracking-wider text-[var(--text-tertiary)]">
                Last RPC Response
              </div>
              <pre
                data-testid="agent-rpc-output"
                className="flex-1 p-2.5 rounded-[var(--r-sm)] bg-[var(--surface-bg)] border border-[var(--border)] text-[10px] font-mono text-[var(--text-secondary)] whitespace-pre-wrap break-words leading-relaxed m-0 overflow-auto max-h-44"
              >
                {rpcOutput}
              </pre>
            </div>
          </>
        )}

        {tab === 'batch' && (
          <div className="flex-1 min-h-0 flex flex-col gap-2">
            <div className="flex items-center justify-between gap-1.5 flex-wrap">
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => setBatchJson(DEFAULT_BATCH_JSON)}
                  className="h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cut-transition"
                >
                  Valid batch
                </button>
                <button
                  type="button"
                  onClick={() => setBatchJson(ROLLBACK_DEMO_JSON)}
                  className="h-6 px-2 rounded-[var(--r-sm)] bg-[var(--surface-control)] hover:bg-[var(--surface-control-hover)] text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] flex items-center gap-1 cut-transition"
                >
                  <IconReset size={11} />
                  <span>Rollback test</span>
                </button>
              </div>
              <button
                type="button"
                onClick={handleExecuteBatch}
                className="h-6 px-2.5 rounded-[var(--r-sm)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-[11px] font-semibold flex items-center gap-1 cut-transition"
              >
                <IconPlay size={11} />
                <span>{dryRun ? 'Validate' : 'Execute'}</span>
              </button>
            </div>

            <textarea
              value={batchJson}
              onChange={(e) => setBatchJson(e.target.value)}
              aria-label="JSON-RPC Batch Transaction Payload"
              spellCheck={false}
              className="flex-1 p-2.5 bg-[var(--surface-bg)] border border-[var(--border)] rounded-[var(--r-sm)] text-[11px] font-mono text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent)] resize-none leading-relaxed"
            />
            <div className="text-[10px] font-mono text-[var(--text-tertiary)] flex items-center justify-between">
              <span>POST /api/rpc</span>
              <span>Atomic rollback on failure</span>
            </div>
          </div>
        )}

        {tab === 'output' && (
          <pre
            data-testid="agent-rpc-output"
            className="flex-1 p-3 rounded-[var(--r-sm)] bg-[var(--surface-bg)] border border-[var(--border)] text-[11px] font-mono text-[var(--text-primary)] whitespace-pre-wrap break-words leading-relaxed m-0 overflow-auto"
          >
            {rpcOutput}
          </pre>
        )}

        {tab === 'audit' && (
          <div className="space-y-1.5">
            {auditLog.map((entry) => (
              <div
                key={entry.id}
                className="p-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--border)] text-[11px] space-y-1"
              >
                <div className="flex items-center justify-between font-mono text-[10px]">
                  <span className="text-[var(--text-tertiary)] truncate">
                    {entry.timestamp} · {entry.actor} · {entry.commandType}
                  </span>
                  <span
                    className={`px-1 py-0.5 rounded-[var(--r-sm)] font-medium ${
                      entry.ok
                        ? 'text-[var(--success)] bg-[var(--success)]/12'
                        : 'text-[var(--danger)] bg-[var(--danger)]/12'
                    }`}
                  >
                    {entry.ok ? 'OK' : entry.errorCode ?? 'ERR'}
                  </span>
                </div>
                <div className="text-[var(--text-primary)] text-[11px]">{entry.summary}</div>
              </div>
            ))}
          </div>
        )}

        {tab === 'mcp' && (
          <div className="space-y-1.5">
            {MCP_TOOL_MANIFEST.map((tool) => (
              <div
                key={tool.name}
                className="p-2 rounded-[var(--r-sm)] bg-[var(--surface-elevated)] border border-[var(--border)] flex flex-col gap-0.5"
              >
                <div className="flex items-center justify-between font-mono text-[11px]">
                  <span className="text-[var(--text-primary)] font-medium">{tool.name}</span>
                  <span className="px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--surface-control)] text-[9px] text-[var(--text-tertiary)]">
                    {tool.category}
                  </span>
                </div>
                <div className="text-[11px] text-[var(--text-secondary)]">{tool.description}</div>
              </div>
            ))}
          </div>
        )}
      </div>
    </aside>
  );
};
