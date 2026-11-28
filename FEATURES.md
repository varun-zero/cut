# CUT — Feature & Milestone Tracker (`FEATURES.md`)

> **Rules**
> - Rust-only product workspace under `./rust/` (`./src/` TS prototype is behavior spec only).
> - **Clean-room rule**: Match useful public API names and deterministic behaviors independently; never copy third-party restrictive code or documentation text.
> - **Verification rule**: Never mark an item `done` without a passing automated Rust test.

## Milestone Summary

| Milestone | Scope | Status | Verification |
| :--- | :--- | :--- | :--- |
| **M1** | Workspace (`cut-core`, `cut-agent`, `cut-media`, `cut-render` stub, `cut-app` headless CLI) compiles, tests pass, `clippy -D warnings`, `cargo deny check`, Linux CI, headless demo MP4 (720p + 1080p) | `done` | `clippy -D warnings` clean, `cargo deny check` ok, `.github/workflows/ci.yml`, `rust/demo.sh` -> 1280x720 & 1920x1080 H.264 MP4s |
| **M2a** | CPU editing engine (`cut-core`) + agent protocol (`cut-agent`): roll/slip/slide/ripple/extend trims, 3/4-point insert/overwrite, lift/extract/replace/close-gap, tracks/links/groups/color, nested/compound/subclip model+resolution, range markers, copy/paste/attributes, clip params model, selectors, idempotency, dry-run diff, checkpoints/branches, permission policy | `done` | 56/56 tests pass (46 `cut-core`, 6 `cut-agent`, 3 `cut-media`, 1 `cut-render`), 4 proptests, 38/38 schema & MCP 1:1 parity, `clippy -D warnings` clean |
| **M2b** | GPU compositor (`wgpu`), linear-light FP16 render graph, blend modes, transforms, rendering nested/compound/reverse/freeze/3D/corner-pin, native dynamically linked `ffmpeg-next` decode/encode | `done` | 173/173 default + 171/171 `--no-default-features` tests pass, `clippy -D warnings` clean (0 `#[allow]`), `cargo deny check` ok, Linux/macOS/Windows CI |
| **M2c** | 4 additional blend modes (13 total), CPU FP16 strictly test-oracle-only, 27 committed golden PNGs with CI regen guard, decode accuracy vs ffmpeg CLI + keyframe index, `get_frame` MCP PNG query, default H.264 export (`openh264`, exact 2.667s duration), release benchmarks + CI regression job, `LICENSING.md` | `done` | 27/27 golden PNGs pass on GPU & CPU oracle under `CI=1`, decode accuracy & `get_frame` tests pass, `rust/demo.sh` probes `h264` 80f = `2.667s`, CI bench job added |
| **M3a** | Keyframes (8 interpolation modes incl. Bezier/AutoBezier/Spring, time remap, 8 commands), WGSL effect plugin architecture (`cut-fx`, `naga` validation, `notify` hot-reload, 13 built-in effects, 10 effect/preset commands), color pipeline (10 transfer functions, 4-way wheels, RGB/luma/HSL curves, HSL qualifier, 33³ tetrahedral 3D LUT GPU shader, `.cube` 1D/3D I/O, auto-WB/color-match, 4 scopes), `get_keyframes`/`evaluate_param`/`get_scopes` MCP queries, 16 new golden PNGs (43 total), `1080p_5effect_stack` bench | `done` | All workspace tests pass (default + `--no-default-features` + 43/43 golden PNGs on GPU & CPU oracle under `CI=1`), 57/57 command schema & MCP 1:1 parity, 0 `#[allow]`, `clippy -D warnings` & `cargo deny check` clean |
| **M3b** | 20 transitions (wipes/slide/push/zoom/spin/cube/page-peel/dip/glitch/flash/whip-pan/blur/shape-reveals + custom WGSL hot-reload, start/center/end alignment, handle checks, default per track), multi-masks (bezier, feather/expand/invert/opacity, add/subtract/intersect, keyframed paths, effect-aware), adjustment layers, `cut-gfx` rich text (`cosmic-text`, spans, OpenType, stroke/shadow/bg/gradient/auto-fit/RTL/CJK/path/animators, `FontManager`) & vector graphics (`lyon`+`tiny-skia` shapes/pen/booleans/dashes/trim/gradients + `resvg` SVG), 26 Batch-2 WGSL effects, 123 new golden PNGs (166 total) | `done` | All workspace tests pass (default + `--no-default-features` + 119/119 `golden_pngs` / 166 PNGs on GPU & CPU FP16 oracle under `CI=1`), 74/74 command schema & MCP 1:1 parity, 0 `#[allow]`, `clippy -D warnings` & `cargo deny check` clean |
| **M4** | Pure-Rust audio engine (`cut-audio`: `symphonia` WAV/MP3/FLAC/AAC/OGG/Opus decode, `rubato` 48 kHz f32 planar resampling, frame-accurate seek & LRU cache, deterministic multitrack mixer with keyframed gain/pan, mute/solo, buses/submixes, stereo+5.1 mapping, constant-power/gain crossfades, scrubbing; full DSP chain: parametric EQ, compressor, true-peak limiter, gate, de-esser, reverb, delay, WSOLA pitch-preserving time-stretch, `nnnoiseless` RNNoise, sidechain ducking; real EBU R128 LUFS/true-peak, silence/beat/FFT/waveform analysis; testable `AudioPlaybackSink`/`AudioCaptureSource` + `MockAudioDevice` + opt-in `cpal` `live-audio`; standalone WAV 16/24/32f, FLAC, AAC, Opus, MP3 export & H.264+AAC/Opus A/V muxing; 12 new commands, 6 queries, 3 real semantic macros) | `done` | 451/451 default + 447/447 `--no-default-features` tests pass under `CI=1` (`cut-core` 260, `cut-audio` 11, `cut-agent` 12, `cut-fx` 24, `cut-gfx` 4, `cut-media` 7, `cut-render` 14 + 119 `golden_pngs`), 86/86 command schema & MCP 1:1 parity, 0 `#[allow]`, `clippy -D warnings` & `cargo deny check` clean, `rust/demo.sh` exports 1080p H.264+AAC MP4 + 24-bit WAV (`ffprobe` exact `3.000000s` video & audio @ 48 kHz) |
| **M5** | Clean-room JS/TS composition runtime (`cut-comp`: `boa_engine` + `oxc` + `taffy`, optional `html-layer`, Remotion-compatible components/hooks/media/canvas2d, full stdlib: `TransitionSeries`, shapes, paths, noise 2D/3D/4D, motion blur, animation-utils, layout-utils, media-utils, captions, fonts, light leaks, SFX, 3D scene/glTF, JSON Schema validation + `defaultProps` write-back, `notify` hot reload, keyframed `prop.*` timeline clips, 9 composition MCP tools, 8 golden PNGs) | `ready-to-verify` | `cut_comp::tests::*`, `cut_core::tests::unit_m5a_composition_clip_commands_roundtrip`, `unit_m5b_composition_workspace_and_keyframed_props_roundtrip`, `cut_core::error_code_tests::err_{add_composition_clip,update_composition_props,create_composition,write_file,set_composition_props,embed_composition_on_timeline}_all_codes`, `cut_agent::tests::rpc_m5_composition_mcp_tools_full_lifecycle_and_errors`, 8 golden PNGs in `cut_render::golden_pngs::golden_png_m5*` |
| **M6** | Renderer: full `cut` CLI (`studio`/`render`/`still`/`compositions`/`benchmark`/`init`/`doctor`/`skills install`/`mcp`/`serve` + all render flags), parallel deterministic frame workers + zero-temp streaming encoder + content-addressed `RenderCache`, 19 export codecs/formats + VFR/rotation/HDR/10-bit/alpha/interlaced probe, CSV/JSON/HTTP batch queue, OTIO/FCPXML/EDL interchange (+ MCP tools), `cut-sdk`, `cut-server` (Axum job queue, SSE/WS, Bearer auth, HMAC-SHA256 webhooks + SSRF guard, S3/local storage) | `ready-to-verify` | `cut_media::m6_tests::*` (6 tests), `cut_sdk::tests::*` (2 tests), `cut_server::tests::*` (2 tests), `cut_agent::tests::rpc_m6_interchange_otio_fcpxml_edl_roundtrip_and_errors`, `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands`, `cli_env_file_init_template_doctor_skills_and_benchmark` |
| **M7** | Native Pro GUI (`cut-ui` wired into `cut-app` via `cut gui`): exact neutral-gray (`#0B0B0B`/`#141414`/`#1C1C1C`/`#262626`/`#2E2E2E`/`#EDEDED`/`#8F8F8F`/`#5A5A5A`) + signal-orange (`#FF5A1F`) tokens (zero purple, zero glow, `Shadow::NONE`), `egui` + `wgpu` zero-copy preview texture, all 11 collapsible/resizable/detachable multi-monitor HiDPI panels (Media Bin, Source Monitor, Program Preview w/ direct handles + rulers/guides/grid/safe areas/before-after split, Virtualized Multi-Track Timeline w/ tools + snap + box select + track-select-forward + fit-to-view + sequence tabs + multicam switcher, Inspector, Keyframe Curve & Speed Graph, Color Wheels/HSL/Scopes, Effects & Transitions Browser, Captions, Export & Render Queue, History & Snapshots), `Ctrl+K` Command Palette exposing all 98 `cut-core` commands, Premiere/CapCut/Resolve keymaps + rebinding, crash-safe atomic autosave + recovery, live human/agent co-editing event bus (`SharedProjectSession` + `poll_coedit_events` MCP parity) | `ready-to-verify` | `cut_ui::tests::*` (5 tests), `cut_core::tests::unit_m7_gui_commands_and_coedit_bus_roundtrip`, `cut_core::error_code_tests::err_{move_clip,set_track_height,set_asset_metadata,create_multicam_clip,switch_multicam_angle,set_caption_cues}_all_codes`, `cut_agent::tests::tools_list_matches_all_commands_one_to_one` (98/98), `rpc_m7_commands_and_live_coedit_event_bus_roundtrip`, `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands` |
| **M8** | Remotion-style Studio Mode (`cut-ui::studio` + `cut studio --native`: Folder tree sidebar, in-composition `<Sequence>` timeline with TSX source write-back, auto-generated JSON Schema Props Editor + `defaultProps` write-back, canvas prop handles, `public/` assets panel + `staticFile`, hot-reload preserving frame+props + source-mapped error overlay, zoom/pan/in-out/loop/rate/rulers/guides/render queue), `cut-player` (`PlayerController`, `CutPlayerWidget`, `EditorStarterWidget`, `<cut-player>` Web Component JSON bridge), 13 clean-room TSX templates (`/templates/` + Studio gallery + `cut init` + `list_templates`/`get_template`/`instantiate_template` MCP tools), 5 clean-room agent `SKILL.md` packs (`/skills/` + `cut skills install`) | `ready-to-verify` | `cut_comp::tests::m8_sequence_timing_extract_and_write_back_roundtrip`, `m8_templates_all_13_compile_lint_clean_and_render_deterministically`, `cut_ui::tests::ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay`, `cut_player::tests::*` (4 tests), `cut_agent::tests::rpc_m8_template_gallery_and_studio_writeback_roundtrip`, `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands`, `cli_env_file_init_template_doctor_skills_and_benchmark` |
| **M9** | Local ONNX model cache (`cut-ai::ModelCache` + SHA-256 verification + `cut models list/verify`), auto-captions with word timestamps + diarization + filler removal, transcript-based editing (`set_clip_transcript`, `delete_transcript_words`), SRT/VTT/ASS/SSA/LRC subtitles & soft-sub mux, AI matte / background removal, subject-aware auto-reframe, video stabilization, content-based scene cut detection, 2x/4x Lanczos upscaling, optical-flow frame interpolation & speed ramps, 4-stem separation & voice isolation, point/planar/mask motion tracking (`set_motion_track`, `apply_track_to_clip`), proxies/relink/project collect (`set_asset_proxy`, `relink_asset`, `cut media proxy/relink/collect`), pluggable AI providers (image/video/TTS/music/caption translate), `get_thumbnails` filmstrip, `lint_timeline` visual QA (black frames, jump cuts, caption overflow, title-safe), 104/104 `cut-core` commands & 1:1 MCP parity | `ready-to-verify` | `cut_core::tests::unit_m9_transcript_proxy_relink_and_motion_track_roundtrip`, `cut_core::error_code_tests::err_{set_clip_transcript,delete_transcript_words,set_asset_proxy,relink_asset,set_motion_track,apply_track_to_clip}_all_codes`, `cut_media::m9_tests::*` (2 tests), `cut_ai::tests::*` (5 tests), `cut_agent::tests::tools_list_matches_all_commands_one_to_one` (104/104), `rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip`, `cut_app::tests::cli_m9_media_proxy_relink_collect_and_models_commands` |
| **M10** | Distributed rendering (`cut-sdk::distributed`: deterministic chunk+stitch `DistributedWorker` trait, Docker/AWS Lambda SigV4/Cloud Run/Vercel Sandbox/Local adapters, exponential-backoff retries, cancellation, cost estimator, `plan_distributed_render` MCP query, `cut render --distributed/--chunk-size/--estimate-cost`), native language bindings (`cut-bindings`: Node `napi-rs` + `@cut-video/sdk` wrapper & Python `pyo3` + maturin stub for `bundle`/`getCompositions`/`selectComposition`/`renderMedia`/`renderStill`/`planDistributedRender`), client-side WASM renderer (`cut-wasm`: `cut-core` + linear-light/WebGPU WGSL compositor + pure-Rust ISO BMFF fMP4 WebCodecs muxer + `<cut-player>` Web Component JS glue), `cut doctor` performance budget diagnostics | `ready-to-verify` | `cut_sdk::tests::sdk_distributed_chunk_stitch_matches_single_node_sha256_with_retries_and_cancel`, `sdk_distributed_adapters_docker_lambda_cloud_run_vercel_and_cost_estimates`, `cut_bindings::tests::bindings_bundle_discover_select_render_still_and_render_media_roundtrip`, `bindings_json_abi_dispatch_distributed_plan_and_structured_errors`, `cut_wasm::tests::wasm_engine_commands_undo_redo_and_deterministic_frame_render`, `wasm_player_web_component_protocol_playback_seek_loop_and_events`, `wasm_webcodecs_fmp4_muxer_h264_vp9_and_aac_box_structure_and_determinism`, `wasm_webgpu_wgsl_shader_and_uniform_layout_contract`, `cut_agent::tests::rpc_m10_plan_distributed_render_query_and_errors`, `cut_app::tests::cli_m10_distributed_render_flags_and_cost_estimate` |

