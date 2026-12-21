import type { ClubSnapshot } from '../../../contracts/generated/contracts.ts';
import {
  LEARNER_AGES,
  ageLabel,
  childDisplayLabel,
  createChildProfile,
  fetchChildProfiles,
  renameChildProfile,
  validLearnerAge,
  type ChildProfile,
} from '../api/auth.ts';
import { ApiFailure } from '../api/client.ts';
import { MissionLearningClient, MissionLearningSession } from '../mission-learning/client.ts';
import { mountMissionActivity } from '../mission-learning/activity.ts';
import { mountQuestionControl } from '../mission-learning/question-control.ts';
import { evaluateSquadBoost } from './affinity.ts';
import {
  ClubClient,
  ClubSession,
  clubCommands,
  type ClubPayload,
  type StarterFriend,
} from './client.ts';
import { CLUB, MISSIONS, SCENES } from './content.ts';
import {
  STARTER_IDS,
  hasTrailSprint,
  isStarterFriend,
  nextTrickLoadout,
  renderStarterAdoption,
  renderTransformationModal,
} from './field-guide.ts';
import {
  firstTrailWithShortcuts,
  inspectShortcut,
  parseShortcutEntityId,
  sceneShortcuts,
} from './hm-world.ts';
import { clubStepPayload } from './learning.ts';
import { mountSoundSwapActivity, type SoundSwapController } from './sound-swap.ts';
import { renderTrustEncounter } from './trust-encounter.ts';
import {
  artImage,
  companionVisualForm,
  htmlText,
  icon,
  itemImage,
  patchIcon,
  portrait,
} from './ui-art.ts';
import { companionCard, menu, panels, questCard, regionNotes, targetForQuest } from './panels.ts';
import { SecretTracker, visibleSecretHotspots, type SecretAction } from './secrets.ts';
import { viewFor, type ClubView } from './view.ts';
import { playRegionMotif, playSound, soundEnabled, toggleSound } from './sound.ts';
import {
  COOP_FORM_ID,
  LinkCableClient,
  describeLinkWave,
  describeRelaySignal,
  describeSwapSignal,
  renderLinkCablePanel,
  type LinkCableSnapshot,
} from './link-cable.ts';
import {
  MEADOW_ROOM,
  MeadowPresenceClient,
  type LinkEmote,
  type PresenceSwapKind,
  type RemoteExplorer,
} from './presence.ts';
import type { ClubWorld } from './world.ts';
import './club.css';

type Effect = NonNullable<ClubSnapshot['effect']>;
const POSITION_SAVE_MS = 8000;

interface ClubAppOptions {
  root: HTMLElement;
  profileId: string;
  csrf: string;
  fetcher?: typeof fetch;
  profiles?: ChildProfile[];
  maxProfiles?: number;
  onProfilesChanged?: (profiles: ChildProfile[]) => void;
  onSwitchProfile?: (profileId: string) => void;
  onSaveProgress?: () => void;
  onSignOut?: () => Promise<void> | void;
}

interface ClubApp {
  ready: Promise<void>;
  destroy(): void;
}

/**
 * Mount the Wonderwilds Rescue Club shell against the club API. Game state is the
 * server snapshot; local state is only presentation (panels, toast, walking).
 */
