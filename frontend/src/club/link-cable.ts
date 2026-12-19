import { ApiFailure } from '../api/client.ts';
import { CLUB, SCENES } from './content.ts';
import type {
  LinkEmote,
  LinkWaveEvent,
  PresenceSwapKind,
  RelaySignalEvent,
  RemoteExplorer,
  SwapSignalEvent,
} from './presence.ts';
import { htmlText, icon, itemImage } from './ui-art.ts';
import type { ClubView } from './view.ts';

export const RELAY_BADGE_ID = 'friendship_relay_patch';
export const SOLO_RELAY_BADGE_ID = 'solo_relay_patch';
export const COOP_FORM_ID = 'relay_guardian';

export interface HouseholdProfileSummary {
  id: string;
  displayName: string;
  adopted: boolean;
}

export interface SwapOfferView {
  kind: PresenceSwapKind;
  id: string;
}

export interface SwapStateView {
  swapId: string;
  initiatorProfileId: string;
  partnerProfileId: string;
  offers: Record<string, SwapOfferView>;
  confirmedProfileIds: string[];
  completed: boolean;
}

export interface RelayStateView {
  relayId: string;
  mode?: 'coop' | 'solo';
  participants: string[];
  completedSteps: Record<string, number>;
  completed: boolean;
}

export interface RelayQuestionChoice {
  id: string;
  label: string;
}

export interface RelayActivityView {
  id: string;
  skillId?: string;
  presentation?: {
    title?: string;
    prompt?: string;
  };
  task?: {
    kind?: string;
    exerciseId?: string;
    choices?: RelayQuestionChoice[];
    interaction?: {
      kind?: string;
      options?: Array<{ id: string; label: string }>;
      fields?: Array<{ id: string; label: string; format?: string }>;
      label?: string;
    };
  };
  hintCount?: number;
  workedExample?: boolean;
  revealedHint?: string;
  lastFeedback?: {
    result?: string;
    message?: string;
    explanation?: string;
  };
}

export interface CurriculumGoalView {
  learnerAge?: number | null;
  skillId: string;
  subject: string;
  objective: string;
}

export interface LinkCableSnapshot {
  schemaVersion: string;
  revision: number;
  selfProfileId: string;
  householdProfiles: HouseholdProfileSummary[];
  swap: SwapStateView | null;
  relay: RelayStateView | null;
  activeRelayActivity: RelayActivityView | null;
  curriculumGoal?: CurriculumGoalView | null;
  recentSwaps: Array<{
    swapId: string;
    profileA: string;
    profileB: string;
    offerA: SwapOfferView;
    offerB: SwapOfferView;
  }>;
}

export type SwapRequestPayload =
  | { type: 'start'; partnerProfileId: string }
  | { type: 'offer'; kind: PresenceSwapKind; id: string }
  | { type: 'confirm'; expectedOffers: Record<string, SwapOfferView> }
  | { type: 'cancel' };

export type RelayRequestPayload =
  | { type: 'start_coop'; partnerProfileId: string }
  | { type: 'start_solo' }
  | { type: 'cancel' }
  | { type: 'begin_question' }
  | { type: 'request_hint' }
  | { type: 'submit_answer'; answer: Record<string, unknown> }
  | { type: 'continue_supported' };

export class LinkCableClient {
  private sequence = 0;
  private pendingWrite: {
    path: string;
    payloadKey: string;
    commandId: string;
    body: string;
  } | null = null;

  constructor(
    private readonly profileId: string,
    private readonly csrf: string,
    private readonly fetcher: typeof fetch = (...args) => fetch(...args),
  ) {}

  snapshot(): Promise<LinkCableSnapshot> {
    return this.request('/api/v1/club/link');
  }

  swap(payload: SwapRequestPayload): Promise<LinkCableSnapshot> {
    return this.sendCommand('/api/v1/club/link/swap', 'swap', payload);
  }

  relay(payload: RelayRequestPayload): Promise<LinkCableSnapshot> {
    return this.sendCommand('/api/v1/club/link/relay', 'relay', payload);
  }