---

## M1 Core Foundation (Baseline)

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Cargo workspace (`cut-core`, `cut-audio`, `cut-fx`, `cut-gfx`, `cut-agent`, `cut-media`, `cut-render`, `cut-app`) | `done` | workspace | M1–M4 | `CI=1 cargo test --workspace` (451/451) + `--no-default-features` (447/447) + `golden_pngs` (119 tests / 166 PNGs on GPU & CPU oracle) |
| Immutable timeline model (`Timeline`, `Track`, `Clip`, `Asset`, `Transition`) | `done` | `cut-core` | M1 | `cut_core::tests::unit_add_clip` + `unit_split_clip` |
| Atomic commands (`register_asset`, `add_clip`, `split_clip`, `trim_clip`, `delete_clip` + ripple, `set_transition`) | `done` | `cut-core` | M1 | `cut_core::tests::unit_register_asset`, `unit_add_clip`, `unit_split_clip`, `unit_trim_clip`, `unit_delete_clip`, `unit_set_transition` |
| Undo / redo stack (`CommandBus::undo`, `redo`) | `done` | `cut-core` | M1–M4 | `cut_core::tests::prop_undo_redo_identity_for_every_command` (all 86 commands) |
| Atomic batch transactions with all-or-nothing rollback | `done` | `cut-core` | M1 / M2a | `cut_core::tests::prop_batch_rollback_leaves_state_byte_identical` |
| Dry-run validation (`dry_run: true` leaves state unchanged) | `done` | `cut-core` | M1 / M2a | `cut_core::tests::idempotency_key_replay_is_noop_and_dry_run_does_not_consume_key` |
| Structured errors with deterministic `code` and `fix_hint` | `done` | `cut-core` | M1–M4 | Per-command error-code tests in `cut_core::error_code_tests::err_*` (all 86 commands) |
| Serde JSON Schema per command (`schemars`) | `done` | `cut-core` | M1–M4 | `cut_core::tests::command_json_schema_contains_every_command_variant` (86/86) |
| Stdio MCP / JSON-RPC 2.0 server (`tools/list`, `tools/call`, `command/execute`, `command/batch`) | `done` | `cut-agent` | M1–M4 | `cut_agent::tests::tools_list_matches_all_commands_one_to_one` (86/86) + `tools_call_executes_with_dry_run_diff_and_idempotency` |
| Query tools (`get_timeline`, `get_clip`, `select_clips`, `list_assets`, `get_scene_cuts`, `resolve_timeline`, `get_frame`, `get_keyframes`, `evaluate_param`, `get_scopes`, `get_waveform`, `get_audio_levels`, `detect_beats`, `detect_silences`, `get_spectrum`, `lint_audio`) + real audio macros (`remove_silences`, `cut_to_beat`, `normalize_audio`) | `done` | `cut-agent` | M1–M4 | `cut_agent::tests::rpc_select_clips_and_resolve_timeline`, `rpc_get_frame_returns_valid_png_at_timecode`, `rpc_keyframes_and_evaluate_param`, `rpc_get_scopes_returns_all_four_scopes_with_pngs`, `rpc_m4_audio_analysis_queries_and_lint_on_real_wav`, `rpc_m4_audio_macros_normalize_remove_silences_and_cut_to_beat` |
| Native dynamically linked `ffmpeg-next` + BSD-2-Clause `openh264` default H.264 + AAC/Opus A/V muxing & standalone audio export (`cut-media`) | `done` | `cut-media` | M1–M4 | `cut_media::tests::native_ffmpeg_h264_export_exact_duration_and_keyframe_index`, `video_decoder_matches_ffmpeg_cli_reference_frames`, `bounded_frame_cache_evicts_lru`, `audio_only_export_wav_flac_aac_opus_mp3_and_loudness_norm`, `native_av_export_muxes_h264_and_aac_with_exact_duration` |
| Linear-light FP16 GPU (`wgpu` + WGSL) compositor (13 blend modes, masks, adjustment layers, 39 effects, 17+ WGSL transitions, CPU FP16 test-oracle-only) (`cut-render`) | `done` | `cut-render` | M1–M3b | `cut_render::tests::gpu_wgsl_linear_fp16_matches_cpu_oracle`, `golden_all_13_blend_modes_in_linear_light`, `frame_hash_differs_between_720p_and_1080p`, `frame_hash_is_deterministic_on_repeated_renders`, `cut_render::golden_pngs::*` (119/119) |
| Headless CLI (`cut-cli mcp \| exec \| schema`) & `rust/demo.sh` | `done` | `cut-app` | M1–M4 | `rust/demo.sh` (`ffprobe` verified 1920x1080 `h264` + 48 kHz stereo `aac` MP4 exact `3.000000s` on both video & audio streams + standalone 24-bit WAV `-14.00 LUFS`) |

