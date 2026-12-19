import assert from 'node:assert/strict';
import test from 'node:test';
import type { ClubSnapshot } from '../../../contracts/generated/contracts.ts';
import { CLUB } from './content.ts';
import {
  MAX_ENCOUNTER_TURNS,
  TRUST_GOAL,
  encounterStatus,
  renderTrustEncounter,
  treatCandidates,
} from './trust-encounter.ts';
import { viewFor } from './view.ts';

function sampleView(overrides?: {
  encounter?: NonNullable<NonNullable<ClubSnapshot['club']>['activeEncounter']> | null;
  abilityCharges?: number;
  tradedItems?: Record<string, number>;
  items?: NonNullable<ClubSnapshot['club']>['items'];
}) {
  const snapshot: ClubSnapshot = {
    schemaVersion: '1.0',
    revision: 5,
    adopted: true,
    contentVersion: '1.0.0',
    rulesVersion: 'club-rules-1',
    club: {
      scene: 'meadow',
      position: null,
      activeFriend: 'pip',
      friends: [
        {
          id: 'pip',
          name: 'Pip',
          type: 'Grove',
          description: CLUB.companions.pip!.description,
          ability: CLUB.companions.pip!.ability,
          hint: CLUB.companions.pip!.hint,
          art: 'pip',
          joined: true,
          active: true,
          partner: false,
          level: 1,
          stage: 'Rookie',
          totalXp: 0,
          xp: 0,
          xpNeeded: 20,
          maxLevel: false,
          equippedTricks: [],
          unlockedForms: [],
        },
        {
          id: 'mochi',
          name: 'Mochi',
          type: 'Dream',
          description: CLUB.companions.mochi!.description,
          ability: CLUB.companions.mochi!.ability,
          hint: CLUB.companions.mochi!.hint,
          art: 'mochi',
          joined: false,
          active: false,
          partner: false,
          level: 1,
          stage: 'Rookie',
          totalXp: 0,
          xp: 0,
          xpNeeded: 20,
          maxLevel: false,
          equippedTricks: [],
          unlockedForms: [],
        },
      ],
      items: overrides?.items ?? [
        {
          id: 'sunberry',
          name: 'Sunberry',
          description: CLUB.items.sunberry!.description,
          count: 2,
          discovered: true,
          canGive: true,
        },
        {
          id: 'bellflower',
          name: 'Moonflower',
          description: CLUB.items.bellflower!.description,
          count: 1,
          discovered: true,
          canGive: true,
        },
        {
          id: 'shell',
          name: 'Star Shell',
          description: CLUB.items.shell!.description,
          count: 1,
          discovered: true,
          canGive: true,
        },
      ],
      journal: [],
      quest: {
        id: 'q1',
        kind: 'errand',
        title: 'Quest',
        area: 'meadow',
        resident: 'juniper',
        description: 'Help',
        status: 'active',
        objective: 'Explore',
        current: 0,
        total: 1,
        steps: [],
        targetIds: [],
        gathering: false,
      },
      patches: 0,
      patchTotal: 1,
      harvested: {},
      gifts: { sunberry: 2, bellflower: 1, shell: 1 },
      trainingSessions: 0,
      finished: false,
      tracked: null,
      partnerFriend: null,
      abilityCharges: overrides?.abilityCharges ?? 4,
      maxAbilityCharges: 4,
      equippedTricks: {},
      unlockedForms: {},
      equippedForms: {},
      activeEncounter:
        overrides?.encounter === undefined
          ? {
              companionId: 'mochi',
              scene: 'meadow',
              trust: 30,
              trustGoal: TRUST_GOAL,
              step: 1,
              mood: 'curious',
              hintsUsed: 0,
              learningCompleted: false,
              log: ['A shy wild Mochi peeks out!'],
            }
          : overrides.encounter,
      unlockedShortcuts: [],
      secretsFound: [],
      curios: [],
      tradedItems: overrides?.tradedItems ?? {},
      relayBadges: [],
    },
  };
  return viewFor(snapshot);
}

