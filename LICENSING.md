# CUT Licensing & FFmpeg Distribution Policy

## Workspace License
All Rust crates in `./rust/` (`cut-core`, `cut-ai`, `cut-audio`, `cut-comp`, `cut-agent`, `cut-media`, `cut-render`, `cut-fx`, `cut-gfx`, `cut-sdk`, `cut-server`, `cut-ui`, `cut-player`, `cut-bindings`, `cut-wasm`, `cut-app`) are licensed under **Apache-2.0**.

Third-party Rust dependencies are audited automatically via `cargo deny check` against `rust/deny.toml` (explicit SPDX allowlist with per-crate attribution; no blanket allows). Notably:
- SVG parsing/rendering (`resvg`/`usvg` in `cut-gfx`) is licensed under **MPL-2.0** (file-level weak copyleft, compatible with Apache-2.0 binaries).
- Pure-Rust multi-format audio decoding (`symphonia` 0.6 + `symphonia-opus` 0.1 in `cut-audio`) is licensed under **MPL-2.0**.
- High-quality FFT resampling (`rubato` 0.16), FFT analysis (`rustfft` 6), and pure-Rust RNNoise denoising (`nnnoiseless` 0.5) are licensed under **MIT**, **MIT/Apache-2.0**, and **BSD-3-Clause** respectively.
- Optional hardware audio I/O (`cpal` 0.15, behind the opt-in `live-audio` feature flag) is licensed under **Apache-2.0**.
- Clean-room JS/TS composition runtime (`cut-comp`): embedded JS engine (`boa_engine` 0.22, **Unlicense OR MIT**), TS/TSX transpiler & source maps (`oxc` 0.160, **MIT**), Flexbox layout (`taffy` 0.16, **MIT**), animated GIF decoder (`gif` 0.13, **MIT OR Apache-2.0**), 3D math (`glam` 0.29, **MIT OR Apache-2.0**), and filesystem hot-reload watcher (`notify` 6, **CC0-1.0**). The optional `html-layer` Cargo feature (default off) invokes an external Chromium binary if configured without linking browser code into the binary.
- Headless renderer SDK & HTTP render server (`cut-sdk`, `cut-server`, `cut-app`): async runtime & HTTP/SSE/WebSocket server (`tokio` 1, `axum` 0.8, `tokio-stream` 0.1, `tower` 0.5, `http-body-util` 0.1 — **MIT**; `futures-util` 0.3, `tempfile` 3 — **MIT OR Apache-2.0**). Cryptographic hashing (FIPS 180-4 SHA-256), HMAC-SHA256 webhook signing, AWS SigV4 S3 upload signing, RFC 4180 CSV batch parsing, and OTIO/FCPXML/EDL interchange are implemented in pure Rust inside the workspace with zero additional third-party licenses.
- Native Pro GUI (`cut-ui`, wired into `cut-app` under the `gui` feature): immediate-mode UI and `wgpu` zero-copy presenter (`egui` 0.31, `egui-wgpu` 0.31, `eframe` 0.31 with `wgpu` backend — **MIT OR Apache-2.0**). Windowing (`eframe`/`egui-wgpu`/`wgpu`) is gated behind `cut-ui/native-window` so headless CI runs all `egui` layout, palette, keymap, autosave, and co-edit tests with `--no-default-features`.
  - Transitive GUI dependencies explicitly attributed in `rust/deny.toml`: `clipboard-win` 5.4.3 and its build dependency `error-code` 3.4.0 (via `arboard` -> `egui-winit` -> `eframe`) are **BSL-1.0** (Boost Software License 1.0); `epaint_default_fonts` 0.31.1 (via `epaint` -> `eframe` `default_fonts`) bundles fonts under **OFL-1.1** and **Ubuntu-font-1.0**.
- Studio Mode (`cut-ui::studio`), Embeddable Player & Editor Starter (`cut-player`), 13 clean-room TSX composition templates (`/templates/`), and 5 clean-room agent `SKILL.md` packs (`/skills/`): 100% Apache-2.0 workspace code reusing existing workspace dependencies with **zero new third-party crates or licenses**.
- Local AI, Tracking, Captions & Media Management (`cut-ai`, `cut-media::media_mgmt`, `cut-media::subtitles`): 100% Apache-2.0 pure-Rust DSP/CV pipelines reusing existing workspace dependencies (`rustfft`, `serde`, `schemars`, `thiserror`) with **zero new third-party crates or licenses**. Optional ONNX model weights (`whisper-base-en`, `rmbg-1.4-fp16`, `realesrgan-x2-plus`, `rife-v4.15-lite`, `htdemucs-4stems`, `voice-iso-clean`, `subject-saliency-v1`) are downloaded on demand into the local `ModelCache` with SHA-256 verification and are never embedded in distributed binaries.
- Distributed Rendering, Native Language Bindings & Client-Side WASM (`cut-sdk::distributed`, `cut-bindings`, `cut-wasm`):
  - Distributed chunk-and-stitch engine, Docker/AWS Lambda/Cloud Run/Vercel Sandbox adapters, pure-Rust AWS SigV4 HMAC-SHA256 signing, deterministic cost estimation, and pure-Rust ISO BMFF / fMP4 WebCodecs muxer (`cut-wasm::muxer`) are 100% Apache-2.0 workspace code with zero additional third-party dependencies.
  - Optional Node.js bindings (`cut-bindings` `--features node-napi`): `napi` 2.16 + `napi-derive` 2.16 (**MIT**).
  - Optional Python bindings (`cut-bindings` `--features python-pyo3`): `pyo3` 0.24.2+ (**MIT OR Apache-2.0**; build dependency `target-lexicon` under **Apache-2.0 WITH LLVM-exception**, explicitly attributed in `rust/deny.toml`).
  - Optional Browser WASM JS exports (`cut-wasm` `--features wasm-js,webgpu`): `wasm-bindgen` 0.2.100 (**MIT OR Apache-2.0**) and workspace `wgpu` 24 (**MIT OR Apache-2.0**).