---

## A. Editor Gaps

### Timeline

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Roll trim | `done` | `cut-core` | M2a | `cut_core::tests::unit_roll_trim` + `prop_roll_slip_slide_ripple_invariants` |
| Slip trim | `done` | `cut-core` | M2a | `cut_core::tests::unit_slip_trim` + `prop_roll_slip_slide_ripple_invariants` |
| Slide trim | `done` | `cut-core` | M2a | `cut_core::tests::unit_slide_trim` + `prop_roll_slip_slide_ripple_invariants` |
| Ripple trim | `done` | `cut-core` | M2a | `cut_core::tests::unit_ripple_trim` + `prop_roll_slip_slide_ripple_invariants` |
| Extend edit | `done` | `cut-core` | M2a | `cut_core::tests::unit_extend_edit` |
| Insert / overwrite edit (3-point and 4-point) | `done` | `cut-core` | M2a | `cut_core::tests::unit_insert_edit` + `unit_overwrite_edit` + `prop_no_overlapping_clips_on_track` |
| Lift / extract edit | `done` | `cut-core` | M2a | `cut_core::tests::unit_lift_range` + `unit_extract_range` |
| Replace edit | `done` | `cut-core` | M2a | `cut_core::tests::unit_replace_edit` |
| Close gap | `done` | `cut-core` | M2a | `cut_core::tests::unit_close_gap` |
| Link / unlink A/V | `done` | `cut-core` | M2a | `cut_core::tests::unit_link_clips` + `unit_unlink_clips` |
| Clip groups | `done` | `cut-core` | M2a | `cut_core::tests::unit_group_clips` + `unit_ungroup_clips` |
| Clip color labels | `done` | `cut-core` | M2a | `cut_core::tests::unit_set_clip_color_label` |
| Track targeting | `done` | `cut-core` | M2a | `cut_core::tests::unit_set_track_target` |
| Unlimited tracks (add / delete / reorder) | `done` | `cut-core` | M2a | `cut_core::tests::unit_add_track` + `unit_delete_track` + `unit_reorder_tracks` |
| Track height | `ready-to-verify` | `cut-core` / `cut-ui` | M7 | `cut_core::tests::unit_m7_gui_commands_and_coedit_bus_roundtrip`, `cut_core::error_code_tests::err_set_track_height_all_codes`, `cut_ui::tests::ui_coedit_event_bus_human_and_agent_roundtrip` |
| Nested sequences | `done` | `cut-core` / `cut-render` | M2a / M2b | `cut_core::tests::unit_create_nested_sequence` + `unit_add_nested_sequence_clip_and_cycle_detection` + `cut_render::tests::nested_sequence_compound_clip_and_subclip_render` |
| Compound clips | `done` | `cut-core` / `cut-render` | M2a / M2b | `cut_core::tests::unit_create_compound_clip` + `cut_render::tests::nested_sequence_compound_clip_and_subclip_render` |
| Multicam (sync by audio/timecode, angle switching) | `ready-to-verify` | `cut-core` / `cut-ui` | M4 / M7 | `cut_core::tests::unit_m7_gui_commands_and_coedit_bus_roundtrip`, `cut_core::error_code_tests::err_create_multicam_clip_all_codes`, `err_switch_multicam_angle_all_codes`, `cut_agent::tests::rpc_m7_commands_and_live_coedit_event_bus_roundtrip` |
| Adjustment layers | `done` | `cut-core` / `cut-render` | M3b | `cut_core::tests::unit_m3b_transitions_masks_adjustment_text_shape_and_svg_commands`, `cut_core::error_code_tests::err_add_adjustment_clip_all_codes`, `cut_render::golden_pngs::golden_png_m3b_adjustment_layer_and_upper_tracks_unaffected` |
| Subclips | `done` | `cut-core` / `cut-render` | M2a / M2b | `cut_core::tests::unit_create_subclip` + `unit_add_subclip_to_timeline` + `cut_render::tests::nested_sequence_compound_clip_and_subclip_render` |
| Multiple sequences in tabs | `ready-to-verify` | `cut-core` / `cut-ui` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Source monitor with in/out marking | `ready-to-verify` | `cut-ui` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Range markers with color and notes | `done` | `cut-core` | M2a | `cut_core::tests::unit_add_marker` + `unit_update_marker` + `unit_delete_marker` |
| Copy / paste including paste attributes | `done` | `cut-core` | M2a | `cut_core::tests::unit_copy_clips` + `unit_paste_clips` + `unit_paste_attributes` |
| Box select | `ready-to-verify` | `cut-ui` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Track select forward | `ready-to-verify` | `cut-core` / `cut-ui` / `cut-agent` | M7 | `cut_core::tests::unit_m7_gui_commands_and_coedit_bus_roundtrip`, `cut_agent::tests::rpc_m7_commands_and_live_coedit_event_bus_roundtrip` |
| Fit-to-view zoom | `ready-to-verify` | `cut-ui` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |

### Clip Operations

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Reverse clip playback | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_reverse` |
| Freeze frame | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_freeze` |
| Speed ramps with optical flow | `ready-to-verify` | `cut-core` / `cut-ai` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Bezier time remap | `done` | `cut-core` / `cut-render` | M3a | `cut_core::tests::unit_m3a_keyframe_effect_preset_and_color_grade_commands` + `cut_render::tests::m3a_keyframed_transform_and_time_remap_render_distinct_frames` |
| Frame blending | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_frame_blending` |
| Pitch-preserving speed | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::dsp_gate_deesser_reverb_delay_and_pitch_preserving_time_stretch`, `cut_core::tests::unit_m4_audio_commands_roundtrip` |
| Anchor point | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_transform_anchor` |
| Skew transform | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_transform_skew` |
| Corner pin | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_transform_corner_pin` |
| 3D transform | `done` | `cut-core` / `cut-render` | M2a / M2b / M2c | `cut_core::tests::unit_set_clip_params` + `cut_render::golden_pngs::golden_png_transform_3d` |
| Motion blur on transforms | `done` | `cut-core` / `cut-render` | M2b / M2c | `cut_render::tests::golden_motion_blur_frame_blending_reverse_freeze_and_fade` + `gpu_wgsl_linear_fp16_matches_cpu_oracle` |
| Masks: multiple masks per clip | `done` | `cut-core` / `cut-fx` / `cut-render` | M3b | `cut_fx::masks::tests::multi_mask_add_subtract_intersect_and_keyframe_interpolation`, `cut_render::golden_pngs::golden_png_m3b_mask_add_subtract_intersect`, `cut_core::error_code_tests::err_reorder_masks_all_codes` |
| Masks: bezier paths | `done` | `cut-core` / `cut-fx` / `cut-render` | M3b | `cut_fx::masks::tests::bezier_mask_invert_opacity_expand_and_feather_behave_as_expected`, `cut_render::golden_pngs::golden_png_m3b_mask_bezier`, `cut_core::error_code_tests::err_add_mask_all_codes` |
| Masks: feather, expand, invert | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_mask_feather`, `golden_png_m3b_mask_expand`, `golden_png_m3b_mask_invert`, `golden_png_m3b_mask_opacity`, `golden_png_m3b_mask_effects_honor_mask` |
| Masks: animated & tracked | `ready-to-verify` | `cut-core` / `cut-fx` / `cut-render` / `cut-ai` | M3b / M9 | `cut_render::golden_pngs::golden_png_m3b_mask_keyframed`, `cut_core::error_code_tests::err_set_mask_keyframe_all_codes`, `cut_ai::tests::m9_point_planar_tracking_and_tracked_mask_commands` |
| Video stabilization | `ready-to-verify` | `cut-ai` / `cut-render` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Subject-aware auto-reframe | `ready-to-verify` | `cut-ai` / `cut-core` / `cut-agent` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip` |

### Keyframes

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Bezier-handle graph editor | `ready-to-verify` | `cut-core` / `cut-ui` | M3a / M7 | `cut_core::tests::keyframes_exact_endpoints_for_all_8_interpolation_modes`, `prop_bezier_monotonic_within_unit_square`, `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Speed graph | `ready-to-verify` | `cut-core` / `cut-ui` | M3b / M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Keyframe multi-select, copy/paste | `ready-to-verify` | `cut-core` / `cut-ui` | M3a / M7 | `cut_core::tests::unit_m3a_keyframe_effect_preset_and_color_grade_commands`, `cut_ui::tests::ui_command_palette_exposes_all_commands_and_dispatches_via_core` |
| Auto-bezier interpolation | `done` | `cut-core` | M3a | `cut_core::tests::keyframes_auto_bezier_monotonic_and_spring_settles` |
| Keyframe value and time scaling | `done` | `cut-core` | M3a | `cut_core::tests::unit_m3a_keyframe_effect_preset_and_color_grade_commands` |
| Keyframes on every param (transform, effect params, mask paths, text, composition props) | `ready-to-verify` | `cut-core` / `cut-render` | M3a / M3b / M5 | `cut_core::tests::unit_m3a_keyframe_effect_preset_and_color_grade_commands`, `unit_m5b_composition_workspace_and_keyframed_props_roundtrip`, `cut_render::tests::m3a_keyframed_transform_and_time_remap_render_distinct_frames`, `cut_render::golden_pngs::golden_png_m3b_mask_keyframed`, `golden_png_m5b_comp_scene3d_and_keyframed_props` |
| Simple expressions / parameter links | `ready-to-verify` | `cut-core` / `cut-comp` | M5 | `cut_core::tests::unit_m5b_composition_workspace_and_keyframed_props_roundtrip`, `cut_comp::tests::tsx_composition_render_determinism_frames_0_15_30` |

