import { evaluateSquadBoost, renderChargePips } from './affinity.ts';
import { SCENES as AREAS } from './content.ts';
import { renderFieldGuidePanel } from './field-guide.ts';
import { mapAreaBadges, mapHubSummary } from './hm-world.ts';
import {
  giftXpFor,
  renderTradedBadge,
  tradedCountFor,
  type CurriculumGoalView,
} from './link-cable.ts';
import { CURIOS } from './secrets.ts';
import { htmlText, icon, itemImage, patchIcon, stagedPortrait } from './ui-art.ts';
import type { ClubView } from './view.ts';

export { targetForQuest } from './view.ts';

export const regionNotes = Object.fromEntries(
  Object.values(AREAS).map((scene) => [scene.id, scene.guide]),
);
const navItems: [string, string, string][] = [
  ['explore', 'compass', 'Explore'],
  ['friends', 'paw', 'Friends'],
  ['satchel', 'bag', 'Satchel'],
  ['journal', 'book', 'Journal'],
];

export function menu() {
  return navItems
    .map(
      ([id, glyph, text]) =>
        `<button type="button" class="nav-item${id === 'explore' ? ' selected' : ''}" data-panel="${id}" aria-label="${text}" title="${text}"${id === 'explore' ? ' aria-current="page"' : ''}>${icon(glyph)}<span>${text}</span></button>`,
    )
    .join('');
}

export function companionCard(view: ClubView, learningGoal?: CurriculumGoalView | null) {
  const f = view.activeFriend;
  const partner = view.partnerFriend;
  const squadBoost = evaluateSquadBoost(view);
  const boostTitle = squadBoost ? ` · ${squadBoost.summaryText}` : '';
  const partnerTitle = partner ? ` + ${partner.name}` : '';
  const goalText = learningGoal?.objective
    ? `Next goal (${learningGoal.subject}): ${learningGoal.objective}`
    : `Train with ${f.name} to grow and advance your learning goals`;
  return `<button class="companion-summary${squadBoost ? ' home-boost' : ''}" data-panel="friends" aria-label="Open Field Guide, ${htmlText(f.name)}, level ${f.level}${partner ? `, partner ${htmlText(partner.name)}` : ''}, ${view.abilityCharges} of ${view.maxAbilityCharges} ability charges" title="${htmlText(f.name)}${htmlText(partnerTitle)} · ${htmlText(f.stage)} · ${htmlText(f.ability)} · ${f.xp} / ${f.xpNeeded} friendship XP · ${view.abilityCharges}/${view.maxAbilityCharges} ability charges${htmlText(boostTitle)}">
    <span class="tiny-portrait">${stagedPortrait(f)}${partner ? `<span class="partner-pip" aria-hidden="true">${stagedPortrait(partner)}</span>` : ''}</span><span class="tiny-stats"><span><strong>${htmlText(f.name)}</strong><small>Lv. ${f.level}</small>${squadBoost ? `<span class="stab-pill" title="${htmlText(squadBoost.summaryText)}">1.5×</span>` : ''}</span>
    <span class="mini-meter" role="progressbar" aria-label="${htmlText(f.name)} friendship XP" aria-valuenow="${f.xp}" aria-valuemin="0" aria-valuemax="${f.xpNeeded}"><i style="width:${f.xpNeeded > 0 ? (f.xp / f.xpNeeded) * 100 : 0}%"></i></span>
    <span class="hud-charges" aria-hidden="true">${renderChargePips(view.abilityCharges, view.maxAbilityCharges)}</span></span></button>
    <button class="train-button" data-action="train" aria-label="Train together — ${htmlText(goalText)}" title="${htmlText(goalText)}">${icon('spark')}<span>Train${learningGoal?.subject ? `<small class="train-goal-tag">${htmlText(learningGoal.subject)}</small>` : ''}</span></button>`;
}

export function questCard(view: ClubView) {
  const q = view.quest;
  const finished = q.status === 'complete';
  const gathering = q.gathering;
  const mystery = gathering && q.targetIds.length === 0;
  const target =
    mystery || !q.area || q.area === view.area.id
      ? q.objective
      : `Go to ${AREAS[q.area]?.name ?? q.area}`;
  return `<button class="quest-emblem" data-panel="journal" aria-label="Open quest journal" title="Open quest journal">${itemImage(q.iconItem)}</button>
    <button class="quest-go" ${finished ? 'data-panel="journal"' : 'data-action="follow"'} title="${finished ? 'Open quest journal' : mystery ? 'Open quest journal to review your clues' : 'Walk to the next quest step'}">
    <strong>${htmlText(q.title)}</strong><span>${htmlText(finished ? 'Quest complete' : target)}${gathering ? ` · ${q.current}/${q.total}` : ''} ${icon('next')}</span></button>`;
}

