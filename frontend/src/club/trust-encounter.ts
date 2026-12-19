import { CLUB, SCENES } from './content.ts';
import { htmlText, icon, itemImage, portrait, typeIcons } from './ui-art.ts';
import type { ClubEncounter, ClubView } from './view.ts';

export const TRUST_GOAL = 80;
export const MAX_TRUST = 100;
export const MAX_ENCOUNTER_TURNS = 5;

export interface EncounterStatus {
  calm: boolean;
  calmTurns: number;
  inGoldenTurn: boolean;
  turnsLeft: number;
  readyToBefriend: boolean;
  goldenBonusAvailable: boolean;
  trustPercent: number;
  moodLabel: string;
}

export interface TreatCandidate {
  id: string;
  name: string;
  count: number;
  favorite: boolean;
  upgraded: boolean;
  boost: number;
  boostLabel: string;
}

export function isUpgradedTreat(view: ClubView, itemId: string): boolean {
  const lower = itemId.toLowerCase();
  return (
    lower.includes('super') ||
    lower.includes('ultra') ||
    lower.includes('golden') ||
    lower.includes('special') ||
    lower.includes('royal') ||
    lower.includes('crafted') ||
    lower.includes('tart') ||
    lower.includes('jam') ||
    lower.includes('pie') ||
    Object.prototype.hasOwnProperty.call(view.tradedItems, itemId) ||
    view.curios.includes(itemId)
  );
}

export function encounterStatus(encounter: ClubEncounter): EncounterStatus {
  const mood = encounter.mood ?? 'curious';
  const inGoldenTurn = mood === 'golden' || mood === 'golden:calm';
  const calm = mood.startsWith('calm') || mood === 'golden:calm';
  let calmTurns = 0;
  if (mood.startsWith('calm:')) {
    const parsed = Number.parseInt(mood.slice('calm:'.length), 10);
    calmTurns = Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
  } else if (mood === 'calm' || mood === 'golden:calm') {
    calmTurns = 1;
  }
  const step = encounter.step ?? 0;
  const turnsLeft = inGoldenTurn ? 1 : Math.max(0, MAX_ENCOUNTER_TURNS - step);
  const readyToBefriend = encounter.trust >= TRUST_GOAL && !inGoldenTurn;
  const goldenBonusAvailable = readyToBefriend;
  const trustPercent = Math.min(MAX_TRUST, Math.max(0, encounter.trust));

  let moodLabel = 'Curious';
  if (inGoldenTurn) {
    moodLabel = calm ? 'Golden Trust · Calm' : 'Golden Trust · Final turn';
  } else if (calm) {
    moodLabel = `Calm (${calmTurns} ${calmTurns === 1 ? 'turn' : 'turns'})`;
  } else if (readyToBefriend) {
    moodLabel = 'Ready to befriend';
  } else if (mood === 'skittish' || turnsLeft <= 1) {
    moodLabel = 'Skittish';
  }

  return {
    calm,
    calmTurns,
    inGoldenTurn,
    turnsLeft,
    readyToBefriend,
    goldenBonusAvailable,
    trustPercent,
    moodLabel,
  };
}

export function treatCandidates(view: ClubView, companionId: string): TreatCandidate[] {
  const home = CLUB.companions[companionId]?.home;
  const status = view.activeEncounter ? encounterStatus(view.activeEncounter) : null;
  const calmBonus = status?.calm ? 10 : 0;

  return view.items
    .filter((item) => item.canGive && item.count > 0)
    .map((item) => {
      const favorite = Boolean(item.area && item.area === home);
      const upgraded = isUpgradedTreat(view, item.id);
      const base = upgraded && favorite ? 55 : upgraded ? 45 : favorite ? 30 : 15;
      const boost = base + calmBonus;
      const tag =
        upgraded && favorite
          ? 'Special favorite'
          : upgraded
            ? 'Crafted treat'
            : favorite
              ? 'Favorite'
              : 'Treat';
      return {
        id: item.id,
        name: item.name,
        count: item.count,
        favorite,
        upgraded,
        boost,
        boostLabel: `${tag} +${boost}`,
      };
    })
    .sort((a, b) => b.boost - a.boost || a.name.localeCompare(b.name));
}