export function startClubApp(options: ClubAppOptions): ClubApp {
  const { root, profileId } = options;
  let profiles: ChildProfile[] =
    options.profiles && options.profiles.length > 0
      ? [...options.profiles]
      : [{ id: profileId, adopted: false }];
  const maxProfiles = options.maxProfiles ?? 12;
  const activePlayerLabel = () => {
    const idx = profiles.findIndex((p) => p.id === profileId);
    const current = idx >= 0 ? profiles[idx]! : { id: profileId, adopted: false };
    return childDisplayLabel(current, Math.max(0, idx));
  };
  const playerButton = (compact: boolean) => {
    if (!options.onSwitchProfile) return '';
    const label = htmlText(activePlayerLabel());
    return `<button type="button" class="player-button${compact ? ' player-button-compact' : ''}"${compact ? '' : ' id="player-switch-btn"'} data-panel="players" aria-haspopup="dialog" aria-label="Switch player (${label})" title="Switch or add player (${label})">${compact ? icon('players', 'player-button-icon') : label}</button>`;
  };
  document.body.classList.add('club-page');
  root.classList.add('club');
  root.innerHTML = `
  <header class="masthead"><div class="mast-inner">
    <a class="brand" href="#" data-panel="explore" aria-label="Wonderwilds Rescue Club, explore">
      <span class="brand-art"><img src="${import.meta.env.BASE_URL}assets/club/club-mark.svg" alt=""></span><span class="brand-type"><strong>Wonderwilds</strong><small>RESCUE CLUB</small></span>
    </a>
    <section id="companion" aria-label="Trail companion"></section>
    ${playerButton(true)}
    <button type="button" class="menu-toggle" data-action="toggle-menu" aria-expanded="false" aria-controls="header-drawer" aria-label="Open menu" title="Menu">${icon('menu')}</button>
    <div class="masthead-menu" id="header-drawer">
      <nav class="main-nav" aria-label="Game navigation">${menu()}</nav>
      <div class="header-tools">
        ${options.onSaveProgress ? `<button class="save-progress-button" data-action="save-progress" aria-label="Save progress with email" title="Save your progress with an email account">Save progress</button>` : ''}
        ${playerButton(false)}
        <button class="sound-button" data-action="sound"></button>
        <button class="help-button" data-panel="help" aria-label="How to play" title="How to play">${icon('help')}<span>How to play</span></button>
        <button class="expand-button" data-action="expand" aria-label="Enter fullscreen" title="Enter fullscreen">${icon('expand')}<span>Fullscreen</span></button>
        ${options.onSignOut ? `<button class="signout-button" data-action="signout" aria-label="Sign out" title="Sign out">${icon('signout')}<span>Sign out</span></button>` : ''}
      </div>
    </div>
  </div></header>
  <main class="playfield" aria-label="Game world">
    <div id="world"></div>
    <div id="world-loading"><span class="loading-paw">${icon('paw')}</span> Opening the trail…</div>
    <div class="top-hud">
      <div class="location-stack">
        <button class="location-badge hud-paper" data-panel="map" aria-label="Region map" title="Open region map">
          <span class="location-symbol">${icon('map')}</span>
          <span class="location-copy"><small id="region-name"></small><strong id="location-name"></strong></span>
          <span id="weather" class="weather"></span>
        </button>
        <button class="nearby is-hidden" id="nearby" data-action="interact"><kbd>E</kbd><span></span></button>
      </div>
      <section id="quest" class="quest-badge hud-paper" aria-label="Current quest"></section>
      <button class="restore-button" data-action="expand" aria-label="Restore game controls" title="Restore game controls">${icon('shrink')}</button>
    </div>
    <div class="message-dock">
      <div id="dialogue" class="dialogue hud-paper" role="status" aria-live="polite" aria-atomic="true" hidden></div>
      <div id="presence-popup" class="presence-popup" role="status" aria-live="polite" aria-atomic="true"></div>
      <div id="world-toast" class="world-toast" role="status"></div>
    </div>
    <span id="save-status" class="save-alert" role="status" hidden></span>
  </main>`;
  const panel = document.createElement('dialog');
  panel.className = 'field-panel';
  panel.setAttribute('aria-labelledby', 'panel-title');
  root.append(panel);

  const $ = <T extends HTMLElement = HTMLElement>(selector: string): T => {
    const element = root.querySelector<T>(selector);
    if (!element) throw new Error('Missing club element: ' + selector);
    return element;
  };
  const client = new ClubClient(profileId, options.csrf, options.fetcher);
  const session = new ClubSession(client, profileId, localStorage);
  const learning = new MissionLearningSession(
    new MissionLearningClient(profileId, options.csrf, options.fetcher),
    profileId,
    localStorage,
  );
  const linkClient = new LinkCableClient(profileId, options.csrf, options.fetcher);
  let linkSnapshot: LinkCableSnapshot | null = null;
  let linkGoalFetched = false;
  let relayQuestionControl: ReturnType<typeof mountQuestionControl> | null = null;
  let relayQuestionActivityId: string | null = null;
  let meadowExplorers: RemoteExplorer[] = [];

  let snapshot: ClubSnapshot | null = null;
  let world: ClubWorld | null = null;
  let returnFocus: Element | null = null;
  let nearby: { id: string; label: string } | null = null;
  let expanded = false;
  let navigation: { area: string; quest: boolean } | null = null;
  let toastTimer = 0;
  let presencePopupTimer = 0;
  let presenceClient: MeadowPresenceClient | null = null;
  let learningActivity: { destroy(): void; focus(): void } | null = null;
  let soundSwapActivity: SoundSwapController | null = null;
  let selectedEncounterTreat: string | undefined;
  let lastMove: { x: number; y: number } | null = null;
  let positionSavedAt = 0;
  let positionSaving = false;
  let destroyed = false;
  let selectedStarter: StarterFriend = isStarterFriend(CLUB.starterFriend)
    ? CLUB.starterFriend
    : 'pip';

  const view = (): ClubView => viewFor(snapshot!);
  const aborters = new Set<AbortController>();
  const on = (
    target: Window | Document | HTMLElement,
    type: string,
    fn: EventListenerOrEventListenerObject,
    opts?: AddEventListenerOptions,
  ) => {
    const controller = new AbortController();
    aborters.add(controller);
    target.addEventListener(type, fn, { ...opts, signal: controller.signal });
  };

  function renderSound() {
    const isOn = soundEnabled();
    const button = $('.sound-button');
    button.setAttribute('aria-label', isOn ? 'Mute game sounds' : 'Enable game sounds');
    button.setAttribute('aria-pressed', String(isOn));
    button.title = isOn ? 'Mute game sounds' : 'Enable game sounds';
    button.innerHTML = `${icon(isOn ? 'volume' : 'muted')}<span>Sound ${isOn ? 'on' : 'off'}</span>`;
  }
  function renderNear(target: { id: string; label: string } | null) {
    nearby = target;
    const button = $('#nearby');
    button.classList.toggle('is-hidden', !target);
    if (target) {
      button.querySelector('span')!.textContent = target.label;
      button.setAttribute('aria-label', target.label);
    }
  }
  function renderHud() {
    if (!snapshot) return;
    const v = view();
    $('#location-name').textContent = v.area.name;
    $('#region-name').textContent = v.area.region;
    document.title = `${v.area.name} · Wonderwilds`;
    const notes = regionNotes[v.area.id]!;
    $('#weather').innerHTML = icon(notes.weatherIcon);
    $('#weather').title = notes.weather;
    $('.location-badge').title = `${v.area.name} · ${notes.weather} · Open region map`;
    $('#companion').innerHTML = companionCard(v, linkSnapshot?.curriculumGoal);
    $('#quest').innerHTML = questCard(v);
    if (world) {
      world.setCollected(snapshot.club?.harvested?.[v.area.id] ?? []);
      world.setUnlockedShortcuts(v.unlockedShortcuts);
      world.setCompanion(
        v.activeFriend.id,
        v.activeFriend.stage,
        companionVisualForm(v.activeFriend),
      );
      world.setSpeedMultiplier?.(hasTrailSprint(v) ? 1.2 : 1);
      world.setPartner(
        v.partnerFriend?.id ?? null,
        v.partnerFriend?.stage ?? null,
        v.partnerFriend ? companionVisualForm(v.partnerFriend) : '',
      );
      world.setObjective(targetForQuest(v));
      world.setSecretHotspots(visibleSecretHotspots(v.area.id, v));
      syncMeadowPresence(v.area.id);
    }
  }
  function showPresencePopup(text: string) {
    const el = $('#presence-popup');
    window.clearTimeout(presencePopupTimer);
    el.innerHTML = `${icon('paw')}<span>${htmlText(text)}</span>`;
    el.classList.add('visible');
    presencePopupTimer = window.setTimeout(() => {
      el.classList.remove('visible');
      el.replaceChildren();
    }, 3600);
  }
  function syncMeadowPresence(areaId: string) {
    if (destroyed || !world) return;
    if (areaId !== MEADOW_ROOM) {
      if (presenceClient?.connected) {
        presenceClient.disconnect(true);
      }
      world.setRemoteExplorers([]);
      return;
    }
    if (!world) return;
    const pos = world.getPosition();
    if (pos.area !== MEADOW_ROOM) return;
    if (!presenceClient) {
      presenceClient = new MeadowPresenceClient({
        profileId,
        room: MEADOW_ROOM,
        getPosition: () => {
          const pos = world?.getPosition();
          return pos && pos.area === MEADOW_ROOM ? { x: pos.x, y: pos.y } : null;
        },
        onSnapshot: (explorers) => {
          meadowExplorers = explorers;
          if (!destroyed && view().area.id === MEADOW_ROOM) {
            world?.setRemoteExplorers(explorers);
          }
          if (panel.open && panel.dataset.screen === 'link') {
            void openLinkCablePanel();
          }
        },
        onJoined: (explorer) => {
          meadowExplorers = [
            ...meadowExplorers.filter((e) => e.profileId !== explorer.profileId),
            explorer,
          ];
          if (destroyed || view().area.id !== MEADOW_ROOM) return;
          world?.upsertRemoteExplorer(explorer);
          showPresencePopup(`${explorer.name} has joined the Meadow`);
          if (panel.open && panel.dataset.screen === 'link') {
            void openLinkCablePanel();
          }
        },
        onMoved: (explorer) => {
          if (!destroyed && view().area.id === MEADOW_ROOM) {
            world?.upsertRemoteExplorer(explorer);
          }
        },
        onLeft: (leftProfileId) => {
          meadowExplorers = meadowExplorers.filter((e) => e.profileId !== leftProfileId);
          world?.removeRemoteExplorer(leftProfileId);
          if (panel.open && panel.dataset.screen === 'link') {
            void openLinkCablePanel();
          }
        },
        onLinkWave: (event) => {
          if (destroyed) return;
          showPresencePopup(describeLinkWave(event));
        },
        onSwapSignal: (event) => {
          if (destroyed) return;
          showPresencePopup(describeSwapSignal(event));
          if (event.action === 'completed') {
            void session.refresh().then((next) => {
              if (!destroyed) {
                snapshot = next;
                renderHud();
                if (panel.open && panel.dataset.screen === 'link') {
                  void openLinkCablePanel();
                }
              }
            });
            return;
          }
          if (panel.open && panel.dataset.screen === 'link') {
            void openLinkCablePanel();
          }
        },
        onRelaySignal: (event) => {
          if (destroyed) return;
          showPresencePopup(describeRelaySignal(event));
          if (event.action === 'completed') {
            void session.refresh().then((next) => {
              if (!destroyed) {
                snapshot = next;
                renderHud();
                if (panel.open && panel.dataset.screen === 'link') {
                  void openLinkCablePanel();
                }
              }
            });
            return;
          }
          if (panel.open && panel.dataset.screen === 'link') {
            void openLinkCablePanel();
          }
        },
      });
    }
    if (!presenceClient.connected) {
      presenceClient.connect();
    }
  }
  function renderMessage(m: {
    speaker?: string;
    title: string;
    text: string;
    portrait?: string;
    item?: string;
    collected?: string;
    type?: string;
  }) {
    $('#dialogue').hidden = false;
    const v = view();
    let picture = '';
    const resident = SCENES[v.area.id]?.entities.find(
      (e) => e.name === m.speaker && e.sprite === m.portrait,
    );
    const friend = v.friends.find((f) => (f.art ?? f.id) === m.portrait);
    let label = resident?.role ?? 'Rescue Club';
    if (m.collected || (!m.portrait && m.item)) {
      picture = itemImage(m.item ?? 'badge');
      label = 'Field satchel';
    } else if (friend) {
      picture = portrait(friend);
      if (friend.active) label = 'Trail companion';
    } else if (m.portrait) {
      picture = artImage('sprite-' + m.portrait, 'resident-portrait');
    } else {
      picture = icon(m.type === 'travel' ? 'map' : 'book');
    }
    $('#dialogue').innerHTML = `<div class="dialogue-art">${picture}</div>
      <div class="dialogue-copy"><div class="dialogue-speaker"><h2>${htmlText(m.title)}</h2><small>${htmlText(label)}</small></div><p>${htmlText(m.text)}</p></div>
      <button class="message-close" data-action="dismiss-message" aria-label="Dismiss message" title="Dismiss message">${icon('cross')}</button>`;
  }
  function toast(text: string, glyph = 'check') {
    const el = $('#world-toast');
    window.clearTimeout(toastTimer);
    el.innerHTML = `${icon(glyph)}<span>${htmlText(text)}</span>`;
    el.classList.add('visible');
    toastTimer = window.setTimeout(() => {
      el.classList.remove('visible');
      el.replaceChildren();
    }, 2400);
  }
  function highlightNav(name: string) {
    const selected = ['friends', 'satchel', 'journal'].includes(name)
      ? name
      : name === 'patches'
        ? 'satchel'
        : 'explore';
    for (const btn of root.querySelectorAll('.nav-item')) {
      const current = (btn as HTMLElement).dataset.panel === selected;
      btn.classList.toggle('selected', current);
      if (current) btn.setAttribute('aria-current', 'page');
      else btn.removeAttribute('aria-current');
    }
  }
  let headerMenuOpen = false;
  function setHeaderMenuOpen(open: boolean, returnFocusToToggle = false) {
    if (headerMenuOpen === open) return;
    headerMenuOpen = open;
    const drawer = root.querySelector<HTMLElement>('#header-drawer');
    const toggle = root.querySelector<HTMLButtonElement>('.menu-toggle');
    drawer?.classList.toggle('open', open);
    if (toggle) {
      toggle.setAttribute('aria-expanded', String(open));
      toggle.setAttribute('aria-label', open ? 'Close menu' : 'Open menu');
      toggle.title = open ? 'Close menu' : 'Menu';
      toggle.innerHTML = icon(open ? 'cross' : 'menu');
      if (!open && returnFocusToToggle) toggle.focus({ preventScroll: true });
    }
  }
  function displayPanel(name: string, title: string, glyph: string, html: string) {
    setHeaderMenuOpen(false);
    navigation = null;
    world?.setPaused(true);
    if (!panel.open) returnFocus = document.activeElement;
    panel.dataset.screen = name;
    panel.innerHTML = `<div class="panel-heading"><div class="panel-heading-icon">${icon(glyph)}</div><h2 id="panel-title">${htmlText(title)}</h2>
      <button class="panel-close" data-action="close" aria-label="Close panel">${icon('cross')}</button></div>
      <div class="panel-body">${html}</div>`;
    if (!panel.open) panel.showModal();
    panel.querySelector<HTMLElement>('.panel-close')?.focus({ preventScroll: true });
    panel.querySelector<HTMLElement>('.panel-body')!.scrollTop = 0;
    highlightNav(name);
  }
  function openPanel(name: string) {
    if (name === 'explore') {
      closePanel();
      return;
    }
    if (name === 'age') {
      playSound('select');
      void openAgePanel();
      return;
    }
    if (name === 'players') {
      playSound('select');
      openPlayersPanel();
      return;
    }
    if (name === 'link') {
      playSound('select');
      void openLinkCablePanel();
      return;
    }
    const page = panels[name];
    if (page && snapshot) {
      playSound('select');
      displayPanel(name, page.title, page.glyph, page.body(view()));
      if (name === 'map') void fillPostcards();
    }
  }
  function renderLinkPanel(statusMessage?: string) {
    if (destroyed || !snapshot) return;
    const activeActivity = linkSnapshot?.activeRelayActivity;
    const sameQuestion =
      Boolean(relayQuestionControl) &&
      Boolean(relayQuestionActivityId) &&
      activeActivity?.id === relayQuestionActivityId &&
      activeActivity?.task?.kind === 'question' &&
      Boolean(activeActivity.task.interaction);
    let preservedMount: HTMLElement | null = null;
    if (sameQuestion) {
      preservedMount = panel.querySelector<HTMLElement>('#link-relay-question-mount');
      preservedMount?.remove();
    } else {
      relayQuestionControl?.destroy();
      relayQuestionControl = null;
      relayQuestionActivityId = null;
    }
    displayPanel(
      'link',
      'Safe Link Cable',
      'spark',
      renderLinkCablePanel(view(), linkSnapshot, meadowExplorers, statusMessage),
    );
    const mountEl = panel.querySelector<HTMLElement>('#link-relay-question-mount');
    const syncSubmit = () => {
      const btn = panel.querySelector<HTMLButtonElement>('[data-link-relay-submit]');
      if (btn) btn.disabled = relayQuestionControl?.answer() === undefined;
    };
    if (mountEl && preservedMount && sameQuestion) {
      mountEl.replaceWith(preservedMount);
      syncSubmit();
    } else if (
      mountEl &&
      activeActivity?.task?.kind === 'question' &&
      activeActivity.task.interaction
    ) {
      relayQuestionControl = mountQuestionControl(
        mountEl,
        activeActivity.task.interaction,
        activeActivity.task.stimuli ?? [],
        () => true,
        syncSubmit,
      );
      relayQuestionActivityId = activeActivity.id;
      syncSubmit();
    }
  }
  function refreshCurriculumGoal() {
    if (destroyed || !snapshot?.club) return;
    void linkClient
      .snapshot()
      .then((next) => {
        if (destroyed) return;
        linkSnapshot = next;
        renderHud();
      })
      .catch(() => {});
  }
  async function openLinkCablePanel(statusMessage?: string) {
    if (!snapshot) return;
    try {
      const [nextLink, nextClub] = await Promise.all([
        linkClient.snapshot(),
        session.refresh().catch(() => null),
      ]);
      if (destroyed) return;
      linkSnapshot = nextLink;
      if (nextClub) {
        snapshot = nextClub;
        renderHud();
      }
    } catch {
      statusMessage ??= 'Could not refresh Link Cable right now.';
    }
    renderLinkPanel(statusMessage);
  }
  async function runLinkAction(
    action: () => Promise<LinkCableSnapshot>,
    onDone?: (next: LinkCableSnapshot) => void,
  ) {
    try {
      linkSnapshot = await action();
      onDone?.(linkSnapshot);
      if (linkSnapshot.swap?.completed || linkSnapshot.relay?.completed) {
        snapshot = await session.refresh();
        renderHud();
      }
      renderLinkPanel();
    } catch {
      renderLinkPanel('That Link Cable action could not be completed yet. Refresh and try again.');
    }
  }
  async function fillPostcards() {
    const images = [...panel.querySelectorAll<HTMLImageElement>('[data-postcard]')];
    if (!images.length) return;
    const { scenePostcard } = await import('./world-postcard.ts');
    await Promise.all(
      images.map(async (img) => {
        const url = await scenePostcard(img.dataset.postcard!);
        if (img.isConnected) img.src = url;
      }),
    );
  }
  function closePanel(focusWorld = false) {
    learningActivity?.destroy();
    learningActivity = null;
    soundSwapActivity?.destroy();
    soundSwapActivity = null;
    relayQuestionControl?.destroy();
    relayQuestionControl = null;
    relayQuestionActivityId = null;
    if (panel.open) panel.close();
    world?.setPaused(false);
    highlightNav('explore');
    if (!focusWorld && returnFocus instanceof HTMLElement && returnFocus.isConnected)
      returnFocus.focus({ preventScroll: true });
    else world?.focus();
    returnFocus = null;
  }
  function showResult(effect: Extract<Effect, { type: 'reward' }>) {
    const v = view();
    const subject = effect.joined || effect.growth?.friend || v.activeFriend.id;
    const friend = v.friends.find((f) => f.id === subject);
    const grownFriend = effect.growth
      ? v.friends.find((f) => f.id === effect.growth!.friend)
      : undefined;
    const isPractice = Boolean(effect.training);
    const glyph = effect.finale ? 'crest' : effect.joined ? 'paw' : effect.quest ? 'flag' : 'spark';
    const art = effect.finale
      ? patchIcon('crest', true)
      : effect.quest && !effect.joined
        ? patchIcon(effect.patch || 'crest', true)
        : portrait(friend ?? v.activeFriend);
    const badge = effect.finale
      ? `${v.area.region} Rescue Club`
      : effect.joined
        ? 'New rescue club friend'
        : effect.quest
          ? 'Quest complete'
          : isPractice
            ? 'Training complete'
            : 'Friendship';
    if (effect.growth?.stageUp && grownFriend) {
      displayPanel(
        'evolution',
        'Stage transformation!',
        'crest',
        renderTransformationModal(grownFriend, {
          title: effect.title,
          text: effect.text,
          xp: effect.growth.xp,
        }),
      );
      return;
    }
    displayPanel(
      'result',
      badge,
      glyph,
      `<div class="result-body"><div class="result-art">${art}</div><h3>${htmlText(effect.title)}</h3><p>${htmlText(effect.text)}</p>
      ${effect.growth?.stageUp && grownFriend ? `<div class="stage-banner">${icon('crest')} ${htmlText(grownFriend.name)} grew into a ${htmlText(grownFriend.stage)}!</div>` : ''}
      ${effect.growth?.xp ? `<div class="xp-reward">${icon('heart')} +${effect.growth.xp} friendship XP${effect.text.includes('1.5×') ? ` <span class="stab-reward-chip">${icon('spark')} 1.5× Shines Here</span>` : ''}</div>` : ''}
      <div class="result-buttons"><button class="button primary" data-action="back">Back to adventure ${icon('arrow')}</button></div></div>`,
    );
  }

  function navigate(targetArea: string, quest = false) {
    if (panel.open) closePanel(true);
    $('#dialogue').hidden = true;
    navigation = { area: targetArea, quest };
    world?.focus();
    continueRoute();
  }
  function continueRoute() {
    if (!navigation || panel.open || !world || !snapshot) return;
    const v = view();
    if (v.area.id !== navigation.area) {
      const sign = firstTrailWithShortcuts(v.area.id, navigation.area, v.unlockedShortcuts);
      if (!sign || !world.walkToEntity(sign)) navigation = null;
      return;
    }
    const follow = navigation.quest;
    navigation = null;
    if (!follow) return;
    const targets = targetForQuest(v);
    const target = targets?.[0];
    if (target) world.walkToEntity(target);
  }

  function openEncounterPanel(noticeText?: string) {
    if (!snapshot) return;
    const v = view();
    if (!v.activeEncounter) return;
    const companion = CLUB.companions[v.activeEncounter.companionId];
    const title = companion ? `Trust Encounter · ${companion.name}` : 'Trust Encounter';
    displayPanel(
      'encounter',
      title,
      'heart',
      renderTrustEncounter(v, {
        selectedTreatId: selectedEncounterTreat,
        busy: session.busy,
      }),
    );
    if (noticeText) toast(noticeText, 'heart');
  }

  function openSoundSwapPanel(completed = false) {
    if (!snapshot?.club) return;
    const active = snapshot.club.activeSoundSwap ?? null;
    if (!active && !completed) return;
    const missionId = active?.missionId ?? 'sound-swap';
    if (panel.dataset.screen === 'sound-swap' && soundSwapActivity && panel.open) {
      soundSwapActivity.update({ state: active, completed, busy: session.busy });
      return;
    }
    soundSwapActivity?.destroy();
    soundSwapActivity = null;
    world?.setPaused(true);
    if (!panel.open) returnFocus = document.activeElement;
    panel.dataset.screen = 'sound-swap';
    panel.innerHTML = `<div id="sound-swap-host"></div>`;
    const host = panel.querySelector<HTMLElement>('#sound-swap-host')!;
    soundSwapActivity = mountSoundSwapActivity({
      host,
      state: active,
      completed,
      busy: session.busy,
      onSubmitSpoken: (spoken) => {
        const currentMissionId = snapshot?.club?.activeSoundSwap?.missionId ?? missionId;
        soundSwapActivity?.update({
          state: snapshot?.club?.activeSoundSwap ?? null,
          completed: false,
          busy: true,
        });
        void command(clubCommands.soundSwapAction(currentMissionId, 'answer', spoken)).finally(
          () => {
            if (
              panel.dataset.screen === 'sound-swap' &&
              soundSwapActivity &&
              panel.open &&
              snapshot?.club?.activeSoundSwap
            ) {
              soundSwapActivity.update({
                state: snapshot.club.activeSoundSwap,
                completed: false,
                busy: session.busy,
              });
            }
          },
        );
      },
      onReplay: () => {
        void command(clubCommands.soundSwapAction(missionId, 'replay'));
      },
      onClose: () => {
        if (snapshot?.club?.activeSoundSwap) {
          void command(
            clubCommands.soundSwapAction(snapshot.club.activeSoundSwap.missionId, 'close'),
          );
        } else {
          closePanel(true);
        }
      },
    });
    if (!panel.open) panel.showModal();
  }

  const secretTracker = new SecretTracker();
  let lastRegion = '';

  function applySecretAction(action: SecretAction) {
    if (action.kind === 'hint') {
      if (action.sound) playSound(action.sound);
      toast(action.text, 'spark');
    } else if (action.kind === 'unlock') {
      playSound(action.sound);
      void command(clubCommands.recordSecret(action.scene, action.secretId));
    }
  }
  function handleEffect(effect: Effect | undefined) {
    if (!effect) return;
    if (effect.type === 'travel') {
      secretTracker.onSceneChange();
      world?.setArea(effect.area, { from: effect.from });
      const region = SCENES[effect.area]?.region ?? '';
      if (region && region !== lastRegion) {
        lastRegion = region;
        playRegionMotif(region);
      } else {
        playSound('travel');
      }
      toast(effect.title, 'pin');
    }
    renderHud();
    if (effect.type === 'learning') {
      void beginLearning(effect);
      return;
    }
    if (effect.type === 'sound_swap') {
      if (effect.resolved) {
        playSound('reward');
        openSoundSwapPanel(true);
      } else {
        if (!effect.missed) playSound('select');
        openSoundSwapPanel(false);
      }
      return;
    }
    if (effect.type === 'encounter') {
      playSound(effect.resolved ? 'encounterSuccess' : 'encounterStart');
      if (snapshot?.club?.activeEncounter && !effect.resolved) {
        openEncounterPanel();
      } else {
        if (panel.dataset.screen === 'encounter') closePanel(true);
        renderMessage({
          title: effect.title,
          text: effect.text,
          portrait: CLUB.companions[effect.companion_id]?.art ?? effect.companion_id,
        });
      }
      return;
    }
    $('#dialogue').hidden = true;
    if (effect.type === 'reward') {
      if (effect.growth?.stageUp) {
        playSound('evolution');
      } else {
        playSound(effect.collected ? 'collect' : 'reward');
      }
      if (effect.collected) {
        const v = view();
        const item = v.items.find((i) => i.id === effect.item);
        const squadBoost = evaluateSquadBoost(v);
        toast(
          squadBoost
            ? `+1 ${item?.name ?? effect.item ?? 'item'} · ${squadBoost.friendName} used ${squadBoost.ability} (1.5× XP, ${v.abilityCharges}/${v.maxAbilityCharges} charges)`
            : `+1 ${item?.name ?? effect.item ?? 'item'}`,
          squadBoost ? 'spark' : 'bag',
        );
        if (effect.growth?.stageUp) showResult(effect);
      } else showResult(effect);
    } else if (effect.type === 'dialogue') {
      renderMessage(effect);
      playSound('talk');
    } else if (effect.type === 'notice') {
      playSound('select');
      toast(effect.title);
      if (panel.dataset.screen === 'encounter' && !snapshot?.club?.activeEncounter) {
        closePanel(true);
      }
      if (panel.dataset.screen === 'sound-swap' && !snapshot?.club?.activeSoundSwap) {
        closePanel(true);
      }
    }
    if (effect.type === 'travel' && navigation) requestAnimationFrame(continueRoute);
  }

  let backgroundCommand: Promise<void> | null = null;

  function inferredLearningReward(
    before: ClubSnapshot | null,
    after: ClubSnapshot,
  ): Extract<Effect, { type: 'reward' }> | undefined {
    if (!before?.club || !after.club) return undefined;
    const prevClub = before.club;
    const nextClub = after.club;
    const completed = nextClub.journal.find(
      (entry) =>
        entry.status === 'complete' &&
        prevClub.journal.find((prev) => prev.id === entry.id)?.status !== 'complete',
    );
    const activeAfter = nextClub.friends.find((friend) => friend.active) ?? nextClub.friends[0];
    const activeBefore = prevClub.friends.find((friend) => friend.id === activeAfter?.id);
    const xpGain =
      activeAfter && activeBefore ? Math.max(0, activeAfter.totalXp - activeBefore.totalXp) : 0;
    const growth = {
      friend: activeAfter?.id ?? prevClub.friends[0]?.id ?? CLUB.starterFriend,
      xp: xpGain,
      level: activeAfter?.level ?? 1,
      levelUp: Boolean(activeBefore && activeAfter && activeAfter.level > activeBefore.level),
      stageUp: Boolean(activeBefore && activeAfter && activeAfter.stage !== activeBefore.stage),
    };
    if (completed) {
      const authored = MISSIONS[completed.id];
      const friendName = activeAfter?.name ?? 'Your friend';
      const recruitId = authored?.reward.recruit;
      const alreadyJoinedRecruit = Boolean(
        recruitId && prevClub.friends.some((friend) => friend.id === recruitId),
      );
      const newlyJoined = nextClub.friends.find(
        (friend) => !prevClub.friends.some((prev) => prev.id === friend.id),
      );
      let text = (authored?.dialogue?.complete ?? completed.description).replaceAll(
        '{friend}',
        friendName,
      );
      if (growth?.levelUp) text += ` ${friendName} reached level ${growth.level}!`;
      let title = authored?.dialogue?.completeTitle ?? `${completed.title} complete!`;
      if (alreadyJoinedRecruit && recruitId) {
        const recruitName =
          nextClub.friends.find((friend) => friend.id === recruitId)?.name ??
          CLUB.companions[recruitId]?.name ??
          'your companion';
        title = `Bond with ${recruitName} strengthened!`;
        text = `${recruitName} pins a patch to your satchel — since ${recruitName} is already travelling with you, your bond grew even stronger!`;
        if (growth?.levelUp) text += ` ${friendName} reached level ${growth.level}!`;
      }
      return {
        type: 'reward',
        speaker: authored?.resident ?? completed.title,
        title,
        text,
        patch: completed.patch ?? undefined,
        joined: alreadyJoinedRecruit ? undefined : (newlyJoined?.id ?? recruitId),
        gift: authored?.reward.gift,
        item: authored?.reward.item,
        quest: completed.id,
        finale: completed.kind === 'finale',
        training: false,
        growth,
      };
    }
    if (nextClub.trainingSessions > prevClub.trainingSessions) {
      const friendName = activeAfter?.name ?? 'Your friend';
      let text = `${friendName} finished pawprint practice and grew stronger together with you!`;
      if (growth?.levelUp) text += ` ${friendName} reached level ${growth.level}!`;
      return {
        type: 'reward',
        speaker: friendName,
        title: CLUB.training.title,
        text,
        training: true,
        growth,
      };
    }
    return undefined;
  }

  async function command(payload: ClubPayload): Promise<void> {
    if (destroyed) return;
    if (!snapshot?.adopted && payload.type !== 'adopt') return;
    // Position saves run in the background; failures surface on the next real action.
    const background = payload.type === 'set_position';
    if (background && session.busy) return;
    if (!background && backgroundCommand) {
      await backgroundCommand;
      if (destroyed) return;
    }
    if (session.busy) return;
    const run = (async () => {
      try {
        if (session.needsRefresh) await session.refresh();
        if (session.hasPending) {
          await session.retry();
          await session.refresh();
        }
        const result = await session.choose(payload);
        applySnapshot(result);
        if (!background) handleEffect(result.effect);
      } catch (error) {
        if (error instanceof ApiFailure && error.code === 'REVISION_CONFLICT') {
          try {
            applySnapshot(await session.refresh());
            if (!background) toast('Your adventure caught up with the saved trail.');
          } catch {
            /* reported below on next action */
          }
        } else if (background) {
          /* retried with the next action */
        } else if (error instanceof ApiFailure && error.code === 'UNAUTHENTICATED') {
          toast('Your session ended. Reconnect to keep playing.', 'lock');
        } else if (!(error instanceof ApiFailure && error.code === 'CONTEXT_CHANGED')) {
          toast('That did not go through. Your trail is saved.', 'pin');
        }
      }
    })();
    if (background) {
      const tracked = run.finally(() => {
        if (backgroundCommand === tracked) backgroundCommand = null;
      });
      backgroundCommand = tracked;
    }
    await run;
  }
  function applySnapshot(next: ClubSnapshot) {
    snapshot = next;
    renderHud();
    if (next.club && !linkGoalFetched) {
      linkGoalFetched = true;
      refreshCurriculumGoal();
    }
  }
  function inspectSecret(scene: string, secretId: string) {
    applySecretAction(secretTracker.onHotspotInspect(scene, secretId, view()));
  }
  function entityInteract(id: string) {
    const v = view();
    const secretAction = secretTracker.onEntityInteract(v.area.id, id, v);
    const point = world?.getPosition();
    const position = point && point.area === v.area.id ? { x: point.x, y: point.y } : undefined;
    const shortcutId = parseShortcutEntityId(id);
    if (shortcutId) {
      const shortcut = sceneShortcuts(v.area).find((sc) => sc.id === shortcutId);
      if (!shortcut) return;
      const outcome = inspectShortcut(v, shortcut);
      if (outcome.kind === 'unlock') {
        void command(clubCommands.unlockShortcut(outcome.scene, outcome.shortcutId));
      } else if (outcome.kind === 'travel') {
        void command(
          position
            ? { type: 'travel', to: outcome.to, position }
            : { type: 'travel', to: outcome.to },
        );
      } else {
        renderMessage({ type: 'dialogue', ...outcome });
        playSound('talk');
      }
      return;
    }
    void command(
      position
        ? { type: 'interact', entity_id: id, position }
        : { type: 'interact', entity_id: id },
    ).then(() => {
      if (secretAction.kind !== 'none') applySecretAction(secretAction);
    });
  }

  let pendingLearningEffect: Extract<Effect, { type: 'learning' }> | null = null;

  function ageOptionsHtml(selected?: number): string {
    return LEARNER_AGES.map(
      (value) =>
        `<option value="${value}"${value === selected ? ' selected' : ''}>${htmlText(ageLabel(value))}</option>`,
    ).join('');
  }

  async function openAgePanel(pendingEffect?: Extract<Effect, { type: 'learning' }>) {
    pendingLearningEffect = pendingEffect ?? null;
    if (!learning.snapshot) {
      await learning.refresh().catch(() => undefined);
    }
    const currentAge = learning.snapshot?.learnerAge;
    const busyActivity = Boolean(learning.snapshot?.activeActivity);
    displayPanel(
      'age',
      'Learning starting point',
      'spark',
      `<div class="result-body">
        <h3>How old is the player?</h3>
        <p>We use this age to set a comfortable starting point in the curriculum. If tasks are too hard, Wonderwilds steps back to easier tasks; if too easy, it moves ahead.</p>
        <div class="age-field">
          <label for="club-age-select">Player’s age</label>
          <select id="club-age-select"${busyActivity ? ' disabled' : ''}>
            <option value="">Choose an age</option>
            ${ageOptionsHtml(currentAge)}
          </select>
          <p class="age-note">${busyActivity ? 'Finish your current practice activity before changing the starting age.' : 'We never store a date of birth. You can update this any time from How to play.'}</p>
          <p class="age-status" id="club-age-status" role="status"></p>
        </div>
        <div class="result-buttons">
          <button class="button primary" data-save-age${busyActivity ? ' disabled' : ''}>Save starting point ${icon('arrow')}</button>
        </div>
      </div>`,
    );
  }

  function syncPlayerButtons() {
    const label = activePlayerLabel();
    for (const btn of root.querySelectorAll<HTMLButtonElement>('.player-button')) {
      if (!btn.classList.contains('player-button-compact')) btn.textContent = label;
      btn.setAttribute('aria-label', `Switch player (${label})`);
      btn.setAttribute('title', `Switch or add player (${label})`);
    }
  }

  function updateProfiles(next: ChildProfile[]) {
    profiles = next;
    options.onProfilesChanged?.(next);
    syncPlayerButtons();
  }

  let switchingProfile = false;
  function switchToProfile(targetId: string) {
    if (switchingProfile || !options.onSwitchProfile) return;
    switchingProfile = true;
    void persistPosition(true).finally(() => {
      if (!destroyed) options.onSwitchProfile?.(targetId);
    });
  }

  function openPlayersPanel(editingProfileId?: string) {
    const busy = session.busy || learning.busy;
    const cards = profiles
      .map((profile, idx) => {
        const isCurrent = profile.id === profileId;
        const label = childDisplayLabel(profile, idx);
        const ageText =
          typeof profile.learnerAge === 'number'
            ? ageLabel(profile.learnerAge)
            : isCurrent && typeof learning.snapshot?.learnerAge === 'number'
              ? ageLabel(learning.snapshot.learnerAge)
              : 'Age not set';
        if (editingProfileId === profile.id) {
          return `<div class="player-card${isCurrent ? ' active' : ''}">
            <form class="player-rename-form" data-rename-form="${htmlText(profile.id)}">
              <label for="rename-player-input" class="sr-only">Player name</label>
              <input id="rename-player-input" type="text" maxlength="40" value="${htmlText(profile.displayName ?? '')}" placeholder="${htmlText(label)}" required />
              <div class="player-actions">
                <button type="submit" class="button small primary">Save</button>
                <button type="button" class="button small" data-cancel-rename>Cancel</button>
              </div>
              <p class="age-status" id="rename-player-status" role="status"></p>
            </form>
          </div>`;
        }
        return `<div class="player-card${isCurrent ? ' active' : ''}">
          <div class="player-meta">
            <strong>${htmlText(label)}</strong>
            <small>${htmlText(ageText)}${isCurrent ? ' · Playing now' : ''}</small>
          </div>
          <div class="player-actions">
            <button type="button" class="button small" data-edit-profile="${htmlText(profile.id)}">Rename</button>
            ${
              isCurrent
                ? '<span class="active-label">Active</span>'
                : `<button type="button" class="button small primary" data-switch-profile="${htmlText(profile.id)}"${busy ? ' disabled' : ''}>Switch</button>`
            }
          </div>
        </div>`;
      })
      .join('');
    const addForm =
      profiles.length < maxProfiles
        ? `<form class="add-player-form" id="add-player-form" novalidate>
            <h3>Add another child</h3>
            <label for="new-player-name">Name or nickname</label>
            <input id="new-player-name" type="text" maxlength="40" placeholder="e.g. Mia" required />
            <label for="new-player-age">Age</label>
            <select id="new-player-age" required>
              <option value="">Choose an age</option>
              ${ageOptionsHtml()}
            </select>
            <p class="age-note">Each child gets their own saved adventure, companions, and age-adapted curriculum.</p>
            <p class="age-status" id="add-player-status" role="status"></p>
            <button type="submit" class="button primary">Add player & switch ${icon('arrow')}</button>
          </form>`
        : `<p class="age-note">Maximum of ${maxProfiles} players per account reached.</p>`;

    displayPanel(
      'players',
      'Players',
      'paw',
      `<div class="result-body">
        <p>Switch between children on this account. Each player keeps their own saved world, companions, and learning progress.</p>
        <div class="player-list">${cards}</div>
        ${addForm}
      </div>`,
    );

    let creatingPlayer = false;
    panel
      .querySelector<HTMLFormElement>('#add-player-form')
      ?.addEventListener('submit', (event) => {
        event.preventDefault();
        if (creatingPlayer) return;
        const form = event.currentTarget as HTMLFormElement;
        const submitBtn = form.querySelector<HTMLButtonElement>('button[type="submit"]');
        const nameInput = panel.querySelector<HTMLInputElement>('#new-player-name');
        const ageSelect = panel.querySelector<HTMLSelectElement>('#new-player-age');
        const status = panel.querySelector<HTMLElement>('#add-player-status');
        const name = nameInput?.value.trim() ?? '';
        const age = Number(ageSelect?.value);
        if (!name || name.length > 40) {
          if (status) status.textContent = 'Please enter a name or nickname.';
          nameInput?.focus();
          return;
        }
        if (!validLearnerAge(age)) {
          if (status) status.textContent = 'Please choose an age between 4 and 12.';
          ageSelect?.focus();
          return;
        }
        creatingPlayer = true;
        if (submitBtn) submitBtn.disabled = true;
        if (status) status.textContent = 'Adding player…';
        void createChildProfile(options.csrf, name, age, options.fetcher)
          .then(({ profile, profiles: updated }) => {
            updateProfiles(updated);
            if (options.onSwitchProfile) {
              switchToProfile(profile.id);
            } else {
              openPlayersPanel();
            }
          })
          .catch(async () => {
            creatingPlayer = false;
            if (submitBtn) submitBtn.disabled = false;
            try {
              const latest = await fetchChildProfiles(options.fetcher);
              if (latest.profiles.length > profiles.length) {
                updateProfiles(latest.profiles);
                openPlayersPanel();
                return;
              }
            } catch {
              // Fall through to retry message.
            }
            if (status) status.textContent = 'Could not add player right now. Please try again.';
          });
      });

    let renamingPlayer = false;
    panel
      .querySelector<HTMLFormElement>('[data-rename-form]')
      ?.addEventListener('submit', (event) => {
        event.preventDefault();
        if (renamingPlayer) return;
        const form = event.currentTarget as HTMLFormElement;
        const submitBtn = form.querySelector<HTMLButtonElement>('button[type="submit"]');
        const targetId = form.dataset.renameForm!;
        const input = form.querySelector<HTMLInputElement>('#rename-player-input');
        const status = form.querySelector<HTMLElement>('#rename-player-status');
        const name = input?.value.trim() ?? '';
        if (!name || name.length > 40) {
          if (status) status.textContent = 'Enter a name between 1 and 40 characters.';
          input?.focus();
          return;
        }
        renamingPlayer = true;
        if (submitBtn) submitBtn.disabled = true;
        if (status) status.textContent = 'Saving…';
        void renameChildProfile(options.csrf, targetId, name, options.fetcher)
          .then((updated) => {
            if (updated.length > 0) updateProfiles(updated);
            openPlayersPanel();
          })
          .catch(() => {
            renamingPlayer = false;
            if (submitBtn) submitBtn.disabled = false;
            if (status) status.textContent = 'Could not rename right now. Please try again.';
          });
      });
  }

  async function saveClubAge(selectId: string, statusId: string): Promise<boolean> {
    const select = panel.querySelector<HTMLSelectElement>(`#${selectId}`);
    const status = panel.querySelector<HTMLElement>(`#${statusId}`);
    const age = Number(select?.value);
    if (!validLearnerAge(age)) {
      if (status) status.textContent = 'Please choose an age between 4 and 12.';
      select?.focus();
      return false;
    }
    if (status) status.textContent = 'Saving…';
    try {
      await learning.refresh();
      if (learning.hasPending) {
        await learning.retry();
        await learning.refresh();
      }
      await learningCommand({ type: 'set_age', age });
      updateProfiles(profiles.map((p) => (p.id === profileId ? { ...p, learnerAge: age } : p)));
      return true;
    } catch {
      if (status) status.textContent = 'Could not save right now. Please try again.';
      return false;
    }
  }

  async function learningCommand(payload: Parameters<MissionLearningSession['choose']>[0]) {
    if (learning.needsRefresh) await learning.refresh();
    return learning.choose(payload);
  }
  async function beginLearning(effect: Extract<Effect, { type: 'learning' }>) {
    try {
      await learning.refresh();
      if (learning.hasPending) {
        await learning.retry();
        await learning.refresh();
      }
      if (!learning.snapshot?.activeActivity) {
        if (typeof learning.snapshot?.learnerAge !== 'number') {
          await openAgePanel(effect);
          return;
        }
        const payload = clubStepPayload(effect, snapshot!.revision);
        if (!payload) return;
        await learningCommand(payload);
      }
      showLearning();
    } catch {
      toast('Practice could not connect. Your adventure is saved. Try again.', 'spark');
    }
  }
  function showLearning(next = learning.snapshot) {
    const activity = next?.activeActivity;
    if (!activity || !next) return closePanel(true);
    learningActivity?.destroy();
    world?.setPaused(true);
    if (!panel.open) returnFocus = document.activeElement;
    panel.dataset.screen = 'activity';
    panel.innerHTML = `<div class="panel-heading"><div class="panel-heading-icon">${icon('spark')}</div><h2 id="panel-title"></h2>
      <button class="panel-close" data-action="close" aria-label="Close panel">${icon('cross')}</button></div>
      <div class="panel-body"><div id="mission-practice"></div></div>`;
    learningActivity = mountMissionActivity(
      panel.querySelector<HTMLElement>('#mission-practice')!,
      activity,
      next,
      {
        onReplace: (updated) => showLearning(updated),
        onAttempt: (answer) =>
          learningCommand({
            type: 'answer',
            encounterId: activity.id,
            variantId: activity.variantId,
            answer,
          }),
        onSupport: (kind) => learningCommand({ type: 'support', encounterId: activity.id, kind }),
        onRetry: () => learning.retry(),
        onRefresh: () => learning.refresh(),
        hasPending: () => learning.hasPending,
        onAbandon: async () => {
          await learningCommand({ type: 'abandon', encounterId: activity.id });
        },
        onFinishTogether: () =>
          learningCommand({
            type: 'finish_together',
            encounterId: activity.id,
            variantId: activity.variantId,
          }),
        onContinue: () => {
          learningActivity?.destroy();
          learningActivity = null;
          const before = snapshot;
          void session
            .refresh()
            .then((updated) => {
              applySnapshot(updated);
              refreshCurriculumGoal();
              closePanel(true);
              const effect = updated.effect ?? inferredLearningReward(before, updated);
              if (effect) handleEffect(effect);
              else if (updated.club?.activeEncounter)
                openEncounterPanel('Learning Spark complete!');
            })
            .catch(() => {
              closePanel(true);
              toast('Your practice is saved. Refresh the adventure to continue.', 'pin');
            });
        },
      },
      panel.querySelector<HTMLHeadingElement>('#panel-title')!,
    );
    if (!panel.open) panel.showModal();
    learningActivity.focus();
  }

  function toggleExpand() {
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {});
    } else if (
      document.fullscreenEnabled &&
      document.documentElement.requestFullscreen &&
      !expanded
    ) {
      void document.documentElement
        .requestFullscreen()
        .then(updateFullscreen)
        .catch(toggleFocusMode);
    } else {
      toggleFocusMode();
    }
  }
  function toggleFocusMode() {
    expanded = !expanded;
    root.classList.toggle('focus-view', expanded);
    updateFullscreen();
  }
  function updateFullscreen() {
    const isFull = Boolean(document.fullscreenElement) || expanded;
    const button = $('.expand-button');
    const label = isFull ? 'Exit fullscreen' : 'Enter fullscreen';
    button.innerHTML = `${icon(isFull ? 'shrink' : 'expand')}<span>${isFull ? 'Exit fullscreen' : 'Fullscreen'}</span>`;
    button.setAttribute('aria-label', label);
    button.title = label;
    world?.focus();
  }

  on(document, 'fullscreenchange', updateFullscreen);
  on(panel, 'keydown', (event) => {
    if (!(event instanceof KeyboardEvent) || !(event.target instanceof Element)) return;
    const starterBtn = event.target.closest<HTMLButtonElement>('button[data-pick-starter]');
    if (!starterBtn) return;
    const step =
      event.key === 'ArrowRight' || event.key === 'ArrowDown'
        ? 1
        : event.key === 'ArrowLeft' || event.key === 'ArrowUp'
          ? -1
          : 0;
    if (step === 0) return;
    event.preventDefault();
    const currentIndex = STARTER_IDS.indexOf(selectedStarter);
    const nextStarter =
      STARTER_IDS[(Math.max(0, currentIndex) + step + STARTER_IDS.length) % STARTER_IDS.length]!;
    selectedStarter = nextStarter;
    const ageSelect = panel.querySelector<HTMLSelectElement>('#adopt-age-select');
    const savedAgeValue = ageSelect?.value ?? '';
    showAdoptPanel();
    if (savedAgeValue) {
      const nextSelect = panel.querySelector<HTMLSelectElement>('#adopt-age-select');
      if (nextSelect) nextSelect.value = savedAgeValue;
    }
    panel.querySelector<HTMLButtonElement>(`button[data-pick-starter="${nextStarter}"]`)?.focus();
  });
  on(document, 'keydown', (event) => {
    if (event instanceof KeyboardEvent && event.key === 'Escape' && headerMenuOpen) {
      event.preventDefault();
      setHeaderMenuOpen(false, true);
    }
  });
  on(document, 'click', (event) => {
    if (!(event.target instanceof Element)) return;
    if (headerMenuOpen && !event.target.closest('.masthead')) {
      setHeaderMenuOpen(false);
    }
    const button = event.target.closest('button, a[data-panel]');
    if (!(button instanceof HTMLElement) || !root.contains(button)) return;
    const data = button.dataset;
    if (headerMenuOpen && button.closest('#header-drawer')) {
      setHeaderMenuOpen(false);
    }
    if (data.panel) {
      event.preventDefault();
      openPanel(data.panel);
      return;
    }
    if (data.selectFriend) {
      closePanel(true);
      void command({ type: 'select_friend', friend_id: data.selectFriend });
      return;
    }
    if (data.equipForm) {
      const [friendId, formId] = data.equipForm.split(':');
      if (friendId && formId) {
        void command(clubCommands.equipForm(friendId, formId)).then(() => {
          if (panel.open && panel.dataset.screen === 'friends') openPanel('friends');
        });
      }
      return;
    }
    if (data.toggleTrick) {
      const [friendId, trickId] = data.toggleTrick.split(':');
      if (friendId && trickId) {
        const friend = view().friends.find((f) => f.id === friendId);
        const current = friend?.equippedTricks ?? view().equippedTricks[friendId] ?? [];
        const next = nextTrickLoadout(current, trickId);
        void command(clubCommands.equipTricks(friendId, next)).then(() => {
          if (panel.open && panel.dataset.screen === 'friends') openPanel('friends');
        });
      }
      return;
    }
    if (data.pickStarter && isStarterFriend(data.pickStarter)) {
      selectedStarter = data.pickStarter;
      const ageSelect = panel.querySelector<HTMLSelectElement>('#adopt-age-select');
      const savedAgeValue = ageSelect?.value ?? '';
      showAdoptPanel();
      if (savedAgeValue) {
        const nextSelect = panel.querySelector<HTMLSelectElement>('#adopt-age-select');
        if (nextSelect) nextSelect.value = savedAgeValue;
      }
      return;
    }
    if (data.startEncounter) {
      selectedEncounterTreat = undefined;
      void command(clubCommands.encounterAction(data.startEncounter, 'start'));
      return;
    }
    if (data.selectTreat) {
      selectedEncounterTreat = data.selectTreat;
      openEncounterPanel();
      return;
    }
    if (data.encounterAction) {
      const active = snapshot?.club?.activeEncounter;
      if (!active) return;
      const action = data.encounterAction;
      if (action === 'treat') {
        const itemId = data.treatId ?? selectedEncounterTreat;
        if (!itemId) return;
        void command(clubCommands.encounterAction(active.companionId, 'treat', { itemId }));
      } else if (action === 'ability') {
        void command(
          clubCommands.encounterAction(active.companionId, 'ability', {
            abilityFriendId: view().activeFriend.id,
          }),
        );
      } else {
        void command(clubCommands.encounterAction(active.companionId, action));
      }
      return;
    }
    if (data.selectPartner !== undefined) {
      const friendId = data.selectPartner || null;
      void command({ type: 'select_partner', friend_id: friendId }).then(() => {
        if (panel.open && panel.dataset.screen === 'friends') openPanel('friends');
      });
      return;
    }
    if (data.gift) {
      void command({ type: 'feed', item_id: data.gift });
      return;
    }
    if (data.linkWave) {
      presenceClient?.sendLinkWave(data.linkWave as LinkEmote);
      toast('Wave sent to Honeybell Meadow!', 'spark');
      return;
    }
    if (data.linkSwapStart) {
      const partnerProfileId = data.linkSwapStart;
      void runLinkAction(() => linkClient.swap({ type: 'start', partnerProfileId }));
      return;
    }
    if (data.linkSwapOffer !== undefined) {
      const select = panel.querySelector<HTMLSelectElement>('#link-swap-offer-select');
      const value = select?.value ?? '';
      const [kind, id] = value.split(':') as [PresenceSwapKind, string];
      if (kind && id) {
        void runLinkAction(
          () => linkClient.swap({ type: 'offer', kind, id }),
          () => presenceClient?.sendSwapSignal('offer', kind, id),
        );
      }
      return;
    }
    if (data.linkSwapConfirm !== undefined) {
      const expectedOffers = linkSnapshot?.swap?.offers ?? {};
      void runLinkAction(
        () => linkClient.swap({ type: 'confirm', expectedOffers }),
        (next) => {
          if (!next.swap?.completed) presenceClient?.sendSwapSignal('confirm');
        },
      );
      return;
    }
    if (data.linkSwapCancel !== undefined) {
      void runLinkAction(
        () => linkClient.swap({ type: 'cancel' }),
        () => presenceClient?.sendSwapSignal('cancel'),
      );
      return;
    }
    if (data.linkRelayCoop) {
      const partnerProfileId = data.linkRelayCoop;
      void runLinkAction(
        () => linkClient.relay({ type: 'start_coop', partnerProfileId }),
        () => presenceClient?.sendRelaySignal('invite'),
      );
      return;
    }
    if (data.linkRelaySolo !== undefined) {
      void runLinkAction(() => linkClient.relay({ type: 'start_solo' }));
      return;
    }
    if (data.linkRelayCancel !== undefined) {
      void runLinkAction(
        () => linkClient.relay({ type: 'cancel' }),
        () => presenceClient?.sendRelaySignal('cancel'),
      );
      return;
    }
    if (data.linkRelayBegin !== undefined) {
      void runLinkAction(
        () => linkClient.relay({ type: 'begin_question' }),
        () => presenceClient?.sendRelaySignal('ready'),
      );
      return;
    }
    if (data.linkRelayHint !== undefined) {
      void runLinkAction(() => linkClient.relay({ type: 'request_hint' }));
      return;
    }
    if (data.linkRelaySupported !== undefined) {
      const prevSteps = linkSnapshot?.relay?.completedSteps[profileId] ?? 0;
      void runLinkAction(
        () => linkClient.relay({ type: 'continue_supported' }),
        (next) => {
          const nextSteps = next.relay?.completedSteps[next.selfProfileId] ?? 0;
          if (!next.relay?.completed && nextSteps > prevSteps) {
            presenceClient?.sendRelaySignal('step_done');
          }
        },
      );
      return;
    }
    if (data.linkRelayChoice) {
      const choiceId = data.linkRelayChoice;
      const prevSteps = linkSnapshot?.relay?.completedSteps[profileId] ?? 0;
      void runLinkAction(
        () =>
          linkClient.relay({
            type: 'submit_answer',
            answer: { kind: 'choice', choiceId },
          }),
        (next) => {
          const nextSteps = next.relay?.completedSteps[next.selfProfileId] ?? 0;
          if (!next.relay?.completed && nextSteps > prevSteps) {
            presenceClient?.sendRelaySignal('step_done');
          }
        },
      );
      return;
    }
    if (data.linkRelaySubmit !== undefined) {
      const prevSteps = linkSnapshot?.relay?.completedSteps[profileId] ?? 0;
      if (relayQuestionControl) {
        const answer = relayQuestionControl.answer();
        if (answer) {
          void runLinkAction(
            () =>
              linkClient.relay({
                type: 'submit_answer',
                answer: answer as unknown as Record<string, unknown>,
              }),
            (next) => {
              const nextSteps = next.relay?.completedSteps[next.selfProfileId] ?? 0;
              if (!next.relay?.completed && nextSteps > prevSteps) {
                presenceClient?.sendRelaySignal('step_done');
              }
            },
          );
        }
        return;
      }
      const input = panel.querySelector<HTMLInputElement>('#link-relay-answer-input');
      const raw = input?.value.trim() ?? '';
      if (raw) {
        const submitted = { kind: 'text', value: raw };
        void runLinkAction(
          () => linkClient.relay({ type: 'submit_answer', answer: submitted }),
          (next) => {
            const nextSteps = next.relay?.completedSteps[next.selfProfileId] ?? 0;
            if (!next.relay?.completed && nextSteps > prevSteps) {
              presenceClient?.sendRelaySignal('step_done');
            }
          },
        );
      }
      return;
    }
    if (data.linkEquipForm) {
      const friendId = data.linkEquipForm;
      void command({ type: 'equip_form', friend_id: friendId, form: COOP_FORM_ID }).then(() => {
        if (panel.open && panel.dataset.screen === 'link') {
          void openLinkCablePanel();
        }
      });
      return;
    }
    if (data.track) {
      closePanel(true);
      void command({ type: 'track', mission_id: data.track });
      return;
    }
    if (data.route) {
      navigate(data.route);
      return;
    }
    if (data.switchProfile) {
      if (session.busy || learning.busy || switchingProfile) {
        toast('Finishing save before switching players…', 'paw');
        return;
      }
      switchToProfile(data.switchProfile);
      return;
    }
    if (data.editProfile) {
      openPlayersPanel(data.editProfile);
      return;
    }
    if (data.cancelRename !== undefined) {
      openPlayersPanel();
      return;
    }
    if (data.saveAge !== undefined) {
      void saveClubAge('club-age-select', 'club-age-status').then((saved) => {
        if (!saved) return;
        const nextEffect = pendingLearningEffect;
        pendingLearningEffect = null;
        if (nextEffect) {
          void beginLearning(nextEffect);
        } else {
          if (panel.dataset.screen === 'age') closePanel(true);
          if (typeof learning.snapshot?.learnerAge === 'number') {
            toast(`Starting point set for ${ageLabel(learning.snapshot.learnerAge)}.`, 'spark');
          }
        }
      });
      return;
    }
    if (data.adopt !== undefined) {
      const chosen = isStarterFriend(data.adopt) ? data.adopt : selectedStarter;
      void (async () => {
        if (panel.querySelector('#adopt-age-select')) {
          const saved = await saveClubAge('adopt-age-select', 'adopt-age-status');
          if (!saved) return;
        }
        await command(clubCommands.adopt(chosen));
        if (panel.dataset.screen === 'adopt') closePanel(true);
      })();
      return;
    }
    switch (data.action) {
      case 'toggle-menu':
        setHeaderMenuOpen(!headerMenuOpen);
        break;
      case 'sound':
        toggleSound();
        renderSound();
        break;
      case 'close':
        closePanel();
        break;
      case 'back':
        closePanel(true);
        break;
      case 'train': {
        playSound('select');
        const post = SCENES[view().area.id]?.entities.find((e) => e.kind === 'practice');
        if (post && world?.walkToEntity(post.id))
          toast('Follow the pawprints to practice.', 'spark');
        else toast('Look for a practice post to train together.', 'spark');
        break;
      }
      case 'rest-camp':
        playSound('select');
        void command({ type: 'rest_at_camp' }).then(() => {
          if (panel.open && panel.dataset.screen === 'friends') openPanel('friends');
        });
        break;
      case 'interact':
        if (nearby) {
          world?.focus();
          world?.interact();
        }
        break;
      case 'expand':
        toggleExpand();
        break;
      case 'follow': {
        const current = view().quest;
        if (current.gathering && current.targetIds.length === 0) {
          openPanel('journal');
          toast('Read your Journal clues and explore Clover Valley to piece it together!', 'book');
        } else {
          navigate(current.area || view().area.id, true);
        }
        break;
      }
      case 'dismiss-message':
        $('#dialogue').hidden = true;
        world?.focus();
        break;
      case 'retry-world':
        window.location.reload();
        break;
      case 'save-progress':
        options.onSaveProgress?.();
        break;
      case 'signout':
        if (options.onSignOut) {
          void Promise.resolve(options.onSignOut()).catch(() => {
            toast('Could not sign out right now. Please try again.', 'paw');
          });
        }
        break;
    }
  });
  on(panel, 'cancel', (event) => {
    event.preventDefault();
    closePanel();
  });
  on(panel, 'click', (event) => {
    if (event.target !== panel) return;
    const box = panel.getBoundingClientRect();
    const mouse = event as MouseEvent;
    if (
      mouse.clientX < box.left ||
      mouse.clientX > box.right ||
      mouse.clientY < box.top ||
      mouse.clientY > box.bottom
    )
      closePanel();
  });
  on(window, 'keydown', (event) => {
    if (!(event instanceof KeyboardEvent)) return;
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || event.repeat)
      return;
    if (
      ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'KeyW', 'KeyA', 'KeyS', 'KeyD'].includes(
        event.code,
      )
    )
      navigation = null;
    if (panel.open) return;
    if (event.key === 'Escape' && expanded) {
      event.preventDefault();
      toggleExpand();
    } else if (event.key.toLowerCase() === 'm') {
      event.preventDefault();
      openPanel('map');
    } else if (event.key === '?') {
      event.preventDefault();
      openPanel('help');
    }
  });
  const worldHost = $('#world');
  on(
    worldHost,
    'pointerdown',
    () => {
      navigation = null;
      $('#dialogue').hidden = true;
    },
    { capture: true },
  );

  async function persistPosition(force = false): Promise<void> {
    if (force && backgroundCommand) {
      await backgroundCommand;
    }
    if (!snapshot || !world || positionSaving || destroyed) return;
    const point = world.getPosition();
    if (point.area !== view().area.id || !lastMove) return;
    if (!force && Date.now() - positionSavedAt < POSITION_SAVE_MS) return;
    positionSaving = true;
    positionSavedAt = Date.now();
    lastMove = null;
    try {
      await command({ type: 'set_position', position: { x: point.x, y: point.y } });
    } catch {
      /* retried with the next action */
    } finally {
      positionSaving = false;
    }
  }
  on(window, 'pagehide', () => persistPosition(true));
  on(document, 'visibilitychange', () => {
    if (document.hidden) persistPosition(true);
  });

  renderSound();
  let resolveReady!: () => void;
  const ready = new Promise<void>((resolve) => {
    resolveReady = resolve;
  });

  function showAdoptPanel() {
    const hasAge = typeof learning.snapshot?.learnerAge === 'number';
    const ageBlock = hasAge
      ? `<p class="age-note">Starting curriculum around ${htmlText(ageLabel(learning.snapshot!.learnerAge!))} — adjusts automatically from answers.</p>`
      : `<div class="age-field">
          <label for="adopt-age-select">Player’s age</label>
          <select id="adopt-age-select">
            <option value="">Choose an age</option>
            ${ageOptionsHtml()}
          </select>
          <p class="age-note">Sets the starting point in the curriculum, steps back if tasks are tricky, and progresses higher when ready.</p>
          <p class="age-status" id="adopt-age-status" role="status"></p>
        </div>`;
    displayPanel(
      'adopt',
      'Wonderwilds Rescue Club',
      'paw',
      renderStarterAdoption(selectedStarter, ageBlock, hasAge),
    );
  }

  async function boot() {
    await session.refresh();
    if (session.hasPending) {
      await session.retry();
      await session.refresh();
    }
    await learning.refresh().catch(() => undefined);
    applySnapshot(session.snapshot!);
    const v = view();
    const hasAge = typeof learning.snapshot?.learnerAge === 'number';
    if (!snapshot!.adopted) {
      showAdoptPanel();
    } else if (learning.snapshot && !hasAge) {
      await openAgePanel();
    }
    const { createWorld } = await import('./world.ts');
    const position = snapshot!.club?.position ?? null;
    world = createWorld(worldHost, {
      initial: { area: snapshot!.club?.scene ?? v.area.id, position },
      companion: v.activeFriend.id,
      stage: v.activeFriend.stage,
      form: companionVisualForm(v.activeFriend),
      speedMultiplier: hasTrailSprint(v) ? 1.2 : 1,
      partner: v.partnerFriend?.id ?? null,
      partnerStage: v.partnerFriend?.stage ?? null,
      partnerForm: v.partnerFriend ? companionVisualForm(v.partnerFriend) : '',
      collected: snapshot!.club?.harvested?.[v.area.id] ?? [],
      unlockedShortcuts: v.unlockedShortcuts,
      objective: targetForQuest(v),
      onMove: (point) => {
        if (point.area === view().area.id) {
          lastMove = { x: point.x, y: point.y };
          persistPosition();
        }
      },
      onWalkTarget: (move) => {
        if (move.area === MEADOW_ROOM && presenceClient?.connected) {
          presenceClient.sendMove(move);
        }
      },
      onNear: renderNear,
      onReady: () => {
        $('#world-loading').hidden = true;
        world?.setPaused(panel.open);
        const current = view();
        lastRegion = current.area.region;
        world?.setSecretHotspots(visibleSecretHotspots(current.area.id, current));
        syncMeadowPresence(current.area.id);
        if (navigation) continueRoute();
      },
      onInteract: entityInteract,
      onSecretInspect: inspectSecret,
    });
    syncMeadowPresence(v.area.id);
    resolveReady();
  }
  const booted = boot().catch((error) => {
    console.error('Could not open Clover Valley', error);
    $('#world-loading').innerHTML =
      `The world could not load.<button class="button small" data-action="retry-world">Reload game</button>`;
    resolveReady();
  });
  void booted;

  return {
    ready,
    destroy() {
      if (destroyed) return;
      destroyed = true;
      window.clearTimeout(toastTimer);
      window.clearTimeout(presencePopupTimer);
      presenceClient?.disconnect(true);
      presenceClient = null;
      persistPosition(true);
      for (const controller of aborters) controller.abort();
      learningActivity?.destroy();
      world?.destroy();
      client.destroy();
      document.body.classList.remove('club-page');
    },
  };
}
