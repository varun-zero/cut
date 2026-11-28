import test from 'node:test';
import assert from 'node:assert/strict';
import {
  SANDBOX_CHANNEL,
  extractTailwindCandidates,
  isValidSandboxFrameMessage,
} from './protocol';
import { buildSandboxSrcDoc, escapeInlineScript } from './srcDoc';
import { compileBrowserComposition, getSandboxRuntimeBundle } from './sandboxCompiler';

test('extractTailwindCandidates parses static, template-literal, and arbitrary Tailwind tokens', () => {
  const src = `
    export default function Demo() {
      const cls = \`flex flex-col bg-gradient-to-r from-cyan-400/80 to-fuchsia-500 bg-clip-text text-transparent backdrop-blur-xl rounded-[24px] p-8\`;
      return <div className={cls}>Hello</div>;
    }
  `;
  const tokens = extractTailwindCandidates(src);
  assert.ok(tokens.includes('bg-gradient-to-r'));
  assert.ok(tokens.includes('from-cyan-400/80'));
  assert.ok(tokens.includes('bg-clip-text'));
  assert.ok(tokens.includes('text-transparent'));
  assert.ok(tokens.includes('backdrop-blur-xl'));
  assert.ok(tokens.includes('rounded-[24px]'));
});

test('buildSandboxSrcDoc enforces strict CSP and escapes script breakouts', () => {
  const html = buildSandboxSrcDoc({
    sessionId: 'sess_123',
    runtimeBundle: 'console.log("</script><img src=x onerror=alert(1)>");',
    width: 1920,
    height: 1080,
  });
  assert.ok(html.includes("connect-src 'none'"), 'CSP blocks network exfiltration');
  assert.ok(html.includes("frame-src 'none'"), 'CSP blocks nested frames');
  assert.ok(html.includes("object-src 'none'"), 'CSP blocks plugins');
  assert.ok(html.includes("base-uri 'none'"), 'CSP blocks base URI hijacking');
  assert.ok(!html.includes('</script><img'), 'inline script closing tag escaped');
  assert.equal(escapeInlineScript('</SCRIPT>'), '<\\/SCRIPT>');
});

test('isValidSandboxFrameMessage enforces channel and sessionId matching', () => {
  assert.equal(
    isValidSandboxFrameMessage(
      { channel: SANDBOX_CHANNEL, sessionId: 'abc', type: 'READY' },
      'abc'
    ),
    true
  );
  assert.equal(
    isValidSandboxFrameMessage(
      { channel: SANDBOX_CHANNEL, sessionId: 'wrong', type: 'READY' },
      'abc'
    ),
    false
  );
  assert.equal(
    isValidSandboxFrameMessage({ channel: 'other', sessionId: 'abc', type: 'READY' }, 'abc'),
    false
  );
});

test('compileBrowserComposition compiles real React TSX + Tailwind v4 CSS and catches syntax errors', async () => {
  const ok = await compileBrowserComposition({
    code: `
      import React from "react";
      import { AbsoluteFill, useCurrentFrame } from "remotion";
      import { motion } from "motion/react";
      export default function Card({ title = "CUT" }: { title?: string }) {
        const frame = useCurrentFrame();
        return (
          <AbsoluteFill className="bg-slate-950 flex items-center justify-center">
            <motion.div className="px-8 py-6 rounded-3xl bg-gradient-to-r from-cyan-400 to-violet-500 text-white font-black">
              {title} #{frame}
            </motion.div>
          </AbsoluteFill>
        );
      }
    `,
    css: '@keyframes glow { from { opacity: 0.4; } to { opacity: 1; } }</style><script>bad()</script>',
  });

  assert.equal(ok.ok, true);
  if (ok.ok) {
    assert.ok(ok.compiledJs.includes('createElement'), 'TSX lowered to React createElement');
    assert.ok(ok.compiledJs.includes('require("motion/react")'), 'motion/react import preserved');
    assert.ok(ok.tailwindCss.includes('bg-slate-950'), 'real Tailwind v4 CSS compiled');
    assert.ok(ok.tailwindCss.includes('rounded-3xl'), 'rounded-3xl utility compiled');
    assert.ok(!ok.customCss.includes('</style>'), 'custom CSS breakout escaped');
  }

  const bad = await compileBrowserComposition({
    code: 'export default function Broken() { return <div><span></div>; }',
  });
  assert.equal(bad.ok, false);
  if (!bad.ok) {
    assert.ok(bad.error.length > 0);
  }

  const huge = await compileBrowserComposition({
    code: 'a'.repeat(210_000),
  });
  assert.equal(huge.ok, false);
});

test('getSandboxRuntimeBundle builds a self-contained browser IIFE with React, Motion, and Lucide', async () => {
  const bundle = await getSandboxRuntimeBundle();
  assert.ok(bundle.length > 50_000, 'bundled runtime contains real React/Motion/Lucide');
  assert.ok(bundle.includes('cut-sandbox-v1'), 'runtime includes CUT sandbox channel');
});
