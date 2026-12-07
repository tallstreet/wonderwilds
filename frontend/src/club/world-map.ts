import { SCENES } from './content.ts';
import { makeArea, waterDepth as measureWater, type Area } from './world-geometry.ts';

export * from './world-geometry.ts';
export const AREAS: Record<string, Area> = Object.fromEntries(
  Object.values(SCENES).map((scene) => [scene.id, makeArea(scene)]),
);

export function waterDepth(areaOrId: string | Area, x: number, y: number) {
  return measureWater(typeof areaOrId === 'string' ? AREAS[areaOrId]! : areaOrId, x, y);
}
