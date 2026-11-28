import React, { useState } from 'react';
import { Play, RotateCcw, Undo2 } from 'lucide-react';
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

interface AgentConsoleProps {
  project: ProjectState;
  auditLog: AuditLogEntry[];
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

export const AgentConsole: React.FC<AgentConsoleProps> = ({
  project,
  auditLog,
  onDispatchAgent,
  onDispatchBatch,
}) => {
  const [rightTab, setRightTab] = useState<'output' | 'log' | 'mcp'>('output');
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
    setRightTab('output');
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
    setRightTab('output');
    setRpcOutput(
      JSON.stringify({ jsonrpc: '2.0', method: `query/${name}`, result: payload }, null, 2)
    );
  };

  const handleExecuteBatch = () => {
    try {
      const parsed = JSON.parse(batchJson);
      if (!Array.isArray(parsed)) {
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
      setRightTab('output');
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
      setRightTab('output');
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
    <main className="flex-1 min-h-0 flex gap-2 overflow-hidden">
      {/* Left: Semantic Helpers & Read Queries */}
      <aside className="w-72 shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col overflow-hidden">
        <div className="h-10 px-3.5 flex items-center justify-between shrink-0">
          <h2 className="text-xs font-semibold text-[var(--text)]">Semantic helpers</h2>
          <label className="flex items-center gap-1.5 text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] cursor-pointer transition-colors duration-[120ms]">
            <input
              type="checkbox"
              checked={dryRun}
              onChange={(e) => setDryRun(e.target.checked)}
              className="rounded-[var(--r-sm)]"
            />
            <span>Dry run</span>
          </label>
        </div>

        <div className="flex-1 overflow-y-auto px-3.5 pb-3.5 space-y-5">
          <div className="grid grid-cols-1 gap-1.5">
            <button
              type="button"
              onClick={() => runSemantic({ type: 'reframe_9_16' })}
              className={`h-8 px-3 rounded-[var(--r-md)] text-left text-xs transition-colors duration-[120ms] flex items-center justify-between ${
                project.config.aspectLabel === '9:16'
                  ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)] font-medium'
                  : 'bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[var(--text)]'
              }`}
            >
              <span>Reframe 9:16</span>
              <span className="text-[10px] font-mono tabular-nums text-[var(--text-dim)]">
                1080×1920
              </span>
            </button>
            <button
              type="button"
              onClick={() => runSemantic({ type: 'reframe_16_9' })}
              className={`h-8 px-3 rounded-[var(--r-md)] text-left text-xs transition-colors duration-[120ms] flex items-center justify-between ${
                project.config.aspectLabel === '16:9'
                  ? 'bg-[var(--raised-2)] text-[var(--text)] border-b border-[var(--accent)] font-medium'
                  : 'bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[var(--text)]'
              }`}
            >
              <span>Reframe 16:9</span>
              <span className="text-[10px] font-mono tabular-nums text-[var(--text-dim)]">
                1920×1080
              </span>
            </button>
            <button
              type="button"
              onClick={() => runSemantic({ type: 'cut_to_beat', bpm: 120 })}
              className="h-8 px-3 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-left text-xs text-[var(--text)] flex items-center justify-between transition-colors duration-[120ms]"
            >
              <span>Cut to beat</span>
              <span className="text-[10px] font-mono text-[var(--text-dim)]">120 BPM</span>
            </button>
            <button
              type="button"
              onClick={() => runSemantic({ type: 'remove_silences', threshold: 0.14 })}
              className="h-8 px-3 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-left text-xs text-[var(--text)] flex items-center justify-between transition-colors duration-[120ms]"
            >
              <span>Remove silences</span>
              <span className="text-[10px] font-mono text-[var(--text-dim)]">Ripple</span>
            </button>
            <button
              type="button"
              onClick={() => runSemantic({ type: 'add_captions' })}
              className="h-8 px-3 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-left text-xs text-[var(--text)] flex items-center justify-between transition-colors duration-[120ms]"
            >
              <span>Add captions</span>
              <span className="text-[10px] font-mono text-[var(--text-dim)]">Karaoke</span>
            </button>
            <button
              type="button"
              onClick={() => runSemantic({ type: 'normalize_audio', targetLufs: -14 })}
              className="h-8 px-3 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-left text-xs text-[var(--text)] flex items-center justify-between transition-colors duration-[120ms]"
            >
              <span>Normalize audio</span>
              <span className="text-[10px] font-mono text-[var(--text-dim)]">-14 LUFS</span>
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
              className="h-8 px-3 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-left text-xs text-[var(--text)] flex items-center justify-between disabled:opacity-40 transition-colors duration-[120ms]"
            >
              <span>Color match A → B</span>
              <span className="text-[10px] font-mono text-[var(--text-dim)]">Grade</span>
            </button>
          </div>

          <div className="pt-4 border-t border-[var(--line)] space-y-2">
            <h2 className="text-xs font-semibold text-[var(--text)]">Query tools</h2>
            <div className="grid grid-cols-1 gap-1.5">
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
                  className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-left text-[11px] font-mono text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
                >
                  {q}()
                </button>
              ))}
            </div>
          </div>
        </div>
      </aside>

