<div align="center">

# CUT

### The GPU-Native Video Engine for Creative Teams, Programmatic Pipelines & AI Agents

**One deterministic Rust engine uniting a pro multi-track NLE, a Remotion-compatible motion studio, and a 100%-parity MCP agent control plane.**

<p>
  <a href="https://github.com/varun-zero/cut/actions"><img src="https://img.shields.io/badge/CI-Linux%20%7C%20macOS%20%7C%20Windows-30A496?style=flat-square" alt="CI Status" /></a>
  <img src="https://img.shields.io/badge/Rust-16%20Crates%20%C2%B7%20forbid(unsafe__code)-1F1E1B?style=flat-square&logo=rust&logoColor=ECEAE4" alt="Rust Workspace" />
  <img src="https://img.shields.io/badge/Tests-552%20Passing%20%C2%B7%20127%20GPU%20Goldens-1F1E1B?style=flat-square" alt="Test Suite" />
  <img src="https://img.shields.io/badge/Protocol-MCP%20%2B%20JSON--RPC%202.0-1F1E1B?style=flat-square" alt="MCP Protocol" />
  <a href="./LICENSING.md"><img src="https://img.shields.io/badge/License-Apache--2.0%20%C2%B7%20LGPL%20Safe-1F1E1B?style=flat-square" alt="Apache 2.0 License" /></a>
</p>

<p>
  <a href="#product-tour">Product Tour</a> &nbsp;·&nbsp;
  <a href="#why-cut">Why CUT</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="#quickstart">Quickstart</a> &nbsp;·&nbsp;
  <a href="#benchmarks--verification">Benchmarks</a> &nbsp;·&nbsp;
  <a href="#commercial-readiness--licensing">Licensing</a>
</p>

<br />

<img src="docs/screenshots/cut-edit-workspace.png" alt="CUT Edit Workspace — Multi-track timeline, Program viewer, media bin, and transform inspector" width="100%" />

<sub><strong>CUT Studio · Edit Workspace</strong> — Layered dark-room surfaces, hover-scrub media bins, direct on-canvas transform handles, calibrated stereo dB metering, and frame-accurate multi-track editing.</sub>

</div>

---

## Executive Overview

Modern video production is fragmented across three disconnected stacks: desktop editors for human craft, JavaScript render pipelines for templated motion graphics, and brittle glue scripts for AI automation. **CUT eliminates the handoff.**

Every action—dragging a cut in the timeline, editing a TypeScript motion component, or executing a multi-step AI agent transaction—flows through a single immutable, undoable, rollback-safe **`CommandBus`**.

<table>
  <tr>
    <td width="33.3%" valign="top">
      <h3>Editorial &amp; Finishing</h3>
      <p>Pro multi-track NLE built on a linear-light FP16 <code>wgpu</code> compositor. Five dedicated workspaces (<strong>Edit</strong>, <strong>Motion</strong>, <strong>Code</strong>, <strong>Color</strong>, <strong>Audio</strong>), Premiere/Resolve/CapCut keymaps, real-time RGB Parade scopes, and full multitrack audio DSP.</p>
    </td>
    <td width="33.3%" valign="top">
      <h3>Programmatic Motion</h3>
      <p>Clean-room Remotion-compatible TypeScript runtime (<code>boa_engine</code> + <code>oxc</code> + <code>taffy</code>) with hot reload, auto-generated visual Props schemas, live-synced timeline clips, and batch data-driven rendering for personalized campaigns at scale.</p>
    </td>
    <td width="33.3%" valign="top">
      <h3>Autonomous AI Co-Editing</h3>
      <p>100% feature parity over <strong>Model Context Protocol (MCP)</strong> and <strong>JSON-RPC 2.0</strong>. All 104 engine commands, inspection queries, and semantic macros support <code>dry_run</code> previews, atomic batch rollback, and structured <code>{ code, fixHint }</code> diagnostics.</p>
    </td>
  </tr>
</table>