## Bundled Fallback Fonts (`cut-gfx`)
`cut-gfx` embeds two compact fallback font files for deterministic headless/CI text shaping (including Latin/code and RTL Arabic) without requiring preinstalled OS fonts:
- `rust/crates/cut-gfx/assets/JetBrainsMono-Regular.ttf` — **Apache-2.0** (~198 KB)
- `rust/crates/cut-gfx/assets/NotoSansArabic-Regular.ttf` — **SIL OFL-1.1** (~239 KB)
- Total bundled font footprint: **~437 KB**.

## FFmpeg Dynamic Linking & LGPL Shared-Library Bundling

`cut-media` uses `ffmpeg-next` with **dynamic linking** (`default-features = false, features = ["codec", "format", "software-scaling"]`) against FFmpeg shared libraries (`libavcodec`, `libavformat`, `libavutil`, `libswscale`).

### No GPL Codecs Linked Into Distributed Binaries
- Distributed `cut` binaries are **never** linked statically or dynamically against GPL codecs (`libx264`, `libx265`) or GPL builds of FFmpeg (`--enable-gpl`).
- Default MP4/MOV/MKV video export uses **H.264** via:
  1. `libopenh264` if provided by the runtime `libavcodec` build (BSD-2-Clause), or
  2. Cisco's **OpenH264** (`openh264` crate, **BSD-2-Clause**) muxed into ISO BMFF MP4 via dynamically linked LGPL `libavformat`.
  3. Hardware H.264/H.265 encoders (`h264_nvenc`, `hevc_nvenc`, `h264_videotoolbox`, `hevc_videotoolbox`, `h264_vaapi`, `h264_qsv`, `h264_amf`) may be loaded at runtime by `libavcodec` where available.
  4. Streaming multi-format export (`cut-media::streaming`) selects exclusively LGPL/BSD/Apache encoders (`libopenh264`, `libvpx-vp9`, `libsvtav1`/`libaom-av1`, `prores_ks`, `dnxhd`, `libwebp_anim`, `aac`, `libopus`, `flac`, `libmp3lame`, `mpeg4`) and pure-Rust deterministic encoders (PNG, APNG, GIF, uncompressed RGBA TIFF, uncompressed HALF-float OpenEXR, WAV) — never `libx264` or `libx265`.
  5. Native LGPL `mpeg4` is used only as a last-resort fallback with an explicit runtime warning.

### Audio Export Licensing (`cut-audio` + `cut-media`)
- **WAV (16-bit PCM, 24-bit PCM, 32-bit float)**: 100% pure-Rust encoder/decoder in `cut-audio::wav` (Apache-2.0, zero external dependencies).
- **AAC** (default MP4/MOV muxed audio & standalone `.m4a`/`.aac`): FFmpeg's native built-in `aac` encoder (LGPL-2.1+, dynamically linked).
- **Opus** (MKV/MP4 muxed audio & standalone `.opus`): `libopus` (BSD-3-Clause, dynamically linked).
- **FLAC** (standalone `.flac`): FFmpeg's native built-in `flac` encoder (LGPL-2.1+, dynamically linked).
- **MP3** (standalone `.mp3`): `libmp3lame` (**LGPL-2.0+**, dynamically linked via FFmpeg shared libraries; never statically linked, preserving end-user relinkability under LGPL).

### Bundling LGPL FFmpeg Shared Libraries & Size Impact
Release distributions bundle **LGPL-only FFmpeg shared libraries** (built with `--disable-gpl --disable-nonfree --enable-shared`) alongside the `cut` executable so end users do not need a preinstalled system FFmpeg and can relink/replace the LGPL shared objects in full compliance with LGPLv2.1+.

| Component (stripped release, x86_64/arm64) | License | Approx. Size |
| :--- | :--- | :--- |
| `cut` Rust binary (`cut-cli` + `wgpu` + core/audio/render/fx/gfx/agent + 437 KB bundled fonts) | Apache-2.0 / MIT / BSD / ISC / Zlib / CC0 / MPL-2.0 / OFL-1.1 / BSL-1.0 / Ubuntu-font-1.0 | ~11–14 MB |
| Cisco OpenH264 H.264 encoder (compiled into `cut-media` / shared) | BSD-2-Clause | ~1.5–2 MB |
| Bundled LGPL FFmpeg shared libs (`libavcodec`, `libavformat`, `libavutil`, `libswscale` — trimmed decoder/muxer build, no GPL codecs) | LGPL-2.1+ | ~12–18 MB |
| **Total Self-Contained Release Bundle** | **Apache-2.0 + LGPL-2.1+ (dynamic) + BSD-2-Clause** | **~25–34 MB** (well under the `<50 MB` target) |

### Headless / GPU-Less / FFmpeg-Less Builds
Building with `--no-default-features` disables `gpu` (`wgpu`), `ffmpeg-native` (`ffmpeg-next` + `openh264`), and `gui` (`cut-ui/native-window` windowing), while `cut-audio`'s live hardware audio device I/O (`cpal`) is behind the opt-in `live-audio` feature flag (off by default), allowing lightweight compilation and headless unit testing (including headless `egui` layout/state tests) on CI runners without Vulkan/GPU drivers, X11/Wayland/AppKit/Win32 displays, audio devices, or FFmpeg development headers.
