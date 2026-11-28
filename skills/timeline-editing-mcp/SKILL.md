---
name: cut-timeline-editing-mcp
description: Operate CUT's 1:1 MCP / JSON-RPC 2.0 protocol for atomic NLE editing, checkpoints/branches, dry-run diffs, interchange, and live human/agent co-editing.
---

# CUT Timeline Editing & MCP Co-Editing Skill

## 1. Protocol Entry & Discovery
- Start stdio MCP server: `cut mcp`
- Always call `tools/list` first to inspect all 98+ typed commands, queries, macros, and `schemars` JSON schemas.
- Every GUI and Studio action maps 1:1 to a `cut-core` command; there are zero GUI-only features.

## 2. Safe Atomic Editing Pattern
1. **Query** current state: `get_timeline`, `select_clips` (filter by track, color label, name, range), `select_track_forward`, `get_frame` (returns PNG + hash at SMPTE timecode).
2. **Preview changes safely**: pass `"dry_run": true` to `tools/call` or `command/batch` to inspect the exact `TimelineDiff` without mutating state.
3. **Commit atomically**: wrap multi-step edits in `command/batch` (all-or-nothing rollback on any validation error) with an `idempotency_key` for safe retries.
4. **Checkpoint & Branch**: call `checkpoint/create` before risky edits or `branch/create` + `branch/switch` to explore alternate cuts and compare via `branch/diff`.
5. **Recover from errors**: every error returns `{ ok: false, error: { code, message, fix_hint } }`; follow `fix_hint` directly.

## 3. Core NLE Editing Commands
- 3/4-point & ripple edits: `insert_edit`, `overwrite_edit`, `roll_trim`, `slip_trim`, `slide_trim`, `ripple_trim`, `extend_edit`, `lift_range`, `extract_range`, `replace_edit`, `close_gap`, `move_clip`.
- Structure & organization: `add_track`, `delete_track`, `reorder_tracks`, `set_track_height`, `set_asset_metadata`, `link_clips`, `group_clips`, `create_nested_sequence`, `create_compound_clip`, `create_subclip`, `create_multicam_clip`, `switch_multicam_angle`.
- Interchange: `export_interchange` / `import_interchange` for OpenTimelineIO (`.otio`), FCPXML, and CMX3600 EDL.

## 4. Live Human + Agent Co-Editing
When attached to a live `SharedProjectSession`, call `poll_coedit_events` with `{ "after_seq": <last_seen> }` to observe human GUI edits in real time; every MCP edit you execute immediately broadcasts to the native GUI and updates the user's timeline and preview.