export function renderTrustEncounter(
  view: ClubView,
  options?: { selectedTreatId?: string; busy?: boolean },
): string {
  const encounter = view.activeEncounter;
  if (!encounter) return '';

  const companion = view.friends.find((f) => f.id === encounter.companionId) ?? {
    id: encounter.companionId,
    name: CLUB.companions[encounter.companionId]?.name ?? encounter.companionId,
    type: CLUB.companions[encounter.companionId]?.type ?? 'Grove',
    art: CLUB.companions[encounter.companionId]?.art,
    ability: CLUB.companions[encounter.companionId]?.ability ?? '',
    description: CLUB.companions[encounter.companionId]?.description ?? '',
  };
  const status = encounterStatus(encounter);
  const treats = treatCandidates(view, encounter.companionId);
  const selectedTreat = treats.find((t) => t.id === options?.selectedTreatId) ?? treats[0] ?? null;
  const busy = Boolean(options?.busy);
  const disabledAttr = busy ? ' disabled' : '';
  const activeFriend = view.activeFriend;
  const homeId = CLUB.companions[encounter.companionId]?.home ?? '';
  const homeName = SCENES[homeId]?.name ?? '';
  const hasCharges = view.abilityCharges > 0;
  const logEntries = (encounter.log ?? []).slice(-4).reverse();

  const choiceBanner = status.readyToBefriend
    ? `<section class="encounter-choice" aria-label="Befriend or Golden Trust choice">
        <div class="encounter-choice-copy">
          <h4>${icon('heart')} ${htmlText(companion.name)} trusts you!</h4>
          <p>Welcome ${htmlText(companion.name)} right now, or risk <strong>1 Golden Trust turn</strong> to reach ${MAX_TRUST} trust for a rare Golden Keepsake and bonus XP.</p>
        </div>
        <div class="encounter-choice-buttons">
          <button type="button" class="button primary" data-encounter-action="befriend"${disabledAttr}>
            ${icon('paw')} Befriend Now
          </button>
          <button type="button" class="button golden" data-encounter-action="golden_bonus"${disabledAttr}>
            ${icon('star')} Risk Golden Trust
          </button>
        </div>
      </section>`
    : status.inGoldenTurn
      ? `<section class="encounter-choice golden-active" aria-label="Golden Trust turn">
          <div class="encounter-choice-copy">
            <h4>${icon('star')} Golden Trust Turn!</h4>
            <p>Reach <strong>${MAX_TRUST} trust</strong> in this final move to earn a rare Golden Keepsake + bonus XP. Otherwise ${htmlText(companion.name)} scurries back into the bushes (you can meet again later!).</p>
          </div>
        </section>`
      : '';

  const treatSection =
    treats.length > 0 && selectedTreat
      ? `<div class="encounter-treat-picker" role="group" aria-label="Choose a treat to offer">
          ${treats
            .map((treat) => {
              const active = treat.id === selectedTreat.id;
              return `<button type="button" class="treat-pill${active ? ' selected' : ''}${treat.favorite ? ' favorite' : ''}" data-select-treat="${htmlText(treat.id)}" aria-pressed="${String(active)}"${disabledAttr}>
                <span class="treat-pill-art">${itemImage(treat.id)}</span>
                <span class="treat-pill-text"><strong>${htmlText(treat.name)}</strong><small>×${treat.count} · ${htmlText(treat.boostLabel)}</small></span>
              </button>`;
            })
            .join('')}
        </div>
        <button type="button" class="button primary encounter-submit" data-encounter-action="treat" data-treat-id="${htmlText(selectedTreat.id)}"${disabledAttr}>
          ${icon('bag')} Offer ${htmlText(selectedTreat.name)} (+${selectedTreat.boost} trust)
        </button>`
      : `<p class="encounter-empty-note">Your satchel has no spare treats right now — try a Learning Spark, companion ability, or gentle wave!</p>`;

  return `<div class="trust-encounter${status.inGoldenTurn ? ' is-golden' : ''}${status.calm ? ' is-calm' : ''}" data-encounter-companion="${htmlText(encounter.companionId)}">
    <header class="encounter-hero">
      <div class="encounter-portrait ${htmlText(companion.type.toLowerCase())}">
        ${portrait(companion)}
      </div>
      <div class="encounter-meta">
        <div class="encounter-title-row">
          <h3>${htmlText(companion.name)}</h3>
          <span class="type-label ${htmlText(companion.type.toLowerCase())}">${icon(typeIcons[companion.type] ?? 'paw')} ${htmlText(companion.type)}</span>
          ${homeName ? `<span class="encounter-habitat">${icon('pin')} ${htmlText(homeName)}</span>` : ''}
        </div>
        <div class="encounter-badges">
          <span class="encounter-pill mood-${status.inGoldenTurn ? 'golden' : status.calm ? 'calm' : status.readyToBefriend ? 'ready' : status.turnsLeft <= 1 ? 'skittish' : 'curious'}" data-encounter-mood>
            ${icon(status.inGoldenTurn ? 'star' : status.calm ? 'moon' : status.readyToBefriend ? 'heart' : 'paw')}
            ${htmlText(status.moodLabel)}
          </span>
          <span class="encounter-pill turns" data-encounter-turns>
            ${icon('compass')} ${status.turnsLeft} ${status.turnsLeft === 1 ? 'turn' : 'turns'} left
          </span>
        </div>
      </div>
    </header>

    <section class="encounter-meter-card" aria-label="Trust progress">
      <div class="encounter-meter-head">
        <span>${icon('heart')} Trust</span>
        <strong>${encounter.trust} / ${encounter.trustGoal}</strong>
      </div>
      <div class="trust-meter" role="progressbar" aria-label="Trust with ${htmlText(companion.name)}" aria-valuenow="${encounter.trust}" aria-valuemin="0" aria-valuemax="${MAX_TRUST}">
        <span class="trust-meter-fill" style="width:${status.trustPercent}%"></span>
        <span class="trust-meter-goal" style="left:${TRUST_GOAL}%" title="Befriend threshold (${TRUST_GOAL})"></span>
      </div>
      <div class="encounter-meter-legend">
        <span>0</span>
        <span>Befriend at ${TRUST_GOAL}</span>
        <span>Golden ${MAX_TRUST}</span>
      </div>
    </section>

    ${choiceBanner}

    <section class="encounter-actions" aria-label="Encounter actions">
      <div class="encounter-card">
        <div class="encounter-card-head">
          <h4>${icon('bag')} Offer a Treat</h4>
          <small>Favorites &amp; crafted treats build more trust</small>
        </div>
        ${treatSection}
      </div>

      <div class="encounter-action-row">
        <div class="encounter-card">
          <div class="encounter-card-head">
            <h4>${icon('moon')} ${htmlText(activeFriend.name)}’s Ability</h4>
            <small>${view.abilityCharges} / ${view.maxAbilityCharges} charges</small>
          </div>
          <p class="encounter-card-copy"><strong>${htmlText(activeFriend.ability)}</strong> calms ${htmlText(companion.name)} for 2 turns, boosting trust and preventing scurry.</p>
          <button type="button" class="button encounter-ability-btn" data-encounter-action="ability"${busy || !hasCharges ? ' disabled' : ''}>
            ${icon('spark')} Use ${htmlText(activeFriend.ability)}
          </button>
          ${!hasCharges ? `<small class="encounter-empty-note">Rest at camp to recharge abilities.</small>` : ''}
        </div>

        <div class="encounter-card">
          <div class="encounter-card-head">
            <h4>${icon('spark')} Learning Spark</h4>
            <small>${encounter.learningCompleted ? 'Completed · playable again' : 'Big trust surge'}</small>
          </div>
          <p class="encounter-card-copy">Solve an adaptive puzzle together. Independent answers give a huge surge; hints always grant safe trust.</p>
          <button type="button" class="button primary encounter-spark-btn" data-encounter-action="spark"${disabledAttr}>
            ${icon('spark')} Start Learning Spark
          </button>
        </div>
      </div>

      <div class="encounter-footer-actions">
        <button type="button" class="button small" data-encounter-action="wave"${disabledAttr}>
          ${icon('paw')} Gentle Wave (+${status.calm ? 15 : 10})
        </button>
        <button type="button" class="button small" data-encounter-action="leave"${disabledAttr}>
          Step Back
        </button>
      </div>
    </section>

    ${
      logEntries.length > 0
        ? `<section class="encounter-log" role="log" aria-live="polite" aria-label="Encounter updates">
            <h4>Trail notes</h4>
            <ul>${logEntries.map((entry) => `<li>${htmlText(entry)}</li>`).join('')}</ul>
          </section>`
        : ''
    }
  </div>`;
}
