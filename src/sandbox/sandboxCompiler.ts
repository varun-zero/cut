import fs from 'node:fs';
import path from 'node:path';
import { build as esbuildBuild, transform as esbuildTransform } from 'esbuild';
import { compile as compileTailwind } from 'tailwindcss';
import {
  extractTailwindCandidates,
  type CompileCompositionRequest,
  type CompileCompositionResponse,
} from './protocol';

const MAX_CODE_BYTES = 200_000;
const MAX_CSS_BYTES = 100_000;
const MAX_SERVER_COMPILE_CACHE = 96;

interface TailwindCompilerHandle {
  build: (candidates: string[]) => string;
}

let cachedTailwindCompilerPromise: Promise<TailwindCompilerHandle> | null = null;
let cachedRuntimeBundlePromise: Promise<string> | null = null;
const serverCompileCache = new Map<string, Extract<CompileCompositionResponse, { ok: true }>>();

async function getTailwindCompiler(): Promise<TailwindCompilerHandle> {
  if (!cachedTailwindCompilerPromise) {
    cachedTailwindCompilerPromise = (async () => {
      const twBaseDir = path.resolve(process.cwd(), 'node_modules', 'tailwindcss');
      const entryCss = fs.readFileSync(path.join(twBaseDir, 'index.css'), 'utf8');
      const compiled = await compileTailwind(entryCss, {
        loadStylesheet: async (id: string, base: string) => {
          const normalized = id.endsWith('.css') ? id : `${id}.css`;
          const candidatePath = path.resolve(twBaseDir, normalized);
          if (!candidatePath.startsWith(twBaseDir + path.sep) && candidatePath !== path.join(twBaseDir, 'index.css')) {
            throw new Error(`Blocked stylesheet lookup outside tailwindcss package: ${id}`);
          }
          return {
            path: candidatePath,
            base: base || twBaseDir,
            content: fs.readFileSync(candidatePath, 'utf8'),
          };
        },
      });
      return {
        build: (candidates: string[]) => compiled.build(candidates),
      };
    })();
  }
  return cachedTailwindCompilerPromise;
}

/**
 * Compiles user TSX/JSX + Tailwind v4 utility classes + optional custom CSS entirely
 * in-memory using `esbuild.transform` and `tailwindcss` v4 programmatic `compile()`,
 * with a bounded LRU cache for sub-millisecond repeat hits.
 */
export async function compileBrowserComposition(
  req: CompileCompositionRequest
): Promise<CompileCompositionResponse> {
  const t0 = performance.now();
  const code = typeof req?.code === 'string' ? req.code : '';
  const rawCss = typeof req?.css === 'string' ? req.css : '';

  if (!code.trim()) {
    return { ok: false, error: 'Composition source code cannot be empty.' };
  }
  if (Buffer.byteLength(code, 'utf8') > MAX_CODE_BYTES) {
    return {
      ok: false,
      error: `Composition source exceeds ${Math.round(MAX_CODE_BYTES / 1000)} KB limit.`,
    };
  }
  if (Buffer.byteLength(rawCss, 'utf8') > MAX_CSS_BYTES) {
    return {
      ok: false,
      error: `Custom CSS exceeds ${Math.round(MAX_CSS_BYTES / 1000)} KB limit.`,
    };
  }

  const cacheKey = `${code}\0${rawCss}`;
  const cached = serverCompileCache.get(cacheKey);
  if (cached) {
    // Refresh LRU order
    serverCompileCache.delete(cacheKey);
    serverCompileCache.set(cacheKey, cached);
    return { ...cached, compileMs: Number((performance.now() - t0).toFixed(2)) };
  }

  let compiledJs: string;
  try {
    const transformed = await esbuildTransform(code, {
      loader: 'tsx',
      jsx: 'transform',
      jsxFactory: 'React.createElement',
      jsxFragment: 'React.Fragment',
      format: 'cjs',
      target: 'es2022',
      sourcefile: 'Composition.tsx',
    });
    compiledJs = transformed.code;
  } catch (err) {
    const e = err as {
      message?: string;
      errors?: Array<{ text: string; location?: { line?: number; column?: number } | null }>;
    };
    const first = e?.errors?.[0];
    return {
      ok: false,
      error: first?.text || (err instanceof Error ? err.message : 'TSX compilation failed'),
      line: first?.location?.line,
      column: first?.location?.column,
    };
  }

  let tailwindCss = '';
  const candidates = extractTailwindCandidates(code);
  if (candidates.length > 0) {
    try {
      const tw = await getTailwindCompiler();
      tailwindCss = tw.build(candidates);
    } catch {
      tailwindCss = '';
    }
  }

  const customCss = rawCss.replace(/<\/style/gi, '<\\/style');
  const result: Extract<CompileCompositionResponse, { ok: true }> = {
    ok: true,
    compiledJs,
    tailwindCss,
    customCss,
    compileMs: Number((performance.now() - t0).toFixed(2)),
    candidateCount: candidates.length,
  };

  if (serverCompileCache.size >= MAX_SERVER_COMPILE_CACHE) {
    const oldest = serverCompileCache.keys().next().value;
    if (oldest !== undefined) serverCompileCache.delete(oldest);
  }
  serverCompileCache.set(cacheKey, result);
  return result;
}

/**
 * Bundles the self-contained browser sandbox runtime (React 19, ReactDOM, Motion, Lucide,
 * Remotion/CUT SDK, WAAPI frame-lock scrubber) once into an in-memory IIFE string.
 */
export async function getSandboxRuntimeBundle(): Promise<string> {
  if (!cachedRuntimeBundlePromise) {
    cachedRuntimeBundlePromise = (async () => {
      const entryPoint = path.resolve(process.cwd(), 'src/sandbox/sandboxRuntimeEntry.tsx');
      const result = await esbuildBuild({
        entryPoints: [entryPoint],
        bundle: true,
        format: 'iife',
        platform: 'browser',
        target: 'es2022',
        minify: true,
        write: false,
        define: {
          'process.env.NODE_ENV': '"production"',
        },
      });
      const outFile = result.outputFiles?.[0];
      if (!outFile) {
        throw new Error('Failed to bundle browser sandbox runtime.');
      }
      return outFile.text;
    })().catch((err) => {
      cachedRuntimeBundlePromise = null;
      throw err;
    });
  }
  return cachedRuntimeBundlePromise;
}