function friendsPanel(view: ClubView) {
  return renderFieldGuidePanel(view);
}

function satchelPanel(view: ClubView) {
  const supplies = view.items.filter((i) => i.area);
  const supplyCount = supplies.reduce((sum, item) => sum + item.count, 0);
  return `<div class="panel-summary">${icon('bag')} <span>${supplyCount} ${supplyCount === 1 ? 'item' : 'items'} in your satchel</span></div>
    <div class="supply-list">${supplies
      .map((i) => {
        const { xp, favorite } = giftXpFor(view, i.id);
        const tradedCount = tradedCountFor(view, i.id);
        return `<article class="supply-entry"><div class="item-tile">${itemImage(i.id)}<b>×${i.count}</b></div>
      <div class="supply-body"><h3>${htmlText(i.name)}${favorite ? ` <span class="favorite-chip">${icon('heart')} ${htmlText(view.activeFriend.name)}’s favorite</span>` : ''}${tradedCount > 0 ? ` ${renderTradedBadge(tradedCount)}` : ''}</h3><p>${htmlText(i.description)}</p>
      ${i.canGive ? `<button class="text-button" data-gift="${htmlText(i.id)}">Give to ${htmlText(view.activeFriend.name)} (+${xp} XP) ${icon('arrow')}</button>` : `<span class="unmet">${icon(i.count ? 'flag' : 'pin')}${htmlText(i.count ? 'Set aside for your errand' : (AREAS[i.area!]?.name ?? i.area))}</span>`}</div>
      </article>`;
      })
      .join('')}</div>
    <button class="collection-link" data-panel="link">${icon('spark')} Safe Link Cable <span>Swaps &amp; Relay ${icon('next')}</span></button>
    <button class="collection-link" data-panel="patches">${icon('crest')} Rescue patches <span>${view.patches} / ${view.patchTotal} ${icon('next')}</span></button>${
      (view.curios ?? []).length
        ? `<div class="panel-summary">${icon('spark')} <span>${view.curios.length} secret ${view.curios.length === 1 ? 'curio' : 'curios'} discovered</span></div>
    <div class="supply-list">${view.curios
      .map((curioId) => {
        const meta = CURIOS[curioId];
        const name = meta?.name ?? curioId;
        const description =
          meta?.description ?? 'A hidden keepsake tucked into your field notebook.';
        return `<article class="supply-entry"><div class="item-tile">${icon('spark')}</div><div class="supply-body"><h3>${htmlText(name)}</h3><p>${htmlText(description)}</p></div></article>`;
      })
      .join('')}</div>`
        : ''
    }`;
}

function journalPanel(view: ClubView) {
  const rank = (q: ClubView['journal'][number]) => {
    if (q.id === view.quest.id && q.status !== 'complete') return 0;
    if (q.status === 'active') return 1;
    if (q.status === 'available') return 2;
    if (q.status === 'complete') return 3;
    return 4;
  };
  const ordered = [...view.journal].sort((a, b) => rank(a) - rank(b));
  return `<div class="panel-summary">${icon('flag')} <span>${view.journal.filter((q) => q.status === 'complete').length} of ${view.journal.length} quests complete</span></div>
    <div class="journal-entries">${ordered
      .map((q) => {
        const current = q.id === view.quest.id && q.status !== 'complete';
        const status =
          q.status === 'complete'
            ? 'Complete'
            : current
              ? 'Tracking'
              : q.status === 'locked'
                ? 'Locked'
                : 'Open';
        return `<article class="journal-entry${current ? ' tracked' : ''}">
        <div class="journal-item">${itemImage(q.iconItem)}</div>
        <div><div class="journal-area">${htmlText(AREAS[q.area]?.name ?? q.area)}</div><h3>${htmlText(q.title)}</h3><p>${htmlText(q.description)}</p>
        <ul class="quest-checklist">${q.steps.map((step) => `<li class="${step.done ? 'done' : ''}"><span>${step.done ? icon('check') : ''}</span>${htmlText(step.text)}</li>`).join('')}</ul></div>
        <div class="entry-action">${status === 'Open' ? `<button class="button small" data-track="${htmlText(q.id)}">Track quest</button>` : `<span class="status-label ${status.toLowerCase()}">${status}</span>`}</div>
      </article>`;
      })
      .join('')}</div>`;
}

