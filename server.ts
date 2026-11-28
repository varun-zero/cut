import { execFile } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import express from 'express';
import { createServer as createViteServer } from 'vite';
import {
  executeBatch,
  executeCommand,
  MCP_TOOL_MANIFEST,
  queryAudioLevels,
  queryClip,
  querySceneCuts,
  querySearchTranscript,
  queryTimeline,
} from './src/core/commands';
import { createInitialStoreState } from './src/core/seed';
import type { Command, EditorStoreState } from './src/core/types';
import {
  compileBrowserComposition,
  getSandboxRuntimeBundle,
} from './src/sandbox/sandboxCompiler';

const execFileAsync = promisify(execFile);

let serverStore: EditorStoreState = createInitialStoreState();

async function startServer() {
  const app = express();
  const PORT = 3000;

  app.use(express.json({ limit: '50mb' }));

  // Sync or read live server-side project state (for headless agent co-editing)
  app.get('/api/state', (_req, res) => {
    res.json({ ok: true, state: serverStore });
  });

  app.post('/api/state/sync', (req, res) => {
    if (req.body && req.body.project) {
      serverStore = req.body as EditorStoreState;
      res.json({ ok: true });
      return;
    }
    res.status(400).json({ ok: false, error: 'Missing project state payload' });
  });

  // MCP tool manifest for OpenCode, Antigravity, Claude Code
  app.get('/api/mcp/tools', (_req, res) => {
    res.json({
      protocol: 'mcp-cut-v1',
      server: 'cut-agent',
      tools: MCP_TOOL_MANIFEST,
    });
  });

  // Self-contained browser sandbox runtime bundle (React 19, Motion, Lucide, Remotion/CUT SDK)
  app.get('/api/sandbox/runtime-bundle', async (_req, res) => {
    try {
      const bundle = await getSandboxRuntimeBundle();
      res.setHeader('Cache-Control', 'public, max-age=300');
      res.json({ ok: true, bundle });
    } catch (err) {
      res.status(500).json({
        ok: false,
        error: err instanceof Error ? err.message : 'Failed to build sandbox runtime',
      });
    }
  });

  // Pure in-memory TSX + Tailwind v4 compiler for isolated iframe composition execution
  app.post('/api/sandbox/compile', async (req, res) => {
    if (typeof req.body?.code !== 'string') {
      res.status(400).json({ ok: false, error: 'Missing required string field: code' });
      return;
    }
    const code = req.body.code;
    const css = typeof req.body?.css === 'string' ? req.body.css : '';
    const result = await compileBrowserComposition({ code, css });
    res.status(200).json(result);
  });

  // Unified JSON-RPC 2.0 / MCP command endpoint backed by src/core/commands.ts
  app.post('/api/rpc', (req, res) => {
    const { id = 1, method, params = {} } = req.body ?? {};
    const dryRun = Boolean(params.dry_run ?? params.dryRun);

    try {
      if (method === 'tools/list') {
        res.json({ jsonrpc: '2.0', id, result: { tools: MCP_TOOL_MANIFEST } });
        return;
      }

      if (method === 'query/get_timeline' || method === 'get_timeline') {
        res.json({ jsonrpc: '2.0', id, result: queryTimeline(serverStore.project) });
        return;
      }

      if (method === 'query/get_clip' || method === 'get_clip') {
        const clip = queryClip(serverStore.project, String(params.clipId ?? ''));
        res.json({ jsonrpc: '2.0', id, result: clip });
        return;
      }

      if (method === 'query/list_assets' || method === 'list_assets') {
        res.json({ jsonrpc: '2.0', id, result: serverStore.project.assets });
        return;
      }

      if (method === 'query/search_transcript' || method === 'search_transcript') {
        res.json({
          jsonrpc: '2.0',
          id,
          result: querySearchTranscript(serverStore.project, String(params.query ?? '')),
        });
        return;
      }

      if (method === 'query/get_scene_cuts' || method === 'get_scene_cuts') {
        res.json({ jsonrpc: '2.0', id, result: querySceneCuts(serverStore.project) });
        return;
      }

      if (method === 'query/get_audio_levels' || method === 'get_audio_levels') {
        const frame = Number(params.frame ?? serverStore.project.playheadFrame);
        res.json({ jsonrpc: '2.0', id, result: queryAudioLevels(serverStore.project, frame) });
        return;
      }

      if (method === 'command/batch') {
        const commands = (params.commands ?? []) as Command[];
        const result = executeBatch(serverStore, commands, { dryRun, actor: 'agent' });
        if (!dryRun) serverStore = result.state;
        res.json({
          jsonrpc: '2.0',
          id,
          result: {
            ok: result.ok,
            dryRun: result.dryRun,
            summary: result.summary,
            data: result.data,
            error: result.error,
          },
        });
        return;
      }

      if (method === 'command/execute' || method === 'tools/call') {
        const cmd: Command =
          method === 'tools/call'
            ? ({ type: params.name, ...(params.arguments ?? {}) } as Command)
            : (params.command as Command);
        const result = executeCommand(serverStore, cmd, { dryRun, actor: 'agent' });
        if (!dryRun) serverStore = result.state;
        res.json({
          jsonrpc: '2.0',
          id,
          result: {
            ok: result.ok,
            dryRun: result.dryRun,
            summary: result.summary,
            data: result.data,
            error: result.error,
          },
        });
        return;
      }

      res.status(400).json({
        jsonrpc: '2.0',
        id,
        error: {
          code: -32601,
          message: `Unknown RPC method '${String(method)}'.`,
          fixHint: 'Use tools/list, tools/call, command/execute, command/batch, or query/get_timeline.',
        },
      });
    } catch (err) {
      res.status(500).json({
        jsonrpc: '2.0',
        id,
        error: {
          code: -32000,
          message: err instanceof Error ? err.message : 'Internal RPC failure',
        },
      });
    }
  });

  // Real FFmpeg H.264 MP4 export endpoint
  app.post('/api/export/ffmpeg', async (req, res) => {
    const { frames, fps = 4, name = 'cut_export' } = req.body ?? {};
    if (!Array.isArray(frames) || frames.length === 0) {
      res.status(400).json({ error: 'frames array (PNG data URLs) is required' });
      return;
    }

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'cut-ffmpeg-'));
    try {
      for (let i = 0; i < frames.length; i++) {
        const dataUrl = String(frames[i]);
        const base64 = dataUrl.replace(/^data:image\/png;base64,/, '');
        const filePath = path.join(tmpDir, `frame_${String(i).padStart(4, '0')}.png`);
        fs.writeFileSync(filePath, Buffer.from(base64, 'base64'));
      }

      const outPath = path.join(tmpDir, 'output.mp4');
      await execFileAsync('ffmpeg', [
        '-y',
        '-framerate',
        String(Math.max(1, Math.min(60, Number(fps)))),
        '-i',
        path.join(tmpDir, 'frame_%04d.png'),
        '-c:v',
        'libx264',
        '-pix_fmt',
        'yuv420p',
        '-movflags',
        '+faststart',
        outPath,
      ]);

      const mp4Buffer = fs.readFileSync(outPath);
      const safeName = String(name).replace(/[^a-zA-Z0-9_-]/g, '_');
      res.setHeader('Content-Type', 'video/mp4');
      res.setHeader('Content-Disposition', `attachment; filename="${safeName}.mp4"`);
      res.send(mp4Buffer);
    } catch (err) {
      res.status(500).json({
        error: err instanceof Error ? err.message : 'FFmpeg encode failed',
      });
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  // Mount Vite middleware in dev or serve dist in production
  if (process.env.NODE_ENV !== 'production') {
    const vite = await createViteServer({
      server: { middlewareMode: true },
      appType: 'spa',
    });
    app.use(vite.middlewares);
  } else {
    const distPath = path.resolve(process.cwd(), 'dist');
    app.use(express.static(distPath));
    app.get('*', (_req, res) => {
      res.sendFile(path.join(distPath, 'index.html'));
    });
  }

  app.listen(PORT, '0.0.0.0', () => {
    console.log(`CUT Studio server listening on http://localhost:${PORT}`);
  });
}

void startServer();
