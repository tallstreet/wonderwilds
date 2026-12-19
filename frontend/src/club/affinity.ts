import { CLUB, SCENES } from './content.ts';
import { htmlText, icon, portrait } from './ui-art.ts';
import type { ClubFriend, ClubView } from './view.ts';

export type AffinityGroupId = 'sun_star' | 'tide_mist' | 'grove_fern' | 'sky_dream' | 'ice_stone';

export interface AffinityGroupInfo {
  id: AffinityGroupId;
  label: string;
  types: readonly [string, string];
  verb: string;
  counters: readonly [string, string];
  countersLabel: string;
  color: string;
  accent: string;
  glyph: string;
}

/**
 * Five intuitive elemental/nature affinity groups forming a clear obstacle cycle:
 * - Sun / Star clears Ice / Mist
 * - Tide / Mist cools Stone / Sun
 * - Grove / Fern bridges Tide / Stone
 * - Sky / Dream lifts Grove / Mist
 * - Ice / Stone anchors Sky / Tide
 */
export const AFFINITY_GROUPS: readonly AffinityGroupInfo[] = [
  {
    id: 'sun_star',
    label: 'Sun / Star',
    types: ['Sun', 'Star'],
    verb: 'clears',
    counters: ['Ice', 'Mist'],
    countersLabel: 'Ice / Mist',
    color: '#d48a28',
    accent: '#fff4dc',
    glyph: 'sun',
  },
  {
    id: 'tide_mist',
    label: 'Tide / Mist',
    types: ['Tide', 'Mist'],
    verb: 'cools',
    counters: ['Stone', 'Sun'],
    countersLabel: 'Stone / Sun',
    color: '#3f8f88',
    accent: '#e1f5f5',
    glyph: 'tide',
  },
  {
    id: 'grove_fern',
    label: 'Grove / Fern',
    types: ['Grove', 'Fern'],
    verb: 'bridges',
    counters: ['Tide', 'Stone'],
    countersLabel: 'Tide / Stone',
    color: '#3d8b5e',
    accent: '#e4f5ea',
    glyph: 'leaf',
  },
  {
    id: 'sky_dream',
    label: 'Sky / Dream',
    types: ['Sky', 'Dream'],
    verb: 'lifts',
    counters: ['Grove', 'Mist'],
    countersLabel: 'Grove / Mist',
    color: '#6b7fc2',
    accent: '#ebe8fa',
    glyph: 'star',
  },
  {
    id: 'ice_stone',
    label: 'Ice / Stone',
    types: ['Ice', 'Stone'],
    verb: 'anchors',
    counters: ['Sky', 'Tide'],
    countersLabel: 'Sky / Tide',
    color: '#5c84ad',
    accent: '#e6eff8',
    glyph: 'crest',
  },
] as const;

const SCENE_AFFINITY: Record<string, string> = {
  village: 'Grove',
  meadow: 'Dream',
  cove: 'Tide',
  orchard: 'Sun',
  sundial: 'Sun',
  glade: 'Star',
  fernfall: 'Fern',
  mossbridge: 'Fern',
  cedarwatch: 'Fern',
  amberwoods: 'Stone',
  redrock: 'Stone',
  windmills: 'Sky',
  bellcrest: 'Sky',
  skycrag: 'Sky',
  coralbay: 'Mist',
  mistisle: 'Mist',
  reedfen: 'Mist',
  frostpass: 'Ice',
  glacierbay: 'Ice',
  silverpeak: 'Ice',
};

const REGION_AFFINITY: Record<string, string> = {
  'Emerald Pinewoods': 'Fern',
  'Sunstone Canyons': 'Stone',
  'Breezebell Highlands': 'Sky',
  'Tidewater Marshes': 'Mist',
  'Silverpeak Alpine': 'Ice',
  'Clover Valley': 'Grove',
};

export function affinityGroupForType(companionType: string): AffinityGroupInfo | null {
  const normalized = companionType.trim().toLowerCase();
  return (
    AFFINITY_GROUPS.find((group) => group.types.some((t) => t.toLowerCase() === normalized)) ?? null
  );
}