<div align="center">
<table>
  <tr>
    <td align="center" width="25%"><strong>16 Crates</strong><br /><sub>100% <code>forbid(unsafe_code)</code></sub></td>
    <td align="center" width="25%"><strong>552 / 552 Tests</strong><br /><sub>Linux · macOS · Windows CI</sub></td>
    <td align="center" width="25%"><strong>127 / 127 Goldens</strong><br /><sub>Bit-verified GPU &amp; CPU Oracle</sub></td>
    <td align="center" width="25%"><strong>12.95 ms / frame</strong><br /><sub>Hardware-ready decode budget</sub></td>
  </tr>
</table>
</div>

---

## Product Tour

### Color Grading & Broadcast Scopes

Precision scrubbable controls (drag to scrub, `Shift` for fine, `Alt` for coarse, double-click to enter exact values), 39 hot-reloadable WGSL optical/color shaders, 33³ tetrahedral `.cube` 3D LUTs, and live Rec.709 RGB Parade, Waveform, Vectorscope, and Histogram scopes.

<p align="center">
  <img src="docs/screenshots/cut-color-scopes.png" alt="CUT Color Workspace with live Rec.709 RGB Parade scopes and optical grading controls" width="100%" />
</p>

<br />

<table>
  <tr>
    <td width="50%" valign="top">
      <h4>Programmatic Code Studio (Remotion-Compatible)</h4>
      <p>Author React/TypeScript motion graphics using <code>useCurrentFrame()</code>, <code>useVideoConfig()</code>, <code>interpolate()</code>, <code>spring()</code>, and <code>Sequence</code>. Live-reloads directly into master timeline clips with typed visual props and batch JSON/CSV rendering.</p>
      <img src="docs/screenshots/cut-code-studio.png" alt="CUT Programmatic Code Studio with live hot-reloading TypeScript composition" width="100%" />
    </td>
    <td width="50%" valign="top">
      <h4>Docked AI Agent Console (MCP &amp; JSON-RPC 2.0)</h4>
      <p>Co-edit live alongside Claude Code, OpenCode, or internal agents. Trigger single-call semantic macros (<code>reframe_9_16</code>, <code>cut_to_beat</code>, <code>remove_silences</code>, <code>add_captions</code>, <code>normalize_audio</code>, <code>color_match</code>) with dry-run diffs and full audit trails.</p>
      <img src="docs/screenshots/cut-agent-console.png" alt="CUT Docked Agent MCP and JSON-RPC 2.0 Console" width="100%" />
    </td>
  </tr>
</table>

<br />

### Multi-Target Delivery & Interchange Pipeline

Export locally with hardware-accelerated codecs, dispatch distributed chunk-and-stitch renders across AWS Lambda / Cloud Run / Docker workers, or exchange projects seamlessly via **OpenTimelineIO (`.otio`)**, **FCPXML**, **CMX3600 EDL**, and Git-diffable `.cut.json`.

<p align="center">
  <img src="docs/screenshots/cut-export-pipeline.png" alt="CUT Export Pipeline modal supporting H.264, WebM, 9:16 vertical, lossless PNG, OpenTimelineIO, and Git-diffable project JSON" width="100%" />
</p>

---

## Why CUT

| Capability | Traditional Desktop NLEs | Cloud Browser Editors | Code-Only Renderers | **CUT** |
| :--- | :---: | :---: | :---: | :---: |
| **Linear-Light FP16 GPU Compositing** | Yes | Limited | No (DOM/Headless Chrome) | **Yes (`wgpu` + WGSL)** |
| **Programmatic TypeScript Motion Studio** | Plugins only | No | Yes | **Native (`cut-comp`)** |
| **100% MCP & JSON-RPC Agent Parity** | No | Partial | Script-only | **104 Commands + Batch Rollback** |
| **Git-Diffable Project Graph & CI Goldens** | Binary files | Proprietary SaaS | Code only | **Deterministic `.cut.json`** |
| **Self-Hosted / Distributed Cloud Farm** | Per-seat license | Vendor lock-in | High browser RAM | **Single `<50 MB` Binary + Workers** |
| **Node.js, Python & Browser WASM Targets** | No | Web only | Node only | **N-API + PyO3 + WebGPU WASM** |

---

## Architecture

CUT is engineered as a modular **16-crate Rust workspace** where every crate enforces `#![forbid(unsafe_code)]`, zero `#[allow]` lint overrides, and strict SPDX license compliance via `cargo deny`.

