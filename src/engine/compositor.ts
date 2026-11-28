import { evaluateComposition } from '../core/compositions';
import { clamp, getClipParamAtFrame } from '../core/keyframes';
import type { Clip, ProjectState, SceneNode } from '../core/types';

export interface CompositeOptions {
  showSafeGuides?: boolean;
  showGrid?: boolean;
  previewScale?: number;
}

const imageCache = new Map<string, HTMLImageElement>();

export function preloadAssetImages(project: ProjectState, onLoad?: () => void): void {
  for (const asset of project.assets) {
    if (!asset.src) continue;
    if (!imageCache.has(asset.src)) {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => onLoad?.();
      img.src = asset.src;
      imageCache.set(asset.src, img);
    }
  }
}

export function getCachedImage(src: string): HTMLImageElement | undefined {
  const img = imageCache.get(src);
  if (img && img.complete && img.naturalWidth > 0) return img;
  return undefined;
}

function mapBlendMode(mode: Clip['blendMode']): GlobalCompositeOperation {
  switch (mode) {
    case 'multiply':
      return 'multiply';
    case 'screen':
      return 'screen';
    case 'overlay':
      return 'overlay';
    case 'add':
      return 'lighter';
    default:
      return 'source-over';
  }
}

function computeTransitionEnvelope(clip: Clip, localFrame: number): {
  alpha: number;
  offsetX: number;
  offsetY: number;
  scaleMult: number;
  wipeProgress: number | null;
} {
  let alpha = 1;
  let offsetX = 0;
  let offsetY = 0;
  let scaleMult = 1;
  let wipeProgress: number | null = null;

  const tIn = clip.transitionIn;
  if (tIn.kind !== 'none' && tIn.kind !== 'cut' && tIn.durationFrames > 0 && localFrame < tIn.durationFrames) {
    const p = clamp(localFrame / tIn.durationFrames, 0, 1);
    const smooth = p * p * (3 - 2 * p);
    switch (tIn.kind) {
      case 'fade':
      case 'dissolve':
        alpha *= smooth;
        break;
      case 'wipe':
        wipeProgress = smooth;
        break;
      case 'slide':
      case 'push':
        offsetX += (1 - smooth) * 0.35;
        alpha *= Math.min(1, smooth * 1.4);
        break;
      case 'zoom':
        scaleMult *= 1.25 - 0.25 * smooth;
        alpha *= smooth;
        break;
    }
  }

  const tOut = clip.transitionOut;
  const remaining = clip.durationFrames - localFrame;
  if (tOut.kind !== 'none' && tOut.kind !== 'cut' && tOut.durationFrames > 0 && remaining < tOut.durationFrames) {
    const p = clamp(remaining / tOut.durationFrames, 0, 1);
    const smooth = p * p * (3 - 2 * p);
    switch (tOut.kind) {
      case 'fade':
      case 'dissolve':
        alpha *= smooth;
        break;
      case 'wipe':
        wipeProgress = smooth;
        break;
      case 'slide':
      case 'push':
        offsetX -= (1 - smooth) * 0.35;
        alpha *= Math.min(1, smooth * 1.4);
        break;
      case 'zoom':
        scaleMult *= 1 + (1 - smooth) * 0.2;
        alpha *= smooth;
        break;
    }
  }

  return { alpha, offsetX, offsetY, scaleMult, wipeProgress };
}

