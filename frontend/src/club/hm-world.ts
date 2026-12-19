import { CLUB, SCENES, type ClubEntity, type ClubScene, type ClubShortcut } from './content.ts';
import { htmlText, icon } from './ui-art.ts';
import type { ClubView } from './view.ts';

const SHORTCUT_PREFIX = 'shortcut:';

export const OPEN_HUB_REGIONS = new Set([
  'Emerald Pinewoods',
  'Sunstone Canyons',
  'Breezebell Highlands',
  'Tidewater Marshes',
]);

export function shortcutKey(sceneId: string, shortcutId: string): string {
  return `${sceneId}:${shortcutId}`;
}

export function shortcutEntityId(shortcutId: string): string {
  return `${SHORTCUT_PREFIX}${shortcutId}`;
}

export function parseShortcutEntityId(entityId: string): string | null {
  return entityId.startsWith(SHORTCUT_PREFIX) ? entityId.slice(SHORTCUT_PREFIX.length) : null;
}

export function sceneShortcuts(scene: Pick<ClubScene, 'shortcuts'>): ClubShortcut[] {
  return scene.shortcuts ?? [];
}

export function shortcutLabel(shortcut: ClubShortcut, unlocked: boolean): string {
  if (unlocked && shortcut.to) {
    const dest = SCENES[shortcut.to]?.name ?? shortcut.to;
    return `Take ${shortcut.label} to ${dest}`;
  }
  if (unlocked) return `${shortcut.label} (Open)`;
  return `Inspect ${shortcut.label}`;
}

export function shortcutToEntity(shortcut: ClubShortcut, unlocked: boolean): ClubEntity {
  return {
    id: shortcutEntityId(shortcut.id),
    kind: `shortcut-${shortcut.obstacleKind ?? 'vines'}`,
    x: shortcut.x,
    y: shortcut.y,
    label: shortcutLabel(shortcut, unlocked),
    name: shortcut.label,
  };
}

export function isShortcutUnlocked(
  view: Pick<ClubView, 'unlockedShortcuts'>,
  sceneId: string,
  shortcutId: string,
): boolean {
  return view.unlockedShortcuts.includes(shortcutKey(sceneId, shortcutId));
}

export function hasShortcutCompanion(
  view: Pick<ClubView, 'activeFriend' | 'partnerFriend'>,
  shortcut: ClubShortcut,
): boolean {
  const candidates = [view.activeFriend, ...(view.partnerFriend ? [view.partnerFriend] : [])];
  if (shortcut.requiredFriend) {
    return candidates.some((friend) => friend.id === shortcut.requiredFriend);
  }
  if (shortcut.requiredType) {
    return candidates.some((friend) => friend.type === shortcut.requiredType);
  }
  return candidates.length > 0;
}

export type ShortcutInspection =
  | { kind: 'unlock'; scene: string; shortcutId: string }
  | { kind: 'travel'; to: string }
  | { kind: 'dialogue'; speaker: string; title: string; text: string; portrait?: string };

export function inspectShortcut(view: ClubView, shortcut: ClubShortcut): ShortcutInspection {
  const unlocked = isShortcutUnlocked(view, view.area.id, shortcut.id);
  if (unlocked) {
    if (shortcut.to) {
      return { kind: 'travel', to: shortcut.to };
    }
    return {
      kind: 'dialogue',
      speaker: shortcut.label,
      title: `${shortcut.label} (Open)`,
      text:
        shortcut.unlockedText ??
        `Your Rescue Club already opened ${shortcut.label} and logged its hidden cache.`,
    };
  }

  if (hasShortcutCompanion(view, shortcut)) {
    return {
      kind: 'unlock',
      scene: view.area.id,
      shortcutId: shortcut.id,
    };
  }

  const required = shortcut.requiredFriend ? CLUB.companions[shortcut.requiredFriend] : undefined;
  const joinedRequired = required
    ? view.friends.some((friend) => friend.id === required.id && friend.joined)
    : false;
  const baseHint =
    shortcut.hint ??
    (required
      ? `${shortcut.label} blocks a hidden path — a companion who knows ${required.ability} could open it!`
      : `${shortcut.label} blocks a hidden path — a Rescue Club companion could open it!`);
  const text =
    joinedRequired && required
      ? `${baseHint} Switch to ${required.name} in Friends (or set them as partner) to use ${required.ability} here!`
      : baseHint;

  return {
    kind: 'dialogue',
    speaker: shortcut.label,
    title: shortcut.label,
    text,
  };
}