```mermaid
flowchart LR
    subgraph Control["Control Surfaces (100% Parity)"]
        GUI["Native & Web Studio<br/>cut-ui / React"]
        CODE["Code Studio<br/>cut-comp (TS/JS)"]
        AI["AI Agents & CI<br/>cut-agent (MCP / RPC)"]
    end

    BUS["Immutable Timeline &<br/>Atomic CommandBus<br/>cut-core (104 cmds)"]

    subgraph Engine["Linear-Light Media Engine"]
        GPU["FP16 GPU Compositor<br/>cut-render + cut-fx + cut-gfx"]
        AUD["48kHz Audio & DSP<br/>cut-audio (EBU R128)"]
        MED["LGPL Media I/O & AI<br/>cut-media + cut-ai"]
    end

    subgraph Delivery["Deployment Targets"]
        CLI["Native Binary<br/>cut-app (<50MB)"]
        SRV["Render Server & Farm<br/>cut-server + cut-sdk"]
        SDK["SDKs & Browser<br/>Node / Python / WASM"]
    end

    GUI --> BUS
    CODE --> BUS
    AI --> BUS
    BUS --> GPU
    BUS --> AUD
    BUS --> MED
    GPU --> CLI
    GPU --> SRV
    GPU --> SDK
    AUD --> CLI
    AUD --> SRV
```

<details>
<summary><strong>Inspect Full 16-Crate Workspace Breakdown</strong></summary>

<br />

| Domain | Crate | Responsibility |
| :--- | :--- | :--- |
| **Core State** | `cut-core` | Immutable timeline model, 104 atomic commands, undo/redo, batch rollback, checkpoints, OTIO / FCPXML / EDL |
| **GPU & Graphics** | `cut-render` | `wgpu` linear-light `Rgba16Float` DAG compositor, 13 blend modes, bezier masks, scopes, 127 GPU/CPU goldens |
| | `cut-fx` | Hot-reloadable WGSL shader plugins (`naga` validation, `notify`), 39 effects, 20 transitions, 33³ 3D LUTs |
| | `cut-gfx` | Rich text shaping (`cosmic-text`, RTL/CJK, bundled fallback fonts) and vector rendering (`lyon` + `resvg`) |
| **Media & Audio** | `cut-media` | Dynamic LGPL `ffmpeg-next` + BSD `openh264` decode/encode, 19 export formats, proxies, subtitles, relink |
| | `cut-audio` | `symphonia` decode, `rubato` resample, multitrack mixer, EQ/Comp/Limiter/RNNoise/WSOLA, EBU R128 LUFS |
| **Motion & Local AI** | `cut-comp` | Clean-room JS/TS composition runtime (`boa_engine` + `oxc` + `taffy`), stdlib, hot-reload, optional `html-layer` |
| | `cut-ai` | SHA-256 verified ONNX model cache, captions/diarization, transcript editing, tracking, stems, auto-reframe |
| **Agent, Server & SDK** | `cut-agent` | Stdio & HTTP MCP / JSON-RPC 2.0 server, 1:1 command parity, live co-edit event bus, structured error hints |
| | `cut-sdk` | Rust rendering SDK, content-addressed `RenderCache`, distributed chunk+stitch workers & cloud cost estimator |
| | `cut-bindings` | Native Node.js (`napi-rs`) and Python (`pyo3`) bindings (`bundle`, `renderMedia`, `renderStill`) |
| | `cut-server` | Axum async render queue, SSE/WebSocket progress, Bearer auth, HMAC-SHA256 webhooks, S3/local storage |
| **UI & Delivery** | `cut-ui` | Native `egui` + `wgpu` zero-copy NLE & Remotion-style Studio Mode with multi-panel docking and autosave |
| | `cut-player` | Embeddable `PlayerController`, `CutPlayerWidget`, and `EditorStarterWidget` |
| | `cut-wasm` | Browser WASM engine, WebGPU WGSL compositor, pure-Rust fMP4/WebCodecs muxer, `<cut-player>` Web Component |
| | `cut-app` | Unified `cut` CLI (`gui`, `studio`, `render`, `still`, `mcp`, `serve`, `init`, `doctor`, `benchmark`) |

</details>

---

## Quickstart

### 1. Launch the Interactive Web Studio