test('encounterStatus derives calm, turnsLeft, readyToBefriend, and golden turn flags', () => {
  const curious = encounterStatus({
    companionId: 'mochi',
    scene: 'meadow',
    trust: 15,
    trustGoal: 80,
    step: 0,
    mood: 'curious',
  });
  assert.equal(curious.calm, false);
  assert.equal(curious.turnsLeft, MAX_ENCOUNTER_TURNS);
  assert.equal(curious.readyToBefriend, false);
  assert.equal(curious.goldenBonusAvailable, false);

  const calmed = encounterStatus({
    companionId: 'mochi',
    scene: 'meadow',
    trust: 45,
    trustGoal: 80,
    step: 2,
    mood: 'calm:2',
  });
  assert.equal(calmed.calm, true);
  assert.equal(calmed.calmTurns, 2);
  assert.equal(calmed.turnsLeft, 3);
  assert.match(calmed.moodLabel, /Calm \(2 turns\)/);

  const ready = encounterStatus({
    companionId: 'mochi',
    scene: 'meadow',
    trust: 80,
    trustGoal: 80,
    step: 2,
    mood: 'ready',
  });
  assert.equal(ready.readyToBefriend, true);
  assert.equal(ready.goldenBonusAvailable, true);

  const golden = encounterStatus({
    companionId: 'mochi',
    scene: 'meadow',
    trust: 85,
    trustGoal: 100,
    step: 3,
    mood: 'golden:calm',
  });
  assert.equal(golden.inGoldenTurn, true);
  assert.equal(golden.calm, true);
  assert.equal(golden.turnsLeft, 1);
  assert.equal(golden.readyToBefriend, false);
  assert.equal(golden.goldenBonusAvailable, false);
});

test('treatCandidates prioritizes upgraded and regional favorite treats and adds calm bonus', () => {
  const view = sampleView({
    tradedItems: { shell: 1 },
    encounter: {
      companionId: 'mochi',
      scene: 'meadow',
      trust: 20,
      trustGoal: 80,
      step: 1,
      mood: 'calm:2',
      log: [],
    },
  });
  const treats = treatCandidates(view, 'mochi');
  assert.equal(treats.length, 3);
  // Shell is upgraded (+45 + 10 calm = 55), bellflower is mochi's meadow favorite (+30 + 10 = 40), sunberry is regular (+15 + 10 = 25)
  assert.equal(treats[0]!.id, 'shell');
  assert.equal(treats[0]!.boost, 55);
  assert.equal(treats[1]!.id, 'bellflower');
  assert.equal(treats[1]!.favorite, true);
  assert.equal(treats[1]!.boost, 40);
  assert.equal(treats[2]!.id, 'sunberry');
  assert.equal(treats[2]!.boost, 25);
});

test('renderTrustEncounter renders accessible controls, Befriend vs Golden choice, and empty states', () => {
  const readyView = sampleView({
    encounter: {
      companionId: 'mochi',
      scene: 'meadow',
      trust: 80,
      trustGoal: 80,
      step: 2,
      mood: 'ready',
      learningCompleted: true,
      log: ['<script>alert(1)</script> Mochi smiled!'],
    },
  });
  const html = renderTrustEncounter(readyView);
  assert.match(html, /role="progressbar"/);
  assert.match(html, /aria-valuenow="80"/);
  assert.match(html, /data-encounter-action="befriend"/);
  assert.match(html, /data-encounter-action="golden_bonus"/);
  assert.match(html, /data-encounter-action="treat"/);
  assert.match(html, /data-encounter-action="ability"/);
  assert.match(html, /data-encounter-action="spark"/);
  assert.doesNotMatch(html, /<script>/);
  assert.match(html, /&lt;script&gt;/);

  const depletedView = sampleView({
    abilityCharges: 0,
    items: [],
    encounter: {
      companionId: 'mochi',
      scene: 'meadow',
      trust: 85,
      trustGoal: 100,
      step: 3,
      mood: 'golden',
      log: [],
    },
  });
  const depletedHtml = renderTrustEncounter(depletedView);
  assert.match(depletedHtml, /Golden Trust Turn!/);
  assert.doesNotMatch(depletedHtml, /data-encounter-action="befriend"/);
  assert.match(depletedHtml, /Rest at camp to recharge abilities/);
  assert.match(depletedHtml, /no spare treats right now/);
});
