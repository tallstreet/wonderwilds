import { WORLD_WIDTH, WORLD_HEIGHT, canWalk, type Area } from './world-geometry.ts';

const CELL = 4;
const COLS = Math.ceil(WORLD_WIDTH / CELL);
const ROWS = Math.ceil(WORLD_HEIGHT / CELL);
const STEPS = [
  [0, -1],
  [-1, 0],
  [1, 0],
  [0, 1],
  [-1, -1],
  [1, -1],
  [-1, 1],
  [1, 1],
] as const;
const grids = new WeakMap<Area, Uint8Array>();
const centerX = (i: number) => (i % COLS) * CELL + CELL / 2;
const centerY = (i: number) => Math.floor(i / COLS) * CELL + CELL / 2;

function walkingGrid(area: Area) {
  if (grids.has(area)) return grids.get(area)!;
  const cells = new Uint8Array(COLS * ROWS);
  for (let i = 0; i < cells.length; i++) cells[i] = canWalk(area, centerX(i), centerY(i)) ? 1 : 0;
  grids.set(area, cells);
  return cells;
}

export function nearestWalkable(area: Area, x: number, y: number) {
  if (Number.isFinite(x) && Number.isFinite(y) && canWalk(area, x, y)) return { x, y };
  const grid = walkingGrid(area);
  let nearest = -1,
    min = Infinity;
  for (let i = 0; i < grid.length; i++) {
    if (!grid[i]) continue;
    const d = (centerX(i) - x) ** 2 + (centerY(i) - y) ** 2;
    if (d < min) {
      min = d;
      nearest = i;
    }
  }
  return nearest < 0
    ? { x: area.spawn[0], y: area.spawn[1] }
    : { x: centerX(nearest), y: centerY(nearest) };
}

export function clearStep(area: Area, x0: number, y0: number, x1: number, y1: number) {
  const distance = Math.hypot(x1 - x0, y1 - y0);
  const steps = Math.max(1, Math.ceil(distance / 2));
  for (let i = 1; i <= steps; i++) {
    if (!canWalk(area, x0 + ((x1 - x0) * i) / steps, y0 + ((y1 - y0) * i) / steps)) return false;
  }
  return true;
}

export function routeTo(area: Area, from: { x: number; y: number }, to: { x: number; y: number }) {
  const grid = walkingGrid(area);
  const startX = Math.max(0, Math.min(COLS - 1, Math.floor(from.x / CELL)));
  const startY = Math.max(0, Math.min(ROWS - 1, Math.floor(from.y / CELL)));
  let start = -1,
    startDistance = Infinity;
  // A foot may be between the grid and a doorway. Pick a reachable adjacent cell.
  for (let y = Math.max(0, startY - 2); y <= Math.min(ROWS - 1, startY + 2); y++)
    for (let x = Math.max(0, startX - 2); x <= Math.min(COLS - 1, startX + 2); x++) {
      const idx = y * COLS + x;
      if (!grid[idx]) continue;
      const dx = centerX(idx) - from.x,
        dy = centerY(idx) - from.y;
      if (
        dx * dx + dy * dy < startDistance &&
        clearStep(area, from.x, from.y, centerX(idx), centerY(idx))
      ) {
        startDistance = dx * dx + dy * dy;
        start = idx;
      }
    }
  if (start < 0) return [];
  const destinationX = Math.max(0, Math.min(COLS - 1, Math.floor(to.x / CELL)));
  const destinationY = Math.max(0, Math.min(ROWS - 1, Math.floor(to.y / CELL)));
  const destination = destinationY * COLS + destinationX;
  const previous = new Int16Array(grid.length);
  previous.fill(-2);
  previous[start] = -1;
  const queue = new Int16Array(grid.length);
  queue[0] = start;
  let head = 0,
    tail = 1,
    best = start,
    bestDistance = Infinity;
  while (head < tail) {
    const i = queue[head++]!,
      cx = i % COLS,
      cy = Math.floor(i / COLS);
    const d = (centerX(i) - to.x) ** 2 + (centerY(i) - to.y) ** 2;
    if (d < bestDistance) {
      bestDistance = d;
      best = i;
    }
    if (i === destination) break;
    for (const [dx, dy] of STEPS) {
      const nx = cx + dx,
        ny = cy + dy;
      if (nx < 0 || nx >= COLS || ny < 0 || ny >= ROWS) continue;
      const next = ny * COLS + nx;
      if (!grid[next] || previous[next] !== -2) continue;
      if (dx && dy && (!grid[cy * COLS + nx]! || !grid[ny * COLS + cx]!)) continue;
      if (!clearStep(area, centerX(i), centerY(i), centerX(next), centerY(next))) continue;
      previous[next] = i;
      queue[tail++] = next;
    }
  }
  const raw: { x: number; y: number }[] = [];
  for (let i = best; i !== -1; i = previous[i]!) raw.push({ x: centerX(i), y: centerY(i) });
  raw.reverse();
  const last = raw[raw.length - 1]!;
  if (clearStep(area, last.x, last.y, to.x, to.y)) raw.push(to);
  // Remove interior grid steps so a diagonal walk stays smooth around tree trunks.
  const path: { x: number; y: number }[] = [];
  let anchor = from,
    index = 0;
  while (index < raw.length) {
    let end = index;
    while (
      end + 1 < raw.length &&
      clearStep(area, anchor.x, anchor.y, raw[end + 1]!.x, raw[end + 1]!.y)
    )
      end++;
    const point = raw[end]!;
    if (Math.hypot(point.x - anchor.x, point.y - anchor.y) > 0.2) {
      path.push(point);
      anchor = point;
    }
    index = end + 1;
  }
  return path;
}
