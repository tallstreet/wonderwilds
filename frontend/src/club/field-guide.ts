import {
  evaluateCompanionBoost,
  renderAffinityWheelGuide,
  renderSquadSummary,
} from './affinity.ts';
import type { StarterFriend } from './client.ts';
import { CLUB, SCENES as AREAS } from './content.ts';
import {
  companionVisualForm,
  htmlText,
  icon,
  stagedPortrait,
  typeIcons,
  type CompanionVisualForm,
} from './ui-art.ts';
import type { ClubFriend, ClubView } from './view.ts';

export const STARTER_IDS: readonly StarterFriend[] = ['pip', 'mochi', 'skipper'];
export const MAX_EQUIPPED_TRICKS = 2;

export const FIELD_GUIDE_ORDER: readonly string[] = [
  'pip',
  'mochi',
  'skipper',
  'maple',
  'luma',
  'clover',
  'pebble',
  'breeze',
  'moss',
  'frost',
];

export interface FieldTrickMeta {
  id: string;
  name: string;
  unlockLevel: number;
  summary: string;
  glyph: string;
}

export const FIELD_TRICKS: readonly FieldTrickMeta[] = [
  {
    id: 'sniff_treats',
    name: 'Sniff Hidden Treats',
    unlockLevel: 1,
    summary: '+1 bonus XP when harvesting treats',
    glyph: 'leaf',
  },
  {
    id: 'trail_sprint',
    name: 'Trail Sprint',
    unlockLevel: 2,
    summary: '+20% walking speed & +2 practice XP',
    glyph: 'wind',
  },
  {
    id: 'calm_critters',
    name: 'Calm Shy Critters',
    unlockLevel: 3,
    summary: '+2 bonus friendship XP on gifts',
    glyph: 'heart',
  },
  {
    id: 'double_harvest',
    name: 'Double Harvest',
    unlockLevel: 5,
    summary: '2× satchel treats from spare nodes',
    glyph: 'spark',
  },
];

export interface FormMeta {
  id: CompanionVisualForm;
  name: string;
  requirement: string;
  detail: string;
}

export const COMPANION_FORMS: readonly FormMeta[] = [
  {
    id: 'rookie',
    name: 'Rookie',
    requirement: 'Lv. 1',
    detail: 'Fresh club coat',
  },
  {
    id: 'scout',
    name: 'Scout',
    requirement: 'Lv. 2',
    detail: 'Trail scarf & star pin',
  },
  {
    id: 'guardian',
    name: 'Guardian',
    requirement: 'Lv. 5',
    detail: 'Glowing cloak & aura',
  },
  {
    id: 'keepsake',
    name: 'Keepsake',
    requirement: 'Home patch',
    detail: 'Club ribbon & charm',
  },
];

export function formatDexNumber(indexOneBased: number): string {
  return `#${String(indexOneBased).padStart(2, '0')}`;
}

export function isStarterFriend(value: string | undefined): value is StarterFriend {
  return value === 'pip' || value === 'mochi' || value === 'skipper';
}

/** Toggle a trick inside the 2-slot active loadout (swaps oldest if already full). */
export function nextTrickLoadout(current: readonly string[], trickId: string): string[] {
  const valid = current.filter((id) => FIELD_TRICKS.some((trick) => trick.id === id));
  if (valid.includes(trickId)) {
    return valid.filter((id) => id !== trickId);
  }
  if (valid.length < MAX_EQUIPPED_TRICKS) {
    return [...valid, trickId];
  }
  return [...valid.slice(valid.length - (MAX_EQUIPPED_TRICKS - 1)), trickId];
}

export function hasTrailSprint(view: ClubView): boolean {
  const activeId = view.activeFriend.id;
  const tricks = view.activeFriend.equippedTricks ?? view.equippedTricks[activeId] ?? [];
  return tricks.includes('trail_sprint');
}

export function isGlimmerDiscovered(view: ClubView): boolean {
  const secrets = view.secretsFound ?? [];
  const curios = view.curios ?? [];
  return (
    secrets.length >= 3 ||
    curios.includes('glimmer_charm') ||
    view.friends.some((f) => f.id === 'glimmer' && f.joined)
  );
}