### Color

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Lift / gamma / gain / offset wheels | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_color_wheels` |
| Curves (RGB, luma, hue-vs-sat, hue-vs-hue) | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_color_curves` |
| HSL secondary qualifier | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_color_hsl_qualifier` |
| Power windows with tracking | `ready-to-verify` | `cut-fx` / `cut-ai` / `cut-core` | M3b / M9 | `cut_ai::tests::m9_point_planar_tracking_and_tracked_mask_commands`, `cut_core::tests::unit_m9_transcript_proxy_relink_and_motion_track_roundtrip` |
| `.cube` / `.3dl` LUT import and export | `partial` | `cut-fx` | M3a / M6 | `cut_fx::lut::tests::cube_lut_1d_and_3d_export_parse_roundtrip`, `cube_lut_3d_identity_tetrahedral_preserves_colors`, `cube_lut_malformed_files_return_structured_errors` (`.cube` 1D & 3D + tetrahedral interp done; `.3dl` deferred) |
| Scopes (waveform, vectorscope, histogram, parade) | `done` | `cut-fx` / `cut-agent` | M3a | `cut_fx::scopes::tests::scopes_on_synthetic_gradient_ramp_match_expected_luma_and_zero_chroma`, `scopes_on_synthetic_color_bars_match_expected_clusters_and_bins`, `cut_agent::tests::rpc_get_scopes_returns_all_four_scopes_with_pngs` |
| Before / after split comparison | `ready-to-verify` | `cut-render` / `cut-ui` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Auto white balance | `done` | `cut-fx` | M3a | `cut_fx::color::tests::auto_white_balance_neutralizes_tinted_synthetic_frame` |
| Auto color match | `done` | `cut-fx` | M3a | `cut_fx::color::tests::color_match_moves_target_mean_toward_reference_within_tolerance` |
| Color management (Rec.709, sRGB, Rec.2020, P3, HLG/PQ HDR, ACES-lite) | `done` | `cut-fx` / `cut-render` | M3a | `cut_fx::color::tests::transfer_srgb_known_values_and_roundtrip`, `transfer_rec709_*`, `transfer_rec2020_*`, `transfer_display_p3_*`, `transfer_hlg_*`, `transfer_pq_*` + `cut_render::golden_pngs::golden_png_color_wheels` |
| Log camera input transforms (S-Log3, V-Log, LogC, C-Log) | `done` | `cut-fx` / `cut-render` | M3a | `cut_fx::color::tests::transfer_slog3_known_values_and_roundtrip`, `transfer_vlog_*`, `transfer_logc3_*`, `transfer_clog_*` |
| Tone mapping | `done` | `cut-fx` / `cut-render` | M3a | `cut_fx::color::tests::tone_mapping_reinhard_aces_and_hable_compress_hdr_monotonically` + `cut_render::golden_pngs::golden_png_color_wheels` |
| 10-bit pipeline | `ready-to-verify` | `cut-render` / `cut-media` | M3b / M6 | `cut_media::m6_tests::m6_probe_parses_vfr_rotation_hdr_10bit_alpha_and_interlaced`, `m6_pure_rust_still_and_animation_encoders_and_presets`, `m6_parallel_streaming_encode_determinism_cache_and_ffprobe` (FP16 linear render + 10-bit probe/import normalization + 10-bit ProRes/DNxHR/EXR/HDR10 export config) |

### Effects (Hot-Reloadable WGSL Plugins)

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| WGSL plugin architecture (hot-reload, param schema, mix amount, mask, presets, copy/paste) | `done` | `cut-fx` / `cut-core` / `cut-render` | M3a / M3b | `cut_fx::plugin::tests::hot_reload_swaps_valid_shader_and_preserves_old_on_invalid_with_line_col`, `all_builtin_effects_and_color_grade_shader_validate_with_naga`, `cut_render::tests::m3a_effect_stack_order_matters_and_mix_zero_is_identity`, `cut_render::golden_pngs::golden_png_m3b_mask_effects_honor_mask` |
| Blur: gaussian, directional, radial, zoom, bokeh, tilt-shift | `partial` | `cut-fx` / `cut-render` | M3a / M6 | `golden_png_fx_gaussian_blur`, `golden_png_fx_directional_blur`, `golden_png_fx_radial_blur`, `golden_png_fx_zoom_blur`, `golden_png_fx_box_blur` (bokeh/tilt-shift deferred) |
| Sharpen | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_sharpen` |
| Glow / bloom | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_glow` |
| Vignette | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_vignette` |
| Film grain | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_film_grain` + `cut_render::tests::m3a_seeded_effects_are_deterministic_and_seed_sensitive` |
| Chromatic aberration & RGB split | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_chromatic_aberration` |
| Glitch effect | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_glitch` + `cut_render::tests::m3a_seeded_effects_are_deterministic_and_seed_sensitive` |
| Pixelate & halftone | `done` | `cut-fx` / `cut-render` | M3a | `cut_render::golden_pngs::golden_png_fx_pixelate` + `golden_png_fx_halftone` |
| VHS / CRT | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_vhs_crt` + `m3b_seeded_effects_batch2_are_deterministic_and_seed_sensitive` |
| Fisheye / lens distortion | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_fisheye` |
| Twirl / bulge / ripple / wave | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_twirl`, `golden_png_m3b_fx_bulge`, `golden_png_m3b_fx_ripple`, `golden_png_m3b_fx_wave` |
| Mirror / kaleidoscope | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_mirror`, `golden_png_m3b_fx_kaleidoscope` |
| Displacement map | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_displacement_map` |
| Edge / outline & emboss | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_edge_outline`, `golden_png_m3b_fx_emboss` |
| Drop shadow & stroke | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_drop_shadow`, `golden_png_m3b_fx_stroke` |
| Light leaks, lens flare, film burn | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_light_leaks`, `golden_png_m3b_fx_lens_flare`, `golden_png_m3b_fx_film_burn` |
| Fractal noise & gradient generators | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_fractal_noise`, `golden_png_m3b_fx_gradient_gen`, `m3b_seeded_effects_batch2_are_deterministic_and_seed_sensitive` |
| Chroma key (with spill suppress & matte choke) | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_chroma_key` |
| Luma key, difference key, color key | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_luma_key`, `golden_png_m3b_fx_difference_key`, `golden_png_m3b_fx_color_key` |
| AI matte effect | `ready-to-verify` | `cut-ai` / `cut-fx` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Denoise, deflicker, deband | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_denoise`, `golden_png_m3b_fx_deflicker`, `golden_png_m3b_fx_deband` |
| Particles with emitters | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_fx_particles` + `m3b_seeded_effects_batch2_are_deterministic_and_seed_sensitive` |

