import assert from 'node:assert/strict';
import test from 'node:test';
import { clubStepPayload, type ClubLearningEffect } from './learning.ts';

const learning = (target: ClubLearningEffect['target']): ClubLearningEffect => ({
  type: 'learning',
  target,
  label: 'Practice',
  introduction: 'Try this step together.',
});

test('mission learning effects map to begin_club_step with the club revision', () => {
  assert.deepEqual(clubStepPayload(learning({ kind: 'mission', mission_id: 'berries' }), 7), {
    type: 'begin_club_step',
    targetKind: 'mission',
    missionId: 'berries',
    clubRevision: 7,
  });
});

test('practice learning effects carry scene and entity identifiers', () => {
  assert.deepEqual(
    clubStepPayload(
      learning({ kind: 'practice', scene: 'village', entity_id: 'practice-village' }),
      12,
    ),
    {
      type: 'begin_club_step',
      targetKind: 'practice',
      sceneId: 'village',
      entityId: 'practice-village',
      clubRevision: 12,
    },
  );
});

test('encounter learning effects carry companion identifier', () => {
  assert.deepEqual(clubStepPayload(learning({ kind: 'encounter', companion_id: 'mochi' }), 15), {
    type: 'begin_club_step',
    targetKind: 'encounter',
    companionId: 'mochi',
    clubRevision: 15,
  });
});

test('incomplete targets fail closed instead of sending a partial command', () => {
  assert.equal(clubStepPayload(learning({ kind: 'mission' }), 3), null);
  assert.equal(clubStepPayload(learning({ kind: 'practice', scene: 'village' }), 3), null);
  assert.equal(clubStepPayload(learning({ kind: 'practice', entity_id: 'p' }), 3), null);
  assert.equal(clubStepPayload(learning({ kind: 'encounter' }), 3), null);
});
