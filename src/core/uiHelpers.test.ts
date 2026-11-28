import test from 'node:test';
import assert from 'node:assert/strict';
import {
  WORKSPACE_PRESETS,
  computeBipolarBar,
  computeRulerStep,
  computeScrubValue,
  formatRulerLabel,
  normalizedLevelToDb,
  parseTimecodeToFrame,
} from './uiHelpers';

test('parseTimecodeToFrame handles raw frames and MM:SS:FF / HH:MM:SS:FF formats', () => {
  assert.equal(parseTimecodeToFrame('42', 30, 480), 42);
  assert.equal(parseTimecodeToFrame('00:02:15', 30, 480), 75);
  assert.equal(parseTimecodeToFrame('00:00:05:00', 30, 480), 150);
  assert.equal(parseTimecodeToFrame('99:99:99', 30, 480), 480);
  assert.equal(parseTimecodeToFrame('invalid', 30, 480), null);
});

test('computeRulerStep adapts to zoom so major labels keep >= 78px separation', () => {
  const zoomedOut = computeRulerStep(0.8, 30);
  assert.ok(zoomedOut.majorFrames * 0.8 >= 78);
  assert.equal(zoomedOut.showFrames, false);

  const zoomedIn = computeRulerStep(6.0, 30);
  assert.ok(zoomedIn.majorFrames * 6.0 >= 78);
  assert.equal(zoomedIn.majorFrames, 15);
  assert.equal(zoomedIn.showFrames, true);
  assert.equal(formatRulerLabel(45, 30, true), '0:01:15');
  assert.equal(formatRulerLabel(60, 30, false), '0:02');
});

test('computeScrubValue respects Shift fine and Alt coarse modifiers and clamps to bounds', () => {
  const normal = computeScrubValue(0, 40, 1, -180, 180);
  const fine = computeScrubValue(0, 40, 1, -180, 180, { shift: true });
  const coarse = computeScrubValue(0, 40, 1, -180, 180, { alt: true });

  assert.ok(fine > 0 && fine < normal);
  assert.ok(coarse > normal);
  assert.equal(computeScrubValue(170, 500, 1, -180, 180), 180);
  assert.equal(computeScrubValue(-170, -500, 1, -180, 180), -180);
});

test('computeBipolarBar anchors fill at zero for bipolar ranges and left for unipolar ranges', () => {
  const positive = computeBipolarBar(90, -180, 180);
  assert.equal(positive.zeroPct, 50);
  assert.equal(positive.leftPct, 50);
  assert.equal(positive.widthPct, 25);

  const negative = computeBipolarBar(-90, -180, 180);
  assert.equal(negative.zeroPct, 50);
  assert.equal(negative.leftPct, 25);
  assert.equal(negative.widthPct, 25);

  const unipolar = computeBipolarBar(0.5, 0, 1);
  assert.equal(unipolar.zeroPct, null);
  assert.equal(unipolar.leftPct, 0);
  assert.equal(unipolar.widthPct, 50);
});

test('workspace presets expose all five NLE pages and dB mapping is monotonic', () => {
  assert.deepEqual(Object.keys(WORKSPACE_PRESETS), ['edit', 'motion', 'code', 'color', 'audio']);
  assert.equal(WORKSPACE_PRESETS.color.showScopesByDefault, true);
  assert.equal(normalizedLevelToDb(1), 0);
  assert.ok(normalizedLevelToDb(0.5) < -5 && normalizedLevelToDb(0.5) > -7);
  assert.equal(normalizedLevelToDb(0), -60);
});
