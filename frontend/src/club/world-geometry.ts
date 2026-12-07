import type { ClubEntity, ClubScene } from './content.ts';

export const WORLD_WIDTH = 416;
export const WORLD_HEIGHT = 240;

export const FOOTPRINTS: Record<string, [number, number, number, number]> = {
  tree: [-5, -6, 10, 8],
  cottage: [-32, -29, 64, 29],
  market: [-29, -25, 58, 26],
  well: [-10, -11, 20, 12],
  shed: [-18, -19, 36, 20],
  fence: [-12, -3, 24, 4],
  endpost: [-2, -3, 4, 5],
  lamppost: [-2, -2, 4, 4],
  lantern: [-2, -3, 4, 5],
  mailbox: [-3, -3, 6, 5],
  watercan: [-3, -3, 6, 4],
  basket: [-4, -3, 8, 5],
  table: [-9, -6, 18, 7],
  crates: [-5, -7, 10, 9],
  barrel: [-4, -5, 8, 6],
  pot: [-3, -3, 6, 4],
  bush: [-5, -4, 10, 5],
  stone: [-4, -3, 8, 4],
  bench: [-10, -3, 20, 5],
  stump: [-4, -3, 8, 4],
  log: [-7, -3, 14, 4],
  flag: [-1, -2, 3, 4],
  hive: [-5, -6, 10, 7],
  tent: [-17, -20, 34, 20],
  lighthouse: [-12, -18, 24, 19],
  umbrella: [-2, -3, 4, 4],
  dockpost: [-2, -3, 4, 5],
  boat: [-13, -6, 26, 8],
};

const solidEntityKinds = new Set(['sign', 'east', 'west', 'practice', 'person']);

export function interactionReach(entity: ClubEntity) {
  if (entity.kind === 'person') return 27;
  return entity.item || ['berry', 'flower', 'shell'].includes(entity.kind) ? 16 : 18;
}

function interpolate(rows: [number, number, number][], y: number, column: number) {
  if (y <= rows[0]![0]) return rows[0]![column]!;
  for (let index = 1; index < rows.length; index++) {
    const previous = rows[index - 1]!,
      next = rows[index]!;
    if (y <= next[0]) {
      const fraction = (y - previous[0]) / (next[0] - previous[0]);
      return previous[column]! + (next[column]! - previous[column]!) * fraction;
    }
  }
  return rows.at(-1)![column]!;
}

// Painting, pathfinding and player movement all sample these same shorelines.
function makeWaterRows(water: ClubScene['water']) {
  if (water?.kind !== 'river' && water?.kind !== 'coast') return undefined;
  const rows = water.rows ?? [];
  return Array.from({ length: WORLD_HEIGHT }, (_, y) => {
    const ripple = Math.sin(y * 0.14) * 1.4 + Math.sin(y * 0.46) * 0.4;
    const x = Math.round(interpolate(rows, y, 1) + ripple);
    const halfWidth = water.kind === 'river' ? Math.round(interpolate(rows, y, 2)) : 0;
    return [x, halfWidth] as [number, number];
  });
}

export interface Area extends Omit<ClubScene, 'roads'> {
  arrivals: Record<string, [number, number]>;
  bridges: [number, number, number, number][];
  roads: [number, [number, number][]][];
  props: { kind: string; x: number; y: number; variant: number }[];
  solids: [number, number, number, number][];
  waterRows?: [number, number][];
}

export function makeArea(scene: ClubScene): Area {
  const props = (scene.props ?? []).map((prop) => ({ variant: 0, ...prop }));
  const entities = scene.entities ?? [];
  const solids: [number, number, number, number][] = [];
  for (const { kind, x, y } of props) {
    const footprint = FOOTPRINTS[kind];
    if (!footprint) continue;
    const [left, top, width, height] = footprint;
    solids.push([x + left - 1, y + top, width + 2, height]);
  }
  for (const entity of entities) {
    if (solidEntityKinds.has(entity.kind)) solids.push([entity.x - 3, entity.y - 4, 6, 5]);
  }

  return {
    ...scene,
    arrivals: scene.arrivals ?? {},
    bridges: scene.bridges ?? [],
    // Ground painting strokes each trail with twice this radius.
    roads: (scene.roads ?? []).map(({ width, points }) => [width / 2, points]),
    props,
    entities,
    solids,
    waterRows: makeWaterRows(scene.water),
  };
}

export function waterDepth(area: Area, x: number, y: number) {
  const water = area?.water;
  if (!water) return -Infinity;
  if (water.kind === 'pond') {
    const [cx, cy] = water.center ?? [0, 0],
      [rx, ry] = water.radii ?? [1, 1];
    const dx = (x - cx) / rx,
      dy = (y - cy) / ry;
    return (
      (1 - Math.sqrt(dx * dx + dy * dy)) * Math.min(rx, ry) * 1.2 + 1.1 * Math.sin((x + y) * 0.12)
    );
  }
  const row = Math.max(0, Math.min(WORLD_HEIGHT - 1, Math.round(y)));
  const [shore, halfWidth] = area.waterRows![row]!;
  return water.kind === 'river' ? halfWidth - Math.abs(x - shore) : x - shore;
}

export function onBridge(area: Area, x: number, y: number) {
  return area.bridges.some(
    ([left, top, w, h]) => x >= left && y >= top && x < left + w && y < top + h,
  );
}

export function canWalk(area: Area, x: number, y: number) {
  if (x < 5 || x > WORLD_WIDTH - 5 || y < 7 || y > WORLD_HEIGHT - 3) return false;
  if (waterDepth(area, x, y) >= -1 && !onBridge(area, x, y)) return false;
  return !area.solids.some(
    ([left, top, w, h]) => x >= left && x <= left + w && y >= top && y <= top + h,
  );
}

export function randomGenerator(seed: number) {
  let n = seed >>> 0;
  return () => {
    n = (Math.imul(1664525, n) + 1013904223) >>> 0;
    return n / 4294967296;
  };
}
