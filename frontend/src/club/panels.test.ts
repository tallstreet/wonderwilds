import assert from 'node:assert/strict';
import test from 'node:test';
import { CLUB, SCENES } from './content.ts';
import { companionCard, panels } from './panels.ts';
import type { ClubFriend, ClubView } from './view.ts';

function friend(id: string, overrides: Partial<ClubFriend> = {}): ClubFriend {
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

test('region map wraps non-current thumbnails in a follow-the-trail button', () => {
  const view = { area: { id: 'village' } } as ClubView;
  const html = panels.map!.body(view);

  assert.match(
    html,
    /<article class="region-entry here"><img class="region-thumbnail game-art"/,
    'current region thumbnail stays non-interactive',
  );
  assert.match(
    html,
    /<button type="button" class="region-thumbnail-button" data-route="meadow" aria-label="Follow the trail to Honeybell Meadow" title="Follow the trail to Honeybell Meadow"><img class="region-thumbnail game-art"/,
    'other region thumbnails trigger Follow the trail via data-route',
  );
});

test('companion HUD card and friends panel display 2-companion squad, 1.5x STAB, Affinity Wheel, and camp rest', () => {
  const pip = friend('pip', { active: true });
  const skipper = friend('skipper', { partner: true });
  const mochi = friend('mochi');
  const view = {
    area: SCENES.orchard!,
    activeFriend: pip,
    partnerFriend: skipper,
    friends: [pip, skipper, mochi],
    abilityCharges: 2,
    maxAbilityCharges: 4,
  } as ClubView;

  const hud = companionCard(view);
  assert.match(hud, /companion-summary home-boost/, 'partner affinity counter triggers HUD boost');
  assert.match(hud, /partner-pip/, 'HUD shows partner portrait pip');
  assert.match(hud, /1\.5×/, 'HUD displays 1.5x STAB badge');
  assert.match(hud, /2 of 4 ability charges/, 'HUD exposes accessible ability charges');

  const roster = panels.friends!.body(view);
  assert.match(roster, /Affinity Wheel/, 'Friends panel renders Affinity Wheel guide');
  assert.match(roster, /data-action="rest-camp"/, 'Friends panel exposes Rest at camp button');
  assert.match(
    roster,
    /data-select-partner="mochi"/,
    'Joined non-partner exposes Set partner button',
  );
  assert.match(roster, /data-select-partner=""/, 'Active partner exposes Rest partner button');
  assert.match(roster, /Cools Sun · 1\.5×/, 'Companion card shows obstacle counter STAB chip');
});
