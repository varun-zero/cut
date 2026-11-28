import test from 'node:test';
import assert from 'node:assert/strict';
import {
  AnimationUtils,
  Easing,
  evolvePath,
  fbm2D,
  fitText,
  getBoundingBox,
  getLength,
  getPointAtLength,
  getTangentAtLength,
  interpolateColors,
  interpolatePath,
  linearTiming,
  makeCircle,
  makeHeart,
  makePie,
  makePolygon,
  makeRect,
  makeStar,
  makeTriangle,
  measureSpring,
  measureText,
  noise2D,
  noise3D,
  noise4D,
  spring,
  springTiming,
} from './remotionEcosystem';

test('@remotion/noise produces deterministic, bounded 2D/3D/4D Simplex noise and FBM', () => {
  const a = noise2D('cut-seed', 1.25, 3.75);
  const b = noise2D('cut-seed', 1.25, 3.75);
  const c = noise2D('other-seed', 1.25, 3.75);
  assert.equal(a, b);
  assert.notEqual(a, c);
  assert.ok(a >= -1 && a <= 1);

  for (let i = 0; i < 40; i++) {
    const n3 = noise3D('s3', i * 0.17, i * 0.23, i * 0.11);
    const n4 = noise4D('s4', i * 0.13, i * 0.19, i * 0.07, i * 0.05);
    const f = fbm2D('fbm', i * 0.1, i * 0.2, 4);
    assert.ok(n3 >= -1 && n3 <= 1);
    assert.ok(n4 >= -1 && n4 <= 1);
    assert.ok(f >= -1 && f <= 1);
  }
});

test('@remotion/paths computes exact line, bezier, and arc lengths plus evolvePath and interpolatePath', () => {
  const rectPath = 'M 0 0 L 100 0 L 100 50 L 0 50 Z';
  assert.ok(Math.abs(getLength(rectPath) - 300) < 0.01);

  const mid = getPointAtLength(rectPath, 50);
  assert.ok(Math.abs(mid.x - 50) < 0.01 && Math.abs(mid.y) < 0.01);

  const tan = getTangentAtLength(rectPath, 50);
  assert.ok(Math.abs(tan.x - 1) < 0.01 && Math.abs(tan.y) < 0.01);

  const evoHalf = evolvePath(0.5, rectPath);
  assert.equal(evoHalf.strokeDasharray, '300.00 300.00');
  assert.equal(evoHalf.strokeDashoffset, 150);

  const circle = makeCircle({ radius: 50 });
  const expectedCirc = 2 * Math.PI * 50;
  assert.ok(Math.abs(getLength(circle.path) - expectedCirc) < 3);

  const star = makeStar({ points: 5, innerRadius: 30, outerRadius: 80 });
  const poly = makePolygon({ points: 6, radius: 75 });
  const morphed = interpolatePath(0.5, star.path, poly.path);
  assert.ok(morphed.startsWith('M ') && morphed.endsWith('Z'));
  const bbox = getBoundingBox(morphed);
  assert.ok(bbox.width > 50 && bbox.height > 50);
});

test('@remotion/shapes generates valid closed paths for all built-in geometries', () => {
  const shapes = [
    makeRect({ width: 120, height: 80, cornerRadius: 12 }),
    makeCircle({ radius: 40 }),
    makePolygon({ points: 8, radius: 50 }),
    makeStar({ points: 5, innerRadius: 25, outerRadius: 60 }),
    makeTriangle({ length: 100, direction: 'right' }),
    makePie({ radius: 50, progress: 0.75 }),
    makeHeart({ height: 100 }),
  ];
  for (const s of shapes) {
    assert.ok(s.path.length > 8);
    assert.ok(s.width > 0 && s.height > 0);
    assert.ok(getLength(s.path) > 10);
  }
});

test('OKLab interpolateColors, exact spring/measureSpring, and TransitionSeries timings work accurately', () => {
  const rgbMid = interpolateColors(0.5, [0, 1], ['#00ff00', '#ff00ff'], { colorSpace: 'rgb' });
  const labMid = interpolateColors(0.5, [0, 1], ['#00ff00', '#ff00ff'], { colorSpace: 'oklab' });
  assert.equal(rgbMid, 'rgb(128, 128, 128)');
  assert.notEqual(labMid, rgbMid, 'OKLab avoids muddy mid-gray blending');

  const settled = measureSpring({ fps: 30, config: { damping: 14, stiffness: 140 } });
  assert.ok(settled >= 10 && settled <= 90);
  assert.equal(spring({ frame: 0, fps: 30 }), 0);
  assert.equal(spring({ frame: 0, fps: 30, reverse: true }), 1);
  assert.ok(spring({ frame: settled, fps: 30, config: { damping: 14, stiffness: 140 } }) > 0.98);

  const lin = linearTiming({ durationInFrames: 20, easing: Easing.quad });
  assert.equal(lin.getDurationInFrames({ fps: 30 }), 20);
  assert.equal(lin.getProgress({ frame: 10, fps: 30 }), 0.25);

  const spr = springTiming({ durationInFrames: 24, config: { damping: 16, stiffness: 160 } });
  assert.equal(spr.getDurationInFrames({ fps: 30 }), 24);
  assert.ok(spr.getProgress({ frame: 12, fps: 30 }) > 0.5);
});

test('@remotion/animation-utils and @remotion/layout-utils produce accurate transforms and fitted text', () => {
  const tf = AnimationUtils.makeTransform([
    AnimationUtils.translateY(24),
    AnimationUtils.rotate(12.5),
    AnimationUtils.scale(1.1),
  ]);
  assert.equal(tf, 'translateY(24px) rotate(12.5deg) scale(1.1)');

  const styleMid = AnimationUtils.interpolateStyles(
    0.5,
    [0, 1],
    { opacity: 0, width: '100px' },
    { opacity: 1, width: '300px' }
  );
  assert.equal(styleMid.opacity, 0.5);
  assert.equal(styleMid.width, '200px');

  const m = measureText({ text: 'BEYOND REMOTION', fontSize: 64, fontWeight: 900 });
  assert.ok(m.width > 200 && m.height > 50);
  const fitted = fitText({ text: 'BEYOND REMOTION', withinWidth: 1000, fontWeight: 900 });
  assert.ok(fitted.fontSize > 40 && fitted.fontSize < 300);
});
