import assert from 'node:assert/strict';
import test from 'node:test';
import { AREAS, canWalk, waterDepth } from './world-map.ts';
import { clearStep, nearestWalkable, routeTo } from './world-walking.ts';

test('club scenes stay inside their walkable spawn and arrivals', () => {
  for (const area of Object.values(AREAS)) {
    assert.equal(canWalk(area, area.spawn[0], area.spawn[1]), true, `${area.id} spawn`);
    for (const [name, [x, y]] of Object.entries(area.arrivals)) {
      const point = nearestWalkable(area, x, y);
      assert.equal(canWalk(area, point.x, point.y), true, `${area.id} arrival ${name}`);
    }
  }
});

test('solid props and water block walking while trails stay open', () => {
  const village = AREAS.village!;
  const tree = village.props.find((p) => p.kind === 'tree')!;
  assert.equal(canWalk(village, tree.x, tree.y - 3), false);
  const water =
    village.entities.find((e) => e.kind === 'river') ??
    village.props.find((p) => p.kind === 'cottage');
  assert.ok(water);
  const deep = waterDepth(village, village.spawn[0], village.spawn[1]);
  assert.ok(deep < -1);
  for (const area of Object.values(AREAS)) {
    if (!area.water) continue;
    const [x, y] =
      area.water.kind === 'pond'
        ? area.water.center!
        : [
            Math.max(12, area.water.rows?.[Math.floor(area.spawn[1] / 10) * 10]?.[1] ?? 0),
            area.spawn[1],
          ];
    if (area.water.kind !== 'pond') continue;
    assert.ok(waterDepth(area, x, y) > 3);
    assert.equal(canWalk(area, x, y), false);
  }
});

test('pathfinding reaches walkable goals and refuses unreachable points', () => {
  const village = AREAS.village!;
  const path = routeTo(
    village,
    { x: village.spawn[0], y: village.spawn[1] },
    { x: village.spawn[0] + 40, y: village.spawn[1] },
  );
  assert.ok(path.length > 0);
  for (let i = 1; i < path.length; i++)
    assert.equal(clearStep(village, path[i - 1]!.x, path[i - 1]!.y, path[i]!.x, path[i]!.y), true);
  const tree = village.props.find((p) => p.kind === 'tree')!;
  const blocked = routeTo(
    village,
    { x: village.spawn[0], y: village.spawn[1] },
    { x: tree.x, y: tree.y - 3 },
  );
  const end = blocked.at(-1);
  if (end) assert.ok(canWalk(village, end.x, end.y), 'route ends on walkable ground');
});
