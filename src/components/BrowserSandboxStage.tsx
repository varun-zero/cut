import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  SANDBOX_CHANNEL,
  createSandboxSessionId,
  isValidSandboxFrameMessage,
  type CompileCompositionResponse,
  type SandboxHostToFrameMessage,
  type SandboxVideoConfig,
} from '../sandbox/protocol';
import { buildSandboxSrcDoc } from '../sandbox/srcDoc';

export interface SandboxStatusInfo {
  status: 'loading' | 'compiling' | 'ready' | 'error';
  error: string | null;
  compileMs?: number;
  renderMs?: number;
  animCount?: number;
  componentName?: string;
}

interface BrowserSandboxStageProps {
  code: string;
  css?: string;
  frame: number;
  props: Record<string, unknown>;
  config: SandboxVideoConfig;
  transparent?: boolean;
  title?: string;
  className?: string;
  testId?: string;
  onStatusChange?: (info: SandboxStatusInfo) => void;
}

// Module-level caches so workspace switches and timeline overlays mount instantaneously
let runtimeBundlePromise: Promise<string> | null = null;
const compileCache = new Map<string, Extract<CompileCompositionResponse, { ok: true }>>();
const MAX_COMPILE_CACHE = 48;

function fetchRuntimeBundle(): Promise<string> {
  if (!runtimeBundlePromise) {
    runtimeBundlePromise = fetch('/api/sandbox/runtime-bundle')
      .then((r) => r.json())
      .then((json: { ok: boolean; bundle?: string; error?: string }) => {
        if (!json.ok || !json.bundle) {
          throw new Error(json.error || 'Failed to load browser sandbox runtime.');
        }
        return json.bundle;
      })
      .catch((err) => {
        runtimeBundlePromise = null;
        throw err;
      });
  }
  return runtimeBundlePromise;
}

async function compileCodeCached(
  code: string,
  css: string
): Promise<CompileCompositionResponse> {
  const key = `${code}\0${css}`;
  const cached = compileCache.get(key);
  if (cached) return cached;

  const resp = await fetch('/api/sandbox/compile', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ code, css }),
  });
  const data = (await resp.json()) as CompileCompositionResponse;
  if (data.ok) {
    if (compileCache.size >= MAX_COMPILE_CACHE) {
      const oldest = compileCache.keys().next().value;
      if (oldest !== undefined) compileCache.delete(oldest);
    }
    compileCache.set(key, data);
  }
  return data;
}