export function orderedFieldGuideFriends(view: ClubView): ClubFriend[] {
  const byId = new Map(view.friends.map((friend) => [friend.id, friend]));
  const ordered: ClubFriend[] = [];
  for (const id of FIELD_GUIDE_ORDER) {
    const match = byId.get(id);
    if (match) {
      ordered.push(match);
      byId.delete(id);
    }
  }
  for (const remaining of byId.values()) {
    if (remaining.id !== 'glimmer') ordered.push(remaining);
  }
  return ordered;
}

export function renderStarterAdoption(
  selected: StarterFriend,
  ageBlock: string,
  hasAge: boolean,
): string {
  const chosen = CLUB.companions[selected] ?? CLUB.companions[CLUB.starterFriend]!;
  const cards = STARTER_IDS.map((id) => {
    const companion = CLUB.companions[id];
    if (!companion) return '';
    const isSelected = id === selected;
    const homeName = AREAS[companion.home]?.name ?? companion.home;
    return `<button type="button" class="starter-card${isSelected ? ' selected' : ''}" data-pick-starter="${htmlText(id)}" role="radio" aria-checked="${isSelected ? 'true' : 'false'}" tabindex="${isSelected ? '0' : '-1'}" aria-label="Choose ${htmlText(companion.name)}, ${htmlText(companion.type)} companion">
      <span class="starter-portrait">${stagedPortrait({ id: companion.id, name: companion.name, art: companion.art, stage: 'Rookie' })}</span>
      <span class="starter-name"><strong>${htmlText(companion.name)}</strong><span class="type-label ${htmlText(companion.type.toLowerCase())}">${icon(typeIcons[companion.type] ?? 'paw')} ${htmlText(companion.type)}</span></span>
      <span class="starter-meta">${icon('spark')} ${htmlText(companion.ability)} · ${htmlText(homeName)}</span>
      <span class="starter-desc">${htmlText(companion.description)}</span>
    </button>`;
  }).join('');

  return `<div class="result-body starter-adoption">
    <h3>Choose your first Rescue Club friend</h3>
    <p class="starter-lead">Pick Pip, Mochi, or Skipper to begin your trail. All 10 companions can still join your club solo as you explore Clover Valley.</p>
    <div class="starter-grid" role="radiogroup" aria-label="Starter companion choices">${cards}</div>
    ${ageBlock}
    <div class="result-buttons"><button type="button" class="button primary" data-adopt="${htmlText(selected)}">${hasAge ? `Adopt ${htmlText(chosen.name)}` : `Save age & adopt ${htmlText(chosen.name)}`} ${icon('arrow')}</button></div>
  </div>`;
}

function unlockedFormsFor(friend: ClubFriend, view: ClubView): Set<string> {
  const forms = new Set<string>(friend.unlockedForms ?? view.unlockedForms?.[friend.id] ?? []);
  if (friend.joined) {
    forms.add('rookie');
    if (friend.level >= 2) forms.add('scout');
    if (friend.level >= 5) forms.add('guardian');
  }
  return forms;
}

function renderFormSelector(friend: ClubFriend, view: ClubView): string {
  const unlocked = unlockedFormsFor(friend, view);
  const current = companionVisualForm(friend);
  return `<div class="form-switcher" role="group" aria-label="${htmlText(friend.name)} forms">
    <span class="sub-label">${icon('crest')} Form</span>
    <div class="chip-row">${COMPANION_FORMS.map((form) => {
      const isUnlocked = unlocked.has(form.id);
      const isEquipped = current === form.id;
      return `<button type="button" class="chip-button${isEquipped ? ' active' : ''}${isUnlocked ? '' : ' locked'}" data-equip-form="${htmlText(friend.id)}:${htmlText(form.id)}" aria-pressed="${isEquipped ? 'true' : 'false'}" ${isUnlocked ? '' : 'disabled'} title="${htmlText(form.detail)} (${htmlText(form.requirement)})">${htmlText(form.name)}${isUnlocked ? '' : ` · ${htmlText(form.requirement)}`}</button>`;
    }).join('')}</div>
  </div>`;
}

