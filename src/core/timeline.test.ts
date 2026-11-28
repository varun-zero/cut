import test from 'node:test';
import assert from 'node:assert/strict';
import {
  executeBatch,
  executeCommand,
  exportToOtio,
  queryAudioLevels,
  querySceneCuts,
  querySearchTranscript,
  queryTimeline,
} from './commands';
import {
  evaluateComposition,
  evaluateCustomScript,
  Freeze,
  Loop,
  resolveCompositionMetadata,
  seededRandom,
  Sequence,
  Series,
} from './compositions';
import {
  Easing,
  evaluateKeyframes,
  formatTimecode,
  interpolate,
  interpolateColors,
  remotionSpring,
  springCurve,
} from './keyframes';
import { createInitialStoreState } from './seed';

test('SMPTE timecode formatting and multi-point Remotion interpolate/color/spring', () => {
  assert.equal(formatTimecode(0, 30), '00:00:00:00');
  assert.equal(formatTimecode(95, 30), '00:00:03:05');
  assert.equal(formatTimecode(3600 * 30 + 12, 30), '01:00:00:12');

  // Multi-point interpolation (fade in -> hold -> fade out)
  assert.equal(interpolate(10, [0, 20, 80, 100], [0, 1, 1, 0]), 0.5);
  assert.equal(interpolate(50, [0, 20, 80, 100], [0, 1, 1, 0]), 1);
  assert.equal(interpolate(90, [0, 20, 80, 100], [0, 1, 1, 0]), 0.5);
  assert.equal(interpolate(-10, [0, 100], [10, 20]), 10);
  assert.equal(interpolate(150, [0, 100], [10, 20]), 20);
  assert.equal(interpolate(50, [0, 100], [0, 100], { easing: Easing.quad }), 25);

  // Color interpolation
  assert.equal(interpolateColors(0, [0, 1], ['#000000', '#ffffff']), '#000000');
  assert.equal(interpolateColors(1, [0, 1], ['#000000', '#ffffff']), '#ffffff');
  assert.equal(interpolateColors(0.5, [0, 1], ['#000000', '#ffffff']), '#808080');

  // Delayed Remotion spring
  assert.equal(remotionSpring({ frame: 5, fps: 30, delay: 10 }), 0);
  assert.ok(remotionSpring({ frame: 30, fps: 30, delay: 10 }) > 0.7);

  const kfs = [
    { id: '1', frame: 0, value: 1, easing: 'linear' as const },
    { id: '2', frame: 30, value: 2, easing: 'hold' as const },
    { id: '3', frame: 60, value: 4, easing: 'linear' as const },
  ];
  assert.equal(evaluateKeyframes(kfs, 15, 0), 1.5);
  assert.equal(evaluateKeyframes(kfs, 45, 0), 2);
  assert.equal(evaluateKeyframes(kfs, 60, 0), 4);
  assert.ok(springCurve(20, 30) > 0.7 && springCurve(20, 30) < 1.2);
});

test('Remotion-style primitives, calculateMetadata, and live sandboxed script evaluator', () => {
  const cfg = {
    width: 1920,
    height: 1080,
    fps: 30,
    sampleRate: 48000,
    aspectLabel: '16:9' as const,
  };

  assert.equal(seededRandom('cut-seed-1'), seededRandom('cut-seed-1'));
  assert.notEqual(seededRandom('cut-seed-1'), seededRandom('cut-seed-2'));

  assert.equal(Sequence(5, 10, 20, () => [{ id: 'a', type: 'rect', x: 0, y: 0 }]).length, 0);
  assert.equal(
    Sequence(8, 10, 20, (f) => [{ id: `pre_${f}`, type: 'rect', x: 0, y: 0 }], { premountFor: 5 })[0].id,
    'pre_0'
  );
  assert.equal(Loop(35, 30, (f) => [{ id: `l_${f}`, type: 'rect', x: 0, y: 0 }])[0].id, 'l_5');
  assert.equal(Freeze(12, (f) => [{ id: `fr_${f}`, type: 'rect', x: 0, y: 0 }])[0].id, 'fr_12');
  assert.equal(
    Series(25, [
      { durationInFrames: 20, render: () => [{ id: 's1', type: 'rect', x: 0, y: 0 }] },
      { durationInFrames: 20, render: (f) => [{ id: `s2_${f}`, type: 'rect', x: 0, y: 0 }] },
    ])[0].id,
    's2_5'
  );

  // calculateMetadata dynamically computes duration from props
  const meta = resolveCompositionMetadata('LowerThird', { durationSeconds: 8 }, cfg);
  assert.equal(meta.durationInFrames, 240);

  // Sandboxed script evaluator runs live Remotion hooks
  const liveScript = `
    export function render(props) {
      const frame = useCurrentFrame();
      const { durationInFrames } = useVideoConfig();
      const alpha = interpolate(frame, [0, durationInFrames], [0, 1]);
      return [text({ x: 0.5, y: 0.5, text: props.title, opacity: alpha })];
    }
  `;
  const evalRes = evaluateCustomScript(liveScript, 30, { title: 'Hello CUT' }, cfg, 60);
  assert.equal(evalRes.ok, true);
  if (evalRes.ok) {
    assert.equal(evalRes.nodes.length, 1);
    assert.equal(evalRes.nodes[0].text, 'Hello CUT');
    assert.equal(evalRes.nodes[0].opacity, 0.5);
  }

  // Deterministic template output
  const nodesA = evaluateComposition('LowerThird', 25, { title: 'TEST' }, cfg);
  const nodesB = evaluateComposition('LowerThird', 25, { title: 'TEST' }, cfg);
  assert.deepEqual(nodesA, nodesB);
});

