import assert from 'node:assert/strict';
import test from 'node:test';
import { IDLE_ANTIC_DELAY_MS, anticForCompanion, computeIdlePose } from './idle-antics.ts';

test('idle antics stay inactive before 3 seconds and activate after', () => {
  const before = computeIdlePose('pip', IDLE_ANTIC_DELAY_MS - 100, false);
  assert.equal(before.active, false);
  assert.equal(before.dx, 0);
  assert.equal(before.dy, 0);

  const after = computeIdlePose('pip', IDLE_ANTIC_DELAY_MS + 450, false);
  assert.equal(after.active, true);
  assert.equal(after.antic, 'tail-chase');
  assert.ok(after.dy < 0 || after.dx !== 0);
});

test('prefers-reduced-motion disables all idle antics', () => {
  for (const id of ['pip', 'mochi', 'skipper', 'frost', 'glimmer']) {
    const pose = computeIdlePose(id, IDLE_ANTIC_DELAY_MS + 1200, true);
    assert.equal(pose.active, false);
    assert.equal(pose.dx, 0);
    assert.equal(pose.dy, 0);
    assert.equal(pose.rotation, 0);
    assert.equal(pose.bubble, null);
  }
});

test('personality-matched antics produce distinct bubbles for Mochi, Skipper, Frost, and Glimmer', () => {
  assert.equal(anticForCompanion('pip'), 'tail-chase');
  assert.equal(anticForCompanion('mochi'), 'sleepy-float');
  assert.equal(anticForCompanion('skipper'), 'wave-bob');
  assert.equal(anticForCompanion('frost'), 'snowflake-sneeze');
  assert.equal(anticForCompanion('glimmer'), 'prism-orbit');

  const mochi = computeIdlePose('mochi', IDLE_ANTIC_DELAY_MS + 1800, false);
  assert.equal(mochi.bubble?.text, 'zZz');

  const frostSneeze = computeIdlePose('frost', IDLE_ANTIC_DELAY_MS + 1000, false);
  assert.equal(frostSneeze.bubble?.text, '❄');

  const glimmer = computeIdlePose('glimmer', IDLE_ANTIC_DELAY_MS + 600, false);
  assert.equal(glimmer.bubble?.text, '✦');
});