function renderTrickLoadout(friend: ClubFriend, view: ClubView): string {
  const equipped = friend.equippedTricks ?? view.equippedTricks?.[friend.id] ?? [];
  const equippedCount = equipped.filter((id) => FIELD_TRICKS.some((t) => t.id === id)).length;
  return `<div class="trick-loadout" role="group" aria-label="${htmlText(friend.name)} field tricks">
    <span class="sub-label">${icon('spark')} Field tricks (${equippedCount}/${MAX_EQUIPPED_TRICKS} active)</span>
    <div class="trick-grid">${FIELD_TRICKS.map((trick) => {
      const unlocked = friend.level >= trick.unlockLevel;
      const isEquipped = equipped.includes(trick.id);
      return `<button type="button" class="trick-chip${isEquipped ? ' active' : ''}${unlocked ? '' : ' locked'}" data-toggle-trick="${htmlText(friend.id)}:${htmlText(trick.id)}" aria-pressed="${isEquipped ? 'true' : 'false'}" ${unlocked ? '' : 'disabled'} title="${htmlText(trick.summary)}">
        <span class="trick-title">${icon(unlocked ? trick.glyph : 'lock')} ${htmlText(trick.name)}</span>
        <small>${unlocked ? htmlText(trick.summary) : `Unlocks at Lv. ${trick.unlockLevel}`}</small>
      </button>`;
    }).join('')}</div>
  </div>`;
}

function renderGlimmerSlot(view: ClubView): string {
  const glimmer = view.friends.find((f) => f.id === 'glimmer' && f.joined);
  const discovered = Boolean(glimmer) || isGlimmerDiscovered(view);
  const actionHtml = glimmer
    ? glimmer.active
      ? `<span class="active-label">${icon('check')} Lead</span>`
      : glimmer.partner
        ? `<span class="partner-label">${icon('paw')} Partner</span><button type="button" class="button small" data-select-friend="glimmer">Make lead</button><button type="button" class="button small ghost" data-select-partner="">Rest partner</button>`
        : `<button type="button" class="button small" data-select-friend="glimmer">Travel together</button><button type="button" class="button small ghost" data-select-partner="glimmer">Set partner</button>`
    : `<span class="unmet compact">${icon(discovered ? 'spark' : 'lock')} ${discovered ? 'Revealed' : 'Secret'}</span>`;
  return `<article class="friend-entry dex-card secret-slot${discovered ? ' discovered' : ' unmet-card'}${glimmer?.active ? ' is-active' : ''}">
    <div class="dex-head">
      <span class="dex-number">#11</span>
      <span class="type-label star">${icon('spark')} ${discovered ? 'Starlight' : 'Secret'}</span>
    </div>
    <div class="portrait-tile star">
      <span class="portrait-shadow"></span>
      ${
        glimmer
          ? stagedPortrait(glimmer)
          : discovered
            ? `<span class="glimmer-emblem" aria-label="Glimmer">${icon('spark')}</span>`
            : `<span class="glimmer-emblem is-silhouette" aria-label="Unknown secret companion">${icon('paw')}</span>`
      }
    </div>
    <div class="friend-details">
      <div class="friend-name"><h3>${discovered ? 'Glimmer' : '???'}</h3></div>
      <p>${
        discovered
          ? (glimmer?.description ??
            'A rare starlight sprite drawn to scouts who uncover Clover Valley’s hidden curios and secrets.')
          : 'Secret Field Guide slot. Uncover hidden curios and valley secrets to reveal who waits at #11.'
      }</p>
      <span class="unmet">${icon('pin')} ${discovered ? 'Starlight Glade · Revealed' : `${(view.secretsFound ?? []).length}/3 valley secrets found`}</span>
    </div>
    <div class="entry-action">${actionHtml}</div>
  </article>`;
}