test('Atomic commands, split, undo/redo, and structured errors with fix hints', () => {
  let store = createInitialStoreState();
  const initialCount = store.project.clips.length;

  const splitRes = executeCommand(store, {
    type: 'split_clip',
    clipId: 'clip_v1_tokyo',
    frame: 60,
  });
  assert.equal(splitRes.ok, true);
  store = splitRes.state;
  assert.equal(store.project.clips.length, initialCount + 1);

  const undoRes = executeCommand(store, { type: 'undo' });
  assert.equal(undoRes.ok, true);
  store = undoRes.state;
  assert.equal(store.project.clips.length, initialCount);

  const redoRes = executeCommand(store, { type: 'redo' });
  assert.equal(redoRes.ok, true);
  store = redoRes.state;
  assert.equal(store.project.clips.length, initialCount + 1);

  const errRes = executeCommand(store, {
    type: 'split_clip',
    clipId: 'clip_v1_tokyo',
    frame: 500,
  });
  assert.equal(errRes.ok, false);
  assert.equal(errRes.error?.code, 'SPLIT_OUT_OF_BOUNDS');
  assert.ok((errRes.error?.fixHint.length ?? 0) > 5);
});

test('Batch transaction supports dry-run and full atomic rollback on failure', () => {
  const store = createInitialStoreState();
  const initialClips = store.project.clips.length;

  const dryRes = executeBatch(
    store,
    [
      { type: 'add_marker', frame: 90, label: 'Check', kind: 'note' },
      { type: 'reframe_9_16' },
    ],
    { dryRun: true, actor: 'agent' }
  );
  assert.equal(dryRes.ok, true);
  assert.equal(dryRes.dryRun, true);
  assert.equal(dryRes.state.project.config.aspectLabel, '16:9');

  const rollbackRes = executeBatch(
    store,
    [
      { type: 'add_clip', trackId: 'track_v1', assetId: 'asset_tokyo', startFrame: 500, durationFrames: 60 },
      { type: 'split_clip', clipId: 'non_existent_clip', frame: 10 },
    ],
    { dryRun: false, actor: 'agent' }
  );
  assert.equal(rollbackRes.ok, false);
  assert.ok(rollbackRes.error?.code.startsWith('BATCH_ROLLED_BACK:'));
  assert.equal(rollbackRes.state.project.clips.length, initialClips);
});

test('Semantic helpers, query tools, and OTIO export', () => {
  let store = createInitialStoreState();

  let res = executeCommand(store, { type: 'reframe_9_16' }, { actor: 'agent' });
  assert.equal(res.ok, true);
  store = res.state;
  assert.equal(store.project.config.width, 1080);
  assert.equal(store.project.config.height, 1920);

  res = executeCommand(store, { type: 'cut_to_beat', bpm: 120 }, { actor: 'agent' });
  assert.equal(res.ok, true);
  store = res.state;
  assert.ok(store.project.markers.some((m) => m.kind === 'beat'));

  res = executeCommand(store, { type: 'remove_silences' }, { actor: 'agent' });
  assert.equal(res.ok, true);
  store = res.state;

  res = executeCommand(store, { type: 'normalize_audio', targetLufs: -14 }, { actor: 'agent' });
  assert.equal(res.ok, true);
  store = res.state;

  res = executeCommand(
    store,
    { type: 'color_match', sourceClipId: 'clip_v1_tokyo', targetClipId: 'clip_v1_desk' },
    { actor: 'agent' }
  );
  assert.equal(res.ok, true);
  store = res.state;

  const tl = queryTimeline(store.project);
  assert.equal(tl.tracks.length, 5);
  assert.ok(querySearchTranscript(store.project, 'GPU').length >= 1);
  assert.ok(querySceneCuts(store.project).length >= 2);
  const levels = queryAudioLevels(store.project, 40);
  assert.ok(levels.activeAudioClips >= 1);

  const otio = exportToOtio(store.project);
  assert.equal(otio.OTIO_SCHEMA, 'Timeline.1');
  assert.equal(otio.tracks.children.length, 5);
});