### Transitions

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Fade, dissolve, dip to color | `done` | `cut-core` / `cut-fx` / `cut-render` | M1 / M2c / M3b | `cut_render::golden_pngs::golden_png_fade`, `golden_png_dissolve`, `golden_png_m3b_tr_dip_to_color` |
| Linear / radial / clock / iris / barn wipes | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_tr_wipe_linear`, `golden_png_m3b_tr_wipe_radial`, `golden_png_m3b_tr_wipe_clock`, `golden_png_m3b_tr_wipe_iris`, `golden_png_m3b_tr_wipe_barn` |
| Slide, push, zoom, spin transitions | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_tr_slide`, `golden_png_m3b_tr_push`, `golden_png_m3b_tr_zoom`, `golden_png_m3b_tr_spin` |
| Cube & page peel transitions | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_tr_cube`, `golden_png_m3b_tr_page_peel` |
| Glitch, flash, whip pan, blur transitions | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_tr_glitch`, `golden_png_m3b_tr_flash`, `golden_png_m3b_tr_whip_pan`, `golden_png_m3b_tr_blur` |
| Shape reveals & custom WGSL transitions | `done` | `cut-fx` / `cut-render` | M3b | `cut_render::golden_pngs::golden_png_m3b_tr_shape_reveal_circle`, `*_diamond`, `*_heart`, `*_star`, `m3b_timeline_transition_alignment_start_center_end_and_custom_wgsl`, `cut_fx::transitions::tests::custom_transition_hot_reload_swaps_valid_and_rejects_invalid_with_line_col` |
| Transition alignment (start/center/end), handles, default transition | `done` | `cut-core` / `cut-render` | M3b | `cut_core::tests::unit_m3b_transitions_masks_adjustment_text_shape_and_svg_commands`, `cut_core::error_code_tests::err_configure_transition_invalid_edge_clip_locked_param_duration_handle`, `err_set_track_default_transition_track_locked_param_duration`, `cut_render::golden_pngs::m3b_timeline_transition_alignment_start_center_end_and_custom_wgsl` |
| Audio crossfades (constant power / constant gain) | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::multitrack_mixer_determinism_buses_51_crossfades_scrubbing_and_voiceover`, `cut_core::error_code_tests::err_set_audio_crossfade_all_codes` |

### Text and Captions

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Multi-style rich text (variable fonts, OpenType features, tracking, leading, stroke, shadow, bg box, gradient fill) | `done` | `cut-gfx` / `cut-render` | M3b | `cut_gfx::text::tests::text_renders_rich_spans_styles_auto_fit_rtl_cjk_path_and_animator`, `cut_render::golden_pngs::golden_png_m3b_text_multistyle_tracking_leading_opentype`, `golden_png_m3b_text_stroke_shadow_background`, `golden_png_m3b_text_gradient_fill` |
| Text on path | `done` | `cut-gfx` / `cut-render` | M3b | `cut_gfx::text::tests::text_renders_rich_spans_styles_auto_fit_rtl_cjk_path_and_animator`, `cut_render::golden_pngs::golden_png_m3b_text_on_path` |
| Per-char / word / line animators with range selectors & in/out/loop presets | `done` | `cut-gfx` / `cut-core` / `cut-render` | M3b | `cut_core::error_code_tests::err_set_text_animator_all_codes`, `cut_render::golden_pngs::golden_png_m3b_text_animator` |
| RTL, CJK, emoji, complex shaping, auto-fit to box | `done` | `cut-gfx` / `cut-render` | M3b | `cut_gfx::text::tests::text_renders_rich_spans_styles_auto_fit_rtl_cjk_path_and_animator`, `cut_render::golden_pngs::golden_png_m3b_text_rtl_arabic`, `golden_png_m3b_text_cjk`, `golden_png_m3b_text_autofit_align` |
| Font manager (system, bundled, Google Fonts cached) | `ready-to-verify` | `cut-gfx` / `cut-comp` | M3b / M5 | `cut_gfx::fonts::tests::font_manager_loads_bundled_fallbacks_system_fonts_and_cache_dir`, `cut_comp::tests::stdlib_fonts_sfx_and_composition_audio_mixdown` |
| Auto-captions & local ONNX Whisper cache (language detect, word timestamps, speaker diarization) | `ready-to-verify` | `cut-ai` / `cut-agent` | M9 | `cut_ai::tests::m9_model_cache_catalog_and_sha256_verification`, `m9_transcription_diarization_filler_detection_and_ripple_delete`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip` |
| Caption templates (TikTok-style, karaoke) | `ready-to-verify` | `cut-gfx` / `cut-comp` | M8 | `cut_comp::tests::m8_templates_all_13_compile_lint_clean_and_render_deterministically`, `cut_comp::tests::stdlib_captions_srt_vtt_roundtrip_and_tiktok_pages`, `cut_app::tests::cli_env_file_init_template_doctor_skills_and_benchmark` |
| Subtitle import/export (SRT, VTT, ASS, SSA, LRC) & soft subs in MP4/MKV | `ready-to-verify` | `cut-media` / `cut-core` | M6 / M9 | `cut_media::m9_tests::m9_subtitles_srt_vtt_ass_ssa_lrc_roundtrip_and_soft_mux_args` |
| Caption translation hook & TTS hook | `ready-to-verify` | `cut-ai` | M9 | `cut_ai::tests::m9_stem_separation_voice_isolation_providers_and_visual_lints` |

### Graphics

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Vector shapes, pen tool, boolean ops, strokes, dashes, trim paths, linear/radial/conic gradients | `done` | `cut-gfx` / `cut-core` / `cut-render` | M3b | `cut_gfx::shapes::tests::shapes_primitives_booleans_gradients_dashes_and_trim_path_render_distinctly`, `cut_render::golden_pngs::golden_png_m3b_shape_rect`, `*_rounded_rect`, `*_ellipse`, `*_polygon`, `*_star`, `*_bezier_path_with_pen_edit`, `*_booleans`, `*_stroke_dashes`, `*_trim_path`, `*_gradients` |
| SVG rendering (`resvg`) | `done` | `cut-gfx` / `cut-core` / `cut-render` | M3b | `cut_gfx::svg::tests::resvg_renders_valid_svg_and_rejects_malformed_svg`, `cut_core::error_code_tests::err_add_svg_all_codes`, `cut_render::golden_pngs::golden_png_m3b_svg_resvg` |
| Lottie rendering (`velato` / clean-room JSON renderer) with property overrides | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::media_primitives_img_gif_lottie_video_audio_and_imperative_canvas2d` |
| Animated GIF / APNG / WebP, image sequences, alpha video | `ready-to-verify` | `cut-media` / `cut-gfx` | M6 | `cut_media::m6_tests::m6_pure_rust_still_and_animation_encoders_and_presets`, `m6_parallel_streaming_encode_determinism_cache_and_ffprobe` |
| glTF 3D scenes with camera & lights, 3D text | `ready-to-verify` | `cut-comp` / `cut-render` | M5 | `cut_comp::tests::scene3d_primitives_and_gltf_parser_deterministic_render`, `cut_render::golden_pngs::golden_png_m5b_comp_scene3d_and_keyframed_props` |
| Audio visualizers (bars, circle, spectrum), charts, syntax-highlighted code blocks, QR codes, stickers/emoji library | `ready-to-verify` | `cut-gfx` / `cut-comp` | M5 / M8 | `cut_comp::tests::stdlib_media_utils_audio_fft_waveform_and_video_metadata`, `cut_comp::tests::m8_templates_all_13_compile_lint_clean_and_render_deterministically` (`audiogram`, `music-visualizer`, `animated-charts`, `code-walkthrough`, `metrics-dashboard`) |

### Audio

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Per-clip gain, pan, keyframes, buses/submixes, 5.1 channel mapping | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::multitrack_mixer_determinism_buses_51_crossfades_scrubbing_and_voiceover`, `cut_core::tests::unit_m4_audio_commands_roundtrip`, `cut_core::error_code_tests::err_set_clip_audio_params_all_codes`, `err_set_track_audio_mix_all_codes`, `err_create_audio_bus_all_codes`, `err_route_track_to_bus_all_codes` |
| Parametric EQ, compressor, limiter, gate, de-esser | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::eq_cuts_and_boosts_target_band_verified_via_fft`, `compressor_reduces_gain_at_configured_ratio_and_limiter_caps_strictly_below_ceiling`, `dsp_gate_deesser_reverb_delay_and_pitch_preserving_time_stretch`, `cut_core::error_code_tests::err_add_audio_dsp_all_codes`, `err_update_and_remove_audio_dsp_all_codes` |
| Reverb, delay, pitch shift | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::dsp_gate_deesser_reverb_delay_and_pitch_preserving_time_stretch` |
| Noise reduction (`nnnoiseless` / RNNoise) | `done` | `cut-audio` | M4 | `cut_audio::tests::noise_reduction_attenuates_stationary_noise_floor_relative_to_clean_tone` |
| Sidechain ducking | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::sidechain_ducking_attenuates_target_only_while_trigger_is_active`, `cut_core::error_code_tests::err_sidechain_link_all_codes` |
| Time-stretch (pure-Rust WSOLA pitch-preserving time-stretch & pitch shift) | `done` | `cut-audio` | M4 | `cut_audio::tests::dsp_gate_deesser_reverb_delay_and_pitch_preserving_time_stretch` |
| Real beat detection & silence detection | `done` | `cut-audio` / `cut-agent` | M4 | `cut_audio::tests::beat_detector_recovers_120_bpm_on_synthetic_click_track`, `silence_detector_finds_exact_silent_ranges_within_20ms`, `cut_agent::tests::rpc_m4_audio_analysis_queries_and_lint_on_real_wav`, `rpc_m4_audio_macros_normalize_remove_silences_and_cut_to_beat` |
| EBU R128 LUFS & true peak (ITU-R BS.1770-4), spectrum analyzer, audio scrubbing | `done` | `cut-audio` / `cut-agent` | M4 | `cut_audio::tests::ebu_r128_lufs_matches_reference_minus_14_and_minus_23_and_normalize_hits_target`, `multitrack_mixer_determinism_buses_51_crossfades_scrubbing_and_voiceover`, `cut_agent::tests::rpc_m4_audio_analysis_queries_and_lint_on_real_wav`, `rpc_m4_audio_macros_normalize_remove_silences_and_cut_to_beat` |
| Voiceover recording (`cpal` behind `live-audio` feature + headless `MockAudioDevice`) | `done` | `cut-audio` / `cut-core` | M4 | `cut_audio::tests::multitrack_mixer_determinism_buses_51_crossfades_scrubbing_and_voiceover`, `cut_core::error_code_tests::err_record_voiceover_all_codes` |
| Stem separation (ONNX cache + 4-stem STFT) & SFX library | `ready-to-verify` | `cut-ai` / `cut-audio` / `cut-comp` | M5 / M9 | `cut_ai::tests::m9_stem_separation_voice_isolation_providers_and_visual_lints`, `cut_comp::tests::stdlib_fonts_sfx_and_composition_audio_mixdown` |

### AI (ONNX Local + Pluggable Cloud Trait)

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Background removal (RMBG / SAM2-class + local ONNX model cache) | `ready-to-verify` | `cut-ai` | M9 | `cut_ai::tests::m9_model_cache_catalog_and_sha256_verification`, `m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Point / planar / object tracking | `ready-to-verify` | `cut-ai` / `cut-core` / `cut-agent` | M9 | `cut_ai::tests::m9_point_planar_tracking_and_tracked_mask_commands`, `cut_core::tests::unit_m9_transcript_proxy_relink_and_motion_track_roundtrip`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip` |
| Upscaling (Real-ESRGAN-class + 2x/4x Lanczos) | `ready-to-verify` | `cut-ai` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Frame interpolation (RIFE-class + optical-flow) | `ready-to-verify` | `cut-ai` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Real scene detection (content-based) | `ready-to-verify` | `cut-ai` / `cut-media` | M9 | `cut_ai::tests::m9_video_stabilization_auto_reframe_scene_cuts_matte_upscale_and_optical_flow` |
| Transcript-based editing (delete words = cut video) | `ready-to-verify` | `cut-ai` / `cut-core` / `cut-agent` | M9 | `cut_core::tests::unit_m9_transcript_proxy_relink_and_motion_track_roundtrip`, `cut_core::error_code_tests::err_delete_transcript_words_all_codes`, `cut_ai::tests::m9_transcription_diarization_filler_detection_and_ripple_delete`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip` |
| Filler & silence removal | `ready-to-verify` | `cut-ai` / `cut-audio` / `cut-agent` | M4 / M9 | `cut_audio::tests::silence_detector_finds_exact_silent_ranges_within_20ms`, `cut_agent::tests::rpc_m4_audio_macros_normalize_remove_silences_and_cut_to_beat`, `cut_ai::tests::m9_transcription_diarization_filler_detection_and_ripple_delete`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip` |
| Voice isolation | `ready-to-verify` | `cut-ai` / `cut-audio` | M9 | `cut_ai::tests::m9_stem_separation_voice_isolation_providers_and_visual_lints` |
| Optional image / video / TTS / music generation providers (trait) | `ready-to-verify` | `cut-ai` | M9 | `cut_ai::tests::m9_stem_separation_voice_isolation_providers_and_visual_lints` |

### Media / IO

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Import formats: mp4/mov/mkv/webm/avi, HEIC/AVIF/WebP/GIF, mp3/wav/flac/aac/ogg/opus | `partial` | `cut-media` / `cut-audio` | M2b / M4 / M6 | `cut_media::tests::video_decoder_matches_ffmpeg_cli_reference_frames`, `cut_audio::tests::symphonia_decodes_wav_mp3_flac_aac_ogg_and_opus_to_48k`, `wav_16_24_32f_roundtrip_resampling_seek_and_bounded_cache` (MP4/FFmpeg video + WAV/MP3/FLAC/AAC/OGG/Opus audio decode done; HEIC/AVIF/WebP/GIF images in M6) |
| Handle VFR, rotation metadata, HDR, 10-bit, alpha, interlaced | `ready-to-verify` | `cut-media` | M6 | `cut_media::m6_tests::m6_probe_parses_vfr_rotation_hdr_10bit_alpha_and_interlaced` |
| Proxy & optimized media, relink missing media, collect/consolidate | `ready-to-verify` | `cut-media` / `cut-core` / `cut-agent` / `cut-app` | M9 | `cut_media::m9_tests::m9_proxy_generation_relink_and_project_collect_roundtrip`, `cut_core::tests::unit_m9_transcript_proxy_relink_and_motion_track_roundtrip`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip`, `cut_app::tests::cli_m9_media_proxy_relink_collect_and_models_commands` |
| Export codecs: H.264/H.265/AV1/VP9/ProRes 422+4444/DNxHR, GIF/APNG/WebP, PNG/JPEG/TIFF/EXR sequences, WAV/MP3/AAC/FLAC/Opus | `ready-to-verify` | `cut-media` / `cut-audio` | M1–M4 / M6 | `cut_media::tests::native_ffmpeg_h264_export_exact_duration_and_keyframe_index`, `audio_only_export_wav_flac_aac_opus_mp3_and_loudness_norm`, `native_av_export_muxes_h264_and_aac_with_exact_duration`, `cut_media::m6_tests::m6_pure_rust_still_and_animation_encoders_and_presets`, `m6_parallel_streaming_encode_determinism_cache_and_ffprobe` |
| Export options: CRF/bitrate/2-pass, 8/10-bit, alpha, range, still, chapters from markers, HDR metadata, social presets, queue | `ready-to-verify` | `cut-media` / `cut-app` | M6 | `cut_media::m6_tests::m6_pure_rust_still_and_animation_encoders_and_presets`, `m6_parallel_streaming_encode_determinism_cache_and_ffprobe`, `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands` |
| Interchange: OTIO, FCPXML, EDL (CMX3600) | `ready-to-verify` | `cut-core` / `cut-media` / `cut-agent` | M6 | `cut_media::m6_tests::m6_interchange_otio_fcpxml_and_edl_roundtrips`, `cut_agent::tests::rpc_m6_interchange_otio_fcpxml_edl_roundtrip_and_errors` |