function renderCuriosChecklist(view: ClubView): string {
  const journal = view.journal ?? [];
  const curios = view.curios ?? [];
  const secrets = view.secretsFound ?? [];
  const earnedPatches = journal.filter((q) => q.patch && q.status === 'complete');
  const totalPatches = view.patchTotal ?? 0;
  return `<section class="field-guide-checklist" aria-label="Curios and rescue stamps checklist">
    <div class="checklist-header">
      <h3>${icon('book')} Field Guide Checklist</h3>
      <span>${view.patches ?? 0}/${totalPatches} stamps · ${curios.length} curios · ${secrets.length} secrets</span>
    </div>
    <div class="checklist-columns">
      <div class="checklist-box">
        <h4>${icon('crest')} Rescue Stamps (${earnedPatches.length}/${totalPatches})</h4>
        <ul class="stamp-list">${journal
          .filter((q) => q.patch)
          .map((q) => {
            const done = q.status === 'complete';
            return `<li class="${done ? 'done' : ''}">${icon(done ? 'check' : 'pin')} <span>${htmlText(q.patchName || q.title)}</span></li>`;
          })
          .join('')}</ul>
      </div>
      <div class="checklist-box">
        <h4>${icon('spark')} Curios &amp; Secrets (${curios.length + secrets.length})</h4>
        ${
          curios.length === 0 && secrets.length === 0
            ? `<p class="checklist-empty">Explore side trails, hidden hollows, and landmarks to log curios and secret stamps.</p>`
            : `<ul class="stamp-list">${[...curios, ...secrets]
                .map(
                  (entry) =>
                    `<li class="done">${icon('spark')} <span>${htmlText(entry.replace(/[_:-]+/g, ' '))}</span></li>`,
                )
                .join('')}</ul>`
        }
      </div>
    </div>
  </section>`;
}

export function renderFieldGuidePanel(view: ClubView): string {
  const ordered = orderedFieldGuideFriends(view);
  const collected = ordered.filter((f) => f.joined).length;
  const total = ordered.length;
  const glimmerFound = isGlimmerDiscovered(view);
  const pct = total > 0 ? Math.round((collected / total) * 100) : 0;
  const favoriteFor = (friendId: string) => {
    const home = CLUB.companions[friendId]?.home;
    return Object.values(CLUB.items).find((item) => item.area && item.area === home);
  };
  const nextStageFor = (level: number) => CLUB.stages.find((stage) => stage.level > level);

  return `<div class="panel-summary field-guide-summary">
      <div class="summary-main">${icon('paw')} <span><strong>${collected} of ${total}</strong> companions in your Field Guide${glimmerFound ? ' · #11 Glimmer revealed!' : ' · +1 secret slot (#11)'}</span></div>
      <div class="dex-progress" role="progressbar" aria-label="Field Guide completion" aria-valuenow="${collected}" aria-valuemin="0" aria-valuemax="${total}"><i style="width:${pct}%"></i></div>
    </div>
    ${renderSquadSummary(view)}
    ${renderAffinityWheelGuide(view)}
    <div class="friend-list field-guide-grid">${ordered
      .map((f, index) => {
        const dexNum = formatDexNumber(index + 1);
        const home = CLUB.companions[f.id]?.home ?? '';
        const favorite = favoriteFor(f.id);
        const nextStage = nextStageFor(f.level);
        const boost = evaluateCompanionBoost(f, view.area.id);
        const visualForm = companionVisualForm(f);
        const actionHtml = f.active
          ? `<span class="active-label">${icon('check')} Lead</span>`
          : f.partner
            ? `<span class="partner-label">${icon('paw')} Partner</span><button type="button" class="button small" data-select-friend="${htmlText(f.id)}">Make lead</button><button type="button" class="button small ghost" data-select-partner="">Rest partner</button>`
            : f.joined
              ? `<button type="button" class="button small" data-select-friend="${htmlText(f.id)}">Travel together</button>${collected >= 2 ? `<button type="button" class="button small ghost" data-select-partner="${htmlText(f.id)}">Set partner</button>` : ''}`
              : `<button type="button" class="button small primary" data-start-encounter="${htmlText(f.id)}" aria-label="Befriend ${htmlText(f.name)}">${icon('heart')} Befriend</button>`;
        return `<article class="friend-entry dex-card${f.joined ? '' : ' unmet-card'}${f.active ? ' is-active' : ''}">
      <div class="dex-head">
        <span class="dex-number">${dexNum}</span>
        <span class="type-label ${htmlText(f.type.toLowerCase())}">${icon(typeIcons[f.type] ?? 'paw')} ${htmlText(f.type)}</span>
        ${boost ? `<span class="home-chip" title="${htmlText(boost.summaryText)}">${icon('spark')} ${htmlText(boost.badgeText)}</span>` : ''}
      </div>
      <div class="portrait-tile ${htmlText(f.type.toLowerCase())} form-${visualForm}">
        <span class="pixel-glint glint-one"></span><span class="pixel-glint glint-two"></span>
        <span class="portrait-shadow"></span>${stagedPortrait(f, { silhouette: !f.joined })}
        ${f.joined && f.stage !== CLUB.stages[0]!.name ? `<span class="rank-pin" title="${htmlText(f.stage)} insignia">${icon(f.stage === CLUB.stages.at(-1)!.name ? 'crest' : 'star')}</span>` : ''}
      </div>
      <div class="friend-details">
        <div class="friend-name"><h3>${htmlText(f.name)}</h3></div>
        <p>${htmlText(f.joined ? f.description : f.hint)}</p>
        ${
          f.joined
            ? `<div class="friend-traits"><span>${icon('spark')} ${htmlText(f.ability)}</span>${favorite ? `<span>${icon('heart')} Loves ${htmlText(favorite.name)}</span>` : ''}</div>
              <div class="rank-detail"><b>Lv. ${f.level} · ${htmlText(f.stage)}</b><span>${f.xp} / ${f.xpNeeded} XP${nextStage ? ` · ${htmlText(nextStage.name)} at Lv. ${nextStage.level}` : ' · Max rank'}</span></div>
              ${renderFormSelector(f, view)}
              ${renderTrickLoadout(f, view)}`
            : `<span class="unmet">${icon('pin')} Habitat: ${htmlText(AREAS[home]?.name ?? home)}</span>`
        }
      </div>
      <div class="entry-action">${actionHtml}</div>
    </article>`;
      })
      .join('')}${renderGlimmerSlot(view)}</div>
    ${renderCuriosChecklist(view)}`;
}