export function isStrongAgainst(attackerType: string, obstacleType: string): boolean {
  const group = affinityGroupForType(attackerType);
  if (!group) return false;
  const target = obstacleType.trim().toLowerCase();
  return group.counters.some((counter) => counter.toLowerCase() === target);
}

export function sceneAffinityType(sceneId: string): string | null {
  if (Object.hasOwn(SCENE_AFFINITY, sceneId)) return SCENE_AFFINITY[sceneId]!;
  const scene = SCENES[sceneId];
  if (scene && Object.hasOwn(REGION_AFFINITY, scene.region)) {
    return REGION_AFFINITY[scene.region]!;
  }
  return null;
}

export type BoostKind = 'home' | 'counter' | 'match';

export interface CompanionBoost {
  friendId: string;
  friendName: string;
  companionType: string;
  ability: string;
  kind: BoostKind;
  verb: string;
  sceneType: string | null;
  badgeText: string;
  summaryText: string;
}

export interface SquadBoost extends CompanionBoost {
  fromPartner: boolean;
}

/** Preview of the server-authoritative 1.5x STAB multiplier (rounds half up). */
export function applyStabPreview(base: number): number {
  return Math.floor((base * 3 + 1) / 2);
}

export function evaluateCompanionBoost(
  friend: Pick<ClubFriend, 'id' | 'name' | 'type' | 'ability' | 'joined'>,
  sceneId: string,
): CompanionBoost | null {
  if (!friend.joined) return null;
  const group = affinityGroupForType(friend.type);
  if (!group) return null;
  const home = CLUB.companions[friend.id]?.home;
  const sceneType = sceneAffinityType(sceneId);

  if (home === sceneId) {
    return {
      friendId: friend.id,
      friendName: friend.name,
      companionType: friend.type,
      ability: friend.ability,
      kind: 'home',
      verb: group.verb,
      sceneType,
      badgeText: 'Shines here · 1.5×',
      summaryText: `${friend.name} shines at home for 1.5× XP & Trust`,
    };
  }

  if (sceneType && isStrongAgainst(friend.type, sceneType)) {
    return {
      friendId: friend.id,
      friendName: friend.name,
      companionType: friend.type,
      ability: friend.ability,
      kind: 'counter',
      verb: group.verb,
      sceneType,
      badgeText: `${group.verb[0]!.toUpperCase()}${group.verb.slice(1)} ${sceneType} · 1.5×`,
      summaryText: `${friend.name} (${friend.type}) ${group.verb} ${sceneType} for 1.5× XP & Trust`,
    };
  }

  if (sceneType && affinityGroupForType(sceneType)?.id === group.id) {
    return {
      friendId: friend.id,
      friendName: friend.name,
      companionType: friend.type,
      ability: friend.ability,
      kind: 'match',
      verb: group.verb,
      sceneType,
      badgeText: 'Shines here · 1.5×',
      summaryText: `${friend.name} (${friend.type}) matches ${sceneType} for 1.5× XP & Trust`,
    };
  }

  return null;
}

const BOOST_PRIORITY: Record<BoostKind, number> = {
  home: 0,
  counter: 1,
  match: 2,
};

export function evaluateSquadBoost(view: ClubView): SquadBoost | null {
  const activeBoost = evaluateCompanionBoost(view.activeFriend, view.area.id);
  const partnerBoost = view.partnerFriend
    ? evaluateCompanionBoost(view.partnerFriend, view.area.id)
    : null;

  if (activeBoost && partnerBoost) {
    return BOOST_PRIORITY[partnerBoost.kind] < BOOST_PRIORITY[activeBoost.kind]
      ? { ...partnerBoost, fromPartner: true }
      : { ...activeBoost, fromPartner: false };
  }
  if (activeBoost) return { ...activeBoost, fromPartner: false };
  if (partnerBoost) return { ...partnerBoost, fromPartner: true };
  return null;
}