```bash
npm install
npm run dev
# Opens CUT Studio + live /api/rpc MCP endpoint at http://localhost:3000
```

### 2. Build & Verify the Native Rust Engine

```bash
cd rust

# Full workspace build & tests (GPU compositor + native media I/O)
cargo test --workspace

# Lightweight headless build (zero GPU / FFmpeg header dependencies)
cargo test --workspace --no-default-features

# Enterprise security, license, formatting & static analysis gates
cargo deny check && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings
```

### 3. Production CLI & Distributed Render Farm

```bash
# Launch native NLE or Remotion-compatible Studio Mode
cut gui project.cut.json
cut studio --native ./templates/lower-thirds

# Local GPU render, lossless frame grab, or distributed cloud chunk-and-stitch
cut render project.cut.json --out master.mp4 --codec h264
cut still project.cut.json --frame 42 --out frame_0042.png
cut render project.cut.json --distributed --chunk-size 60 --estimate-cost

# Expose stdio MCP server for AI coding agents or production HTTP render API
cut mcp --project project.cut.json
cut serve --bind 0.0.0.0:8080
```

### 4. Programmatic AI Co-Editing via MCP / JSON-RPC 2.0

Every command supports `dry_run: true` validation and all-or-nothing transactional rollback:

```bash
# Inspect registered MCP tools and JSON Schemas
curl http://localhost:3000/api/mcp/tools

# Execute an atomic multi-step batch edit
curl -X POST http://localhost:3000/api/rpc \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "command/batch",
    "params": {
      "dry_run": false,
      "commands": [
        { "type": "add_marker", "frame": 90, "label": "Beat Drop", "kind": "beat" },
        { "type": "apply_effect", "clipId": "clip_v1_tokyo", "patch": { "contrast": 1.18, "vignette": 0.25 } }
      ]
    }
  }'
```

---

## Benchmarks & Verification

All milestones (`M1–M10`, **224 / 224** tracked items in [`FEATURES.md`](./FEATURES.md)) are continuously verified across Linux, macOS, and Windows in GitHub Actions.

| Verification Gate | Platform / Scope | Result |
| :--- | :--- | :--- |
| **Workspace Test Suite (Default)** | All 16 crates (Linux GPU / Lavapipe) | **552 / 552 passing** |
| **Headless Test Suite (`--no-default-features`)** | Linux · macOS · Windows CI | **548 / 548 passing** |
| **Visual Golden Regression** | GPU (`wgpu`) & CPU Oracle (`CI=1`) | **127 / 127 bit-verified PNGs** |
| **Bindings & Browser Targets** | `wasm32-unknown-unknown`, Node N-API, Python PyO3 | **Clean check & test** |
| **Security & Static Audit** | `cargo deny`, `clippy -D warnings`, `forbid(unsafe_code)` | **0 warnings · 0 unsafe blocks** |
| **Release Performance Benchmarks** | `cargo bench --workspace` | **12.95 ms/frame decode** · all composite budgets green |

---

## Documentation & Resources

| Document | Purpose |
| :--- | :--- |
| [`ARCHITECTURE.md`](./ARCHITECTURE.md) | Crate dependency graph, linear-light FP16 render DAG, and threading model |
| [`AGENTS.md`](./AGENTS.md) | MCP / JSON-RPC 2.0 tool catalog, semantic macros, and structured error contract |
| [`FEATURES.md`](./FEATURES.md) | End-to-end M1–M10 specification and 224-item verification matrix |
| [`LICENSING.md`](./LICENSING.md) | Apache-2.0 workspace license, SPDX audit, and LGPL FFmpeg bundling policy |
| [`templates/`](./templates/) | 13 clean-room TypeScript motion composition templates |
| [`skills/`](./skills/) | 5 clean-room AI agent `SKILL.md` workflow packs (`cut skills install`) |

---

## Commercial Readiness & Licensing

CUT is licensed under the **Apache License 2.0**—permissive for internal enterprise deployments, SaaS render farms, and commercial products. Third-party media codecs use strictly **LGPL dynamic FFmpeg** and **BSD OpenH264** linking (zero GPL contamination), audited automatically on every commit by `cargo deny check`. See [`LICENSING.md`](./LICENSING.md) for complete SPDX attributions.
