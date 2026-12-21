import assert from 'node:assert/strict';
import test from 'node:test';
import { clubCommands } from './client.ts';
import { MISSIONS, SCENES } from './content.ts';
import { phonemeCueFor } from './sound-swap.ts';
import { patchIcon } from './ui-art.ts';
import { isClubCommand } from './validation.ts';

test('Scuttle and the early sound-swap mission are authored in Clover Village', () => {
  const village = SCENES.village;
  assert.ok(village, 'village scene exists');
  const scuttle = village.entities.find((e) => e.id === 'scuttle');
  assert.ok(scuttle, 'scuttle resident exists in village');
  assert.equal(scuttle.sprite, 'scuttle');

  const mission = MISSIONS['sound-swap'];
  assert.ok(mission, 'sound-swap mission exists');
  assert.equal(mission.area, 'village');
  assert.equal(mission.resident, 'scuttle');
  assert.equal(mission.order, 12);
  assert.equal(mission.reward.patch, 'sound-swap');
});

test('soundSwapAction produces schema-valid ClubCommand payloads', () => {
  const answerCmd = {
    schemaVersion: '1.0',
    commandId: 'ss-test-1',
    expectedRevision: 2,
    payload: clubCommands.soundSwapAction('sound-swap', 'answer', 'hop'),
  };
  assert.equal(isClubCommand(answerCmd), true);

  const closeCmd = {
    schemaVersion: '1.0',
    commandId: 'ss-test-2',
    expectedRevision: 3,
    payload: clubCommands.soundSwapAction('sound-swap', 'close'),
  };
  assert.equal(isClubCommand(closeCmd), true);
});

test('phonemeCueFor maps chain tiles to gentle spoken sounds and patchIcon renders sound-swap art', () => {
  assert.equal(phonemeCueFor('sh'), 'shhh');
  assert.equal(phonemeCueFor('h'), 'huh');
  assert.equal(phonemeCueFor('o'), 'ah');
  assert.equal(phonemeCueFor('p'), 'puh');
  assert.equal(phonemeCueFor('t'), 'tuh');
  assert.equal(phonemeCueFor('u'), 'uh');

  const svg = patchIcon('sound-swap', true);
  assert.ok(svg.includes('#f36c3d'), 'uses coral crab palette');
  assert.ok(svg.includes('#6fa8e8'), 'uses digraph tile accent');
});
