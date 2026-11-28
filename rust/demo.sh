#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/cut-cargo-target}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# M4 headless demo: GPU linear-light FP16 compositor + pure-Rust multitrack audio engine (cut-audio)
# exporting a 1080p MP4 with H.264 video AND mixed 48 kHz AAC audio, plus a standalone 24-bit WAV mixdown.
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

MUSIC_WAV="$TMP_DIR/music_bed.wav"
VOICE_WAV="$TMP_DIR/voiceover.wav"
BATCH_FILE="$TMP_DIR/m4_batch.json"

OUT_1080="$SCRIPT_DIR/milestone4_demo_1080p.mp4"
OUT_WAV="$SCRIPT_DIR/milestone4_demo_mix.wav"

# Generate deterministic 48 kHz stereo audio stems (music chord bed + voiceover lead tone)
ffmpeg -nostdin -y -loglevel error \
  -f lavfi -i "sine=frequency=220:sample_rate=48000:duration=3.0" \
  -f lavfi -i "sine=frequency=330:sample_rate=48000:duration=3.0" \
  -filter_complex "[0:a][1:a]amix=inputs=2:duration=shortest,volume=0.25,aformat=channel_layouts=stereo[a]" \
  -map "[a]" -c:a pcm_s24le "$MUSIC_WAV"

ffmpeg -nostdin -y -loglevel error \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=1.2" \
  -af "volume=0.45,aformat=channel_layouts=stereo" \
  -c:a pcm_s24le "$VOICE_WAV"

cat <<EOF > "$BATCH_FILE"
[
  { "type": "register_asset", "id": "music_stem", "path": "$MUSIC_WAV", "duration_frames": 90, "width": 1, "height": 1, "fps": 30 },
  { "type": "register_asset", "id": "voice_stem", "path": "$VOICE_WAV", "duration_frames": 36, "width": 1, "height": 1, "fps": 30 },
  { "type": "add_clip", "track_id": "track_v1", "asset_id": "shot_a", "name": "Shot A", "start_frame": 0, "duration_frames": 30 },
  { "type": "add_clip", "track_id": "track_v1", "asset_id": "shot_b", "name": "Shot B", "start_frame": 30, "duration_frames": 30 },
  { "type": "add_clip", "track_id": "track_v1", "asset_id": "shot_c", "name": "Shot C", "start_frame": 60, "duration_frames": 30 },
  { "type": "set_transition", "clip_id": "clip_1", "edge": "in", "kind": "fade", "duration_frames": 8 },
  { "type": "set_clip_params", "clip_id": "clip_2", "blend_mode": "screen", "motion_blur": true },
  { "type": "add_track", "id": "track_a2", "name": "A2 Voiceover", "kind": "audio" },
  { "type": "add_clip", "track_id": "track_a1", "asset_id": "music_stem", "name": "Music Bed", "start_frame": 0, "duration_frames": 90 },
  { "type": "add_clip", "track_id": "track_a2", "asset_id": "voice_stem", "name": "Voiceover", "start_frame": 25, "duration_frames": 36 },
  { "type": "set_audio_crossfade", "clip_id": "clip_4", "edge": "in", "curve": "constant_power", "duration_frames": 6, "alignment": "start" },
  { "type": "set_audio_crossfade", "clip_id": "clip_4", "edge": "out", "curve": "constant_power", "duration_frames": 8, "alignment": "end" },
  { "type": "add_audio_dsp", "target_kind": "track", "target_id": "track_a1", "effect_id": "music_eq", "kind": "parametric_eq", "eq_bands": [{ "kind": "peak", "freq_hz": 1000.0, "gain_db": -2.5, "q": 1.2, "enabled": true }] },
  { "type": "add_sidechain_link", "link_id": "duck_music", "trigger_track_id": "track_a2", "target_track_id": "track_a1", "threshold_db": -24.0, "ratio": 6.0, "attack_ms": 10.0, "release_ms": 120.0 },
  { "type": "add_audio_dsp", "target_kind": "master", "effect_id": "master_lim", "kind": "limiter", "params": { "ceiling_db": -1.0, "release_ms": 50.0 } },
  { "type": "export_audio", "output_path": "$OUT_WAV", "format": "wav24", "sample_rate": 48000, "channel_layout": "stereo", "bitrate_kbps": 192, "target_lufs": -14.0 },
  { "type": "add_marker", "start_frame": 25, "duration_frames": 36, "label": "Voiceover Ducking", "color": "blue", "notes": "M4 sidechain ducking + AAC mux demo" }
]
EOF

cargo run -p cut-app -- exec --batch "$BATCH_FILE" --width 1920 --height 1080 --export "$OUT_1080"

if command -v ffprobe >/dev/null 2>&1; then
  echo "--- ffprobe 1080p MP4 (video + audio streams) ---"
  ffprobe -v error \
    -show_entries stream=index,codec_type,codec_name,width,height,r_frame_rate,nb_frames,sample_rate,channels,duration \
    -show_entries format=duration,size \
    -of default=noprint_wrappers=1 "$OUT_1080"
  echo "--- ffprobe standalone WAV mixdown ---"
  ffprobe -v error \
    -show_entries stream=index,codec_type,codec_name,sample_rate,channels,bits_per_sample,duration \
    -show_entries format=duration,size \
    -of default=noprint_wrappers=1 "$OUT_WAV"
fi
