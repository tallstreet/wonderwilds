import assert from 'node:assert/strict';
import test from 'node:test';
import {
  CURIOS,
  MYTHIC_COMPANION_ID,
  SecretTracker,
  canRevealGlimmerTrail,
  fieldGuideSlotNumber,
  visibleSecretHotspots,
} from './secrets.ts';

function makeView(
  overrides: {
    activeFriendId?: string;
    patches?: number;
    secretsFound?: string[];
  } = {},
) {
  return {
    activeFriend: { id: overrides.activeFriendId ?? 'pip' } as { id: string },
    patches: overrides.patches ?? 0,
    secretsFound: overrides.secretsFound ?? [],
  };
}

test('reverse chimes in meadow unlock only on flower3 -> flower2 -> flower1', () => {
  const tracker = new SecretTracker();
  const view = makeView();

  // Forward order does not unlock
  assert.equal(tracker.onEntityInteract('meadow', 'flower1', view).kind, 'none');
  assert.equal(tracker.onEntityInteract('meadow', 'flower2', view).kind, 'none');

  // Reverse order unlocks on the 3rd chime
  const step1 = tracker.onEntityInteract('meadow', 'flower3', view);
  assert.equal(step1.kind, 'hint');
  assert.equal(step1.sound, 'cue2');

  const step2 = tracker.onEntityInteract('meadow', 'flower2', view);
  assert.equal(step2.kind, 'hint');
  assert.equal(step2.sound, 'cue1');

  const step3 = tracker.onEntityInteract('meadow', 'flower1', view);
  assert.deepEqual(step3, {
    kind: 'unlock',
    scene: 'meadow',
    secretId: 'reverse_chimes',
    sound: 'secret',
  });
});

test('wishing stump in village requires 3 inspections before unlocking', () => {
  const tracker = new SecretTracker();
  const view = makeView();

  const tap1 = tracker.onHotspotInspect('village', 'wishing_stump', view);
  assert.equal(tap1.kind, 'hint');
  const tap2 = tracker.onHotspotInspect('village', 'wishing_stump', view);
  assert.equal(tap2.kind, 'hint');
  const tap3 = tracker.onHotspotInspect('village', 'wishing_stump', view);
  assert.deepEqual(tap3, {
    kind: 'unlock',
    scene: 'village',
    secretId: 'wishing_stump',
    sound: 'secret',
  });
});

test('golden firefly in cove and echo stone in orchard unlock with distinct cues', () => {
  const tracker = new SecretTracker();
  const view = makeView();

  assert.deepEqual(tracker.onHotspotInspect('cove', 'golden_firefly', view), {
    kind: 'unlock',
    scene: 'cove',
    secretId: 'golden_firefly',
    sound: 'secret',
  });

  assert.deepEqual(tracker.onHotspotInspect('orchard', 'echo_stone', view), {
    kind: 'unlock',
    scene: 'orchard',
    secretId: 'echo_stone',
    sound: 'echoChord',
  });
});

test('glimmer starlight trail in glade appears only with Luma active and 5+ patches', () => {
  const tracker = new SecretTracker();

  const locked = makeView({ activeFriendId: 'pip', patches: 5 });
  assert.equal(canRevealGlimmerTrail(locked), false);
  assert.equal(visibleSecretHotspots('glade', locked).length, 0);
  assert.equal(tracker.onHotspotInspect('glade', 'mythic_glimmer', locked).kind, 'hint');

  const tooFewPatches = makeView({ activeFriendId: 'luma', patches: 4 });
  assert.equal(canRevealGlimmerTrail(tooFewPatches), false);
  assert.equal(visibleSecretHotspots('glade', tooFewPatches).length, 0);

  const ready = makeView({ activeFriendId: 'luma', patches: 5 });
  assert.equal(canRevealGlimmerTrail(ready), true);
  assert.equal(visibleSecretHotspots('glade', ready).length, 1);
  assert.deepEqual(tracker.onHotspotInspect('glade', 'mythic_glimmer', ready), {
    kind: 'unlock',
    scene: 'glade',
    secretId: 'mythic_glimmer',
    sound: 'secret',
  });
});

test('field guide assigns #11 to Glimmer and all 5 curios have metadata', () => {
  const friends = [{ id: 'pip' }, { id: 'mochi' }, { id: 'skipper' }, { id: MYTHIC_COMPANION_ID }];
  assert.equal(fieldGuideSlotNumber('pip', friends), 1);
  assert.equal(fieldGuideSlotNumber(MYTHIC_COMPANION_ID, friends), 11);
  assert.equal(Object.keys(CURIOS).length, 5);
});