/** Compact charge pips HTML for HUD or panel display. */
export function renderChargePips(charges: number, maxCharges: number): string {
  const safeMax = Math.max(1, maxCharges);
  const safeCharges = Math.max(0, Math.min(safeMax, charges));
  return Array.from({ length: safeMax }, (_, i) => {
    const filled = i < safeCharges;
    return `<span class="charge-pip${filled ? ' filled' : ''}" aria-hidden="true"></span>`;
  }).join('');
}

/** Active 2-companion squad & camp ability-charge card shown at the top of the Friends panel. */
export function renderSquadSummary(view: ClubView): string {
  const joinedCount = view.friends.filter((f) => f.joined).length;
  const squadBoost = evaluateSquadBoost(view);
  const needsRest = view.abilityCharges < view.maxAbilityCharges;
  const partnerHtml = view.partnerFriend
    ? `<div class="squad-slot filled">
        <span class="squad-portrait">${portrait(view.partnerFriend)}</span>
        <div class="squad-slot-copy">
          <small>Trail partner</small>
          <strong>${htmlText(view.partnerFriend.name)}</strong>
          <span>${htmlText(view.partnerFriend.type)} · Lv. ${view.partnerFriend.level}</span>
        </div>
        <button type="button" class="button small ghost" data-select-partner="" aria-label="Rest trail partner ${htmlText(view.partnerFriend.name)}">Rest</button>
      </div>`
    : `<div class="squad-slot empty">
        <div class="squad-slot-copy">
          <small>Trail partner</small>
          <strong>${joinedCount >= 2 ? 'Choose a partner below' : 'Unlocks at 2 friends'}</strong>
          <span>${joinedCount >= 2 ? 'Pair a 2nd friend for dual Affinity boosts & shared XP.' : 'Recruit another friend to travel as a 2-companion squad.'}</span>
        </div>
      </div>`;

  return `<section class="squad-card" aria-label="Active rescue squad and ability charges">
    <div class="squad-slots">
      <div class="squad-slot filled lead">
        <span class="squad-portrait">${portrait(view.activeFriend)}</span>
        <div class="squad-slot-copy">
          <small>Lead companion</small>
          <strong>${htmlText(view.activeFriend.name)}</strong>
          <span>${htmlText(view.activeFriend.type)} · Lv. ${view.activeFriend.level}</span>
        </div>
      </div>
      ${partnerHtml}
    </div>
    <div class="squad-status-row">
      <div class="charges-box" role="status" aria-label="Ability charges ${view.abilityCharges} of ${view.maxAbilityCharges}">
        <span class="charges-label">${icon('spark')} Ability charges <b>${view.abilityCharges}/${view.maxAbilityCharges}</b></span>
        <span class="charge-pips">${renderChargePips(view.abilityCharges, view.maxAbilityCharges)}</span>
      </div>
      <button type="button" class="button small${needsRest ? ' primary' : ''}" data-action="rest-camp" aria-label="Rest at camp to refill ability charges">
        ${icon('heart')} ${needsRest ? 'Rest at camp' : 'Campfire ready'}
      </button>
    </div>
    ${
      squadBoost
        ? `<div class="squad-boost-banner">${icon('spark')} <span><strong>1.5× Shines Here active:</strong> ${htmlText(squadBoost.summaryText)}</span></div>`
        : `<div class="squad-boost-banner neutral">${icon('compass')} <span>Match your squad to ${htmlText(view.area.name)}’s affinity for <strong>1.5× XP &amp; Trust</strong>.</span></div>`
    }
  </section>`;
}