/**
 * Finds the first trail sign or unlocked shortcut entity to walk toward when
 * routing between areas. Prefers the shortest hop count, including unlocked HM shortcuts.
 */
export function firstTrailWithShortcuts(
  from: string,
  to: string,
  unlockedShortcuts: readonly string[],
  sceneBook: Record<string, ClubScene> = SCENES,
): string | null {
  if (!sceneBook[from] || !sceneBook[to] || from === to) return null;
  const unlocked = new Set(unlockedShortcuts);
  const visited = new Set([from]);
  const queue: { scene: string; first: string | null }[] = [{ scene: from, first: null }];
  for (let i = 0; i < queue.length; i++) {
    const current = queue[i]!;
    const scene = sceneBook[current.scene]!;
    const hops: { to: string; entityId: string }[] = [];
    for (const exit of scene.entities) {
      if (exit.to) hops.push({ to: exit.to, entityId: exit.id });
    }
    for (const shortcut of scene.shortcuts ?? []) {
      if (shortcut.to && unlocked.has(shortcutKey(scene.id, shortcut.id))) {
        hops.push({ to: shortcut.to, entityId: shortcutEntityId(shortcut.id) });
      }
    }
    for (const hop of hops) {
      if (visited.has(hop.to) || !sceneBook[hop.to]) continue;
      const first = current.first ?? hop.entityId;
      if (hop.to === to) return first;
      visited.add(hop.to);
      queue.push({ scene: hop.to, first });
    }
  }
  return null;
}

export function isMidGameHubOpen(view: Partial<Pick<ClubView, 'journal'>>): boolean {
  const completed = new Set(
    (view.journal ?? []).filter((entry) => entry.status === 'complete').map((entry) => entry.id),
  );
  return completed.has('berries') && (completed.has('chimes') || completed.has('lantern'));
}

export function regionShortcutSummary(
  scene: ClubScene,
  unlockedShortcuts: readonly string[] | undefined,
): { total: number; unlocked: number } {
  const list = scene.shortcuts ?? [];
  const unlockedSet = new Set(unlockedShortcuts ?? []);
  const unlocked = list.filter((shortcut) =>
    unlockedSet.has(shortcutKey(scene.id, shortcut.id)),
  ).length;
  return { total: list.length, unlocked };
}

export function mapHubSummary(view: ClubView): string {
  const totalAreas = Object.keys(SCENES).length;
  const totalShortcuts = Object.values(SCENES).reduce(
    (sum, scene) => sum + (scene.shortcuts?.length ?? 0),
    0,
  );
  const unlockedCount = Object.values(SCENES).reduce(
    (sum, scene) => sum + regionShortcutSummary(scene, view.unlockedShortcuts).unlocked,
    0,
  );
  const hubText = isMidGameHubOpen(view)
    ? 'Open Hub unlocked: explore all 4 outer regions in any order'
    : 'Finish Clover Valley onboarding to open all 4 outer regions in any order';
  return `${totalAreas} areas · ${hubText} · ${unlockedCount}/${totalShortcuts} ability shortcuts open`;
}

export function mapAreaBadges(area: ClubScene, view: ClubView): string {
  const chips: string[] = [];
  if (OPEN_HUB_REGIONS.has(area.region) && isMidGameHubOpen(view)) {
    chips.push(`<span class="home-chip">${icon('compass')} Open hub</span>`);
  }
  const summary = regionShortcutSummary(area, view.unlockedShortcuts);
  if (summary.total > 0) {
    chips.push(
      `<span class="home-chip">${icon('spark')} ${htmlText(`${summary.unlocked}/${summary.total} ${summary.total === 1 ? 'shortcut' : 'shortcuts'}`)}</span>`,
    );
  }
  return chips.length ? `<div class="friend-traits">${chips.join('')}</div>` : '';
}
