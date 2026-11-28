# CUT

**GPU-accelerated video editor, programmatic motion engine, and AI-agent studio in Rust.**

CUT unifies three workflows inside one deterministic engine: a pro multi-track NLE, a clean-room Remotion-compatible TypeScript composition runtime, and a 100% parity Model Context Protocol (MCP) & JSON-RPC 2.0 command layer for AI co-editing. Every edit—whether driven by a human in the GUI, a script in Code Studio, or an agent over MCP—executes through the same atomic, undoable, rollback-safe `CommandBus`.

![CUT Edit Workspace](docs/screenshots/cut-edit-workspace.png)

---

## Highlights

- **Layered Pro NLE & Dockable Workspaces**: Five dedicated workspaces (`Edit`, `Motion`, `Code`, `Color`, `Audio`) with resizable splitters, CapCut-style 8-category tool rail, hover-scrub media bins, Premiere/Resolve/CapCut keymaps, JKL shuttle transport, direct on-canvas transform handles, calibrated broadcast stereo dB meters, and a `Ctrl+K` Command Palette.
- **Linear-Light FP16 GPU Compositor (`wgpu` + WGSL)**: 13 linear-light blend modes, 39 hot-reloadable WGSL effects, 20 GPU transitions, bezier multi-masks, adjustment layers, 33³ tetrahedral 3D LUTs (`.cube`), rich text (`cosmic-text` with RTL/CJK), vector shapes (`lyon` + `resvg`), and real-time RGB Parade / Waveform / Vectorscope / Histogram scopes.
- **Programmatic Motion Studio (`cut-comp`)**: Clean-room JS/TS composition runtime (`boa_engine` + `oxc` + `taffy`) supporting `useCurrentFrame()`, `useVideoConfig()`, `interpolate()`, `interpolateColors()`, `spring()`, `Sequence`, `TransitionSeries`, auto-generated JSON Schema Props, hot-reload, batch data-driven renders, and 13 starter templates in [`/templates/`](./templates/).
- **100% AI-Agent Parity (`cut-agent` / MCP / JSON-RPC 2.0)**: All 104 `cut-core` commands, read queries (`get_timeline`, `get_frame`, `get_scopes`, `get_waveform`, `detect_beats`, `lint_timeline`), and semantic macros (`reframe_9_16`, `cut_to_beat`, `remove_silences`, `add_captions`, `normalize_audio`, `color_match`) are exposed with JSON Schema validation, `dry_run` diffs, idempotency keys, atomic batch rollback, and structured `{ code, fixHint }` errors.
- **Pure-Rust Multitrack Audio Engine (`cut-audio`)**: `symphonia` decode, `rubato` 48 kHz resampling, keyframed gain/pan, parametric EQ, compressor, true-peak limiter, gate, de-esser, reverb, delay, WSOLA pitch-preserving time-stretch, RNNoise denoising, sidechain ducking, and EBU R128 LUFS loudness normalization.
- **Native, Server, Distributed & Browser WASM Targets**: Single static native binary (`<50 MB` self-contained bundle with LGPL-only dynamic FFmpeg + OpenH264), Axum HTTP/SSE/WS render server, distributed chunk-and-stitch rendering (Docker / AWS Lambda / Cloud Run / Vercel Sandbox), Node N-API + Python PyO3 bindings, and a WebGPU/WebCodecs WASM player.

---

## Studio Views

### Color Workspace & Live RGB Parade Scopes
Bipolar and unipolar scrubbable numeric fields (drag to scrub, `Shift` for fine, `Alt` for coarse, double-click to type), optical effects, LUT looks, and real-time Rec.709 RGB Parade scopes.

![CUT Color Workspace and RGB Parade Scopes](docs/screenshots/cut-color-scopes.png)

### Programmatic Code Studio (Remotion-Compatible)
Hot-reloading TypeScript composition editor with live-synced timeline clips, typed visual props schema, 2-way JSON sync, and batch data-row rendering—docked directly above the master timeline.

![CUT Programmatic Code Studio](docs/screenshots/cut-code-studio.png)

### Dockable Agent MCP & JSON-RPC Console
Live human + AI co-editing with one-click semantic macros, read-only inspection queries, atomic multi-command batch transactions with rollback verification, full audit trail, and MCP tool manifest.

![CUT Docked Agent MCP Console](docs/screenshots/cut-agent-console.png)

---

## Architecture — 16 Rust Crates (`forbid(unsafe_code)`)

All 16 crates in [`./rust/`](./rust/) enforce `#![forbid(unsafe_code)]`, zero `#[allow]` suppressions, and clean `cargo clippy -D warnings` + `cargo deny check` across Linux, macOS, and Windows.