### Project and UI

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Crash-safe autosave, snapshots, history panel, project templates, bins with search/tags | `ready-to-verify` | `cut-core` / `cut-ui` | M7 | `cut_ui::tests::ui_autosave_crash_recovery_and_snapshot_restore`, `cut_core::error_code_tests::err_set_asset_metadata_all_codes`, `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Native `egui` GUI (inspector for all params, graph editor, scopes, effects/transitions browsers, captions panel, script panel, export dialog, render queue) | `ready-to-verify` | `cut-ui` / `cut-app` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels`, `ui_command_palette_exposes_all_commands_and_dispatches_via_core`, `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands` |
| Direct-manipulation preview handles (transform/crop/mask/text), rulers/guides/grid/safe areas, detachable panels, multi-monitor, HiDPI | `ready-to-verify` | `cut-ui` | M7 | `cut_ui::tests::ui_headless_egui_layout_theme_tokens_and_all_panels` |
| Keymap presets (Premiere / CapCut / Resolve), rebinding, accessibility | `ready-to-verify` | `cut-ui` | M7 | `cut_ui::tests::ui_keymap_presets_premiere_capcut_resolve_and_rebinding` |

---

## B. Remotion Replacement (Clean-Room)

### Runtime

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Embedded JS engine (`boa_engine`), TS/TSX via `oxc`, ES modules, source maps, local package resolution | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::transpile_es_modules_and_source_map_error_location`, `cut_comp::tests::tsx_composition_render_determinism_frames_0_15_30` |
| Declarative component model with hooks -> native scene graph + `taffy` flexbox & CSS-subset (position, size, margin, padding, transform, opacity, filter, mix-blend-mode, border-radius, overflow, gradients, box-shadow, text) | `ready-to-verify` | `cut-comp` / `cut-gfx` | M5 | `cut_comp::tests::taffy_flexbox_layout_and_css_subset`, `cut_render::golden_pngs::golden_png_m5a_comp_flexbox_gradient_card` |
| Optional `html-layer` cargo feature (webview/headless Chromium, off by default) | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::html_layer_deterministic_fallback_renderer` |
| Imperative 2D canvas API (paths, paints, shaders) | `ready-to-verify` | `cut-comp` / `cut-gfx` | M5 | `cut_comp::tests::media_primitives_img_gif_lottie_video_audio_and_imperative_canvas2d` |
| Determinism: seeded random, lint/warn on `Date.now`/`Math.random`/unsandboxed `fetch`, `delayRender`/`continueRender`/`cancelRender` with timeouts, asset prefetch cache | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::determinism_linter_and_delay_render_timeout_and_cancel`, `cut_comp::tests::tsx_composition_render_determinism_frames_0_15_30` |

### Components

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| `AbsoluteFill` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::taffy_flexbox_layout_and_css_subset`, `cut_render::golden_pngs::golden_png_m5a_comp_flexbox_gradient_card` |
| `Sequence` (`from`, `durationInFrames`, `name`, `premountFor`, `postmountFor`, `layout="none"`) | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::sequence_series_loop_freeze_still_and_composition_metadata`, `cut_render::golden_pngs::golden_png_m5a_comp_sequence_spring_f15` |
| `Series` (+`offset`), `Loop`, `Freeze`, `Still` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::sequence_series_loop_freeze_still_and_composition_metadata` |
| `Composition` (`id`, `component`, `durationInFrames`, `fps`, `width`, `height`, `defaultProps`, `schema`, `calculateMetadata`), `Folder` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::sequence_series_loop_freeze_still_and_composition_metadata`, `cut_comp::tests::schema_validation_all_types_and_default_props_write_back` |
| `Img`, `Video` / `OffthreadVideo` (`trimBefore`/`After`, `playbackRate`, per-frame `volume` fn, `muted`, `loop`, `objectFit`, tone mapping) | `ready-to-verify` | `cut-comp` / `cut-media` | M5 | `cut_comp::tests::media_primitives_img_gif_lottie_video_audio_and_imperative_canvas2d` |
| `Audio`, `Gif`, `Lottie`, `staticFile` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::media_primitives_img_gif_lottie_video_audio_and_imperative_canvas2d` |

### Functions

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| `useCurrentFrame`, `useVideoConfig`, `useCurrentScale`, `getInputProps` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::sequence_series_loop_freeze_still_and_composition_metadata`, `cut_comp::tests::tsx_composition_render_determinism_frames_0_15_30` |
| `interpolate`, `interpolateColors` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::math_interpolate_colors_spring_easing_and_seeded_random` |
| `spring`, `measureSpring` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::math_interpolate_colors_spring_easing_and_seeded_random`, `cut_render::golden_pngs::golden_png_m5a_comp_sequence_spring_f15` |
| Full `Easing` set, `random(seed)` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::math_interpolate_colors_spring_easing_and_seeded_random` |

