import React from 'react';

export const SpecView: React.FC = () => {
  return (
    <main className="flex-1 min-h-0 overflow-y-auto px-2 py-1">
      <article className="max-w-5xl mx-auto space-y-2 pb-8">
        {/* Title Panel */}
        <header className="p-5 bg-[var(--panel)] rounded-[var(--r-lg)] flex items-end justify-between gap-4">
          <div>
            <h1 className="text-xl font-bold tracking-tight text-[var(--text)]">
              CUT Architecture Specification
            </h1>
            <p className="mt-1 text-xs text-[var(--text-dim)]">
              Single static binary (&lt;50 MB, &lt;1 s cold start, &lt;200 MB idle RAM) · Rust Cargo workspace · Unified Human GUI + AI Agent Command Layer
            </p>
          </div>
          <span className="px-2.5 py-1 rounded-[var(--r-sm)] bg-[var(--raised)] text-[11px] font-mono text-[var(--text-dim)] shrink-0">
            ARCHITECTURE.md · AGENTS.md
          </span>
        </header>

        {/* 1. UI Selection Justification (2 lines) */}
        <section className="p-5 bg-[var(--panel)] rounded-[var(--r-lg)] space-y-2.5">
          <h2 className="text-sm font-semibold text-[var(--text)]">
            01. UI Toolkit Selection: egui over Slint
          </h2>
          <div className="p-3.5 bg-[var(--raised)] rounded-[var(--r-md)] text-xs text-[var(--text-dim)] leading-relaxed">
            <code className="text-[var(--text)]">egui</code> is chosen over{' '}
            <code className="text-[var(--text)]">Slint</code> because its immediate-mode rendering shares the compositor&apos;s{' '}
            <code className="text-[var(--text)]">wgpu</code> device directly for zero-copy preview texture blitting and 60 fps custom-drawn virtualized timelines with &lt;4 MB binary overhead. Unlike Slint&apos;s retained DSL bridge,{' '}
            <code className="text-[var(--text)]">egui</code> drives deterministic frame-synchronized scrubbing, bezier curve editors, and live agent co-editing state updates with zero cross-language allocation overhead.
          </div>
        </section>

        {/* 2. Crate Dependency Graph */}
        <section className="p-5 bg-[var(--panel)] rounded-[var(--r-lg)] space-y-3">
          <h2 className="text-sm font-semibold text-[var(--text)]">
            02. Cargo Workspace Crate Dependency Graph
          </h2>
          <div className="p-5 bg-[var(--bg)] border border-[var(--line)] rounded-[var(--r-md)] overflow-x-auto">
            <svg viewBox="0 0 880 356" className="w-full h-auto max-w-4xl mx-auto">
              {/* Connectors */}
              <g stroke="var(--line)" strokeWidth="1.4" fill="none">
                {/* app -> ui, agent, ai */}
                <path d="M440 44 L440 68 M170 68 L710 68 M170 68 L170 88 M440 68 L440 88 M710 68 L710 88" />
                {/* ui, agent, ai -> render, comp */}
                <path d="M170 128 L170 148 L300 148 L300 168" />
                <path d="M440 128 L440 148 M300 148 L580 148 L580 168" />
                <path d="M710 128 L710 148 L580 148" />
                {/* render, comp -> media, fx, gfx, audio */}
                <path d="M300 208 L300 222 M145 222 L735 222 M145 222 L145 238 M340 222 L340 238 M540 222 L540 238 M735 222 L735 238" />
                <path d="M580 208 L580 222" />
                {/* media, fx, gfx, audio -> core */}
                <path d="M145 278 L145 294 L735 294 L735 278 M340 278 L340 294 M540 278 L540 294 M440 294 L440 308" />
              </g>
              {/* Nodes */}
              {[
                { x: 365, y: 10, w: 150, h: 34, label: 'cut-app', sub: 'GUI · CLI · Daemon', primary: true },
                { x: 95, y: 88, w: 150, h: 40, label: 'cut-ui', sub: 'egui · timeline' },
                { x: 365, y: 88, w: 150, h: 40, label: 'cut-agent', sub: 'MCP · JSON-RPC' },
                { x: 635, y: 88, w: 150, h: 40, label: 'cut-ai', sub: 'whisper · ONNX' },
                { x: 225, y: 168, w: 150, h: 40, label: 'cut-render', sub: 'wgpu · FP16 graph' },
                { x: 505, y: 168, w: 150, h: 40, label: 'cut-comp', sub: 'Rhai · QuickJS' },
                { x: 70, y: 238, w: 150, h: 40, label: 'cut-media', sub: 'ffmpeg · HW decode' },
                { x: 265, y: 238, w: 150, h: 40, label: 'cut-fx', sub: 'WGSL shaders' },
                { x: 465, y: 238, w: 150, h: 40, label: 'cut-gfx', sub: 'vello · cosmic-text' },
                { x: 660, y: 238, w: 150, h: 40, label: 'cut-audio', sub: 'cpal · symphonia' },
                { x: 345, y: 308, w: 190, h: 40, label: 'cut-core', sub: 'model · cmds · OTIO', primary: true },
              ].map((n) => (
                <g key={n.label}>
                  <rect
                    x={n.x}
                    y={n.y}
                    width={n.w}
                    height={n.h}
                    rx="8"
                    fill={n.primary ? 'var(--raised-2)' : 'var(--raised)'}
                    stroke={n.primary ? 'var(--text-dim)' : 'var(--line)'}
                    strokeWidth="1.2"
                  />
                  <text
                    x={n.x + n.w / 2}
                    y={n.y + 16}
                    textAnchor="middle"
                    fill="var(--text)"
                    fontSize="11"
                    fontFamily="JetBrains Mono, monospace"
                    fontWeight="600"
                  >
                    {n.label}
                  </text>
                  <text
                    x={n.x + n.w / 2}
                    y={n.y + 30}
                    textAnchor="middle"
                    fill="var(--text-dim)"
                    fontSize="9"
                    fontFamily="JetBrains Mono, monospace"
                  >
                    {n.sub}
                  </text>
                </g>
              ))}
            </svg>
          </div>
        </section>

        {/* 3. Data Model & Render Graph */}
        <section className="grid grid-cols-1 md:grid-cols-2 gap-2">
          <div className="p-5 bg-[var(--panel)] rounded-[var(--r-lg)] space-y-2.5">
            <h2 className="text-sm font-semibold text-[var(--text)]">
              03. Core Data Model (cut-core)
            </h2>
            <ul className="space-y-1.5 text-xs text-[var(--text-dim)] font-mono leading-relaxed list-none p-0 m-0">
              <li>Project: schema_version, config(fps, w, h), assets[], tracks[], clips[], markers[]</li>
              <li>Clip: start_frame, duration, source_in, speed, transform, effects, keyframes, transitions</li>
              <li>CommandBus: apply(state, cmd, dry_run) -&gt; Result&lt;Event, StructuredError{`{code, fix_hint}`}&gt;</li>
              <li>BatchTransaction: structural-sharing clone, atomic commit or full rollback on error</li>
              <li>Serialization: git-diffable JSON/TOML + OpenTimelineIO (.otio) interchange</li>
            </ul>
          </div>

          <div className="p-5 bg-[var(--panel)] rounded-[var(--r-lg)] space-y-2.5">
            <h2 className="text-sm font-semibold text-[var(--text)]">
              04. Linear-Light Render Graph (cut-render)
            </h2>
            <ol className="space-y-1.5 text-xs text-[var(--text-dim)] font-mono leading-relaxed list-decimal list-inside p-0 m-0">
              <li>HW Decode (NVENC / VideoToolbox / VAAPI / AMF) into bounded GPU texture pool</li>
              <li>Input Color Transform: Rec.709 / sRGB / Log -&gt; Linear Rgba16Float</li>
              <li>Programmatic Comp Pass: cut-comp (frame, props, config) -&gt; vello + cosmic-text</li>
              <li>Effect &amp; Transition DAG: hot-reloadable WGSL passes (3D LUT, blur, chroma, transitions)</li>
              <li>Tone-map Rec.709 -&gt; zero-copy egui viewport blit or HW video muxer</li>
            </ol>
          </div>
        </section>

        {/* 4. Milestone Delivery Matrix */}
        <section className="p-5 bg-[var(--panel)] rounded-[var(--r-lg)] space-y-3">
          <h2 className="text-sm font-semibold text-[var(--text)]">
            05. Milestone Delivery &amp; Parity Matrix
          </h2>
          <div className="border border-[var(--line)] rounded-[var(--r-md)] bg-[var(--bg)] overflow-hidden">
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-[var(--line)] bg-[var(--raised)] text-[var(--text-dim)] font-mono">
                  <th className="py-2.5 px-3 font-medium">Milestone</th>
                  <th className="py-2.5 px-3 font-medium">Scope</th>
                  <th className="py-2.5 px-3 font-medium">Live Studio Coverage</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--line)]/60 text-[var(--text-dim)]">
                <tr>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">M1 · Architecture</td>
                  <td className="py-2.5 px-3">Crate graph, data model, render graph, egui vs Slint</td>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">ARCHITECTURE.md + rust/ workspace</td>
                </tr>
                <tr>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">M2 · Core + Agent</td>
                  <td className="py-2.5 px-3">Timeline model, atomic commands, batch rollback, MCP/RPC</td>
                  <td className="py-2.5 px-3 font-mono text-[var(--text-dim)]">/api/rpc + Agent Console + unit tests</td>
                </tr>
                <tr>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">M3 · Compositor</td>
                  <td className="py-2.5 px-3">Multi-track blend, FX, transitions, keyframe curves</td>
                  <td className="py-2.5 px-3 font-mono text-[var(--text-dim)]">Canvas compositor + Graph Editor</td>
                </tr>
                <tr>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">M4 · Audio Engine</td>
                  <td className="py-2.5 px-3">Mixer, EQ, ducking, waveforms, beat detection, LUFS</td>
                  <td className="py-2.5 px-3 font-mono text-[var(--text-dim)]">Web Audio synth + stereo LUFS meter</td>
                </tr>
                <tr>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">M5 · Compositions</td>
                  <td className="py-2.5 px-3">Sequence, Series, Loop, Freeze, interpolate, spring, JSON props</td>
                  <td className="py-2.5 px-3 font-mono text-[var(--text-dim)]">Code Studio + live sandbox + batch</td>
                </tr>
                <tr>
                  <td className="py-2.5 px-3 font-mono text-[var(--text)]">M6 · GUI &amp; Export</td>
                  <td className="py-2.5 px-3">Layered dark NLE, Ctrl+K palette, Premiere/CapCut keys, FFmpeg</td>
                  <td className="py-2.5 px-3 font-mono text-[var(--text-dim)]">Full NLE + WebM/FFmpeg MP4/OTIO</td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      </article>
    </main>
  );
};
