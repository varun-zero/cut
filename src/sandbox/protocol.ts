export const SANDBOX_CHANNEL = 'cut-sandbox-v1' as const;

export type CompRuntimeMode = 'browser' | 'canvas';

export interface SandboxVideoConfig {
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
}

export type SandboxHostToFrameMessage =
  | {
      channel: typeof SANDBOX_CHANNEL;
      sessionId: string;
      type: 'MOUNT';
      compiledJs: string;
      tailwindCss: string;
      customCss: string;
      frame: number;
      props: Record<string, unknown>;
      config: SandboxVideoConfig;
      transparent: boolean;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      sessionId: string;
      type: 'SEEK_FRAME';
      frame: number;
      props: Record<string, unknown>;
      config: SandboxVideoConfig;
    };

export type SandboxFrameToHostMessage =
  | {
      channel: typeof SANDBOX_CHANNEL;
      sessionId: string;
      type: 'READY';
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      sessionId: string;
      type: 'MOUNTED';
      componentName: string;
      frame: number;
      renderMs: number;
      animCount: number;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      sessionId: string;
      type: 'FRAME_RENDERED';
      frame: number;
      renderMs: number;
      animCount: number;
    }
  | {
      channel: typeof SANDBOX_CHANNEL;
      sessionId: string;
      type: 'ERROR';
      phase: 'mount' | 'render' | 'runtime';
      message: string;
    };

export interface CompileCompositionRequest {
  code: string;
  css?: string;
}

export type CompileCompositionResponse =
  | {
      ok: true;
      compiledJs: string;
      tailwindCss: string;
      customCss: string;
      compileMs: number;
      candidateCount: number;
    }
  | {
      ok: false;
      error: string;
      line?: number;
      column?: number;
    };

export function createSandboxSessionId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
    const bytes = new Uint8Array(12);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
  }
  return `cut_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

export function isValidSandboxFrameMessage(
  data: unknown,
  expectedSessionId: string
): data is SandboxFrameToHostMessage {
  if (!data || typeof data !== 'object') return false;
  const obj = data as Record<string, unknown>;
  if (obj.channel !== SANDBOX_CHANNEL) return false;
  if (obj.sessionId !== expectedSessionId) return false;
  return (
    obj.type === 'READY' ||
    obj.type === 'MOUNTED' ||
    obj.type === 'FRAME_RENDERED' ||
    obj.type === 'ERROR'
  );
}

/**
 * Extracts potential Tailwind CSS utility class candidates from TSX/JSX source
 * (handles className="...", className={`...`}, clsx(...), arbitrary [...] values,
 * responsive/state variants, and color/opacity modifiers).
 */
export function extractTailwindCandidates(source: string): string[] {
  const candidates = new Set<string>();
  // Match string literals and template chunks
  const literalRegex = /(["'`])((?:\\.|(?!\1)[^\\])*?)\1/g;
  let m: RegExpExecArray | null;
  while ((m = literalRegex.exec(source)) !== null) {
    const raw = m[2];
    // Strip ${...} interpolation markers inside template literals while preserving surrounding classes
    const cleaned = raw.replace(/\$\{[^}]*\}/g, ' ');
    const tokens = cleaned.split(/[\s,;]+/);
    for (const tok of tokens) {
      if (!tok || tok.length > 96) continue;
      if (/^[!@-]?[a-zA-Z0-9_\-/:.[\]()%#]+$/.test(tok)) {
        candidates.add(tok);
      }
    }
  }
  return Array.from(candidates);
}
