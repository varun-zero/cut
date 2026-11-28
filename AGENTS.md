# AGENTS.md — CUT Agent Control Protocol

CUT exposes 100% of its editing, motion-graphics, audio, and export capabilities over MCP (Model Context Protocol), JSON-RPC 2.0 (`/api/rpc`), and headless CLI. There are no GUI-only features.

## Quickstart for OpenCode, Antigravity & Claude Code

### MCP Endpoint / JSON-RPC
- **Manifest**: `GET /api/mcp/tools`
- **Execute**: `POST /api/rpc` with `{ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "<tool>", "arguments": { ... }, "dry_run": false } }`
- **Batch Transaction**: `method: "command/batch"` with `{ "commands": [...], "dry_run": false }`. All-or-nothing rollback on any validation failure.

## Core Tools

### Timeline Mutation Commands (Atomic & Undoable)
- `add_clip`: Insert media, text, shape, adjustment, audio, or composition clip onto a track at `startFrame`.
- `split_clip`: Split clip `clipId` at `frame`, preserving keyframes and source offsets.
- `trim_clip`: Adjust clip `startFrame`, `durationFrames`, or `sourceInFrame`.
- `move_clip`: Move clip to a target `trackId` and `startFrame`.
- `delete_clip` / `ripple_delete_clip`: Remove clip (ripple shifts downstream clips on the same track).
- `duplicate_clip`: Clone a clip immediately after its out-point.
- `set_keyframe`: Add/update a keyframe on any animatable parameter (`x`, `y`, `scale`, `rotation`, `opacity`, `volumeDb`) with `easing` (`linear | ease | bezier | hold | spring`).
- `apply_effect`: Set color wheels/exposure/contrast/saturation/temperature/blur/glow/vignette/grain/glitch/chromaKey.
- `set_transition`: Attach `cut | fade | dissolve | wipe | slide | zoom | push` to clip in/out.
- `run_composition`: Embed or update a Remotion-style programmatic composition (`LowerThird`, `KineticTitle`, `MetricCounter`, `CodeReveal`, `LogoReveal`) with typed JSON `props`.
- `add_marker`: Place timeline markers for beats, scenes, or notes.
- `undo` / `redo`: Step backward or forward through atomic operation history.

### Query Tools (Read-Only)
- `get_timeline`: Compact JSON representation of tracks, clips, markers, and playhead.
- `get_clip`: Detailed properties, effects, and keyframes for a clip ID.
- `list_assets`: Media bin assets with duration, resolution, and type.
- `search_transcript`: Full-text search across timed caption segments and words.
- `get_waveform`: Normalized peak envelope array for an audio clip.
- `get_scene_cuts`: Detected scene cut frame indices across video tracks.
- `get_audio_levels`: Momentary/integrated LUFS and peak dB estimates.

### Semantic Helpers (Single-Call Macros)
- `remove_silences`: Detects low-energy gaps and ripple-deletes dead air.
- `cut_to_beat`: Aligns clip cuts and markers to detected BPM beat grid.
- `add_captions`: Generates synchronized per-word karaoke caption track.
- `reframe_9_16`: Switches canvas to 1080x1920 vertical 9:16 and auto-centers focal subjects.
- `normalize_audio`: Normalizes all audio clips to target integrated loudness (default `-14 LUFS`).
- `color_match`: Matches target clip exposure/contrast/saturation/temperature to a reference clip.

## Error Contract
All errors return structured JSON with a deterministic `code` and actionable `fixHint`:
```json
{
  "ok": false,
  "error": {
    "code": "SPLIT_OUT_OF_BOUNDS",
    "message": "Frame 420 is outside clip clip_1 range [0, 180].",
    "fixHint": "Pass a frame strictly between 1 and 179."
  }
}
```