  private async sendCommand(
    path: string,
    prefix: string,
    payload: SwapRequestPayload | RelayRequestPayload,
  ): Promise<LinkCableSnapshot> {
    const payloadKey = JSON.stringify(payload);
    let prepared = this.pendingWrite;
    if (!prepared || prepared.path !== path || prepared.payloadKey !== payloadKey) {
      const commandId = this.nextCommandId(prefix);
      prepared = {
        path,
        payloadKey,
        commandId,
        body: JSON.stringify({ commandId, payload }),
      };
      this.pendingWrite = prepared;
    }
    try {
      const snapshot = await this.request(path, prepared.body);
      if (this.pendingWrite === prepared) this.pendingWrite = null;
      return snapshot;
    } catch (error) {
      // Clear pending identity on definitive 4xx rejections; preserve on uncertain network/5xx errors.
      if (
        error instanceof ApiFailure &&
        error.status >= 400 &&
        error.status < 500 &&
        error.status !== 408 &&
        error.status !== 429 &&
        this.pendingWrite === prepared
      ) {
        this.pendingWrite = null;
      }
      throw error;
    }
  }

  private nextCommandId(prefix: string): string {
    this.sequence += 1;
    const rand =
      typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID().slice(0, 8)
        : String(Date.now());
    return `${prefix}-${rand}-${this.sequence}`;
  }

