import club from '../../../content/club/club.v1.json';
import village from '../../../content/club/scenes/village.json';
import meadow from '../../../content/club/scenes/meadow.json';
import cove from '../../../content/club/scenes/cove.json';
import orchard from '../../../content/club/scenes/orchard.json';
import glade from '../../../content/club/scenes/glade.json';
import berries from '../../../content/club/missions/berries.json';
import chimes from '../../../content/club/missions/chimes.json';
import crest from '../../../content/club/missions/crest.json';
import lantern from '../../../content/club/missions/lantern.json';
import orchardHarvest from '../../../content/club/missions/orchard.json';
import gladeLights from '../../../content/club/missions/glade.json';
import bellkeeper from '../../../content/club/missions/bellkeeper.json';
import starChart from '../../../content/club/missions/star-chart.json';
import timeCapsule from '../../../content/club/missions/time-capsule.json';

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
  ([glade, orchard, village, meadow, cove] as unknown as ClubScene[]).map((scene) => [
    scene.id,
    scene,
  ]),
);

export const MISSIONS: Record<string, ClubMission> = Object.fromEntries(
  (
    [
      berries,
      chimes,
      bellkeeper,
      lantern,
      orchardHarvest,
      starChart,
      gladeLights,
      timeCapsule,
      crest,
    ] as unknown as ClubMission[]
  )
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