      {/* Center: Atomic Batch Transaction Composer */}
      <section className="flex-1 min-w-0 flex flex-col bg-[var(--panel)] rounded-[var(--r-lg)] overflow-hidden">
        <div className="h-10 px-4 flex items-center justify-between gap-3 shrink-0">
          <span className="text-xs font-semibold text-[var(--text)]">
            Batch transaction · JSON-RPC
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setBatchJson(DEFAULT_BATCH_JSON)}
              className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
            >
              Valid batch
            </button>
            <button
              type="button"
              onClick={() => setBatchJson(ROLLBACK_DEMO_JSON)}
              className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] flex items-center gap-1 transition-colors duration-[120ms]"
            >
              <RotateCcw className="w-3 h-3" strokeWidth={1.75} />
              <span>Rollback test</span>
            </button>
            <button
              type="button"
              onClick={() => runSemantic({ type: 'undo' })}
              aria-label="Undo last agent edit"
              className="h-7 px-2.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-[11px] text-[var(--text-dim)] hover:text-[var(--text)] flex items-center gap-1 transition-colors duration-[120ms]"
            >
              <Undo2 className="w-3 h-3" strokeWidth={1.75} />
              <span>Undo</span>
            </button>
            <button
              type="button"
              onClick={handleExecuteBatch}
              className="h-7 px-3 rounded-[var(--r-md)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-xs font-semibold flex items-center gap-1.5 transition-colors duration-[120ms]"
            >
              <Play className="w-3 h-3" strokeWidth={1.75} />
              <span>{dryRun ? 'Validate batch' : 'Execute batch'}</span>
            </button>
          </div>
        </div>

        <div className="flex-1 min-h-0 px-3.5 pb-1 flex flex-col">
          <textarea
            value={batchJson}
            onChange={(e) => setBatchJson(e.target.value)}
            aria-label="JSON-RPC Batch Transaction Payload"
            spellCheck={false}
            className="flex-1 p-3.5 bg-[var(--bg)] border border-[var(--line)] rounded-[var(--r-md)] text-xs font-mono text-[var(--text)] focus:outline-none focus:ring-2 focus:ring-[var(--accent)] focus:border-transparent resize-none leading-relaxed"
          />
        </div>

        <div className="h-9 px-4 flex items-center justify-between text-[11px] font-mono text-[var(--text-dim)] shrink-0">
          <span>POST /api/rpc · GET /api/mcp/tools</span>
          <span>Live co-editing synced to GUI timeline</span>
        </div>
      </section>

      {/* Right: RPC Response / Audit Log / MCP Schema */}
      <aside className="w-[440px] shrink-0 bg-[var(--panel)] rounded-[var(--r-lg)] flex flex-col min-h-0 overflow-hidden">
        <div className="h-10 px-4 flex items-center gap-5 shrink-0">
          {(
            [
              { id: 'output', label: 'RPC Result' },
              { id: 'log', label: `Audit (${auditLog.length})` },
              { id: 'mcp', label: `MCP (${MCP_TOOL_MANIFEST.length})` },
            ] as const
          ).map((t) => {
            const active = rightTab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setRightTab(t.id)}
                className={`relative h-full text-xs font-medium whitespace-nowrap flex items-center transition-colors duration-[120ms] ${
                  active
                    ? 'text-[var(--text)]'
                    : 'text-[var(--text-dim)] hover:text-[var(--text)]'
                }`}
              >
                <span>{t.label}</span>
                {active && (
                  <span
                    aria-hidden="true"
                    className="absolute bottom-1 inset-x-0 h-0.5 rounded-[var(--r-full)] bg-[var(--accent)]"
                  />
                )}
              </button>
            );
          })}
        </div>

        <div className="flex-1 overflow-auto px-3.5 pb-3.5">
          {rightTab === 'output' && (
            <pre
              data-testid="agent-rpc-output"
              className="p-3.5 rounded-[var(--r-md)] bg-[var(--bg)] border border-[var(--line)] text-[11px] font-mono text-[var(--text)] whitespace-pre-wrap break-words leading-relaxed m-0 min-h-full"
            >
              {rpcOutput}
            </pre>
          )}

          {rightTab === 'log' && (
            <div className="space-y-1.5">
              {auditLog.map((entry) => (
                <div
                  key={entry.id}
                  className="p-2.5 rounded-[var(--r-md)] bg-[var(--raised)] text-[11px] space-y-1"
                >
                  <div className="flex items-center justify-between font-mono text-[10px]">
                    <span className="text-[var(--text-dim)]">
                      {entry.timestamp} · {entry.actor} · {entry.commandType}
                    </span>
                    <span
                      className={`px-1.5 py-0.5 rounded-[var(--r-sm)] font-medium ${
                        entry.ok
                          ? 'bg-[var(--raised-2)] text-[var(--text)]'
                          : 'bg-[var(--raised-2)] text-[var(--text-dim)]'
                      }`}
                    >
                      {entry.ok ? 'OK' : entry.errorCode ?? 'ERR'}
                    </span>
                  </div>
                  <div className="text-[var(--text)]">{entry.summary}</div>
                </div>
              ))}
            </div>
          )}

          {rightTab === 'mcp' && (
            <div className="space-y-1.5">
              {MCP_TOOL_MANIFEST.map((tool) => (
                <div
                  key={tool.name}
                  className="p-2.5 rounded-[var(--r-md)] bg-[var(--raised)] flex flex-col gap-1"
                >
                  <div className="flex items-center justify-between font-mono text-[11px]">
                    <span className="text-[var(--text)] font-medium">{tool.name}</span>
                    <span className="px-1.5 py-0.5 rounded-[var(--r-sm)] bg-[var(--raised-2)] text-[10px] text-[var(--text-dim)]">
                      {tool.category}
                    </span>
                  </div>
                  <div className="text-[11px] text-[var(--text-dim)]">{tool.description}</div>
                </div>
              ))}
            </div>
          )}
        </div>
      </aside>
    </main>
  );
};