### Libraries

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Transitions: `TransitionSeries` (`fade`/`slide`/`wipe`/`flip`/`clockWipe`/`iris`/`cube`, linear/spring timings, custom presentations) | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::js_stdlib_transition_series_motion_blur_animation_utils_light_leak_and_three_canvas`, `cut_render::golden_pngs::golden_png_m5b_comp_transition_series_wipe` |
| Shapes: `circle`/`rect`/`triangle`/`star`/`polygon`/`ellipse`/`pie`/`arrow`/`heart` | `ready-to-verify` | `cut-comp` / `cut-gfx` | M5 | `cut_comp::tests::stdlib_shapes_and_paths_full_geometry_and_evolve`, `cut_render::golden_pngs::golden_png_m5b_comp_shapes_and_evolve_path` |
| Paths: `getLength`, `getPointAtLength`, `evolvePath`, `interpolatePath`, parse/scale/translate/reverse/warp, bounding box | `ready-to-verify` | `cut-comp` / `cut-gfx` | M5 | `cut_comp::tests::stdlib_shapes_and_paths_full_geometry_and_evolve`, `cut_render::golden_pngs::golden_png_m5b_comp_shapes_and_evolve_path` |
| Noise 2D/3D/4D | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::stdlib_noise_2d_3d_4d_deterministic_and_smooth`, `cut_render::golden_pngs::golden_png_m5b_comp_noise_and_light_leak` |
| Motion blur (`Trail`, camera blur), animation-utils (`makeTransform`, `interpolateStyles`) | `ready-to-verify` | `cut-comp` / `cut-render` | M5 | `cut_comp::tests::js_stdlib_transition_series_motion_blur_animation_utils_light_leak_and_three_canvas`, `cut_render::golden_pngs::golden_png_m5b_comp_trail_motion_blur_and_captions` |
| Layout-utils (`measureText`, `fitText`, `fillTextBox`) | `ready-to-verify` | `cut-comp` / `cut-gfx` | M5 | `cut_comp::tests::stdlib_layout_utils_measure_fit_and_fill_text_box`, `cut_render::golden_pngs::golden_png_m5b_comp_trail_motion_blur_and_captions` |
| Media-utils (`getAudioData`, `visualizeAudio`, waveform, video metadata) | `ready-to-verify` | `cut-comp` / `cut-audio` | M5 | `cut_comp::tests::stdlib_media_utils_audio_fft_waveform_and_video_metadata` |
| Captions (parse/serialize SRT/VTT, TikTok-style pages), fonts + Google Fonts `loadFont`, light leaks, SFX, 3D scenes (glTF/projection), `preload` | `ready-to-verify` | `cut-comp` | M5 | `cut_comp::tests::stdlib_captions_srt_vtt_roundtrip_and_tiktok_pages`, `stdlib_fonts_sfx_and_composition_audio_mixdown`, `scene3d_primitives_and_gltf_parser_deterministic_render`, `cut_render::golden_pngs::golden_png_m5b_comp_noise_and_light_leak`, `golden_png_m5b_comp_scene3d_and_keyframed_props` |
| Props schema (JSON Schema) -> auto-generated Studio controls with write-back to `defaultProps` in source | `ready-to-verify` | `cut-comp` / `cut-ui` | M5 / M8 | `cut_comp::tests::schema_validation_all_types_and_default_props_write_back`, `cut_ui::tests::ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay` |

### Studio

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Composition sidebar with folders, in-composition timeline (drag `from`/duration, writes back to source) | `ready-to-verify` | `cut-ui` / `cut-comp` | M8 | `cut_comp::tests::m8_sequence_timing_extract_and_write_back_roundtrip`, `cut_ui::tests::ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay` |
| Props editor, visual controls (canvas handles bound to props), assets panel with drag-drop (`public/` dir) | `ready-to-verify` | `cut-ui` | M8 | `cut_ui::tests::ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay` |
| Hot reload preserving frame and props, error overlay with source maps | `ready-to-verify` | `cut-comp` / `cut-ui` | M5 / M8 | `cut_comp::tests::hot_reload_preserves_frame_and_props_and_keeps_last_good_on_error`, `cut_ui::tests::ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay` |
| Zoom/pan, in/out range, loop, playback rate, render queue UI, rulers/guides | `ready-to-verify` | `cut-ui` | M8 | `cut_ui::tests::ui_studio_mode_folder_tree_schema_props_sequence_writeback_assets_and_error_overlay` |
| Compositions embed as timeline clips with keyframable props | `ready-to-verify` | `cut-core` / `cut-comp` / `cut-render` | M5 | `cut_core::tests::unit_m5b_composition_workspace_and_keyframed_props_roundtrip`, `cut_render::golden_pngs::golden_png_m5a_comp_embedded_over_video`, `golden_png_m5b_comp_scene3d_and_keyframed_props` |

### Rendering

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| CLI: `cut studio \| render <comp> \| still \| compositions \| benchmark \| init \| doctor \| skills install \| mcp \| serve` | `ready-to-verify` | `cut-app` | M1 / M6 | `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands`, `cut_app::tests::cli_env_file_init_template_doctor_skills_and_benchmark` |
| Render flags (`props`, `codec`, `crf`, `bitrate`, `two-pass`, `concurrency`, frame range, `scale`, `muted`, audio codec, image format, pixel format, `every-nth-frame`, `transparent`, hw accel, env file, presets, chapters, HDR metadata) | `ready-to-verify` | `cut-app` / `cut-media` | M6 | `cut_app::tests::cli_parses_all_m6_render_flags_and_subcommands`, `cut_media::m6_tests::m6_pure_rust_still_and_animation_encoders_and_presets`, `m6_parallel_streaming_encode_determinism_cache_and_ffprobe` |
| Parallel deterministic frame workers feeding streaming encoder (no temp files), deterministic audio mixdown, GIF, image sequence, alpha (ProRes 4444, VP9 alpha) | `ready-to-verify` | `cut-render` / `cut-media` | M6 | `cut_media::m6_tests::m6_sha256_matches_nist_test_vector_and_render_cache_lru_and_disk`, `m6_parallel_streaming_encode_determinism_cache_and_ffprobe`, `cut_sdk::tests::sdk_render_media_parallel_determinism_cache_and_cancel` |
| Library: `cut-sdk` crate + `napi-rs` (Node) and `pyo3` (Python) bindings (`bundle`, `getCompositions`, `selectComposition`, `renderMedia`, `renderStill`) | `ready-to-verify` | `cut-sdk` / `cut-bindings` | M6 / M10 | `cut_sdk::tests::sdk_bundle_discover_select_and_render_still_determinism`, `sdk_render_media_parallel_determinism_cache_and_cancel`, `cut_bindings::tests::bindings_bundle_discover_select_render_still_and_render_media_roundtrip`, `bindings_json_abi_dispatch_distributed_plan_and_structured_errors` |
| HTTP render server (job queue, SSE/WebSocket progress, cancel, HMAC-SHA256 webhooks, S3-compatible output) | `ready-to-verify` | `cut-server` / `cut-app` / `cut-sdk` | M6 | `cut_server::tests::server_http_job_lifecycle_mock_s3_and_signed_webhook`, `server_cancellation_bearer_auth_ssrf_and_path_confinement` |
| Distributed rendering (chunk + stitch worker trait: Docker, AWS Lambda, Cloud Run, Vercel sandbox adapters, retries, cost estimate) | `ready-to-verify` | `cut-sdk` / `cut-agent` / `cut-app` | M10 | `cut_sdk::tests::sdk_distributed_chunk_stitch_matches_single_node_sha256_with_retries_and_cancel`, `sdk_distributed_adapters_docker_lambda_cloud_run_vercel_and_cost_estimates`, `cut_agent::tests::rpc_m10_plan_distributed_render_query_and_errors`, `cut_app::tests::cli_m10_distributed_render_flags_and_cost_estimate` |
| Client-side rendering: `cut-wasm` (core + wgpu/WebGPU + WebCodecs mux) | `ready-to-verify` | `cut-wasm` | M10 | `cut_wasm::tests::wasm_engine_commands_undo_redo_and_deterministic_frame_render`, `wasm_player_web_component_protocol_playback_seek_loop_and_events`, `wasm_webcodecs_fmp4_muxer_h264_vp9_and_aac_box_structure_and_determinism`, `wasm_webgpu_wgsl_shader_and_uniform_layout_contract` |
| Batch: CSV/JSON/API rows x template, per-row props, deterministic output hashes, render cache | `ready-to-verify` | `cut-app` / `cut-media` / `cut-comp` | M6 | `cut_media::m6_tests::m6_batch_csv_determinism_and_cancellation`, `m6_sha256_matches_nist_test_vector_and_render_cache_lru_and_disk` |

### Player and SDK

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| `cut-player` embeddable web component (WASM/WebGPU) and `egui` widget (controls, loop, in/out frame, rate, volume, seek events, input props) | `ready-to-verify` | `cut-player` / `cut-wasm` / `cut-ui` | M8 / M10 | `cut_player::tests::player_controller_playback_loop_in_out_rate_volume_seek_events_and_deterministic_render`, `player_widget_headless_egui_renders_controls_and_frame`, `player_web_bridge_json_commands_snapshot_and_custom_element_spec`, `cut_wasm::tests::wasm_player_web_component_protocol_playback_seek_loop_and_events`, `wasm_webgpu_wgsl_shader_and_uniform_layout_contract` |
| Editor starter: embeddable timeline editor | `ready-to-verify` | `cut-player` / `cut-ui` | M8 | `cut_player::tests::editor_starter_headless_egui_dispatches_undoable_core_commands` |
| Template gallery (12+: TikTok captions, lower thirds, subscribe button, animated charts, code walkthrough, news, product promo, tweet-to-video, slideshow, audiogram, music visualizer, podcast clip) | `ready-to-verify` | `cut-comp` / `cut-agent` / `cut-ui` / `cut-app` | M8 | `cut_comp::tests::m8_templates_all_13_compile_lint_clean_and_render_deterministically`, `cut_agent::tests::rpc_m8_template_gallery_and_studio_writeback_roundtrip`, `cut_app::tests::cli_env_file_init_template_doctor_skills_and_benchmark` (13 clean-room TSX templates) |

