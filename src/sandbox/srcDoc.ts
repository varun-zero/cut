export interface BuildSandboxSrcDocOptions {
  sessionId: string;
  runtimeBundle: string;
  width: number;
  height: number;
  transparent?: boolean;
}

/**
 * Escapes any closing `</script` sequences inside an inline script payload so
 * untrusted or bundled strings can never break out of the surrounding `<script>` tag.
 */
export function escapeInlineScript(js: string): string {
  return js.replace(/<\/(script)/gi, '<\\/$1');
}

/**
 * Builds the isolated `srcdoc` HTML document loaded inside `<iframe sandbox="allow-scripts">`.
 * - Enforces a strict Content Security Policy blocking network exfiltration (`connect-src 'none'`),
 *   nested frames (`frame-src 'none'`), plugins (`object-src 'none'`), and base-URI hijacking.
 * - Keeps the iframe on an opaque null origin (no `allow-same-origin`).
 * - Mounts a logical composition stage (`width` x `height`) scaled cleanly to fit the viewport.
 */
export function buildSandboxSrcDoc({
  sessionId,
  runtimeBundle,
  width,
  height,
  transparent = false,
}: BuildSandboxSrcDocOptions): string {
  const safeW = Math.max(64, Math.min(7680, Math.round(width)));
  const safeH = Math.max(64, Math.min(4320, Math.round(height)));
  const safeSessionJson = escapeInlineScript(JSON.stringify(String(sessionId)));
  const safeBundle = escapeInlineScript(runtimeBundle);
  const bg = transparent ? 'transparent' : '#09090b';

  const csp = [
    "default-src 'none'",
    "script-src 'unsafe-inline' 'unsafe-eval'",
    "style-src 'unsafe-inline'",
    "img-src data: blob: https:",
    "font-src data:",
    "connect-src 'none'",
    "frame-src 'none'",
    "object-src 'none'",
    "base-uri 'none'",
  ].join('; ');

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta http-equiv="Content-Security-Policy" content="${csp}" />
<style id="cut-base-css">
  *, *::before, *::after { box-sizing: border-box; }
  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: ${bg};
    color: #f8fafc;
    font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", Roboto, sans-serif;
    -webkit-font-smoothing: antialiased;
  }
  #cut-stage {
    position: absolute;
    left: 50%;
    top: 50%;
    width: ${safeW}px;
    height: ${safeH}px;
    transform-origin: center center;
    transform: translate(-50%, -50%) scale(1);
    overflow: hidden;
  }
</style>
<style id="cut-tailwind-css"></style>
<style id="cut-custom-css"></style>
</head>
<body>
<div id="cut-stage"></div>
<script>window.__CUT_SANDBOX_SESSION__ = ${safeSessionJson};</script>
<script>${safeBundle}</script>
</body>
</html>`;
}
