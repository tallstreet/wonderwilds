import type {
  ClubSnapshot,
  MissionLearningCommand,
} from '../../../contracts/generated/contracts.ts';

export type ClubLearningEffect = Extract<NonNullable<ClubSnapshot['effect']>, { type: 'learning' }>;

/**
 * Translate the server-issued club learning effect into the mission-learning
 * begin payload. The club revision binds the request to the snapshot the
 * player saw; the server re-checks legality against current state.
 */
export function clubStepPayload(
  effect: ClubLearningEffect,
  clubRevision: number,
): MissionLearningCommand['payload'] | null {
  const target = effect.target;
  if (target.kind === 'mission') {
    if (!target.mission_id) return null;
    return {
      type: 'begin_club_step',
      targetKind: 'mission',
      missionId: target.mission_id,
      clubRevision,
    };
  }
  if (target.kind === 'practice') {
    if (!target.scene || !target.entity_id) return null;
    return {
      type: 'begin_club_step',
      targetKind: 'practice',
      sceneId: target.scene,
      entityId: target.entity_id,
      clubRevision,
    };
  }
  if (target.kind === 'encounter') {
    if (!target.companion_id) return null;
    return {
      type: 'begin_club_step',
      targetKind: 'encounter',
      companionId: target.companion_id,
      clubRevision,
    };
  }
  return null;
}