export function renderTransformationModal(
  friend: ClubFriend,
  detail: { title: string; text: string; xp?: number },
): string {
  const previousStage = friend.stage === 'Guardian' ? 'Scout' : 'Rookie';
  const form = companionVisualForm(friend);
  const unlockedTrick = FIELD_TRICKS.find((trick) => trick.unlockLevel === friend.level);
  const accessoryNote =
    form === 'guardian'
      ? 'Glowing Guardian cloak & starlight aura unlocked!'
      : 'Scout trail scarf & star insignia unlocked!';

  return `<div class="result-body evolution-modal">
    <div class="evolution-burst" aria-hidden="true"></div>
    <div class="evolution-stage-track">
      <span class="stage-pill prior">${htmlText(previousStage)}</span>
      <span class="stage-arrow">${icon('arrow')}</span>
      <span class="stage-pill next">${icon('crest')} ${htmlText(friend.stage)}</span>
    </div>
    <div class="result-art evolution-portrait">${stagedPortrait(friend)}</div>
    <h3>${htmlText(friend.name)} grew into a ${htmlText(friend.stage)}!</h3>
    <p class="evolution-highlight">${icon('spark')} ${htmlText(accessoryNote)}</p>
    ${unlockedTrick ? `<p class="evolution-trick">${icon(unlockedTrick.glyph)} New Field Trick unlocked: <strong>${htmlText(unlockedTrick.name)}</strong> — ${htmlText(unlockedTrick.summary)}</p>` : ''}
    <p>${htmlText(detail.text)}</p>
    ${detail.xp ? `<div class="xp-reward">${icon('heart')} +${detail.xp} friendship XP</div>` : ''}
    <div class="result-buttons">
      <button type="button" class="button" data-panel="friends">${icon('paw')} Customize forms &amp; tricks</button>
      <button type="button" class="button primary" data-action="back">Back to adventure ${icon('arrow')}</button>
    </div>
  </div>`;
}
