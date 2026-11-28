import React, { useState } from 'react';
import { Download, X } from 'lucide-react';
import type { ProjectState } from '../core/types';
import {
  exportCurrentFramePng,
  exportProjectJson,
  exportProjectOtio,
  exportViaServerFfmpeg,
  exportVideoWebM,
} from '../engine/exporter';

interface ExportModalProps {
  open: boolean;
  project: ProjectState;
  onClose: () => void;
}

type ExportPresetId = 'mp4-ffmpeg' | 'webm-1080p' | 'webm-shorts' | 'png-frame' | 'otio' | 'json';

const PRESETS: Array<{ id: ExportPresetId; title: string; spec: string }> = [
  { id: 'mp4-ffmpeg', title: 'H.264 MP4 (FFmpeg Server)', spec: '1280×720 · libx264 · yuv420p' },
  { id: 'webm-1080p', title: 'YouTube 1080p WebM', spec: '1280×720 · VP9 · 30 fps' },
  { id: 'webm-shorts', title: 'Shorts / Reels 9:16 WebM', spec: '540×960 · VP9 · 30 fps' },
  { id: 'png-frame', title: 'Current Frame PNG', spec: 'Lossless still at playhead' },
  { id: 'otio', title: 'OpenTimelineIO (.otio)', spec: 'Premiere / Resolve interchange' },
  { id: 'json', title: 'CUT Project (.cut.json)', spec: 'Git-diffable schema v1.0' },
];

export const ExportModal: React.FC<ExportModalProps> = ({ open, project, onClose }) => {
  const [preset, setPreset] = useState<ExportPresetId>('mp4-ffmpeg');
  const [progress, setProgress] = useState<number | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  if (!open) return null;

  const handleRunExport = async () => {
    setErrorMessage(null);
    setStatusMessage(null);
    setProgress(5);
    try {
      if (preset === 'png-frame') {
        exportCurrentFramePng(project, project.playheadFrame);
        setProgress(100);
        setStatusMessage(`Saved PNG still at frame ${project.playheadFrame}.`);
      } else if (preset === 'json') {
        exportProjectJson(project);
        setProgress(100);
        setStatusMessage('Saved git-diffable .cut.json project.');
      } else if (preset === 'otio') {
        exportProjectOtio(project);
        setProgress(100);
        setStatusMessage('Saved OpenTimelineIO (.otio) interchange timeline.');
      } else if (preset === 'webm-1080p') {
        await exportVideoWebM(project, {
          width: 1280,
          height: 720,
          fps: 30,
          onProgress: setProgress,
        });
        setStatusMessage('Exported WebM video.');
      } else if (preset === 'webm-shorts') {
        await exportVideoWebM(project, {
          width: 540,
          height: 960,
          fps: 30,
          onProgress: setProgress,
        });
        setStatusMessage('Exported 9:16 vertical WebM.');
      } else if (preset === 'mp4-ffmpeg') {
        const res = await exportViaServerFfmpeg(project, {
          width: 1280,
          height: 720,
          onProgress: setProgress,
        });
        setStatusMessage(`Encoded ${res.filename} (${Math.round(res.bytes / 1024)} KB) via FFmpeg.`);
      }
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : 'Export failed');
      setProgress(null);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Export Project"
      onClick={onClose}
      className="fixed inset-0 z-50 bg-[var(--backdrop)] backdrop-blur-[8px] flex items-center justify-center p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-lg bg-[var(--panel)] border border-[var(--line)] rounded-[var(--r-lg)] flex flex-col overflow-hidden"
      >
        <div className="h-10 px-4 flex items-center justify-between">
          <h2 className="text-sm font-semibold text-[var(--text)]">Export</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close export modal"
            className="w-7 h-7 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] flex items-center justify-center text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            <X className="w-4 h-4" strokeWidth={1.75} />
          </button>
        </div>

        <div className="px-4 pb-4 pt-1 space-y-1.5">
          {PRESETS.map((item) => {
            const selected = preset === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => {
                  setPreset(item.id);
                  setStatusMessage(null);
                  setErrorMessage(null);
                  setProgress(null);
                }}
                className={`w-full px-3 py-2.5 rounded-[var(--r-md)] border text-left flex items-center justify-between gap-3 transition-colors duration-[120ms] ${
                  selected
                    ? 'bg-[var(--raised-2)] border-[var(--line)] text-[var(--text)]'
                    : 'bg-[var(--raised)] border-transparent text-[var(--text-dim)] hover:bg-[var(--raised-2)] hover:text-[var(--text)]'
                }`}
              >
                <span className="text-xs font-medium">{item.title}</span>
                <span className="text-[11px] font-mono text-[var(--text-dim)]">{item.spec}</span>
              </button>
            );
          })}

          {progress !== null && (
            <div className="pt-2 space-y-1">
              <div className="h-1.5 w-full bg-[var(--raised-2)] rounded-[var(--r-full)] overflow-hidden">
                <div
                  className="h-full bg-[var(--accent)] rounded-[var(--r-full)] transition-[width] duration-[120ms]"
                  style={{ width: `${progress}%` }}
                />
              </div>
              <div className="text-[11px] font-mono tabular-nums text-[var(--text-dim)]">
                {progress}%
              </div>
            </div>
          )}

          {statusMessage && (
            <div className="pt-1 text-xs font-mono text-[var(--text)]">{statusMessage}</div>
          )}
          {errorMessage && (
            <div className="pt-1 text-xs font-mono text-[var(--text-dim)]">{errorMessage}</div>
          )}
        </div>

        <div className="px-4 py-3 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="h-8 px-3.5 rounded-[var(--r-md)] bg-[var(--raised)] hover:bg-[var(--raised-2)] text-xs text-[var(--text-dim)] hover:text-[var(--text)] transition-colors duration-[120ms]"
          >
            Close
          </button>
          <button
            type="button"
            onClick={handleRunExport}
            className="h-8 px-4 rounded-[var(--r-md)] bg-[var(--accent)] hover:bg-[var(--accent-hover)] text-[var(--on-accent)] text-xs font-semibold flex items-center gap-1.5 transition-colors duration-[120ms]"
          >
            <Download className="w-3.5 h-3.5" strokeWidth={1.75} />
            <span>Start export</span>
          </button>
        </div>
      </div>
    </div>
  );
};