export function drawSceneNodes(
  ctx: CanvasRenderingContext2D,
  nodes: SceneNode[],
  width: number,
  height: number
): void {
  const scaleRef = width / 1280;
  for (const node of nodes) {
    ctx.save();
    ctx.globalAlpha = clamp(node.opacity ?? 1, 0, 1);
    const px = node.x * width;
    const py = node.y * height;

    if (node.type === 'rect' || node.type === 'bar') {
      const rw = (node.width ?? 0.1) * width;
      const rh = (node.height ?? 0.1) * height;
      if (node.fill) {
        ctx.fillStyle = node.fill;
        ctx.fillRect(px, py, rw, rh);
      }
      if (node.stroke) {
        ctx.strokeStyle = node.stroke;
        ctx.lineWidth = (node.strokeWidth ?? 1) * scaleRef;
        ctx.strokeRect(px, py, rw, rh);
      }
    } else if (node.type === 'line') {
      ctx.strokeStyle = node.stroke ?? '#FFFFFF';
      ctx.lineWidth = (node.strokeWidth ?? 2) * scaleRef;
      ctx.beginPath();
      ctx.moveTo(px, py);
      ctx.lineTo(px + (node.width ?? 0) * width, py + (node.height ?? 0) * height);
      ctx.stroke();
    } else if (node.type === 'circle') {
      ctx.beginPath();
      ctx.arc(px, py, (node.radius ?? 0.05) * width, 0, Math.PI * 2);
      if (node.fill) {
        ctx.fillStyle = node.fill;
        ctx.fill();
      }
      if (node.stroke) {
        ctx.strokeStyle = node.stroke;
        ctx.lineWidth = (node.strokeWidth ?? 1.5) * scaleRef;
        ctx.stroke();
      }
    } else if (node.type === 'text' && node.text) {
      const fontSize = Math.max(10, Math.round((node.fontSize ?? 24) * scaleRef));
      const family =
        node.fontFamily === 'mono'
          ? '"JetBrains Mono", monospace'
          : '"Plus Jakarta Sans", sans-serif';
      ctx.font = `${node.fontWeight ?? 600} ${fontSize}px ${family}`;
      ctx.fillStyle = node.fill ?? '#FFFFFF';
      ctx.textAlign = node.align ?? 'left';
      ctx.textBaseline = 'middle';
      if ('letterSpacing' in ctx && node.letterSpacing) {
        (ctx as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing = `${node.letterSpacing * scaleRef}px`;
      }
      ctx.fillText(node.text, px, py);
    } else if (node.type === 'code' && node.lines) {
      const fontSize = Math.max(11, Math.round((node.fontSize ?? 18) * scaleRef));
      const lineH = fontSize * 1.6;
      ctx.font = `400 ${fontSize}px "JetBrains Mono", monospace`;
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      node.lines.forEach((line, i) => {
        const ly = py + i * lineH;
        if (node.highlightLine === i + 1) {
          ctx.fillStyle = 'rgba(255,255,255,0.09)';
          ctx.fillRect(px - 10 * scaleRef, ly - lineH * 0.45, (node.width ?? 0.7) * width, lineH * 0.9);
        }
        ctx.fillStyle = '#5C5C5C';
        ctx.fillText(String(i + 1).padStart(2, '0'), px, ly);
        ctx.fillStyle = node.highlightLine === i + 1 ? '#FFFFFF' : '#B8B8B8';
        ctx.fillText(line, px + 34 * scaleRef, ly);
      });
    }
    ctx.restore();
  }
}

function drawTextClip(
  ctx: CanvasRenderingContext2D,
  clip: Clip,
  sequenceFrame: number,
  width: number,
  height: number
): void {
  const cfg = clip.textConfig;
  if (!cfg) return;
  const scaleRef = width / 1280;
  const fontSize = Math.max(12, Math.round(cfg.fontSize * scaleRef));
  ctx.font = `${cfg.fontWeight} ${fontSize}px "Plus Jakarta Sans", sans-serif`;
  ctx.textBaseline = 'middle';

  const cx = width * (0.5 + getClipParamAtFrame(clip, 'x', sequenceFrame));
  const cy = height * (0.5 + getClipParamAtFrame(clip, 'y', sequenceFrame));

  if (cfg.karaokeHighlight && cfg.words && cfg.words.length > 0) {
    const gap = 8 * scaleRef;
    const widths = cfg.words.map((w) => ctx.measureText(w.word).width);
    const totalW = widths.reduce((a, b) => a + b, 0) + gap * (cfg.words.length - 1);
    const padX = 18 * scaleRef;
    const padY = 12 * scaleRef;

    if (cfg.backgroundBox) {
      ctx.fillStyle = 'rgba(0, 0, 0, 0.82)';
      ctx.fillRect(cx - totalW / 2 - padX, cy - fontSize / 2 - padY, totalW + padX * 2, fontSize + padY * 2);
      ctx.strokeStyle = '#2A2A2A';
      ctx.lineWidth = 1;
      ctx.strokeRect(cx - totalW / 2 - padX, cy - fontSize / 2 - padY, totalW + padX * 2, fontSize + padY * 2);
    }

    let cursorX = cx - totalW / 2;
    ctx.textAlign = 'left';
    cfg.words.forEach((w, idx) => {
      const isActive = sequenceFrame >= w.startFrame && sequenceFrame < w.endFrame;
      const isSpoken = sequenceFrame >= w.endFrame;
      if (isActive) {
        ctx.fillStyle = '#FFFFFF';
        ctx.fillRect(cursorX - 4 * scaleRef, cy - fontSize * 0.55, widths[idx] + 8 * scaleRef, fontSize * 1.12);
        ctx.fillStyle = '#000000';
      } else {
        ctx.fillStyle = isSpoken ? '#E5E5E5' : '#808080';
      }
      ctx.fillText(w.word, cursorX, cy);
      cursorX += widths[idx] + gap;
    });
    return;
  }

  const metrics = ctx.measureText(cfg.text);
  const padX = 16 * scaleRef;
  const padY = 10 * scaleRef;
  if (cfg.backgroundBox) {
    ctx.fillStyle = 'rgba(0, 0, 0, 0.78)';
    ctx.fillRect(cx - metrics.width / 2 - padX, cy - fontSize / 2 - padY, metrics.width + padX * 2, fontSize + padY * 2);
  }
  ctx.textAlign = cfg.align;
  ctx.fillStyle = cfg.color;
  ctx.fillText(cfg.text, cx, cy);
}

/** Deterministic linear-light style compositor rendering frame `frame` onto canvas */
export function renderProjectFrame(
  ctx: CanvasRenderingContext2D,
  project: ProjectState,
  frame: number,
  width: number,
  height: number,
  options: CompositeOptions = {}
): void {
  ctx.save();
  ctx.fillStyle = '#000000';
  ctx.fillRect(0, 0, width, height);

  // Render tracks bottom-to-top (v1 first, then comp, then v2 overlay)
  const visualTracks = project.tracks
    .filter((t) => t.kind !== 'audio' && t.visible && !t.muted)
    .slice()
    .reverse();

  const hasSolo = visualTracks.some((t) => t.solo);
  const activeTracks = hasSolo ? visualTracks.filter((t) => t.solo) : visualTracks;

  for (const track of activeTracks) {
    const activeClips = project.clips.filter(
      (c) =>
        !c.disabled &&
        c.trackId === track.id &&
        frame >= c.startFrame &&
        frame < c.startFrame + c.durationFrames
    );

    for (const clip of activeClips) {
      const localFrame = frame - clip.startFrame;
      const trans = computeTransitionEnvelope(clip, localFrame);
      const opacity = clamp(getClipParamAtFrame(clip, 'opacity', frame) * trans.alpha, 0, 1);
      if (opacity <= 0.002) continue;

      ctx.save();
      ctx.globalAlpha = opacity;
      ctx.globalCompositeOperation = mapBlendMode(clip.blendMode);

      if (trans.wipeProgress !== null) {
        ctx.beginPath();
        ctx.rect(0, 0, width * trans.wipeProgress, height);
        ctx.clip();
      }

      if (clip.kind === 'comp' && clip.compConfig) {
        if (clip.compConfig.runtime !== 'browser') {
          const nodes = evaluateComposition(
            clip.compConfig.templateId,
            localFrame,
            clip.compConfig.props,
            project.config,
            clip.compConfig.customScript
          );
          drawSceneNodes(ctx, nodes, width, height);
        }
      } else if (clip.kind === 'text') {
        drawTextClip(ctx, clip, frame, width, height);
      } else if (clip.kind === 'video' || clip.kind === 'image') {
        const asset = project.assets.find((a) => a.id === clip.assetId);
        const img = asset?.src ? getCachedImage(asset.src) : undefined;

        const tx = (getClipParamAtFrame(clip, 'x', frame) + trans.offsetX) * width;
        const ty = (getClipParamAtFrame(clip, 'y', frame) + trans.offsetY) * height;
        const scale = getClipParamAtFrame(clip, 'scale', frame) * trans.scaleMult;
        const rot = (getClipParamAtFrame(clip, 'rotation', frame) * Math.PI) / 180;

        // Subtle deterministic cinema drift when playing so video clips feel alive
        const driftProgress = (clip.reversed ? clip.durationFrames - localFrame : localFrame) / Math.max(1, clip.durationFrames);
        const driftX = (driftProgress - 0.5) * 14;

        // Apply CSS filter chain for GPU-accelerated exposure/contrast/sat/blur/temp
        const fx = clip.effects;
        const brightness = clamp(1 + fx.exposure * 0.45, 0.2, 2.4);
        const contrast = clamp(fx.contrast, 0.4, 2.2);
        const saturate = clamp(fx.saturation, 0, 2.5);
        const sepia = fx.temperature > 0 ? fx.temperature * 0.35 : 0;
        const hueRotate = fx.temperature < 0 ? fx.temperature * 26 : 0;
        const blurPx = clamp(fx.blur, 0, 20);
        ctx.filter = `brightness(${brightness.toFixed(2)}) contrast(${contrast.toFixed(2)}) saturate(${saturate.toFixed(2)}) sepia(${sepia.toFixed(2)}) hue-rotate(${hueRotate.toFixed(1)}deg) blur(${blurPx.toFixed(1)}px)`;

        ctx.translate(width / 2 + tx + driftX, height / 2 + ty);
        ctx.rotate(rot);
        ctx.scale(
          scale * (clip.transform.flipX ? -1 : 1),
          scale * (clip.transform.flipY ? -1 : 1)
        );

        // Cover fit maintaining aspect ratio cleanly (for both 16:9 and 9:16 reframes)
        if (img) {
          const imgRatio = img.naturalWidth / img.naturalHeight;
          const canvasRatio = width / height;
          const overscan = 1.05;
          let drawW = width * overscan;
          let drawH = height * overscan;
          if (imgRatio > canvasRatio) {
            drawH = height * overscan;
            drawW = drawH * imgRatio;
          } else {
            drawW = width * overscan;
            drawH = drawW / imgRatio;
          }
          // Apply crop clipping
          const cropL = clip.transform.cropLeft * drawW;
          const cropR = clip.transform.cropRight * drawW;
          const cropT = clip.transform.cropTop * drawH;
          const cropB = clip.transform.cropBottom * drawH;
          ctx.beginPath();
          ctx.rect(-drawW / 2 + cropL, -drawH / 2 + cropT, drawW - cropL - cropR, drawH - cropT - cropB);
          ctx.clip();
          ctx.drawImage(img, -drawW / 2, -drawH / 2, drawW, drawH);

          // Glitch horizontal slice pass if enabled
          if (fx.glitch > 0.05) {
            const slices = Math.ceil(fx.glitch * 8);
            for (let s = 0; s < slices; s++) {
              const seed = Math.sin((localFrame + s * 13) * 12.9898) * 43758.5453;
              const frac = seed - Math.floor(seed);
              const sy = -drawH / 2 + frac * drawH;
              const sh = drawH * 0.035;
              const shift = (frac - 0.5) * 42 * fx.glitch;
              ctx.drawImage(
                img,
                0,
                frac * img.naturalHeight,
                img.naturalWidth,
                img.naturalHeight * 0.035,
                -drawW / 2 + shift,
                sy,
                drawW,
                sh
              );
            }
          }
        } else {
          // Clean dark placeholder while image loads
          ctx.fillStyle = '#121212';
          ctx.fillRect(-width / 2, -height / 2, width, height);
          ctx.strokeStyle = '#2A2A2A';
          ctx.strokeRect(-width / 2 + 1, -height / 2 + 1, width - 2, height - 2);
        }

        ctx.filter = 'none';
        ctx.restore();

        // Post-pass: Vignette + subtle film grain
        if (fx.vignette > 0.01) {
          ctx.save();
          const grad = ctx.createRadialGradient(
            width / 2,
            height / 2,
            Math.min(width, height) * 0.25,
            width / 2,
            height / 2,
            Math.max(width, height) * 0.72
          );
          grad.addColorStop(0, 'rgba(0,0,0,0)');
          grad.addColorStop(1, `rgba(0,0,0,${clamp(fx.vignette * 0.85, 0, 0.85).toFixed(2)})`);
          ctx.fillStyle = grad;
          ctx.fillRect(0, 0, width, height);
          ctx.restore();
        }

        if (fx.glow > 0.05) {
          ctx.save();
          ctx.globalCompositeOperation = 'screen';
          ctx.fillStyle = `rgba(255,255,255,${(fx.glow * 0.12).toFixed(3)})`;
          ctx.fillRect(0, 0, width, height);
          ctx.restore();
        }
        continue;
      }

      ctx.restore();
    }
  }

  // Optional Rule-of-Thirds & Precision Grid
  if (options.showGrid) {
    ctx.save();
    ctx.strokeStyle = 'rgba(236,234,228,0.14)';
    ctx.lineWidth = 1;
    for (let i = 1; i < 3; i++) {
      const gx = Math.round((width * i) / 3) + 0.5;
      const gy = Math.round((height * i) / 3) + 0.5;
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, height);
      ctx.moveTo(0, gy);
      ctx.lineTo(width, gy);
      ctx.stroke();
    }
    ctx.restore();
  }

  // Optional Action/Title Safe Guides (hairline broadcast overlay)
  if (options.showSafeGuides) {
    ctx.save();
    ctx.strokeStyle = 'rgba(48,164,150,0.45)';
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.strokeRect(width * 0.05, height * 0.05, width * 0.9, height * 0.9);
    ctx.strokeStyle = 'rgba(236,234,228,0.32)';
    ctx.strokeRect(width * 0.1, height * 0.1, width * 0.8, height * 0.8);
    // Center crosshair
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.moveTo(width / 2 - 12, height / 2);
    ctx.lineTo(width / 2 + 12, height / 2);
    ctx.moveTo(width / 2, height / 2 - 12);
    ctx.lineTo(width / 2, height / 2 + 12);
    ctx.stroke();
    ctx.restore();
  }

  ctx.restore();
}