### Agent Skills

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Ship `SKILL.md` packs for Claude Code / OpenCode / Antigravity (composition authoring, rendering, captions, transitions, effects, editing) + `cut skills install` | `ready-to-verify` | `cut-agent` / `cut-app` | M8 | `cut_app::tests::cli_env_file_init_template_doctor_skills_and_benchmark` (5 clean-room `SKILL.md` packs × 3 agents = 15 files) |
| Composition MCP tools (`create_composition`, `write_file`, `lint_composition`, `get_composition_schema`, `set_composition_props`, `render_still`, `render`, `list_compositions`, `embed_composition_on_timeline`, `list_templates`, `get_template`, `instantiate_template`) | `ready-to-verify` | `cut-agent` / `cut-core` | M5 / M8 | `cut_agent::tests::rpc_m5_composition_mcp_tools_full_lifecycle_and_errors`, `cut_agent::tests::rpc_m8_template_gallery_and_studio_writeback_roundtrip`, `cut_agent::tests::tools_list_matches_all_commands_one_to_one` (98/98 commands + M8 template tools) |

---

## C. Agent Interface Additions

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Commands and JSON schemas for every feature (no GUI-only actions) | `ready-to-verify` | `cut-core` / `cut-agent` / `cut-ui` | M1–M9 | `cut_core::tests::command_json_schema_contains_every_command_variant` + `cut_agent::tests::tools_list_matches_all_commands_one_to_one` (104/104 commands 1:1 `ready-to-verify`) + `cut_ui::tests::ui_command_palette_exposes_all_commands_and_dispatches_via_core` |
| Selectors (query clips by predicate) | `done` | `cut-core` / `cut-agent` | M2a | `cut_core::tests::select_clips_filters_by_predicates` + `cut_agent::tests::rpc_select_clips_and_resolve_timeline` |
| Idempotency keys | `done` | `cut-core` / `cut-agent` | M2a | `cut_core::tests::idempotency_key_replay_is_noop_and_dry_run_does_not_consume_key` + `cut_agent::tests::tools_call_executes_with_dry_run_diff_and_idempotency` |
| Dry-run with diff preview | `done` | `cut-core` / `cut-agent` | M2a | `cut_core::tests::idempotency_key_replay_is_noop_and_dry_run_does_not_consume_key` + `cut_agent::tests::tools_call_executes_with_dry_run_diff_and_idempotency` |
| Checkpoints / branches | `done` | `cut-core` / `cut-agent` | M2a | `cut_core::tests::checkpoints_and_branches_create_list_diff_restore_switch` + `cut_agent::tests::rpc_checkpoints_branches_and_undo_redo` |
| Event subscription for human edits, progress notifications, cancellation, file refs for large payloads | `ready-to-verify` | `cut-core` / `cut-agent` / `cut-ui` | M6 / M7 | `cut_core::tests::unit_m7_gui_commands_and_coedit_bus_roundtrip`, `cut_agent::tests::rpc_m7_commands_and_live_coedit_event_bus_roundtrip`, `cut_ui::tests::ui_coedit_event_bus_human_and_agent_roundtrip`, `cut_server::tests::server_cancellation_bearer_auth_ssrf_and_path_confinement` |
| Queries (`get_frame`, `get_keyframes`, `evaluate_param`, `get_scopes`, `get_thumbnails`, `get_waveform`, `get_audio_levels`, `detect_beats`, `detect_silences`, `get_spectrum`, `get_transcript`, `search_transcript`, `list_ai_models`, `scan_missing_media`, `plan_distributed_render`) | `ready-to-verify` | `cut-agent` / `cut-ai` / `cut-sdk` | M2c / M3a / M4 / M9 / M10 | `cut_agent::tests::rpc_get_frame_returns_valid_png_at_timecode`, `rpc_keyframes_and_evaluate_param`, `rpc_get_scopes_returns_all_four_scopes_with_pngs`, `rpc_m4_audio_analysis_queries_and_lint_on_real_wav`, `rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip`, `rpc_m10_plan_distributed_render_query_and_errors` |
| Lints (audio clipping, black frames, jump cuts, caption overflow, safe areas, nondeterminism) | `ready-to-verify` | `cut-agent` / `cut-ai` | M4 / M5 / M9 | `cut_agent::tests::rpc_m4_audio_analysis_queries_and_lint_on_real_wav`, `rpc_m5_composition_mcp_tools_full_lifecycle_and_errors`, `cut_ai::tests::m9_stem_separation_voice_isolation_providers_and_visual_lints`, `cut_agent::tests::rpc_m9_ai_transcript_tracking_thumbnails_lint_and_relink_roundtrip` |
| Permission policy per tool set | `done` | `cut-agent` | M2a | `cut_agent::tests::permission_policy_enforces_tool_sets` |

---

## D. Performance and Quality

| Feature | Status | Crate | Milestone | Test |
| :--- | :--- | :--- | :--- | :--- |
| Targets: 60 fps preview 1080p on mid-range GPU, <50 MB binary (AI models downloaded on demand), <1 s cold start, <200 MB idle RAM | `ready-to-verify` | workspace / `cut-app` | M2b–M10 | `cut_app::tests::cli_m10_distributed_render_flags_and_cost_estimate`, `cut_render/benches/compositor_bench.rs`, `cut_media/benches/decode_bench.rs` (verify release binary size, cold start, idle RAM, and GPU preview FPS in OpenCode) |
| Frame-accurate video & audio decode with keyframe index & bounded caches, bounded GPU texture pools, graceful quality downscale | `done` | `cut-media` / `cut-audio` / `cut-render` | M2b / M2c / M4 | `cut_media::tests::native_ffmpeg_h264_export_exact_duration_and_keyframe_index`, `video_decoder_matches_ffmpeg_cli_reference_frames`, `bounded_frame_cache_evicts_lru`, `cut_audio::tests::wav_16_24_32f_roundtrip_resampling_seek_and_bounded_cache`, `cut_render::tests::graceful_quality_downscale_and_bounded_texture_pool` |
| Golden-frame tests per effect / transition / blend | `done` | `cut-render` / `cut-fx` / `cut-gfx` | M2c / M3a / M3b | 166 committed golden PNGs across 119 tests in `cut-render/tests/golden_pngs.rs` (13 blends, 7 transforms, 7 clip/transition ops, 39 effects, 3 color grades, 20 transitions × 0%/50%/100%, 11 masks, 1 adjustment layer, 9 rich text, 16 vector shapes/SVG) verified on GPU & CPU FP16 oracle under `CI=1` |
| Proptests for edit ops & keyframe math | `done` | `cut-core` | M2a / M3a / M3b / M4 | `cut_core::tests::prop_no_overlapping_clips_on_track`, `prop_roll_slip_slide_ripple_invariants`, `prop_undo_redo_identity_for_every_command` (all 86 commands), `prop_batch_rollback_leaves_state_byte_identical`, `prop_bezier_monotonic_within_unit_square` |
| Determinism test (render video & audio mix twice, identical hash) | `done` | `cut-render` / `cut-audio` | M1–M4 | `cut_render::tests::frame_hash_is_deterministic_on_repeated_renders`, `frame_hash_differs_between_720p_and_1080p`, `m3a_seeded_effects_are_deterministic_and_seed_sensitive`, `cut_render::golden_pngs::m3b_seeded_effects_batch2_are_deterministic_and_seed_sensitive`, `cut_audio::tests::multitrack_mixer_determinism_buses_51_crossfades_scrubbing_and_voiceover` |
| Benchmarks in CI failing on regression | `done` | workspace / `.github` | M2c / M3a / M3b | `.github/workflows/ci.yml` (`bench` job with `CUT_BENCH_MAX_MS_PER_FRAME: "2500.0"`, `CUT_BENCH_M3B_MAX_MS_PER_FRAME: "6000.0"`, `CUT_DECODE_BENCH_MAX_MS_PER_FRAME: "250.0"`), `cut-media/benches/decode_bench.rs`, `cut-render/benches/compositor_bench.rs` (`1080p_3layer_composite`, `1080p_5layer_transform_blend`, `1080p_5effect_stack`, `1080p_3layer_masks_text_5effects`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | `done` | workspace | M1–M4 | `cargo clippy --workspace --all-targets -- -D warnings` (both default & `--no-default-features`, 0 warnings, 0 `#[allow]`) |
| `cargo-deny` license & dependency audit (`rust/deny.toml`) | `done` | workspace | M1–M4 | `cargo deny --manifest-path rust/Cargo.toml check` (`advisories ok, bans ok, licenses ok, sources ok`) |
| Win / macOS / Linux CI | `done` | `.github` | M1 / M2b / M2c | `.github/workflows/ci.yml` (`ubuntu-latest` full + bench + `macos-latest` & `windows-latest` `--no-default-features` build & test) |
