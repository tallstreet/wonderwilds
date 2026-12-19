import assert from 'node:assert/strict';
import test from 'node:test';
import type { ClubSnapshot } from '../../../contracts/generated/contracts.ts';
import { CLUB } from './content.ts';
import {
  COOP_FORM_ID,
  LinkCableClient,
  describeLinkWave,
  describeRelaySignal,
  describeSwapSignal,
  giftXpFor,
  renderLinkCablePanel,
  renderTradedBadge,
  tradedCountFor,
  type LinkCableSnapshot,
} from './link-cable.ts';
import { panels } from './panels.ts';
import { viewFor } from './view.ts';

function sampleSnapshot(overrides?: Partial<NonNullable<ClubSnapshot['club']>>): ClubSnapshot {
  const quest = {
    id: 'm1',
    kind: 'errand' as const,
    title: 'First Trail',
    area: 'meadow',
    resident: 'ranger_moss',
    description: 'Walk the meadow together.',
    status: 'active' as const,
    objective: 'Walk the meadow',
    gathering: false,
    current: 0,
    total: 1,
    targetIds: [],
    patch: 'meadow',
    steps: [],
  };
  return {
    schemaVersion: '1.0',
    revision: 2,
    adopted: true,
    club: {
      scene: 'meadow',
      position: { x: 61, y: 137 },
      activeFriend: 'pip',
      friends: [
        {
          id: 'pip',
          name: 'Pip',
          type: 'Meadow',
          description: 'A curious red fox.',
          ability: 'Scent Trail',
          hint: 'Loves meadow moonflowers.',
          joined: true,
          active: true,
          level: 2,
          totalXp: 35,
          xp: 10,
          xpNeeded: 40,
          stage: 'Sprout',
          maxLevel: false,
          partner: true,
          equippedTricks: [],
          unlockedForms: [],
        },
      ],
      items: [
        {
          id: 'bellflower',
          name: 'Moonflower',
          description: 'A soft-petaled flower that chimes in a breeze.',
          count: 2,
          discovered: true,
          canGive: true,
        },
        {
          id: 'shell',
          name: 'Star Shell',
          description: 'A pearly shell that catches the harbor lantern’s light.',
          count: 1,
          discovered: true,
          canGive: true,
        },
      ],
      journal: [quest],
      quest,
      patches: 0,
      patchTotal: 6,
      gifts: { bellflower: 2, shell: 1 },
      trainingSessions: 0,
      finished: false,
      harvested: {},
      tradedItems: { bellflower: 1 },
      relayBadges: [],
      curios: [],
      unlockedForms: {},
      ...overrides,
    },
  };
}

test('traded items calculate +50% bonus XP and stack with favorite treats', () => {
  const view = viewFor(sampleSnapshot());
  assert.equal(tradedCountFor(view, 'bellflower'), 1);
  assert.equal(tradedCountFor(view, 'shell'), 0);

  const activeHome = CLUB.companions[view.activeFriend.id]?.home;
  const bellflowerFav = CLUB.items.bellflower?.area === activeHome;
  const expectedBase = bellflowerFav ? CLUB.giftXp + Math.floor(CLUB.giftXp / 2) : CLUB.giftXp;
  const expectedTraded = expectedBase + Math.floor(expectedBase / 2);

  const tradedGift = giftXpFor(view, 'bellflower');
  assert.equal(tradedGift.traded, true);
  assert.equal(tradedGift.favorite, bellflowerFav);
  assert.equal(tradedGift.xp, expectedTraded);

  const plainNonTraded = giftXpFor(view, 'shell');
  assert.equal(plainNonTraded.traded, false);
  assert.equal(plainNonTraded.favorite, false);
  assert.equal(plainNonTraded.xp, CLUB.giftXp);

  assert.match(renderTradedBadge(2), /Link Cable \+50% XP \(×2\)/);
});

test('satchel panel shows celebratory traded badge and Link Cable entry', () => {
  const view = viewFor(sampleSnapshot());
  const expectedXp = giftXpFor(view, 'bellflower').xp;
  const html = panels.satchel!.body(view);
  assert.match(html, /Link Cable \+50% XP/);
  assert.match(html, new RegExp(`\\+${expectedXp} XP`));
  assert.match(html, /data-panel="link"/);
});

