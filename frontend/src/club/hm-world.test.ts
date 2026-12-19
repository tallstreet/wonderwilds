import assert from 'node:assert/strict';
import test from 'node:test';
import { CLUB, SCENES } from './content.ts';
import {
  firstTrailWithShortcuts,
  inspectShortcut,
  isMidGameHubOpen,
  mapAreaBadges,
  mapHubSummary,
  parseShortcutEntityId,
  sceneShortcuts,
  shortcutEntityId,
  shortcutKey,
  shortcutToEntity,
} from './hm-world.ts';
import { panels } from './panels.ts';
import type { ClubFriend, ClubView } from './view.ts';

function makeFriend(id: string, joined = true): ClubFriend {
  const def = CLUB.companions[id]!;
  return {
    ...def,
    joined,
    active: false,
    partner: false,
    level: 1,
    stage: CLUB.stages[0]!.name,
    totalXp: 0,
    xp: 0,
    xpNeeded: 20,
    maxLevel: false,
    equippedTricks: [],
    unlockedForms: [],
  };
}

function makeView(overrides: Partial<ClubView> = {}): ClubView {
  const pip = { ...makeFriend('pip', true), active: true };
  return {
    area: SCENES.village!,
    activeFriend: pip,
    partnerFriend: null,
    friends: [pip, makeFriend('clover', false), makeFriend('breeze', false)],
    items: [],
    journal: [],
    quest: {
      id: '',
      kind: 'errand',
      title: '',
      area: 'village',
      resident: '',
      description: '',
      status: 'locked',
      objective: '',
      current: 0,
      total: 0,
      steps: [],
      targetIds: [],
      gathering: false,
      iconItem: 'badge',
    },
    patches: 0,
    patchTotal: 0,
    bagCount: 0,
    harvested: {},
    adopted: true,
    abilityCharges: 4,
    maxAbilityCharges: 4,
    equippedTricks: {},
    unlockedForms: {},
    equippedForms: {},
    activeEncounter: null,
    unlockedShortcuts: [],
    secretsFound: [],
    curios: [],
    tradedItems: {},
    relayBadges: [],
    ...overrides,
  };
}

test('all 6 authored HM shortcuts exist across early scenes with distinct obstacle kinds', () => {
  const expected: [string, string, string][] = [
    ['village', 'vine-chasm', 'clover'],
    ['village', 'frost-bridge', 'frost'],
    ['orchard', 'sandstone-wall', 'pebble'],
    ['cove', 'misty-stones', 'moss'],
    ['meadow', 'star-archway', 'luma'],
    ['glade', 'wind-ledge', 'breeze'],
  ];
  for (const [sceneId, shortcutId, friendId] of expected) {
    const shortcut = sceneShortcuts(SCENES[sceneId]!).find((s) => s.id === shortcutId);
    assert.ok(shortcut, `expected shortcut ${sceneId}:${shortcutId}`);
    assert.equal(shortcut.requiredFriend, friendId);
    const entity = shortcutToEntity(shortcut, false);
    assert.equal(parseShortcutEntityId(entity.id), shortcutId);
    assert.match(entity.kind, /^shortcut-/);
  }
});

test('inspectShortcut shows curiosity hint without companion, unlocks with active or partner, and travels once open', () => {
  const vineChasm = sceneShortcuts(SCENES.village!).find((s) => s.id === 'vine-chasm')!;

  // Without Clover: curiosity hint naming Vine weave
  const locked = inspectShortcut(makeView(), vineChasm);
  assert.equal(locked.kind, 'dialogue');
  assert.match(locked.text, /Vine weave/);

  // With Clover joined but neither active nor partner: includes switch nudge
  const joinedNotActive = inspectShortcut(
    makeView({ friends: [makeFriend('pip', true), makeFriend('clover', true)] }),
    vineChasm,
  );
  assert.equal(joinedNotActive.kind, 'dialogue');
  assert.match(joinedNotActive.text, /Switch to Clover/);

  // With Clover as partner: triggers UnlockShortcut
  const withPartner = inspectShortcut(
    makeView({ partnerFriend: makeFriend('clover', true) }),
    vineChasm,
  );
  assert.deepEqual(withPartner, {
    kind: 'unlock',
    scene: 'village',
    shortcutId: 'vine-chasm',
  });

  // Already unlocked wind-ledge in glade travels directly to windmills
  const windLedge = sceneShortcuts(SCENES.glade!).find((s) => s.id === 'wind-ledge')!;
  const openTravel = inspectShortcut(
    makeView({
      area: SCENES.glade!,
      unlockedShortcuts: [shortcutKey('glade', 'wind-ledge')],
    }),
    windLedge,
  );
  assert.deepEqual(openTravel, { kind: 'travel', to: 'windmills' });
});

test('firstTrailWithShortcuts uses unlocked wind-ledge from glade to windmills', () => {
  assert.equal(firstTrailWithShortcuts('glade', 'windmills', []), 'trail-orchard-return');
  assert.equal(
    firstTrailWithShortcuts('glade', 'windmills', ['glade:wind-ledge']),
    shortcutEntityId('wind-ledge'),
  );
});

test('mid-game open hub status and mapPanel badges reflect onboarding and shortcut progress', () => {
  const before = makeView({
    journal: [{ ...makeView().quest, id: 'berries', status: 'complete' }],
  });
  assert.equal(isMidGameHubOpen(before), false);

  const afterChimes = makeView({
    journal: [
      { ...makeView().quest, id: 'berries', status: 'complete' },
      { ...makeView().quest, id: 'chimes', status: 'complete' },
    ],
    unlockedShortcuts: ['village:vine-chasm'],
  });
  assert.equal(isMidGameHubOpen(afterChimes), true);
  assert.match(mapHubSummary(afterChimes), /Open Hub unlocked/);
  assert.match(mapHubSummary(afterChimes), /1\/6 ability shortcuts open/);
  assert.match(mapAreaBadges(SCENES.fernfall!, afterChimes), /Open hub/);
  assert.match(mapAreaBadges(SCENES.village!, afterChimes), /1\/2 shortcuts/);

  const html = panels.map!.body(afterChimes);
  assert.match(html, /Open Hub unlocked/);
  assert.match(html, /1\/2 shortcuts/);
});
