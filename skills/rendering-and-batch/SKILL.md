---
name: cut-rendering-and-batch
description: Render deterministic video, stills, alpha codecs, image sequences, batch CSV/JSON datasets, and HTTP render server jobs with CUT CLI and cut-server.
---

# CUT Rendering & Batch Pipeline Skill

## 1. CLI Rendering (`cut render` & `cut still`)
- Single MP4 (YouTube 1080p preset):
  `cut render src/index.tsx --preset youtube --output out/video.mp4`
- Vertical 9:16 Shorts/Reels/TikTok:
  `cut render src/index.tsx --composition TikTokCaptions --preset tiktok --output out/short.mp4`
- Transparent WebM (VP9 + alpha) or ProRes 4444:
  `cut render src/index.tsx --codec vp9 --transparent --pixel-format yuva420p --output out/overlay.webm`
  `cut render src/index.tsx --codec prores4444 --transparent --output out/master.mov`
- Frame range, stride, and `.env` injection:
  `cut render src/index.tsx --frames 0-89 --every-nth-frame 2 --concurrency 8 --env-file .env --output out/preview.mp4`
- Deterministic still (PNG, JPEG, TIFF, EXR, WebP):
  `cut still src/index.tsx --frame 15 --props '{"title":"Launch"}' --output out/thumb.png`

## 2. Batch Data-Driven Rendering
Provide a CSV or JSON rows file via `--batch-data` to render N deterministic outputs from one template:
```bash
cut render src/index.tsx \
  --batch-data campaigns.csv \
  --cache-dir .cut/cache \
  --output out/batch/
```
Each row merges into `defaultProps`, shares the content-addressed `RenderCache`, and outputs deterministic SHA-256 digests per artifact.

## 3. Self-Hosted Render Server (`cut serve`)
Start the Axum job queue with Bearer auth, SSE/WebSocket progress streaming, HMAC-SHA256 signed webhooks, and S3-compatible uploads:
```bash
cut serve --bind 127.0.0.1:8080 --concurrency 4 --api-token "$CUT_API_TOKEN" --webhook-secret "$CUT_WEBHOOK_SECRET"
```
Endpoints:
- `POST /api/v1/jobs` — enqueue composition or timeline render
- `GET /api/v1/jobs/{id}` — inspect status, progress, SHA-256, output URL
- `GET /api/v1/jobs/{id}/events` — SSE progress stream (`/ws` for WebSocket)
- `POST /api/v1/jobs/{id}/cancel` — cancel in-flight job cleanly

## 4. Diagnostics & Benchmarking
- `cut doctor --json` — check CPU threads, FFmpeg/ffprobe, LGPL/BSD codecs, GPU/GUI features.
- `cut benchmark --frames 60 --width 1280 --height 720` — deterministic throughput check.
- `cut init ./my-video --template tiktok-captions` — scaffold any of the 13 built-in templates.
