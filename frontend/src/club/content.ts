import club from '../../../content/club/club.v1.json';
import bundled from '../../../content/club/bundled.v1.json';
import village from '../../../content/club/scenes/village.json';
import meadow from '../../../content/club/scenes/meadow.json';
import cove from '../../../content/club/scenes/cove.json';
import orchard from '../../../content/club/scenes/orchard.json';
import glade from '../../../content/club/scenes/glade.json';
import fernfall from '../../../content/club/scenes/fernfall.json';
import mossbridge from '../../../content/club/scenes/mossbridge.json';
import cedarwatch from '../../../content/club/scenes/cedarwatch.json';
import amberwoods from '../../../content/club/scenes/amberwoods.json';
import redrock from '../../../content/club/scenes/redrock.json';
import sundial from '../../../content/club/scenes/sundial.json';
import windmills from '../../../content/club/scenes/windmills.json';
import bellcrest from '../../../content/club/scenes/bellcrest.json';
import skycrag from '../../../content/club/scenes/skycrag.json';
import coralbay from '../../../content/club/scenes/coralbay.json';
import reedfen from '../../../content/club/scenes/reedfen.json';
import mistisle from '../../../content/club/scenes/mistisle.json';
import frostpass from '../../../content/club/scenes/frostpass.json';
import silverpeak from '../../../content/club/scenes/silverpeak.json';
import glacierbay from '../../../content/club/scenes/glacierbay.json';

export const ART_BASE = (import.meta.env?.BASE_URL ?? '/') + 'assets/club/';

export interface ClubEntity {
  id: string;
  kind: string;
  x: number;
  y: number;
  to?: string;
  item?: string;
  name?: string;
  label?: string;
  role?: string;
  sprite?: string;
  dialogue?: string;
  friend?: string;
  companion?: string;
}
export interface ClubShortcut {
  id: string;
  label: string;
  requiredFriend?: string;
  requiredType?: string;
  to?: string;
  hint?: string;
  unlockedText?: string;
  rewardItem?: string;
  rewardXp?: number;
  curio?: string;
  obstacleKind?: 'vines' | 'sandstone' | 'mist' | 'runes' | 'wind' | 'frost';
  x: number;
  y: number;
}
export interface ClubScene {
  id: string;
  name: string;
  region: string;
  theme?: string;
  seed: number;
  guide: { landmark: string; text: string; weather: string; weatherIcon: string };
  thumbnail?: string;
  spawn: [number, number];
  arrivals?: Record<string, [number, number]>;
  water?: {
    kind: 'river' | 'coast' | 'pond';
    rows?: [number, number, number][];
    center?: [number, number];
    radii?: [number, number];
  };
  bridges?: [number, number, number, number][];
  roads?: { width: number; points: [number, number][] }[];
  props?: { kind: string; x: number; y: number; variant?: number }[];
  entities: ClubEntity[];
  shortcuts?: ClubShortcut[];
}
export interface ClubCompanion {
  id: string;
  art?: string;
  name: string;
  type: string;
  home: string;
  color?: string;
  description: string;
  ability: string;
  hint: string;
}
export interface ClubItem {
  id: string;
  name: string;
  art?: string;
  icon?: string;
  area?: string;
  description: string;
  giftText?: string;
}
export interface ClubMission {
  id: string;
  kind: string;
  order: number;
  title: string;
  area: string;
  resident: string;
  item?: string;
  dialogue?: { completeTitle: string; complete: string };
  reward: { item?: string; patch?: string; patchName?: string; gift?: string; recruit?: string };
}

export const CLUB = club as unknown as {
  startScene: string;
  starterFriend: string;
  patchItem: string;
  pickupXp: number;
  giftXp: number;
  levelXp: number[];
  stages: { level: number; name: string }[];
  playerSprite?: string;
  companions: Record<string, ClubCompanion>;
  items: Record<string, ClubItem>;
  training: { title: string; xp: number };
};

export const SCENES: Record<string, ClubScene> = Object.fromEntries(
  (
    [
      village,
      meadow,
      cove,
      orchard,
      glade,
      fernfall,
      mossbridge,
      cedarwatch,
      amberwoods,
      redrock,
      sundial,
      windmills,
      bellcrest,
      skycrag,
      coralbay,
      reedfen,
      mistisle,
      frostpass,
      silverpeak,
      glacierbay,
    ] as unknown as ClubScene[]
  ).map((scene) => [scene.id, scene]),
);

export const MISSIONS: Record<string, ClubMission> = Object.fromEntries(
  (bundled.missions as unknown as ClubMission[])
    .slice()
    .sort((a, b) => a.order - b.order || a.id.localeCompare(b.id))
    .map((mission) => [mission.id, mission]),
);

/** The icon shown for a journal entry; the wire projection omits the authored item. */
export function journalIcon(missionId: string, patch?: string) {
  const mission = MISSIONS[missionId];
  return mission?.item ?? mission?.reward.item ?? patch ?? CLUB.patchItem;
}

// A map selection follows the same signed trails as walking through the world.
export function firstTrail(
  from: string,
  to: string,
  sceneBook: Record<string, ClubScene> = SCENES,
): string | null {
  if (!sceneBook[from] || !sceneBook[to] || from === to) return null;
  const visited = new Set([from]);
  const queue: { scene: string; first: string | null }[] = [{ scene: from, first: null }];
  for (let i = 0; i < queue.length; i++) {
    const current = queue[i]!;
    for (const exit of sceneBook[current.scene]!.entities) {
      if (!exit.to || visited.has(exit.to) || !sceneBook[exit.to]) continue;
      const first = current.first ?? exit.id;
      if (exit.to === to) return first;
      visited.add(exit.to);
      queue.push({ scene: exit.to, first });
    }
  }
  return null;
}
