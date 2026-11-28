import React from 'react';
import { IconClose, IconSpec } from './Icons';

interface SpecViewProps {
  width?: number;
  onClose?: () => void;
}

const CRATE_LAYERS = [
  { layer: 'App & Surface', crates: 'cut-app · cut-ui · cut-player · cut-server · cut-wasm' },
  { layer: 'Agent & SDK', crates: 'cut-agent · cut-sdk · cut-bindings (Node N-API / PyO3)' },
  { layer: 'AI & Comp', crates: 'cut-ai (whisper / ONNX) · cut-comp (Rhai / QuickJS / HTML)' },
  { layer: 'GPU Engine', crates: 'cut-render (wgpu FP16) · cut-fx (WGSL) · cut-gfx (vello)' },
  { layer: 'Media & Core', crates: 'cut-media (FFmpeg HW) · cut-audio (cpal) · cut-core (OTIO)' },
];

const MILESTONES = [
  { id: 'M1–M2', scope: 'Core timeline model, atomic CommandBus, batch rollback, MCP/RPC' },
  { id: 'M3–M4', scope: 'wgpu FP16 render graph, WGSL shaders, 3D LUTs, audio mixer & LUFS' },
  { id: 'M5', scope: 'Programmatic Remotion-style compositions, springs, HTML/SVG layers' },
  { id: 'M6–M7', scope: 'Native egui NLE, scopes, proxy cache, AI captions/silences/beat grid' },
  { id: 'M8–M10', scope: 'SDK, Node/Python bindings, WebGPU WASM player, headless server, CI goldens' },
];

export const SpecView: React.FC<SpecViewProps> = ({ width = 420, onClose }) => {
  return (
    <aside
      style={{ width }}
      aria-label="Architecture Specification"
      className="shrink-0 bg-[var(--surface-panel)] border-l border-[var(--border)] flex flex-col min-h-0 overflow-hidden"
    >
      <div className="h-9 px-3 bg-[var(--surface-elevated)] border-b border-[var(--border)] flex items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-1.5 min-w-0">
          <IconSpec size={13} className="text-[var(--accent)] shrink-0" />
          <span className="text-[12px] font-semibold text-[var(--text-primary)] truncate">
            Architecture
          </span>
          <span className="text-[10px] font-mono text-[var(--text-tertiary)] shrink-0">
            16 crates
          </span>
        </div>
        {onClose && (
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Architecture Spec panel"
            className="w-6 h-6 rounded-[var(--r-sm)] text-[var(--text-secondary)] hover:bg-[var(--surface-control)] hover:text-[var(--text-primary)] flex items-center justify-center cut-transition"
          >
            <IconClose size={13} />
          </button>
        )}
      </div>

      <div className="flex-1 overflow-y-auto p-3 space-y-3">
        <section className="p-3 rounded-[var(--r-md)] bg-[var(--surface-elevated)] border border-[var(--border)] space-y-1">
          <h2 className="text-[12px] font-semibold text-[var(--text-primary)]">
            CUT Rust Engine + Unified Agent Layer
          </h2>
          <p className="text-[11px] text-[var(--text-secondary)] leading-relaxed">
            Single static binary (&lt;50 MB, &lt;1 s cold start, 16 Cargo crates,{' '}
            <code className="font-mono text-[var(--text-primary)]">forbid(unsafe_code)</code>).
            100% parity between GUI interactions and MCP / JSON-RPC agent calls.
          </p>
        </section>

        <section className="space-y-1.5">
          <h3 className="text-[10px] font-mono uppercase tracking-wider text-[var(--text-tertiary)]">
            Workspace Crate Stack (16 Crates)
          </h3>
          <div className="border border-[var(--border)] rounded-[var(--r-sm)] bg-[var(--surface-bg)] divide-y divide-[var(--border)]">
            {CRATE_LAYERS.map((row) => (
              <div key={row.layer} className="px-2.5 py-2 space-y-0.5">
                <div className="text-[10px] font-semibold text-[var(--text-secondary)]">
                  {row.layer}
                </div>
                <div className="text-[10px] font-mono text-[var(--text-primary)] leading-snug">
                  {row.crates}
                </div>
              </div>
            ))}
          </div>
        </section>

        <section className="space-y-1.5">
          <h3 className="text-[10px] font-mono uppercase tracking-wider text-[var(--text-tertiary)]">
            Linear-Light Render Graph
          </h3>
          <ol className="p-2.5 rounded-[var(--r-sm)] bg-[var(--surface-bg)] border border-[var(--border)] space-y-1 text-[10px] font-mono text-[var(--text-secondary)] list-decimal list-inside m-0 leading-relaxed">
            <li>HW Decode (NVENC / VideoToolbox / VAAPI) into GPU texture pool</li>
            <li>Color Transform: Rec.709 / sRGB / Log → Linear Rgba16Float</li>
            <li>Programmatic Comp Pass: cut-comp → vello + cosmic-text</li>
            <li>Hot-reloadable WGSL Effect &amp; Transition DAG + 3D LUTs</li>
            <li>Tone-map Rec.709 → zero-copy egui viewport blit or HW muxer</li>
          </ol>
        </section>

        <section className="space-y-1.5">
          <h3 className="text-[10px] font-mono uppercase tracking-wider text-[var(--text-tertiary)]">
            Milestone Verification (M1–M10)
          </h3>
          <div className="border border-[var(--border)] rounded-[var(--r-sm)] bg-[var(--surface-bg)] divide-y divide-[var(--border)]">
            {MILESTONES.map((m) => (
              <div key={m.id} className="px-2.5 py-2 flex items-start gap-2.5 text-[11px]">
                <span className="font-mono text-[10px] text-[var(--success)] w-12 shrink-0 pt-0.5">
                  {m.id}
                </span>
                <span className="text-[var(--text-secondary)] leading-snug">{m.scope}</span>
              </div>
            ))}
          </div>
        </section>
      </div>
    </aside>
  );
};