export const BrowserSandboxStage: React.FC<BrowserSandboxStageProps> = ({
  code,
  css = '',
  frame,
  props,
  config,
  transparent = false,
  title = 'CUT Browser Composition Sandbox',
  className = '',
  testId = 'browser-sandbox-iframe',
  onStatusChange,
}) => {
  const sessionId = useMemo(() => createSandboxSessionId(), []);
  const iframeRef = useRef<HTMLIFrameElement | null>(null);

  const [runtimeBundle, setRuntimeBundle] = useState<string | null>(null);
  const [iframeReady, setIframeReady] = useState(false);
  const [compiled, setCompiled] = useState<Extract<CompileCompositionResponse, { ok: true }> | null>(
    null
  );
  const [compileVersion, setCompileVersion] = useState(0);
  const [statusInfo, setStatusInfo] = useState<SandboxStatusInfo>({
    status: 'loading',
    error: null,
  });

  const latestFrameRef = useRef(frame);
  latestFrameRef.current = frame;
  const latestPropsRef = useRef(props);
  latestPropsRef.current = props;
  const latestConfigRef = useRef(config);
  latestConfigRef.current = config;
  const onStatusRef = useRef(onStatusChange);
  onStatusRef.current = onStatusChange;
  const mountedRef = useRef(false);

  const emitStatus = (next: SandboxStatusInfo) => {
    setStatusInfo(next);
    onStatusRef.current?.(next);
  };

  // 1. Fetch cached self-contained browser runtime bundle once
  useEffect(() => {
    let alive = true;
    fetchRuntimeBundle()
      .then((bundle) => {
        if (alive) setRuntimeBundle(bundle);
      })
      .catch((err) => {
        if (alive) {
          emitStatus({
            status: 'error',
            error: err instanceof Error ? err.message : 'Failed to load sandbox runtime',
          });
        }
      });
    return () => {
      alive = false;
    };
  }, []);

  // 2. Build strict CSP srcdoc once runtime bundle is available
  const srcDoc = useMemo(() => {
    if (!runtimeBundle) return '';
    return buildSandboxSrcDoc({
      sessionId,
      runtimeBundle,
      width: config.width,
      height: config.height,
      transparent,
    });
    // Intentionally keep iframe alive across width/height updates (handled via postMessage config)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [runtimeBundle, sessionId, transparent]);

  // 3. Strict postMessage bridge verifying event.source and sessionId
  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      const win = iframeRef.current?.contentWindow;
      if (!win || event.source !== win) return;
      if (!isValidSandboxFrameMessage(event.data, sessionId)) return;

      const msg = event.data;
      if (msg.type === 'READY') {
        setIframeReady(true);
      } else if (msg.type === 'MOUNTED') {
        mountedRef.current = true;
        emitStatus({
          status: 'ready',
          error: null,
          renderMs: msg.renderMs,
          animCount: msg.animCount,
          componentName: msg.componentName,
        });
      } else if (msg.type === 'FRAME_RENDERED') {
        setStatusInfo((prev) => ({
          ...prev,
          status: 'ready',
          error: null,
          renderMs: msg.renderMs,
          animCount: msg.animCount,
        }));
      } else if (msg.type === 'ERROR') {
        emitStatus({
          status: 'error',
          error: msg.message,
        });
      }
    };

    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, [sessionId]);

  // 4. Compile TSX + Tailwind v4 CSS via /api/sandbox/compile (cached + debounced on live edits)
  useEffect(() => {
    let cancelled = false;
    const cacheKey = `${code}\0${css}`;
    const isCached = compileCache.has(cacheKey);
    const delayMs = isCached ? 0 : 120;

    if (!isCached) {
      emitStatus({ status: 'compiling', error: null });
    }

    const timer = window.setTimeout(() => {
      compileCodeCached(code, css)
        .then((res) => {
          if (cancelled) return;
          if (!res.ok) {
            const loc = res.line ? ` (line ${res.line})` : '';
            emitStatus({
              status: 'error',
              error: `${res.error}${loc}`,
            });
            return;
          }
          setCompiled(res);
          setCompileVersion((v) => v + 1);
          setStatusInfo((prev) => ({ ...prev, compileMs: res.compileMs }));
        })
        .catch((err) => {
          if (cancelled) return;
          emitStatus({
            status: 'error',
            error: err instanceof Error ? err.message : 'Compilation request failed',
          });
        });
    }, delayMs);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [code, css]);

  // 5. Mount compiled module into live iframe whenever compiled bundle or iframe readiness changes
  useEffect(() => {
    if (!iframeReady || !compiled) return;
    const win = iframeRef.current?.contentWindow;
    if (!win) return;

    const msg: SandboxHostToFrameMessage = {
      channel: SANDBOX_CHANNEL,
      sessionId,
      type: 'MOUNT',
      compiledJs: compiled.compiledJs,
      tailwindCss: compiled.tailwindCss,
      customCss: compiled.customCss,
      frame: latestFrameRef.current,
      props: latestPropsRef.current,
      config: latestConfigRef.current,
      transparent,
    };
    win.postMessage(msg, '*');
  }, [iframeReady, compiled, compileVersion, sessionId, transparent]);

  // 6. Fast, zero-reload rAF-coalesced frame & prop seeking via postMessage
  useEffect(() => {
    if (!iframeReady || !mountedRef.current) return;
    const rafId = window.requestAnimationFrame(() => {
      const win = iframeRef.current?.contentWindow;
      if (!win) return;
      const msg: SandboxHostToFrameMessage = {
        channel: SANDBOX_CHANNEL,
        sessionId,
        type: 'SEEK_FRAME',
        frame,
        props,
        config,
      };
      win.postMessage(msg, '*');
    });
    return () => window.cancelAnimationFrame(rafId);
  }, [iframeReady, frame, props, config, sessionId]);

  return (
    <div
      data-sandbox-status={statusInfo.status}
      data-frame={frame}
      className={`relative overflow-hidden ${className}`}
    >
      {srcDoc ? (
        <iframe
          ref={iframeRef}
          title={title}
          data-testid={testId}
          data-sandbox-status={statusInfo.status}
          data-frame={frame}
          sandbox="allow-scripts"
          srcDoc={srcDoc}
          className="w-full h-full block border-0 bg-transparent pointer-events-none"
        />
      ) : (
        <div className="w-full h-full flex items-center justify-center bg-[var(--surface-bg)] text-[11px] font-mono text-[var(--text-tertiary)]">
          Initializing sandbox…
        </div>
      )}
    </div>
  );
};
