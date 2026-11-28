# CUT — System Architecture Specification (Milestone 1)

## 1. UI Toolkit Selection: `egui` over `Slint`
`egui` is selected over `Slint` because its immediate-mode rendering integrates directly onto the shared `wgpu` device for zero-copy preview texture blitting and 60 fps custom-drawn virtualized timelines with minimal binary footprint (<4 MB overhead). Unlike `Slint`'s retained DSL scene graph, `egui` allows deterministic frame-synchronized timeline scrubbing, custom bezier graph editors, and sub-millisecond UI updates from agent commands without cross-language bridge allocations.

## 2. Cargo Workspace Crate Dependency Graph

```
                      ┌──────────┐
                      │   app    │  (binary: GUI + headless CLI + MCP daemon)
                      └────┬─────┘
           ┌───────────────┼───────────────┐
           ▼               ▼               ▼
      ┌────────┐     ┌───────────┐    ┌─────────┐
      │   ui   │     │   agent   │    │   ai    │
      │ (egui) │     │ (MCP/RPC) │    │(whisper)│
      └───┬────┘     └─────┬─────┘    └────┬────┘
          │                │               │
          └────────┬───────┴───────┬───────┘
                   ▼               ▼
            ┌────────────┐   ┌──────────┐
            │   render   │   │   comp   │  (Rhai/QuickJS Remotion runtime)
            │   (wgpu)   │   └────┬─────┘
            └──┬───┬───┬─┘        │
               │   │   ▼          ▼
               │   │ ┌────┐   ┌──────┐
               │   │ │ fx │   │ gfx  │  (vello, cosmic-text, velato, resvg)
               │   │ └────┘   └──────┘
               ▼   ▼
         ┌───────┐ ┌───────┐
         │ media │ │ audio │  (cpal, symphonia, rubato, LUFS)
         └───┬───┘ └───┬───┘
             └────┬────┘
                  ▼
            ┌──────────┐
            │   core   │  (immutable timeline model, commands, undo/redo, OTIO)
            └──────────┘
```

## 3. Core Data Model (`cut-core`)
- **Project**: `{ schema_version: "1.0", id, name, fps, width, height, sample_rate, assets, sequences, active_sequence_id, operation_log }`. Serialized as git-diffable JSON/TOML with lossless OTIO import/export.
- **Sequence**: Ordered `tracks: Vec<Track>` (Video, Overlay, Composition, Audio), `markers: Vec<Marker>`, `captions: Vec<CaptionSegment>`.
- **Clip**: `{ id, track_id, asset_id?, kind, name, start_frame, duration_frames, source_in_frame, speed, reversed, transform, effects, keyframes, transition_in?, transition_out?, audio, comp_script?, comp_props? }`.
- **Command Layer**: Every GUI action and agent RPC call emits a typed `Command` enum variant. `CommandBus::apply(state, cmd, dry_run)` validates invariants, returns `Result<MutationEvent, StructuredError { code, message, fix_hint }>`, and appends an inverse patch to the crash-safe WAL + undo ring buffer.
- **Batch Transactions**: `BatchTransaction { commands: Vec<Command>, dry_run: bool }` clones the lightweight structural-sharing snapshot, executes atomically, and rolls back completely if any command fails.

## 4. Linear-Light GPU Render Graph (`cut-render`)
1. **Decode Pass (`cut-media`)**: Hardware decode (NVENC / VideoToolbox / VAAPI / AMF) into bounded GPU texture ring pool; proxy downscale fallback under frame-budget pressure (<16.6 ms for 60 fps @ 1080p).
2. **Input Color Transform**: sRGB / Rec.709 / Log -> Linear FP16 (`Rgba16Float`) working space.
3. **Layer & Composition Pass**: Evaluates `cut-comp` deterministic `(frame, props, config) -> SceneTree` nodes and rasterizes vectors/Lottie/text via `vello` + `cosmic-text` onto FP16 surfaces.
4. **Effect & Transition DAG (`cut-fx`)**: Hot-reloadable WGSL compute/fragment passes (3D LUT, lift/gamma/gain, curves, Gaussian blur, glow, chroma key, masks, optical-flow speed ramp, shader transitions).
5. **Output Display / Encode**: Tone-map to Rec.709/sRGB -> zero-copy blit to `egui` preview texture or hardware video encoder muxed with `cut-audio` PCM graph.

## 5. Agent Interface & Co-Editing (`cut-agent`)
- Single command bus exposed identically over **MCP (stdio/SSE)**, **JSON-RPC 2.0 (WebSocket/HTTP)**, and **headless CLI** (`cut exec --batch ops.json --export out.mp4`).
- Real-time event broadcast: GUI subscribes to `CommandApplied` events; agents receive `UserEdited` events for live human/agent co-editing.
- Semantic macro tools (`remove_silences`, `cut_to_beat`, `add_captions`, `reframe_9_16`, `normalize_audio`, `color_match`) compile down to atomic primitive commands so every macro is single-step undoable and auditable.