test('LinkCableClient sends CSRF and X-Wonderwilds-Profile headers', async () => {
  const requests: Array<{
    url: string;
    method: string;
    csrf: string | null;
    profile: string | null;
    body?: unknown;
  }> = [];
  const fakeLink: LinkCableSnapshot = {
    schemaVersion: '1.0',
    revision: 1,
    selfProfileId: 'profile-a',
    householdProfiles: [
      { id: 'profile-a', displayName: 'Rowan', adopted: true },
      { id: 'profile-b', displayName: 'Fern', adopted: true },
    ],
    swap: null,
    relay: null,
    activeRelayActivity: null,
    recentSwaps: [],
  };

  const client = new LinkCableClient('profile-a', 'csrf-token-123', (async (
    input: RequestInfo | URL,
    init?: RequestInit,
  ) => {
    const headers = new Headers(init?.headers);
    requests.push({
      url: String(input),
      method: init?.method ?? 'GET',
      csrf: headers.get('X-CSRF-Token'),
      profile: headers.get('X-Wonderwilds-Profile'),
      body: init?.body ? JSON.parse(String(init.body)) : undefined,
    });
    return new Response(JSON.stringify(fakeLink), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }) as typeof fetch);

  await client.snapshot();
  await client.swap({ type: 'start', partnerProfileId: 'profile-b' });
  await client.relay({ type: 'start_solo' });

  assert.equal(requests.length, 3);
  assert.equal(requests[0]!.url, '/api/v1/club/link');
  assert.equal(requests[0]!.method, 'GET');
  assert.equal(requests[0]!.profile, 'profile-a');
  assert.equal(requests[1]!.url, '/api/v1/club/link/swap');
  assert.equal(requests[1]!.csrf, 'csrf-token-123');
  assert.deepEqual((requests[1]!.body as { payload: unknown }).payload, {
    type: 'start',
    partnerProfileId: 'profile-b',
  });
  assert.equal(requests[2]!.url, '/api/v1/club/link/relay');
  assert.deepEqual((requests[2]!.body as { payload: unknown }).payload, { type: 'start_solo' });
});

test('renderLinkCablePanel renders structured two-party swap, age-adapted relay, and solo fallback', () => {
  const view = viewFor(
    sampleSnapshot({
      relayBadges: ['friendship_relay_patch'],
      unlockedForms: { pip: [COOP_FORM_ID] },
      friends: [
        {
          id: 'pip',
          name: 'Pip',
          type: 'Meadow',
          description: 'A curious red fox.',
          ability: 'Scent Trail',
          hint: 'Loves meadow moonflowers.',
          joined: true,
          active: true,
          level: 3,
          totalXp: 75,
          xp: 10,
          xpNeeded: 40,
          stage: 'Sprout',
          maxLevel: false,
          partner: true,
          equippedTricks: [],
          unlockedForms: [COOP_FORM_ID],
        },
      ],
    }),
  );

  const link: LinkCableSnapshot = {
    schemaVersion: '1.0',
    revision: 3,
    selfProfileId: 'profile-a',
    householdProfiles: [
      { id: 'profile-a', displayName: 'Rowan', adopted: true },
      { id: 'profile-b', displayName: 'Fern', adopted: true },
    ],
    swap: {
      swapId: 'swap-1',
      initiatorProfileId: 'profile-a',
      partnerProfileId: 'profile-b',
      offers: {
        'profile-a': { kind: 'treat', id: 'bellflower' },
        'profile-b': { kind: 'postcard', id: 'meadow' },
      },
      confirmedProfileIds: ['profile-b'],
      completed: false,
    },
    relay: {
      relayId: 'relay-1',
      mode: 'coop',
      participants: ['profile-a', 'profile-b'],
      completedSteps: { 'profile-a': 0, 'profile-b': 1 },
      completed: false,
    },
    activeRelayActivity: {
      id: 'act-1',
      presentation: {
        title: 'Meadow Relay Question',
        prompt: 'What is 3 + 2?',
      },
      task: {
        kind: 'choice',
        choices: [
          { id: 'c1', label: '4' },
          { id: 'c2', label: '5' },
        ],
      },
      hintCount: 2,
      workedExample: true,
      revealedHint: 'Count 2 more after 3.',
    },
    curriculumGoal: {
      learnerAge: 6,
      skillId: 'math.add.within_10',
      subject: 'math',
      objective: 'Add numbers within 10',
    },
    recentSwaps: [],
  };

  const html = renderLinkCablePanel(view, link, [
    {
      profileId: 'profile-b',
      name: 'Fern',
      x: 80,
      y: 120,
      targetX: 80,
      targetY: 120,
      facing: 'down',
    },
  ]);

  assert.match(html, /Confirm swap/);
  assert.match(html, /Next Learning Goal \(Age 6\)/);
  assert.match(html, /Add numbers within 10/);
  assert.match(html, /What is 3 \+ 2\?/);
  assert.match(html, /Count 2 more after 3/);
  assert.match(html, /Continue with guide/);
  assert.match(html, /Equip Relay Guardian/);
  assert.match(html, /data-link-wave="want_swap"/);
});

test('structured Meadow signal descriptions never require free-text chat', () => {
  assert.match(
    describeLinkWave({
      profileId: 'p2',
      name: 'Fern',
      kind: 'want_swap',
    }),
    /Fern wants to trade treats or postcards/,
  );
  assert.match(
    describeSwapSignal({
      profileId: 'p2',
      name: 'Fern',
      action: 'completed',
    }),
    /Link Cable swap complete/,
  );
  assert.match(
    describeRelaySignal({
      profileId: 'p2',
      name: 'Fern',
      action: 'completed',
    }),
    /Rescue Relay complete/,
  );
});