  private async request(path: string, bodyJson?: string): Promise<LinkCableSnapshot> {
    const isPost = bodyJson !== undefined;
    const response = await this.fetcher(path, {
      method: isPost ? 'POST' : 'GET',
      credentials: 'same-origin',
      redirect: 'error',
      headers: {
        Accept: 'application/json',
        'X-Wonderwilds-Profile': this.profileId,
        ...(isPost ? { 'Content-Type': 'application/json', 'X-CSRF-Token': this.csrf } : {}),
      },
      body: bodyJson,
    });
    if (!response.ok) {
      const code =
        response.status === 400
          ? 'INVALID_INPUT'
          : response.status === 401
            ? 'UNAUTHENTICATED'
            : response.status === 403
              ? 'FORBIDDEN'
              : response.status === 409
                ? 'REVISION_CONFLICT'
                : 'UNAVAILABLE';
      throw new ApiFailure(code, response.status);
    }
    return parseLinkCableSnapshot(await response.json());
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Validates an untrusted Link Cable wire snapshot before the panel consumes its fields. */
export function parseLinkCableSnapshot(raw: unknown): LinkCableSnapshot {
  if (!isRecord(raw)) throw new ApiFailure('UNAVAILABLE', 502);
  if (raw.schemaVersion !== '1.0') throw new ApiFailure('UNAVAILABLE', 502);
  if (typeof raw.revision !== 'number' || !Number.isSafeInteger(raw.revision) || raw.revision < 0) {
    throw new ApiFailure('UNAVAILABLE', 502);
  }
  if (typeof raw.selfProfileId !== 'string' || raw.selfProfileId.length === 0) {
    throw new ApiFailure('UNAVAILABLE', 502);
  }
  if (!Array.isArray(raw.householdProfiles) || !Array.isArray(raw.recentSwaps)) {
    throw new ApiFailure('UNAVAILABLE', 502);
  }
  for (const profile of raw.householdProfiles) {
    if (
      !isRecord(profile) ||
      typeof profile.id !== 'string' ||
      typeof profile.displayName !== 'string' ||
      typeof profile.adopted !== 'boolean'
    ) {
      throw new ApiFailure('UNAVAILABLE', 502);
    }
  }
  if (raw.swap !== null && raw.swap !== undefined) {
    if (
      !isRecord(raw.swap) ||
      typeof raw.swap.swapId !== 'string' ||
      typeof raw.swap.initiatorProfileId !== 'string' ||
      typeof raw.swap.partnerProfileId !== 'string' ||
      !isRecord(raw.swap.offers) ||
      !Array.isArray(raw.swap.confirmedProfileIds) ||
      typeof raw.swap.completed !== 'boolean'
    ) {
      throw new ApiFailure('UNAVAILABLE', 502);
    }
  }
  if (raw.relay !== null && raw.relay !== undefined) {
    if (
      !isRecord(raw.relay) ||
      typeof raw.relay.relayId !== 'string' ||
      !Array.isArray(raw.relay.participants) ||
      !isRecord(raw.relay.completedSteps) ||
      typeof raw.relay.completed !== 'boolean'
    ) {
      throw new ApiFailure('UNAVAILABLE', 502);
    }
  }
  return raw as unknown as LinkCableSnapshot;
}

/** Number of swapped copies of `itemId` held by the active profile. */
export function tradedCountFor(view: ClubView, itemId: string): number {
  const count = view.tradedItems[itemId];
  return typeof count === 'number' && count > 0 ? count : 0;
}

/** Friendship XP granted when gifting `itemId` to the active companion (favorite +50%, traded +50%). */
export function giftXpFor(
  view: ClubView,
  itemId: string,
): {
  xp: number;
  favorite: boolean;
  traded: boolean;
} {
  const item = CLUB.items[itemId];
  const activeHome = CLUB.companions[view.activeFriend.id]?.home;
  const favorite = Boolean(item?.area && item.area === activeHome);
  const traded = tradedCountFor(view, itemId) > 0;
  let xp = favorite ? CLUB.giftXp + Math.floor(CLUB.giftXp / 2) : CLUB.giftXp;
  if (traded) {
    xp += Math.floor(xp / 2);
  }
  return { xp, favorite, traded };
}

/** Celebratory badge rendered in the Satchel UI for swapped treats. */
export function renderTradedBadge(count: number): string {
  if (count <= 0) return '';
  return `<span class="traded-chip" title="Received via Link Cable swap — grants +50% bonus friendship XP">${icon('spark')} Link Cable +50% XP${count > 1 ? ` (×${count})` : ''}</span>`;
}

export function describeOffer(offer: SwapOfferView): string {
  if (offer.kind === 'treat') {
    return `${CLUB.items[offer.id]?.name ?? offer.id} (Treat)`;
  }
  return `${SCENES[offer.id]?.name ?? offer.id} Postcard`;
}

export function describeLinkWave(event: LinkWaveEvent): string {
  switch (event.kind) {
    case 'wave':
      return `${event.name} waved hello in the Meadow!`;
    case 'cheer':
      return `${event.name} cheered for your rescue team!`;
    case 'want_swap':
      return `${event.name} wants to trade treats or postcards!`;
    case 'want_relay':
      return `${event.name} invited you to a 2-Player Rescue Relay!`;
  }
}

export function describeSwapSignal(event: SwapSignalEvent): string {
  switch (event.action) {
    case 'offer':
      return `${event.name} offered ${event.kind && event.id ? describeOffer({ kind: event.kind, id: event.id }) : 'an item'} on the Link Cable`;
    case 'confirm':
      return `${event.name} confirmed the Link Cable swap!`;
    case 'completed':
      return 'Link Cable swap complete! Swapped treats grant +50% XP.';
    case 'cancel':
      return `${event.name} cancelled the swap.`;
  }
}

export function describeRelaySignal(event: RelaySignalEvent): string {
  switch (event.action) {
    case 'invite':
      return `${event.name} invited you to a Rescue Relay!`;
    case 'ready':
      return `${event.name} is ready for the Rescue Relay!`;
    case 'step_done':
      return `${event.name} finished their Rescue Relay question!`;
    case 'completed':
      return 'Rescue Relay complete! Friendship Relay Patch & Relay Guardian form unlocked!';
    case 'cancel':
      return `${event.name} stepped out of the Rescue Relay.`;
  }
}

export function renderLinkCablePanel(
  view: ClubView,
  link: LinkCableSnapshot | null,
  meadowExplorers: RemoteExplorer[],
  statusMessage?: string,
): string {
  const selfId = link?.selfProfileId ?? '';
  const otherProfiles = (link?.householdProfiles ?? []).filter((p) => p.id !== selfId && p.adopted);
  const nameFor = (id: string) =>
    link?.householdProfiles.find((p) => p.id === id)?.displayName ??
    meadowExplorers.find((e) => e.profileId === id)?.name ??
    'Explorer';
  const giftableTreats = view.items.filter((i) => i.canGive && i.area);
  const postcards = Object.values(SCENES);
  const hasRelayBadge =
    view.relayBadges.includes(RELAY_BADGE_ID) || view.relayBadges.includes(SOLO_RELAY_BADGE_ID);
  const activeUnlockedForms = view.unlockedForms[view.activeFriend.id] ?? [];
  const hasCoopForm = activeUnlockedForms.includes(COOP_FORM_ID);
  const isCoopFormEquipped = view.equippedForms[view.activeFriend.id] === COOP_FORM_ID;

  const swap = link?.swap ?? null;
  const relay = link?.relay ?? null;
  const activity = link?.activeRelayActivity ?? null;

  const meadowWaveBar =
    meadowExplorers.length > 0
      ? `<section class="link-section" aria-label="Meadow Quick Waves">
          <h3>${icon('spark')} Live in Honeybell Meadow (${meadowExplorers.map((e) => htmlText(e.name)).join(', ')})</h3>
          <div class="link-wave-row">
            ${(
              [
                ['wave', 'Wave hello'],
                ['cheer', 'Cheer!'],
                ['want_swap', 'Let’s swap'],
                ['want_relay', 'Rescue Relay!'],
              ] as Array<[LinkEmote, string]>
            )
              .map(
                ([kind, label]) =>
                  `<button type="button" class="button small" data-link-wave="${kind}">${htmlText(label)}</button>`,
              )
              .join('')}
          </div>
        </section>`
      : '';

  let swapHtml = '';
  if (!swap || swap.completed) {
    swapHtml = `<p>Trade treats (+50% friendship XP when gifted!) or Valley Postcards with another player in your household. No free-text chat — just safe, two-party confirmed swaps.</p>
      ${
        otherProfiles.length > 0
          ? `<div class="link-partner-row">
              ${otherProfiles
                .map(
                  (p) =>
                    `<button type="button" class="button small" data-link-swap-start="${htmlText(p.id)}">Start swap with ${htmlText(p.displayName)}</button>`,
                )
                .join('')}
            </div>`
          : `<p class="unmet">Add another player profile in your household (and adopt their Rescue Club companion) to swap treats and postcards.</p>`
      }`;
  } else {
    const partnerId =
      swap.initiatorProfileId === selfId ? swap.partnerProfileId : swap.initiatorProfileId;
    const myOffer = swap.offers[selfId];
    const partnerOffer = swap.offers[partnerId];
    const myConfirmed = swap.confirmedProfileIds.includes(selfId);
    const partnerConfirmed = swap.confirmedProfileIds.includes(partnerId);
    const bothOffered = Boolean(myOffer && partnerOffer);

    swapHtml = `<div class="swap-status-grid">
        <div class="swap-slot">
          <strong>Your offer</strong>
          <p>${myOffer ? htmlText(describeOffer(myOffer)) : 'Pick a treat or postcard below'}</p>
          <span class="status-label">${myConfirmed ? 'Confirmed' : 'Reviewing'}</span>
        </div>
        <div class="swap-slot">
          <strong>${htmlText(nameFor(partnerId))}’s offer</strong>
          <p>${partnerOffer ? htmlText(describeOffer(partnerOffer)) : 'Waiting for offer…'}</p>
          <span class="status-label">${partnerConfirmed ? 'Confirmed' : 'Waiting'}</span>
        </div>
      </div>
      <div class="swap-picker">
        <label for="link-swap-offer-select">Choose treat or postcard to offer:</label>
        <div class="swap-picker-row">
          <select id="link-swap-offer-select" aria-label="Choose treat or postcard to offer">
            <optgroup label="Satchel Treats (+50% XP for partner)">
              ${giftableTreats
                .map(
                  (t) =>
                    `<option value="treat:${htmlText(t.id)}">${htmlText(t.name)} (×${t.count})</option>`,
                )
                .join('')}
            </optgroup>
            <optgroup label="Valley Postcards">
              ${postcards
                .map(
                  (s) =>
                    `<option value="postcard:${htmlText(s.id)}">${htmlText(s.name)} Postcard</option>`,
                )
                .join('')}
            </optgroup>
          </select>
          <button type="button" class="button small" data-link-swap-offer="1">Set offer</button>
        </div>
      </div>
      <div class="link-actions">
        <button type="button" class="button small" data-link-swap-confirm="1"${bothOffered && !myConfirmed ? '' : ' disabled'}>${myConfirmed ? 'Waiting for partner…' : 'Confirm swap'}</button>
        <button type="button" class="text-button" data-link-swap-cancel="1">Cancel swap</button>
      </div>`;
  }

  let relayHtml = '';
  if (!relay || relay.completed) {
    relayHtml = `<p>Team up for an age-adapted <strong>Rescue Relay</strong>! Each explorer answers a quick question matched to their own level to earn the <strong>Friendship Relay Patch</strong> and unlock the <strong>Relay Guardian</strong> form.</p>
      <div class="link-partner-row">
        ${otherProfiles
          .map(
            (p) =>
              `<button type="button" class="button small" data-link-relay-coop="${htmlText(p.id)}">2-Player Relay with ${htmlText(p.displayName)}</button>`,
          )
          .join('')}
        <button type="button" class="button small" data-link-relay-solo="1">Solo Rescue Relay (2 questions)</button>
      </div>`;
  } else {
    const target = relay.mode === 'solo' ? 2 : 1;
    const mySteps = relay.completedSteps[selfId] ?? 0;
    const myDone = mySteps >= target;
    const progressRows = relay.participants
      .map((pid) => {
        const done = relay.completedSteps[pid] ?? 0;
        return `<li>${htmlText(pid === selfId ? 'You' : nameFor(pid))}: <b>${done}/${target}</b> ${done >= target ? icon('check') : ''}</li>`;
      })
      .join('');

    let questionHtml = '';
    if (myDone) {
      questionHtml = `<p class="relay-waiting">${icon('check')} Your Rescue Relay question is complete! Waiting for your partner to finish theirs.</p>`;
    } else if (!activity) {
      questionHtml = `<button type="button" class="button small" data-link-relay-begin="1">Start my age-adapted question</button>`;
    } else {
      const interaction = activity.task?.interaction;
      const singleChoices =
        interaction?.kind === 'single_choice' && interaction.options?.length
          ? interaction.options
          : (activity.task?.choices ?? []);
      const multiChoices =
        interaction?.kind === 'multi_choice' && interaction.options?.length
          ? interaction.options
          : [];
      const numberFields =
        interaction?.kind === 'number_entry' && interaction.fields?.length
          ? interaction.fields
          : [];
      let controlsHtml = '';
      if (singleChoices.length > 0) {
        controlsHtml = `<div class="relay-choices">
            ${singleChoices
              .map(
                (c) =>
                  `<button type="button" class="button small" data-link-relay-choice="${htmlText(c.id)}">${htmlText(c.label)}</button>`,
              )
              .join('')}
          </div>`;
      } else if (multiChoices.length > 0) {
        controlsHtml = `<div class="relay-choices" data-relay-answer-kind="choices">
            ${multiChoices
              .map(
                (c) =>
                  `<label class="relay-check-option"><input type="checkbox" data-relay-multi-choice="${htmlText(c.id)}" /> <span>${htmlText(c.label)}</span></label>`,
              )
              .join('')}
            <button type="button" class="button small" data-link-relay-submit="choices">Check answer</button>
          </div>`;
      } else if (numberFields.length > 0) {
        controlsHtml = `<div class="relay-input-row" data-relay-answer-kind="numbers">
            ${numberFields
              .map(
                (f) =>
                  `<label class="relay-field-label"><span>${htmlText(f.label)}</span><input type="text" inputmode="decimal" data-relay-number-field="${htmlText(f.id)}" aria-label="${htmlText(f.label)}" placeholder="Enter number" /></label>`,
              )
              .join('')}
            <button type="button" class="button small" data-link-relay-submit="numbers">Check answer</button>
          </div>`;
      } else {
        const textLabel = interaction?.label ?? 'Your answer';
        controlsHtml = `<div class="relay-input-row" data-relay-answer-kind="text">
            <input id="link-relay-answer-input" type="text" data-relay-text-input="1" aria-label="${htmlText(textLabel)}" placeholder="Type your answer" />
            <button type="button" class="button small" data-link-relay-submit="text">Check answer</button>
          </div>`;
      }
      questionHtml = `<div class="relay-question-card">
          <h4>${htmlText(activity.presentation?.title ?? 'Rescue Relay Question')}</h4>
          <p>${htmlText(activity.presentation?.prompt ?? 'Answer together to advance the relay!')}</p>
          ${activity.revealedHint ? `<p class="relay-hint"><strong>Hint:</strong> ${htmlText(activity.revealedHint)}</p>` : ''}
          ${activity.lastFeedback?.message ? `<p class="relay-feedback">${htmlText(activity.lastFeedback.message)}</p>` : ''}
          ${controlsHtml}
          <div class="link-actions">
            <button type="button" class="text-button" data-link-relay-hint="1">Ask for a hint</button>
            ${
              (activity.hintCount ?? 0) > 0 || activity.workedExample
                ? `<button type="button" class="text-button" data-link-relay-supported="1">Continue with guide</button>`
                : ''
            }
          </div>
        </div>`;
    }

    relayHtml = `<ul class="relay-progress">${progressRows}</ul>
      ${questionHtml}
      <div class="link-actions">
        <button type="button" class="text-button" data-link-relay-cancel="1">Cancel relay</button>
      </div>`;
  }

  const formRewardHtml = hasCoopForm
    ? `<div class="relay-form-banner">
        ${icon('crest')} <span><strong>Relay Guardian</strong> form unlocked for ${htmlText(view.activeFriend.name)}!</span>
        ${
          isCoopFormEquipped
            ? `<span class="active-label">${icon('check')} Equipped</span>`
            : `<button type="button" class="button small" data-link-equip-form="${htmlText(view.activeFriend.id)}">Equip Relay Guardian</button>`
        }
      </div>`
    : '';

  const tradedSummary = Object.entries(view.tradedItems)
    .filter(([key, count]) => !key.startsWith('postcard:') && count > 0)
    .map(
      ([id, count]) =>
        `<span class="traded-chip">${itemImage(id)} ${htmlText(CLUB.items[id]?.name ?? id)} ×${count} (+50% XP)</span>`,
    )
    .join('');

  const goalBanner = link?.curriculumGoal
    ? `<div class="link-status" role="note">
        ${icon('book')} <strong>Next Learning Goal${link.curriculumGoal.learnerAge ? ` (Age ${link.curriculumGoal.learnerAge})` : ''}:</strong>
        ${htmlText(link.curriculumGoal.objective)} — try a Rescue Relay question to practice and earn your Relay Patch!
      </div>`
    : '';

  return `<div class="link-cable-panel">
    <div class="panel-summary">${icon('spark')} <span>Safe Link Cable · ${hasRelayBadge ? 'Relay Patch earned' : 'Swaps & 2-Player Rescue Relay'}</span></div>
    ${statusMessage ? `<p class="link-status" role="status">${htmlText(statusMessage)}</p>` : ''}
    ${goalBanner}
    ${meadowWaveBar}
    ${tradedSummary ? `<div class="traded-summary-row">${tradedSummary}</div>` : ''}
    ${formRewardHtml}
    <section class="link-section" aria-label="Treat and Postcard Swap">
      <h3>${icon('bag')} Treat &amp; Postcard Swap</h3>
      ${swapHtml}
    </section>
    <section class="link-section" aria-label="Rescue Relay">
      <h3>${icon('flag')} Age-Adapted Rescue Relay</h3>
      ${relayHtml}
    </section>
  </div>`;
}
