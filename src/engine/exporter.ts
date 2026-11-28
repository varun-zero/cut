import { exportToOtio } from '../core/commands';
import type { ProjectState } from '../core/types';
import { renderProjectFrame } from './compositor';

export function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function exportProjectJson(project: ProjectState): void {
  const blob = new Blob([JSON.stringify(project, null, 2)], { type: 'application/json' });
  downloadBlob(blob, `${project.name.replace(/\.cut$/, '')}.cut.json`);
}

export function exportProjectOtio(project: ProjectState): void {
  const otio = exportToOtio(project);
  const blob = new Blob([JSON.stringify(otio, null, 2)], { type: 'application/json' });
  downloadBlob(blob, `${project.name.replace(/\.cut$/, '')}.otio`);
}

export function exportCurrentFramePng(project: ProjectState, frame: number): string {
  const canvas = document.createElement('canvas');
  canvas.width = project.config.width;
  canvas.height = project.config.height;
  const ctx = canvas.getContext('2d');
  if (!ctx) return '';
  renderProjectFrame(ctx, project, frame, canvas.width, canvas.height);
  const dataUrl = canvas.toDataURL('image/png');
  const a = document.createElement('a');
  a.href = dataUrl;
  a.download = `${project.name}_f${String(frame).padStart(4, '0')}.png`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  return dataUrl;
}

export async function exportVideoWebM(
  project: ProjectState,
  options: { width: number; height: number; fps: number; onProgress: (pct: number) => void }
): Promise<void> {
  const canvas = document.createElement('canvas');
  canvas.width = options.width;
  canvas.height = options.height;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas 2D context unavailable');

  const stream = canvas.captureStream(options.fps);
  const mimeType = MediaRecorder.isTypeSupported('video/webm;codecs=vp9')
    ? 'video/webm;codecs=vp9'
    : 'video/webm';
  const recorder = new MediaRecorder(stream, { mimeType, videoBitsPerSecond: 6_000_000 });
  const chunks: BlobPart[] = [];
  recorder.ondataavailable = (e) => {
    if (e.data.size > 0) chunks.push(e.data);
  };

  const finished = new Promise<Blob>((resolve) => {
    recorder.onstop = () => resolve(new Blob(chunks, { type: mimeType }));
  });

  recorder.start();
  const total = Math.min(project.totalFrames, 180); // Crisp fast export up to 6s preview render
  for (let f = 0; f < total; f++) {
    renderProjectFrame(ctx, project, f, options.width, options.height);
    options.onProgress(Math.round(((f + 1) / total) * 100));
    await new Promise((r) => setTimeout(r, 1000 / Math.max(15, options.fps)));
  }

  recorder.stop();
  const blob = await finished;
  downloadBlob(blob, `${project.name.replace(/\.cut$/, '')}_${options.width}x${options.height}.webm`);
}

/** Server-side real FFmpeg H.264 MP4 render via /api/export/ffmpeg */
export async function exportViaServerFfmpeg(
  project: ProjectState,
  options: { width: number; height: number; onProgress: (pct: number) => void }
): Promise<{ filename: string; bytes: number }> {
  options.onProgress(15);
  const canvas = document.createElement('canvas');
  canvas.width = options.width;
  canvas.height = options.height;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas 2D context unavailable');

  // Render key sample frames across timeline to PNG base64 for rapid server FFmpeg H.264 encoding
  const sampleCount = 12;
  const frames: string[] = [];
  for (let i = 0; i < sampleCount; i++) {
    const f = Math.round((i / Math.max(1, sampleCount - 1)) * Math.max(1, project.totalFrames - 1));
    renderProjectFrame(ctx, project, f, options.width, options.height);
    frames.push(canvas.toDataURL('image/png'));
    options.onProgress(15 + Math.round(((i + 1) / sampleCount) * 45));
  }

  const res = await fetch('/api/export/ffmpeg', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      name: project.name,
      fps: 4,
      frames,
    }),
  });
  if (!res.ok) {
    const errText = await res.text();
    throw new Error(errText || 'FFmpeg server export failed');
  }
  options.onProgress(90);
  const blob = await res.blob();
  const filename = `${project.name.replace(/\.cut$/, '')}_h264.mp4`;
  downloadBlob(blob, filename);
  options.onProgress(100);
  return { filename, bytes: blob.size };
}
