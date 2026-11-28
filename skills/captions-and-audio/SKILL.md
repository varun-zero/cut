---
name: cut-captions-and-audio
description: Work with CUT pure-Rust audio mixing, EBU R128 loudness normalization, silence/beat macros, DSP chains, and SRT/VTT TikTok-style captions.
---

# CUT Captions & Audio Engineering Skill

## 1. Pure-Rust Audio Mixing & DSP (MCP Tools)
Every audio operation is deterministic at 48 kHz f32 planar internally:
- Clip parameters: `set_clip_audio_params` (`gain_db`, `pan`, `fade_in_frames`, `fade_out_frames`, `speed`, `pitch_preserve`).
- Track & bus routing: `set_track_audio_mix`, `create_audio_bus`, `route_track_to_bus` (supports stereo and 5.1 channel layouts).
- DSP chain: `add_audio_dsp`, `update_audio_dsp`, `remove_audio_dsp` (`parametric_eq`, `compressor`, `limiter`, `gate`, `de_esser`, `reverb`, `delay`, `noise_reduction`).
- Sidechain ducking: `add_sidechain_link` (duck music bed automatically under voiceover track).
- Crossfades: `set_audio_crossfade` (`constant_power` or `constant_gain`).

## 2. Audio Analysis Queries & Single-Call Semantic Macros
- Queries: `get_waveform`, `get_audio_levels` (EBU R128 integrated/short-term/momentary LUFS + true peak dBTP), `detect_beats` (BPM + beat frames), `detect_silences`, `get_spectrum`, `lint_audio` (detects clipping, DC offset, loudness target violations).
- Macros (atomic & undoable):
  - `normalize_audio` — targets `-14.0 LUFS` (streaming) or `-23.0 LUFS` (broadcast).
  - `remove_silences` — detects dead air and ripple-deletes gaps cleanly.
  - `cut_to_beat` — aligns clip cuts and markers to detected BPM beat grid.

## 3. Captions & Word-Highlighted Karaoke Templates
- Timeline captions: `set_caption_cues` stores timed cues on a caption track for both GUI Captions Panel and composition rendering.
- Inside TSX compositions (`"cut/captions"`):
  - `const { captions } = parseSrt(srtString)` / `parseVtt(vttString)`
  - `const { pages } = createTikTokStyleCaptions({ captions, combineTokensWithinMilliseconds: 1200 })`
  - Highlight each token where `currentMs >= token.fromMs && currentMs <= token.toMs`.
- Ready-to-use templates: `tiktok-captions`, `podcast-clip`, `audiogram`, `music-visualizer`.