function patchesPanel(view: ClubView) {
  const patches = view.journal.filter((q) => q.patch);
  const finales = view.journal.filter((q) => q.kind === 'finale');
  return `<div class="panel-summary">${icon('crest')} <span>${view.patches} of ${view.patchTotal} regional rescue patches earned</span></div>
    <div class="supply-list">${patches
      .map((q) => {
        const earned = q.status === 'complete';
        return `<article class="supply-entry"><div class="item-tile patch-tile">${patchIcon(q.patch!, earned)}</div><div class="supply-body">
        <h3>${htmlText(q.patchName || q.title)}</h3><p>${htmlText(q.description)}</p><span class="unmet">${icon(earned ? 'check' : 'pin')}${earned ? 'Earned' : htmlText(AREAS[q.area]?.name ?? q.area)}</span></div></article>`;
      })
      .join('')}</div>
    ${finales
      .map(
        (q) =>
          `<div class="crest-note">${patchIcon('crest', q.status === 'complete')}<div><h3>${htmlText(q.title)}</h3><p>${htmlText(q.status === 'complete' ? q.objective : q.description)}</p></div></div>`,
      )
      .join('')}`;
}

function mapPanel(view: ClubView) {
  return `<div class="panel-summary">${icon('compass')} <span>${htmlText(mapHubSummary(view))}</span></div>
    <div class="region-list">${Object.values(AREAS)
      .sort((a, b) => Number(b.id === view.area.id) - Number(a.id === view.area.id))
      .map((area) => {
        const here = area.id === view.area.id;
        const thumbnail = `<img class="region-thumbnail game-art" ${area.thumbnail ? `src="${htmlText(area.thumbnail)}"` : `data-postcard="${area.id}"`} alt="${htmlText(area.name)} landscape">`;
        const media = here
          ? thumbnail
          : `<button type="button" class="region-thumbnail-button" data-route="${area.id}" aria-label="Follow the trail to ${htmlText(area.name)}" title="Follow the trail to ${htmlText(area.name)}">${thumbnail}</button>`;
        return `<article class="region-entry${here ? ' here' : ''}">${media}<div>
        <div class="region-status">${here ? `${icon('pin')} You are here` : htmlText(`${area.region} · ${regionNotes[area.id]?.landmark ?? ''}`)}</div>
        <h3>${htmlText(area.name)}</h3><p>${htmlText(regionNotes[area.id]?.text ?? '')}</p>${mapAreaBadges(area, view)}
        ${here ? '' : `<button class="text-button" data-route="${area.id}">Follow the trail ${icon('arrow')}</button>`}</div></article>`;
      })
      .join('')}</div>`;
}

function helpPanel() {
  return `<div class="help-list">
    <div><span class="help-glyph">${icon('compass')}</span><section><h3>Walk around</h3><p>The world fills your screen. Use the arrow keys or WASD. On a mouse or touchscreen, select a spot on the ground to walk there.</p></section></div>
    <div><span class="help-glyph">${icon('talk')}</span><section><h3>Meet neighbors and collect items</h3><p>Press E or Space beside a friend, bush, shell, or trail sign. You can also select one directly to walk up and interact.</p></section></div>
    <div><span class="help-glyph">${icon('flag')}</span><section><h3>Follow a quest</h3><p>Select the quest at the top of the world to walk toward its objective. Open the journal to track a different errand.</p></section></div>
    <div><span class="help-glyph">${icon('paw')}</span><section><h3>Grow together</h3><p>Practice the pawprint patterns, finish errands, or give a friend a spare item. Each kitten earns its own levels and new rescue-club insignia.</p></section></div>
    <div><span class="help-glyph">${icon('check')}</span><section><h3>Resume your adventure</h3><p>The game saves on this device as you play. Close a panel with Escape to return to the trail.</p></section></div>
    <div><span class="help-glyph">${icon('spark')}</span><section><h3>Learning starting point</h3><p>A grown-up can set or update the player’s age. Practice starts around that age and automatically steps back or ahead from answers.</p><p><button class="button small" data-panel="age">Set player age</button> <button class="button small" data-panel="players">Manage players</button></p></section></div>
  </div>`;
}

export const panels: Record<
  string,
  { title: string; glyph: string; body: (view: ClubView) => string }
> = {
  friends: { title: 'Field Guide', glyph: 'paw', body: friendsPanel },
  satchel: { title: 'Field satchel', glyph: 'bag', body: satchelPanel },
  journal: { title: 'Quest journal', glyph: 'book', body: journalPanel },
  patches: { title: 'Rescue patches', glyph: 'crest', body: patchesPanel },
  map: { title: 'Region map', glyph: 'map', body: mapPanel },
  help: { title: 'How to play', glyph: 'compass', body: helpPanel },
};