/** Visual 5-group Affinity Wheel SVG and accessible obstacle cycle guide. */
export function renderAffinityWheelGuide(view: ClubView): string {
  const sceneType = sceneAffinityType(view.area.id);
  const sceneGroup = sceneType ? affinityGroupForType(sceneType) : null;
  const squadGroups = new Set<AffinityGroupId>();
  const activeGroup = affinityGroupForType(view.activeFriend.type);
  if (activeGroup) squadGroups.add(activeGroup.id);
  const partnerGroup = view.partnerFriend ? affinityGroupForType(view.partnerFriend.type) : null;
  if (partnerGroup) squadGroups.add(partnerGroup.id);

  // Pentagonal layout coordinates for the 5 affinity groups inside viewBox="0 0 280 220"
  const nodes: readonly { group: AffinityGroupInfo; x: number; y: number }[] = [
    { group: AFFINITY_GROUPS[0]!, x: 140, y: 38 }, // Sun / Star (top)
    { group: AFFINITY_GROUPS[1]!, x: 234, y: 92 }, // Tide / Mist (top-right)
    { group: AFFINITY_GROUPS[2]!, x: 198, y: 184 }, // Grove / Fern (bottom-right)
    { group: AFFINITY_GROUPS[3]!, x: 82, y: 184 }, // Sky / Dream (bottom-left)
    { group: AFFINITY_GROUPS[4]!, x: 46, y: 92 }, // Ice / Stone (top-left)
  ];

  const svgNodes = nodes
    .map(({ group, x, y }) => {
      const inSquad = squadGroups.has(group.id);
      const isScene = sceneGroup?.id === group.id;
      const stroke = inSquad ? '#2f5d42' : isScene ? '#b66a1d' : group.color;
      const strokeWidth = inSquad || isScene ? 3 : 1.75;
      return `<g class="affinity-node${inSquad ? ' in-squad' : ''}${isScene ? ' scene-match' : ''}">
        <circle cx="${x}" cy="${y}" r="28" fill="${group.accent}" stroke="${stroke}" stroke-width="${strokeWidth}"></circle>
        <text x="${x}" y="${y - 3}" text-anchor="middle" font-size="9.5" font-weight="700" fill="#2c2530">${htmlText(group.label)}</text>
        <text x="${x}" y="${y + 10}" text-anchor="middle" font-size="8" fill="#5e5463">${htmlText(group.verb)}</text>
      </g>`;
    })
    .join('');

  const listItems = AFFINITY_GROUPS.map((group) => {
    const inSquad = squadGroups.has(group.id);
    const countersScene = Boolean(
      sceneType && group.counters.some((t) => t.toLowerCase() === sceneType.toLowerCase()),
    );
    return `<li class="affinity-rule${inSquad ? ' in-squad' : ''}${countersScene ? ' counters-scene' : ''}">
      <span class="affinity-pill" style="background:${group.accent};border-color:${group.color};color:#2c2530">${icon(group.glyph)} ${htmlText(group.label)}</span>
      <span class="affinity-verb">${htmlText(group.verb)}</span>
      <strong>${htmlText(group.countersLabel)}</strong>
      ${countersScene ? `<span class="affinity-here-tag">1.5× here</span>` : ''}
    </li>`;
  }).join('');

  return `<details class="affinity-guide" open>
    <summary class="affinity-guide-summary">
      ${icon('compass')} <span>Affinity Wheel · 1.5× Shines Here Guide</span>
      ${sceneType ? `<small>${htmlText(view.area.name)}: ${htmlText(sceneType)}</small>` : ''}
    </summary>
    <div class="affinity-guide-body">
      <svg class="affinity-wheel-svg" viewBox="0 0 280 220" role="img" aria-label="Five-group Affinity Wheel: Sun and Star clears Ice and Mist; Tide and Mist cools Stone and Sun; Grove and Fern bridges Tide and Stone; Sky and Dream lifts Grove and Mist; Ice and Stone anchors Sky and Tide.">
        <polygon points="140,38 234,92 198,184 82,184 46,92" fill="none" stroke="#d8cedd" stroke-width="2" stroke-dasharray="4 3"></polygon>
        <circle cx="140" cy="116" r="24" fill="#fffdf9" stroke="#e4dce8" stroke-width="1.5"></circle>
        <text x="140" y="113" text-anchor="middle" font-size="9" font-weight="700" fill="#4f4556">1.5×</text>
        <text x="140" y="124" text-anchor="middle" font-size="7.5" fill="#776e79">Shines</text>
        ${svgNodes}
      </svg>
      <ul class="affinity-cycle-list">${listItems}</ul>
    </div>
  </details>`;
}
