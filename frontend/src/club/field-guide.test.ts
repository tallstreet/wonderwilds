import assert from 'node:assert/strict';
import test from 'node:test';
import {
  FIELD_GUIDE_ORDER,
  hasTrailSprint,
  isGlimmerDiscovered,
  nextTrickLoadout,
  orderedFieldGuideFriends,
  renderFieldGuidePanel,
  renderStarterAdoption,
  renderTransformationModal,
} from './field-guide.ts';
import { companionVisualForm, stagedPortrait } from './ui-art.ts';
import type { ClubFriend, ClubView } from './view.ts';

function makeFriend(overrides: Partial<ClubFriend> & { id: string; name: string }): ClubFriend {
  return {
    type: 'Grove',
    description: 'A friendly trail scout.',
    ability: 'Leaf leap',
    hint: 'Meet in Clover Village.',
    art: overrides.id,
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
    ...overrides,
  };
}

function makeView(overrides?: Partial<ClubView>): ClubView {
  const friends: ClubFriend[] = FIELD_GUIDE_ORDER.map((id, idx) =>
    makeFriend({
      id,
      name: id[0]!.toUpperCase() + id.slice(1),
      joined: idx === 0,
      active: idx === 0,
      level: idx === 0 ? 2 : 1,
      stage: idx === 0 ? 'Scout' : 'Rookie',
      unlockedForms: idx === 0 ? ['rookie', 'scout'] : [],
      equippedForm: idx === 0 ? 'scout' : undefined,
      equippedTricks: idx === 0 ? ['sniff_treats', 'trail_sprint'] : [],
    }),
  );
  return {
    area: { id: 'village', name: 'Clover Village' } as ClubView['area'],
    activeFriend: friends[0]!,
    partnerFriend: null,
    friends,
    items: [],
    journal: [
      {
        id: 'berries',
        kind: 'errand',
        title: 'A berry good start',
        area: 'village',
        resident: 'juniper',
        description: 'Pick sunberries',
        patch: 'berries',
        patchName: 'Garden patch',
        status: 'complete',
        objective: 'Done',
        current: 3,
        total: 3,
        steps: [],
        targetIds: [],
        gathering: false,
        iconItem: 'sunberry',
      },
    ],
    quest: {} as ClubView['quest'],
    patches: 1,
    patchTotal: 1,
    bagCount: 0,
    harvested: {},
    adopted: true,
    abilityCharges: 4,
    maxAbilityCharges: 4,
    equippedTricks: { pip: ['sniff_treats', 'trail_sprint'] },
    unlockedForms: { pip: ['rookie', 'scout'] },
    equippedForms: { pip: 'scout' },
    activeEncounter: null,
    unlockedShortcuts: [],
    secretsFound: [],
    curios: [],
    tradedItems: {},
    relayBadges: [],
    ...overrides,
  };
}

test('3-starter adoption selector renders Pip, Mochi, and Skipper with selected state', () => {
  const html = renderStarterAdoption('mochi', '<div id="age-slot"></div>', true);
  assert.match(html, /data-pick-starter="pip"/);
  assert.match(html, /data-pick-starter="mochi"[^>]*aria-checked="true"/);
  assert.match(html, /data-pick-starter="skipper"/);
  assert.match(html, /data-adopt="mochi"/);
  assert.match(html, /Adopt Mochi/);
  assert.match(html, /id="age-slot"/);
});

test('Field Guide renders #01-#10 in order plus #11 secret Glimmer slot and silhouettes', () => {
  const view = makeView();
  const ordered = orderedFieldGuideFriends(view);
  assert.equal(ordered[0]!.id, 'pip');
  assert.equal(ordered[9]!.id, 'frost');

  const html = renderFieldGuidePanel(view);
  assert.match(html, /#01/);
  assert.match(html, /#10/);
  assert.match(html, /#11/);
  assert.match(html, /1 of 10/);
  assert.match(html, /is-silhouette/);
  assert.match(html, /Habitat:/);
  assert.match(html, /Field Guide Checklist/);
  assert.match(html, /Garden patch/);
  assert.match(html, /\?\?\?/);
  assert.equal(isGlimmerDiscovered(view), false);

  const revealedView = makeView({ secretsFound: ['s1', 's2', 's3'] });
  assert.equal(isGlimmerDiscovered(revealedView), true);
  const revealedHtml = renderFieldGuidePanel(revealedView);
  assert.match(revealedHtml, /Glimmer/);
  assert.match(revealedHtml, /Revealed/);
});

test('nextTrickLoadout enforces 2-of-4 active field tricks and swaps smoothly', () => {
  assert.deepEqual(nextTrickLoadout([], 'sniff_treats'), ['sniff_treats']);
  assert.deepEqual(nextTrickLoadout(['sniff_treats'], 'trail_sprint'), [
    'sniff_treats',
    'trail_sprint',
  ]);
  assert.deepEqual(nextTrickLoadout(['sniff_treats', 'trail_sprint'], 'calm_critters'), [
    'trail_sprint',
    'calm_critters',
  ]);
  assert.deepEqual(nextTrickLoadout(['trail_sprint', 'calm_critters'], 'trail_sprint'), [
    'calm_critters',
  ]);
  assert.equal(hasTrailSprint(makeView()), true);
});

test('stage transformations render form overlays and celebratory modal', () => {
  const scoutPip = makeFriend({
    id: 'pip',
    name: 'Pip',
    joined: true,
    level: 2,
    stage: 'Scout',
    equippedForm: 'scout',
  });
  assert.equal(companionVisualForm(scoutPip), 'scout');
  assert.match(stagedPortrait(scoutPip), /stage-accessory form-scout/);

  const guardianPip = makeFriend({
    id: 'pip',
    name: 'Pip',
    joined: true,
    level: 5,
    stage: 'Guardian',
    equippedForm: 'guardian',
  });
  assert.equal(companionVisualForm(guardianPip), 'guardian');
  assert.match(stagedPortrait(guardianPip), /stage-accessory form-guardian/);

  const modalHtml = renderTransformationModal(guardianPip, {
    title: 'Practice complete!',
    text: 'Pip mastered the trail.',
    xp: 14,
  });
  assert.match(modalHtml, /Pip grew into a Guardian!/);
  assert.match(modalHtml, /Glowing Guardian cloak/);
  assert.match(modalHtml, /Double Harvest/);
  assert.match(modalHtml, /\+14 friendship XP/);
});
