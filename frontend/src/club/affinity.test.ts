import assert from 'node:assert/strict';
import test from 'node:test';
import {
  AFFINITY_GROUPS,
  affinityGroupForType,
  applyStabPreview,
  evaluateCompanionBoost,
  evaluateSquadBoost,
  isStrongAgainst,
  renderAffinityWheelGuide,
  renderSquadSummary,
  sceneAffinityType,
} from './affinity.ts';
import { CLUB, SCENES } from './content.ts';
import type { ClubFriend, ClubView } from './view.ts';

function makeFriend(id: string, overrides: Partial<ClubFriend> = {}): ClubFriend {
  const base = CLUB.companions[id]!;
  return {
    id: base.id,
    name: base.name,
    type: base.type,
    description: base.description,
    ability: base.ability,
    hint: base.hint,
    art: base.art,
    joined: true,
    active: false,
    partner: false,
    level: 2,
    stage: 'Scout',
    totalXp: 24,
    xp: 4,
    xpNeeded: 28,
    maxLevel: false,
    ...overrides,
  };
}

function makeView(
  areaId: string,
  active: ClubFriend,
  partner: ClubFriend | null,
  charges = 4,
): ClubView {
  const friends = [active, ...(partner ? [partner] : [])];
  return {
    area: SCENES[areaId]!,
    activeFriend: active,
    partnerFriend: partner,
    friends,
    items: [],
    journal: [],
    quest: {
      id: 'berries',
      kind: 'errand',
      title: 'Sunberry picnic',
      area: areaId,
      resident: 'juniper',
      description: 'Gather berries',
      status: 'active',
      objective: 'Gather berries',
      current: 0,
      total: 3,
      steps: [],
      targetIds: [],
      gathering: true,
      iconItem: 'sunberry',
    },
    patches: 0,
    patchTotal: 5,
    bagCount: 0,
    harvested: {},
    adopted: true,
    abilityCharges: charges,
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
  };
}

test('all 10 companion types map into 5 balanced affinity groups', () => {
  assert.equal(AFFINITY_GROUPS.length, 5);
  const typesByGroup = new Map<string, Set<string>>();
  for (const companion of Object.values(CLUB.companions)) {
    const group = affinityGroupForType(companion.type);
    assert.ok(group, `missing affinity group for ${companion.id} (${companion.type})`);
    const types = typesByGroup.get(group.id) ?? new Set<string>();
    types.add(companion.type);
    typesByGroup.set(group.id, types);
  }
  assert.equal(typesByGroup.size, 5);
  for (const [id, types] of typesByGroup) {
    assert.equal(types.size, 2, `group ${id} should have 2 companion types`);
  }
});

test('5-group affinity obstacle cycle matches specification', () => {
  assert.equal(isStrongAgainst('Sun', 'Ice'), true);
  assert.equal(isStrongAgainst('Star', 'Mist'), true);
  assert.equal(isStrongAgainst('Tide', 'Stone'), true);
  assert.equal(isStrongAgainst('Mist', 'Sun'), true);
  assert.equal(isStrongAgainst('Grove', 'Tide'), true);
  assert.equal(isStrongAgainst('Fern', 'Stone'), true);
  assert.equal(isStrongAgainst('Sky', 'Grove'), true);
  assert.equal(isStrongAgainst('Dream', 'Mist'), true);
  assert.equal(isStrongAgainst('Ice', 'Sky'), true);
  assert.equal(isStrongAgainst('Stone', 'Tide'), true);
  assert.equal(isStrongAgainst('Sun', 'Tide'), false);
  assert.equal(isStrongAgainst('Grove', 'Sky'), false);
});

test('every authored scene resolves to a valid affinity type', () => {
  for (const sceneId of Object.keys(SCENES)) {
    const type = sceneAffinityType(sceneId);
    assert.ok(type, `scene ${sceneId} should map to an affinity type`);
    assert.ok(affinityGroupForType(type), `type ${type} should belong to an affinity group`);
  }
});

test('STAB 1.5x boost evaluates active and partner companions accurately', () => {
  assert.equal(applyStabPreview(1), 2);
  assert.equal(applyStabPreview(2), 3);
  assert.equal(applyStabPreview(12), 18);
  assert.equal(applyStabPreview(20), 30);

  const pip = makeFriend('pip', { active: true });
  const skipper = makeFriend('skipper', { partner: true });

  // Pip shines at home in village.
  const pipHome = evaluateCompanionBoost(pip, 'village');
  assert.equal(pipHome?.kind, 'home');
  assert.match(pipHome?.badgeText ?? '', /1\.5×/);

  // Pip alone in orchard (Sun) gets no boost.
  assert.equal(evaluateCompanionBoost(pip, 'orchard'), null);

  // Pairing Skipper (Tide -> cools Sun) grants the squad a partner affinity counter boost!
  const squadView = makeView('orchard', pip, skipper, 2);
  const boost = evaluateSquadBoost(squadView);
  assert.ok(boost);
  assert.equal(boost.fromPartner, true);
  assert.equal(boost.kind, 'counter');
  assert.equal(boost.friendId, 'skipper');
});

test('visual Affinity Wheel guide and squad summary render accessible controls', () => {
  const pip = makeFriend('pip', { active: true });
  const maple = makeFriend('maple', { partner: true });
  const view = makeView('frostpass', pip, maple, 1);

  const squadHtml = renderSquadSummary(view);
  assert.match(squadHtml, /Ability charges <b>1\/4<\/b>/);
  assert.match(squadHtml, /data-action="rest-camp"/);
  assert.match(squadHtml, /1\.5× Shines Here active:/);
  assert.match(squadHtml, /Maple/);

  const wheelHtml = renderAffinityWheelGuide(view);
  assert.match(wheelHtml, /<svg class="affinity-wheel-svg"/);
  assert.match(wheelHtml, /Sun \/ Star/);
  assert.match(wheelHtml, /Ice \/ Mist/);
  assert.match(wheelHtml, /1\.5× here/);
});