| Layer | Crate | Responsibility |
| :--- | :--- | :--- |
| **Core** | `cut-core` | Immutable timeline model, 104 atomic commands, undo/redo, batch rollback, checkpoints, OTIO/FCPXML/EDL |
| **GPU & FX** | `cut-render` | `wgpu` linear-light `Rgba16Float` DAG compositor, 13 blend modes, masks, scopes, 127 GPU/oracle goldens |
| | `cut-fx` | Hot-reloadable WGSL shader plugins (`naga` validation, `notify`), 39 effects, 20 transitions, 3D LUTs |
| | `cut-gfx` | Rich text shaping (`cosmic-text`, RTL/CJK, bundled fallback fonts) and vector graphics (`lyon` + `resvg`) |
| **Media & Audio** | `cut-media` | Dynamic LGPL `ffmpeg-next` + BSD `openh264` decode/encode, 19 export formats, proxies, subtitles, relink |
| | `cut-audio` | `symphonia` decode, `rubato` resample, multitrack mixer, full DSP chain, EBU R128 LUFS, WAV/AAC/Opus/FLAC |
| **Motion & AI** | `cut-comp` | Clean-room JS/TS composition engine (`boa_engine` + `oxc` + `taffy`), stdlib, hot-reload, optional `html-layer` |
| | `cut-ai` | Local SHA-256 verified ONNX model cache, captions/diarization, transcript editing, tracking, stems, auto-reframe |
| **Agent & SDK** | `cut-agent` | Stdio & HTTP MCP / JSON-RPC 2.0 server, 1:1 command parity, live co-edit event bus, structured errors |
| | `cut-sdk` | Rust rendering SDK, content-addressed `RenderCache`, distributed chunk+stitch workers & cost estimator |
| | `cut-bindings` | Native Node.js (`napi-rs`) and Python (`pyo3`) bindings (`bundle`, `renderMedia`, `renderStill`) |
| | `cut-server` | Axum async render queue, SSE/WebSocket progress, Bearer auth, HMAC-SHA256 webhooks, S3/local storage |
| **UI & Delivery** | `cut-ui` | Native `egui` + `wgpu` zero-copy NLE & Remotion-style Studio Mode with multi-panel docking and autosave |
| | `cut-player` | Embeddable `PlayerController`, `CutPlayerWidget`, and `EditorStarterWidget` |
| | `cut-wasm` | Browser WASM engine, WebGPU WGSL compositor, pure-Rust fMP4/WebCodecs muxer, `<cut-player>` Web Component |
| | `cut-app` | Unified `cut` binary (`gui`, `studio`, `render`, `still`, `mcp`, `serve`, `init`, `doctor`, `benchmark`) |

---

## Quickstart

### 1. Run the Live Web Studio
```bash
npm install
npm run dev
# Opens the interactive CUT Studio + live /api/rpc MCP endpoint at http://localhost:3000
```

### 2. Build & Test the Rust Engine
```bash
cd rust

# Full workspace build & tests (GPU + native FFmpeg)
cargo test --workspace

# Lightweight headless build (no GPU / FFmpeg headers / windowing required)
cargo test --workspace --no-default-features

# Security, licensing, formatting & lint gates
cargo deny check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

### 3. CLI Usage (`cut`)
```bash
# Launch native GUI or Remotion-style Studio Mode
cut gui project.cut.json
cut studio --native ./templates/lower-thirds

# Render video or lossless still frame (local or distributed)
cut render project.cut.json --out render.mp4 --codec h264
cut still project.cut.json --frame 42 --out frame_0042.png
cut render project.cut.json --distributed --chunk-size 60 --estimate-cost

# Start stdio MCP server for coding agents or HTTP render server
cut mcp --project project.cut.json
cut serve --bind 127.0.0.1:8080

# Inspect system readiness, hardware encoders, and performance budgets
cut doctor
```

### 4. AI Agent Control (MCP / JSON-RPC 2.0)
Execute single commands or atomic multi-step batch transactions (with automatic rollback on validation error) via `POST /api/rpc` or `cut mcp`:

```bash
# Discover all registered MCP tools & JSON schemas
curl http://localhost:3000/api/mcp/tools

# Execute an atomic batch transaction (dry_run: true validates without mutating)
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

## Verification & Performance

| Gate | Status | Result |
| :--- | :--- | :--- |
| Rust Workspace Tests (default) | Pass | 552 / 552 tests passing across 16 crates |
| Rust Workspace Tests (`--no-default-features`) | Pass | 548 / 548 headless tests passing (Linux / macOS / Windows CI) |
| Visual Regression Goldens (GPU + CPU Oracle) | Pass | 127 / 127 golden PNGs verified bit-accurately under `CI=1` |
| Static & License Audits | Pass | `cargo clippy -D warnings` (0 warnings), `cargo deny check`, `forbid(unsafe_code)` |
| Feature Tracker ([`FEATURES.md`](./FEATURES.md)) | Complete | 224 / 224 items verified across Milestones M1–M10 |
| Release Benchmarks (`cargo bench`) | Pass | 12.95 ms/frame decode; 1080p multi-effect GPU composite well under CI budgets |

---

## Documentation

- [`ARCHITECTURE.md`](./ARCHITECTURE.md) — Engine architecture, crate dependency graph, and linear-light render pipeline.
- [`AGENTS.md`](./AGENTS.md) — MCP / JSON-RPC 2.0 protocol, semantic macros, and structured error contract.
- [`FEATURES.md`](./FEATURES.md) — Complete M1–M10 milestone and test verification matrix (224/224 done).
- [`LICENSING.md`](./LICENSING.md) — Apache-2.0 workspace license, SPDX dependency audit, and LGPL dynamic FFmpeg bundling policy.
- [`templates/`](./templates/) — 13 clean-room TypeScript motion composition templates.
- [`skills/`](./skills/) — 5 clean-room agent `SKILL.md` packs (`cut skills install`).

---

## License

Licensed under the **Apache License 2.0**. See [`LICENSING.md`](./LICENSING.md) for third-party SPDX attributions and LGPL-only dynamic FFmpeg distribution compliance.
