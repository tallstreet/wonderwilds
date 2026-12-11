import {
  AREAS,
  WORLD_WIDTH as W,
  WORLD_HEIGHT as H,
  randomGenerator,
  waterDepth,
} from './world-map.ts';
import type { Area } from './world-geometry.ts';
import { painting, bloom, type Paint } from './world-paint.ts';

type Rand = () => number;
type Terrain = {
  turf: string[];
  shade: string;
  light: string;
  blade: string;
  tip: string;
  clay: string[];
  seam: string;
  hem: string;
  stone: string;
};
const terrain: Record<string, Terrain> = {
  village: {
    turf: ['#79cb7e', '#a9df6e', '#9bd466'],
    shade: '#68b879',
    light: '#c6ec71',
    blade: '#69aa60',
    tip: '#c1e982',
    clay: ['#ffe2a3', '#fbd48f', '#f3c17c'],
    seam: '#afbb72',
    hem: '#ddb176',
    stone: '#e0b579',
  },
  meadow: {
    turf: ['#80cf99', '#ade383', '#afdb6f'],
    shade: '#7ac58a',
    light: '#dded83',
    blade: '#6cb27a',
    tip: '#c3e88d',
    clay: ['#ffdfaa', '#fad394', '#f2c383'],
    seam: '#b4c07a',
    hem: '#deb67f',
    stone: '#dfb982',
  },
  cove: {
    turf: ['#78c997', '#a3d979', '#b5df83'],
    shade: '#77b988',
    light: '#c4e987',
    blade: '#68af7b',
    tip: '#bfe38c',
    clay: ['#ffdaa9', '#ffdbb0', '#f8cba6'],
    seam: '#c3bc8c',
    hem: '#e6b78e',
    stone: '#e6ba98',
  },
  orchard: {
    turf: ['#8ed06b', '#bfe268', '#b0d95f'],
    shade: '#78b865',
    light: '#dff07c',
    blade: '#73ab58',
    tip: '#d8ef84',
    clay: ['#ffe09a', '#f9cb7d', '#efb86c'],
    seam: '#b9ba6c',
    hem: '#dfa96b',
    stone: '#e2b074',
  },
  glade: {
    turf: ['#5fb888', '#7ecb8a', '#6fc285'],
    shade: '#4c9c78',
    light: '#a4e39e',
    blade: '#4e9670',
    tip: '#9fe2a8',
    clay: ['#f0dcb0', '#e4ca9a', '#d7ba88'],
    seam: '#8fa97e',
    hem: '#c6a77c',
    stone: '#c9ad84',
  },
  pinewood: {
    turf: ['#4e9c72', '#64b37a', '#57a574'],
    shade: '#3c7f5f',
    light: '#8dd192',
    blade: '#3c7e5c',
    tip: '#8fd49c',
    clay: ['#e2caa0', '#d4b888', '#c6a777'],
    seam: '#7d9874',
    hem: '#b3956c',
    stone: '#b89f7c',
  },
  canyon: {
    turf: ['#c99761', '#d8aa72', '#cf9f68'],
    shade: '#b07c4b',
    light: '#ebd09a',
    blade: '#a87549',
    tip: '#edd29c',
    clay: ['#f2cba0', '#e8b989', '#dda674'],
    seam: '#b88f64',
    hem: '#cc9869',
    stone: '#cfa074',
  },
  highland: {
    turf: ['#7bc49d', '#98d696', '#89ce98'],
    shade: '#64ab8b',
    light: '#c7eba8',
    blade: '#5ea383',
    tip: '#c4eba8',
    clay: ['#f4e4bd', '#ebd6a8', '#dfc695'],
    seam: '#9db48b',
    hem: '#cbb286',
    stone: '#d0ba90',
  },
  marsh: {
    turf: ['#5ca89a', '#74bd9e', '#66b39c'],
    shade: '#478b83',
    light: '#9ed9ba',
    blade: '#468c80',
    tip: '#9bd8ba',
    clay: ['#ded4b2', '#cfc39e', '#c0b28d'],
    seam: '#7c9f94',
    hem: '#afa382',
    stone: '#b6aa8b',
  },
  alpine: {
    turf: ['#b9d6df', '#cde4eb', '#c2dde6'],
    shade: '#98bcc9',
    light: '#eef8fc',
    blade: '#88aebc',
    tip: '#f2fbff',
    clay: ['#d8dfe6', '#cad3dc', '#bbc6d1'],
    seam: '#9bb3bf',
    hem: '#aab8c4',
    stone: '#b8c5d1',
  },
};

const flowerBeds: Record<string, [number, number, number, number][]> = {
  village: [
    [38, 97, 0, 6],
    [121, 77, 1, 6],
    [149, 87, 0, 6],
    [196, 76, 3, 6],
    [280, 101, 1, 6],
    [290, 153, 0, 6],
    [290, 171, 1, 4],
    [272, 201, 3, 6],
    [164, 211, 0, 5],
    [132, 226, 1, 6],
    [57, 155, 0, 8],
    [37, 154, 3, 4],
    [377, 135, 0, 5],
    [376, 189, 2, 5],
    [189, 96, 1, 4],
    [66, 222, 0, 4],
  ],
  meadow: [
    [40, 109, 2, 10],
    [66, 104, 1, 9],
    [97, 100, 0, 7],
    [60, 162, 1, 8],
    [70, 184, 2, 10],
    [110, 187, 0, 8],
    [142, 145, 1, 8],
    [157, 151, 2, 9],
    [182, 147, 2, 6],
    [193, 184, 1, 7],
    [229, 146, 0, 7],
    [258, 158, 2, 9],
    [286, 172, 1, 7],
    [323, 177, 0, 9],
    [352, 143, 2, 8],
    [369, 82, 1, 6],
    [203, 85, 0, 7],
    [111, 69, 1, 5],
    [270, 220, 2, 7],
    [327, 204, 1, 9],
    [38, 172, 0, 7],
  ],
  cove: [
    [38, 113, 0, 5],
    [123, 83, 0, 5],
    [133, 107, 2, 5],
    [68, 171, 1, 5],
    [82, 188, 0, 6],
    [132, 210, 0, 5],
    [119, 57, 1, 5],
    [124, 72, 3, 4],
  ],
  orchard: [
    [48, 114, 3, 7],
    [132, 82, 0, 6],
    [186, 154, 3, 8],
    [84, 178, 1, 7],
    [164, 198, 0, 6],
    [276, 152, 3, 7],
    [354, 152, 1, 6],
    [340, 194, 0, 7],
    [256, 206, 3, 6],
  ],
  glade: [
    [66, 110, 2, 7],
    [146, 100, 1, 6],
    [144, 168, 2, 8],
    [76, 192, 1, 6],
    [252, 102, 2, 7],
    [312, 112, 1, 6],
    [298, 154, 2, 8],
    [348, 178, 1, 6],
    [244, 196, 2, 7],
  ],
  pinewood: [
    [64, 108, 1, 6],
    [148, 168, 2, 6],
    [288, 156, 1, 6],
    [354, 176, 0, 5],
  ],
  canyon: [
    [74, 110, 3, 5],
    [156, 172, 3, 5],
    [294, 162, 0, 5],
    [348, 182, 3, 5],
  ],
  highland: [
    [58, 112, 2, 8],
    [142, 164, 1, 8],
    [276, 158, 2, 8],
    [344, 174, 1, 7],
  ],
  marsh: [
    [68, 110, 2, 6],
    [152, 170, 1, 6],
    [284, 164, 2, 6],
    [350, 180, 1, 5],
  ],
  alpine: [
    [72, 112, 2, 5],
    [154, 170, 2, 5],
    [286, 164, 2, 5],
    [348, 178, 2, 4],
  ],
};

const cache = new Map<string, HTMLCanvasElement>();
const themeOf = (area: Area) => area.theme ?? area.id;
const waterKind = (area: Area) => area.water?.kind;

function addCurve(path: Path2D, points: [number, number][], move = true, closed = false) {
  if (move) path.moveTo(...points[0]!);
  else path.lineTo(...points[0]!);
  const end = points.length;
  const at = (i: number) =>
    closed ? points[(i + end) % end]! : points[Math.max(0, Math.min(end - 1, i))]!;
  for (let i = 0; i < (closed ? end : end - 1); i++) {
    const a = at(i - 1),
      b = at(i),
      c = at(i + 1),
      d = at(i + 2);
    path.bezierCurveTo(
      b[0] + (c[0] - a[0]) / 6,
      b[1] + (c[1] - a[1]) / 6,
      c[0] - (d[0] - b[0]) / 6,
      c[1] - (d[1] - b[1]) / 6,
      c[0],
      c[1],
    );
  }
  if (closed) path.closePath();
  return path;
}

function curve(points: [number, number][], closed = false) {
  return addCurve(new Path2D(), points, true, closed);
}

function toRight(points: [number, number][]) {
  const path = curve(points);
  path.lineTo(W + 14, points.at(-1)![1]);
  path.lineTo(W + 14, points[0]![1]);
  path.closePath();
  return path;
}

function distanceToTrail(area: Area, x: number, y: number) {
  let closest = Infinity;
  for (const [radius, points] of area.roads) {
    for (let i = 1; i < points.length; i++) {
      const [ax, ay] = points[i - 1]!,
        [bx, by] = points[i]!;
      const dx = bx - ax,
        dy = by - ay;
      if (!dx && !dy) continue;
      const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)));
      closest = Math.min(closest, Math.hypot(x - ax - t * dx, y - ay - t * dy) - radius);
    }
  }
  return closest;
}

function beachEdge(y: number) {
  return 138 + Math.sin(y * 0.037 - 0.8) * 12 + Math.sin(y * 0.107) * 3.3 + Math.cos(y * 0.014) * 5;
}

function sandAt(area: Area, x: number, y: number) {
  return themeOf(area) === 'cove' && x > beachEdge(y);
}

function lawns(g: Paint, area: Area, colors: Terrain, rand: Rand) {
  g.rect(-1, -1, W + 2, H + 2, 0, g.grad(0, 0, W * 0.42, H, ...colors.turf));
  g.path(
    'M-12 -8H432V31C401 20 388 30 373 34C345 46 326 21 305 38C288 49 270 45 257 42C237 35 220 50 196 43C177 36 172 35 153 43C129 54 112 42 99 44C72 49 60 68 35 63C18 59 9 76-12 75Z',
    g.grad(0, 0, 5, 95, colors.shade, colors.turf[0]!),
  );
  g.path(
    'M-14 245V177C12 166 18 186 41 185C67 184 70 203 91 200C115 196 126 210 152 206C173 203 184 216 207 214C220 214 240 227 249 245Z',
    'rgba(103,181,107,.18)',
  );
  g.path(
    'M306 244C286 228 259 219 259 201C258 185 279 190 288 179C300 165 320 176 337 167C364 150 375 159 392 144C408 131 421 132 434 130V246Z',
    'rgba(113,187,112,.18)',
  );
  const glades =
    themeOf(area) === 'meadow'
      ? [
          [41, 107, 0.93, 0.62],
          [96, 169, 1.3, 1.1],
          [211, 80, 1, 0.62],
          [212, 158, 1.6, 0.8],
          [332, 174, 1.3, 0.9],
          [357, 93, 0.72, 0.5],
          [239, 206, 1.2, 0.8],
        ]
      : [
          [36, 113, 0.93, 0.72],
          [124, 76, 1.1, 0.7],
          [90, 163, 1.3, 0.8],
          [208, 96, 1.1, 0.67],
          [261, 176, 1.2, 0.78],
          [160, 215, 1.3, 0.84],
          [389, 149, 0.85, 0.65],
        ];
  for (const [x, y, sx, sy] of glades) {
    g.local(x!, y!, sx!, sy!, () => {
      g.path(
        'M-32 2C-30-4-21-2-17-8C-12-14-2-10 1-12C11-16 16-8 21-9C29-10 35-6 32-2C40 2 33 7 23 6C17 12 7 6 1 10C-8 15-15 8-21 10C-29 11-36 7-32 2Z',
        'rgba(228,246,161,.23)',
      );
    });
  }
  // Low rounded leaf islands break up the sunlit lawns between the buildings.
  for (let n = 0; n < 29; n++) {
    const x = rand() * W,
      y = rand() * H,
      scale = 0.4 + rand() * 0.5;
    g.local(x, y, scale, scale * 0.64, () => {
      g.path(
        'M-10 1Q-10-2-6-2Q-4-5 0-3Q4-6 7-2Q12-2 12 1Q8 4 0 3Q-7 5-10 1Z',
        'rgba(106,183,108,.17)',
      );
    });
  }
  if (themeOf(area) !== 'cove') return;
  const dune: [number, number][] = [];
  for (let y = -10; y < H + 14; y += 7) dune.push([beachEdge(y), y]);
  g.path(toRight(dune), g.grad(100, 12, 260, H, '#ffe2bf', '#ffdbb5', '#f7ccaa'), '#adc68b', 2.8);
  g.line(curve(dune), '#e8c697', 1.45);
  for (const [x, y, sx] of [
    [202, 30, 0.83],
    [175, 74, 0.72],
    [246, 105, 1],
    [194, 162, 1.1],
    [180, 211, 0.78],
    [224, 179, 0.62],
  ] as const) {
    g.local(x, y, sx, 0.8, () => {
      g.path('M-16 1C-8-3-3-4 6-3Q15-3 21-5C14 0 8 1 1 0Q-7-1-16 1Z', '#f3c6a5');
      g.line('M-6 1.4Q2-.1 8 .6', '#ffe8c6', 0.86);
    });
  }
}

function stone(g: Paint, x: number, y: number, s: number, color: string, top: string) {
  g.local(x, y, s, s, () => {
    g.path('M-2.7.2Q-2.6-1.3-1-1.6Q1.3-2.1 2.8-.3Q3 .7 1.7.9L-1.7 1Q-2.8 1-2.7.2Z', color);
    g.line('M-1.9-.5Q-.7-1.4.9-1', top, 0.55);
  });
}

// At a fork the two inner banks ease into one another, like a worn footpath.
function trailCorners(area: Area) {
  const corners: { x: number; y: number; ux: number; uy: number; vx: number; vy: number }[] = [];
  for (const branch of area.roads) {
    const [radius, points] = branch;
    if (radius > 15) continue;
    for (const head of [true, false]) {
      const [x, y] = head ? points[0]! : points.at(-1)!,
        toward = head ? points[1]! : points.at(-2)!;
      const length = Math.hypot(toward[0] - x, toward[1] - y);
      if (!length) continue;
      const ux = (toward[0] - x) / length,
        uy = (toward[1] - y) / length;
      let nearest: { px: number; py: number; d: number; vx: number; vy: number; r: number } | null =
        null;
      for (const road of area.roads) {
        if (road === branch || road[0] > 15) continue;
        for (let i = 1; i < road[1].length; i++) {
          const [ax, ay] = road[1][i - 1]!,
            [bx, by] = road[1][i]!;
          const dx = bx - ax,
            dy = by - ay,
            size = Math.hypot(dx, dy);
          if (!size) continue;
          const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (size * size)));
          const px = ax + t * dx,
            py = ay + t * dy,
            d = Math.hypot(x - px, y - py);
          if (d < 4 && (!nearest || d < nearest.d))
            nearest = { px, py, d, vx: dx / size, vy: dy / size, r: road[0] };
        }
      }
      if (!nearest) continue;
      for (const side of [-1, 1]) {
        const vx = nearest.vx * side,
          vy = nearest.vy * side,
          turn = ux * vy - uy * vx;
        if (Math.abs(turn) < 0.54) continue;
        const sign = Math.sign(turn),
          ax = x - uy * radius * sign,
          ay = y + ux * radius * sign;
        const bx = nearest.px + vy * nearest.r * sign,
          by = nearest.py - vx * nearest.r * sign;
        const along = ((bx - ax) * vy - (by - ay) * vx) / turn;
        if (along > 0) corners.push({ x: ax + ux * along, y: ay + uy * along, ux, uy, vx, vy });
      }
    }
  }
  return corners;
}

function trails(g: Paint, area: Area, colors: Terrain, rand: Rand) {
  const paths = area.roads.map(([radius, points]) => ({ radius, line: curve(points) }));
  const sandy = themeOf(area) === 'cove',
    corners = trailCorners(area);
  const face = sandy
    ? g.grad(70, 50, 258, 88, '#ffdaa6', '#ffddb0', '#fbd4ac')
    : g.grad(45, 6, 140, H, ...colors.clay);
  const seam = sandy ? g.grad(95, 0, 189, 0, colors.seam, '#e2bd93', '#f1c9a8') : colors.seam;
  const hem = sandy ? g.grad(95, 0, 189, 0, colors.hem, '#e9bf94', '#f5cda6') : colors.hem;
  for (const [pad, fill] of [
    [3.3, seam],
    [1.55, hem],
    [0, face],
  ] as const) {
    for (const { radius, line } of paths) g.path(line, null, fill, radius * 2 + pad);
    for (const { x, y, ux, uy, vx, vy } of corners) {
      const path = new Path2D(),
        away = 5.1,
        inner = 1.1,
        offset = pad * 0.42;
      const cx = x + (ux + vx) * offset,
        cy = y + (uy + vy) * offset;
      path.moveTo(cx + ux * away, cy + uy * away);
      path.quadraticCurveTo(cx, cy, cx + vx * away, cy + vy * away);
      path.lineTo(cx - (ux + vx) * inner, cy - (uy + vy) * inner);
      path.closePath();
      g.path(path, fill);
    }
  }
  for (let n = 0; n < 250; n++) {
    const x = rand() * W,
      y = rand() * H;
    if (distanceToTrail(area, x, y) > -2.3 || waterDepth(area.id, x, y) > -3) continue;
    const s = 0.36 + rand() * 0.37;
    if (n % 3) {
      stone(g, x, y, s, colors.stone, '#ffebbc');
      if (n % 2) g.ellipse(x + 2.9, y + 0.4, 0.8, 0.43, colors.stone);
    } else {
      g.local(x, y, s, s, () => g.line('M-3 .1Q-1-.7 1.5-.3', '#ecc495', 0.9));
    }
  }
  if (themeOf(area) === 'village') {
    for (const [x, y, s] of [
      [88, 99, 0.91],
      [87, 103, 0.7],
      [92, 104, 0.76],
      [168, 88, 0.87],
      [172, 92, 1],
      [167, 95, 0.64],
      [176, 126, 0.8],
      [183, 128, 1.05],
      [194, 128, 0.76],
      [201, 132, 0.77],
      [181, 136, 0.85],
      [191, 138, 0.68],
      [239, 93, 0.95],
      [244, 89, 0.8],
    ] as const) {
      if (distanceToTrail(area, x, y) < 0) stone(g, x, y, s, '#dfbb88', '#ffdfab');
    }
  }
}

function grassClump(
  g: Paint,
  x: number,
  y: number,
  scale: number,
  colors: Terrain,
  mirrored: boolean,
) {
  g.local(x, y, mirrored ? -scale : scale, scale, () => {
    g.ellipse(0.2, 0.6, 3.4, 0.72, 'rgba(55,128,76,.12)');
    g.path(
      'M-3 .8Q-4.1-.9-4.1-2.2Q-2.6-1.7-1.5-.7Q-2.1-3.1-1.8-4Q.1-2.9.9-.6Q1.6-2.2 3.1-2.6Q2.9-1 2 .6Q-.3 1.25-3 .8Z',
      colors.blade,
    );
    g.line('M-1.3-2.65Q-.4-1.7.1-.8', colors.tip, 0.52);
  });
}

function vegetation(g: Paint, area: Area, colors: Terrain, rand: Rand) {
  for (let y = 6; y < H + 7; y += 15) {
    for (let x = 5; x < W + 6; x += 17) {
      if (rand() < 0.45) continue;
      const px = x + (rand() - 0.5) * 15,
        py = y + (rand() - 0.5) * 13;
      if (
        distanceToTrail(area, px, py) < 1.7 ||
        waterDepth(area.id, px, py) > -4 ||
        sandAt(area, px + 2, py)
      )
        continue;
      const scale = 0.51 + rand() * 0.44;
      grassClump(g, px, py, scale, colors, rand() > 0.5);
      if (rand() > 0.62) grassClump(g, px + 4.2, py + 0.7, scale * 0.64, colors, rand() > 0.5);
    }
  }
  for (const [cx, cy, kind, count] of flowerBeds[themeOf(area)] ?? []) {
    for (let i = 0; i < count; i++) {
      const x = cx + (rand() + rand() - 1) * 16,
        y = cy + (rand() + rand() - 1) * 8.2;
      if (distanceToTrail(area, x, y) < 1 || waterDepth(area.id, x, y) > -4 || sandAt(area, x, y))
        continue;
      const size = 0.92 + rand() * 0.91;
      if (i % 3 === 0) grassClump(g, x + 1, y + size * 1.6, 0.64, colors, true);
      g.ellipse(
        x + 0.23,
        y + 0.36 * size,
        size * 0.91,
        size * 0.69,
        ['#9dad67', '#d48d82', '#a88bc6', '#d7ad58'][kind]!,
      );
      bloom(g, x, y, size, i % 5 === 2 ? 0 : kind);
      if (i % 3 === 1)
        g.ellipse(
          x + size * 0.45,
          y + size * 1.27,
          size * 0.61,
          size * 0.23,
          colors.blade,
          null,
          0,
          -0.43,
        );
    }
  }
  if (themeOf(area) !== 'cove') return;
  for (let i = 0; i < 130; i++) {
    const x = 130 + rand() * 155,
      y = rand() * H;
    if (!sandAt(area, x, y) || waterDepth(area.id, x, y) > -7 || distanceToTrail(area, x, y) < 1)
      continue;
    if (i % 4 === 0) {
      stone(g, x, y, 0.44 + rand() * 0.35, '#d5b29e', '#fff0d7');
      stone(g, x + 2.8, y + 0.6, 0.31, '#e1b5a5', '#ffe7c9');
    } else {
      g.ellipse(x, y, 0.77, 0.36, '#e9bfa0');
      if (i % 2) g.ellipse(x + 2, y - 1.1, 0.44, 0.28, '#f3c6a6');
    }
  }
}

function banksAt(area: Area, y: number): [number, number] {
  return [
    -waterDepth(area.id, 0, y),
    waterKind(area) === 'coast' ? W + 12 : W + waterDepth(area.id, W, y),
  ];
}

function waterShape(area: Area, inset: number, wander = 0) {
  if (waterKind(area) === 'pond') {
    const [cx, cy] = area.water!.center ?? [0, 0],
      radii = area.water!.radii ?? [1, 1];
    const points: [number, number][] = [];
    for (let n = 0; n < 56; n++) {
      const angle = (n * Math.PI) / 28,
        dx = Math.cos(angle),
        dy = Math.sin(angle);
      const threshold =
        inset + wander * (0.64 * Math.sin(angle * 3 + 0.7) + 0.35 * Math.sin(angle * 5));
      let low = 0,
        high = Math.max(...radii) * 2 + 8;
      for (let j = 0; j < 10; j++) {
        const mid = (low + high) / 2;
        if (waterDepth(area.id, cx + dx * mid, cy + dy * mid) > threshold) low = mid;
        else high = mid;
      }
      points.push([cx + dx * low, cy + dy * low]);
    }
    return curve(points, true);
  }
  const left: [number, number][] = [],
    right: [number, number][] = [];
  for (let y = -10; y < H + 14; y += 5) {
    const [a, b] = banksAt(area, y);
    const l = a + inset + wander * (0.74 * Math.sin(y * 0.052 + 0.3) + 0.3 * Math.sin(y * 0.124));
    const r = b - inset + wander * (0.7 * Math.cos(y * 0.041) + 0.3 * Math.sin(y * 0.108 + 0.6));
    const midpoint = (a + b) / 2;
    left.push([waterKind(area) === 'river' ? Math.min(l, midpoint) : l, y]);
    right.push([Math.max(midpoint, r), y]);
  }
  if (waterKind(area) === 'coast') return toRight(left);
  const path = curve(left);
  addCurve(path, right.reverse(), false);
  path.closePath();
  return path;
}

function waterBands(g: Paint, area: Area) {
  const bands: [number, number, string | CanvasGradient][] =
    waterKind(area) === 'coast'
      ? [
          [-1.8, 0, '#eabca4'],
          [-0.1, 0, '#fff3d9'],
          [1.3, 0.34, '#c3f1da'],
          [5.4, 1.8, '#a1e9da'],
          [14, 4.3, '#86e1d6'],
          [36, 7.2, '#70d8d5'],
          [71, 11, g.grad(270, 0, 414, H, '#61d2d8', '#53c5d0', '#69d4d6')],
        ]
      : waterKind(area) === 'pond'
        ? [
            [-3.8, 0, '#72b17b'],
            [-2, 0.2, '#b8be80'],
            [-0.6, 0.1, '#e5e4a8'],
            [0.1, 0.14, '#b3eed8'],
            [2.3, 0.87, '#92e4d8'],
            [5.6, 1.15, '#74d7d1'],
            [11, 1.6, g.grad(300, 30, 350, 75, '#61cbd1', '#49b2c6')],
          ]
        : [
            [-3.5, 0, '#76ae75'],
            [-2.2, 0, '#acb67a'],
            [-0.95, 0, '#e4d499'],
            [0.1, 0, '#bef0d3'],
            [1.85, 0.48, '#96e5d1'],
            [5.25, 1.22, '#69d9cc'],
            [10.8, 2.6, g.grad(307, 0, 354, H, '#4fc9cc', '#41bdc8', '#53c8ce')],
          ];
  for (const [depth, wander, color] of bands) g.path(waterShape(area, depth, wander), color);
}

function wave(g: Paint, x: number, y: number, w: number, shade: string, twin = false) {
  g.local(x, y, w, w, () => {
    g.path(
      'M-4.8.1C-3.2.2-2.5-.35-1.5-.74C-.2-1.23.7-.65 1.9-.59Q3.3-.46 4.8-.95C3.8.04 2.7.38 1.4.32Q-.6-.05-1.6.31Q-3.4.95-4.8.1Z',
      shade,
    );
    if (twin) g.line('M.6 1.8Q1.9 1.2 3.9 1.4', shade, 0.42);
  });
}

function lily(g: Paint, x: number, y: number, size: number, flowering: boolean | number) {
  g.local(x, y, size, size, () => {
    g.ellipse(0.6, 0.6, 4.6, 1.9, 'rgba(50,137,137,.3)');
    g.path(
      'M.2.2 3.5 1.7C.7 3.1-4.4 2.1-4.4-.1C-4.5-2.3.4-2.9 3.5-1.5C4.4-1 4.7-.4 4.4.2Z',
      '#8bce91',
      '#62aa89',
      0.5,
    );
    g.line('M-2.8-.8Q-1.2-1.7.5-1.6', '#bde5a0', 0.45);
    if (flowering) {
      g.path(
        'M-1.6-1.1Q-4.3-2.2-3.7-3.2Q-2.1-3.1-1-2.2Q-.9-4.5.3-5.2Q1.5-4.2 1.4-2.6Q2.8-3.7 4.1-3.3Q3.9-1.7 1.7-1Q.3-.2-1.6-1.1Z',
        '#ffb8cd',
        '#db92ad',
        0.38,
      );
      g.ellipse(0.4, -1.7, 0.82, 0.48, '#ffe389');
    }
  });
}

function coveSurf(g: Paint, area: Area) {
  for (const [y0, y1, offset, bow] of [
    [-3, 17, 4, 1.6],
    [23, 48, 6.8, 2.1],
    [55, 79, 2.8, 1.3],
    [83, 117, 9.3, 2.2],
    [125, 141, 2.5, 1.1],
    [149, 175, 6.7, 2],
    [180, 210, 4.7, 2.3],
    [215, 241, 11.6, 2.1],
  ] as const) {
    const points: [number, number][] = [];
    for (let y = y0; y <= y1; y += 2.5) {
      const t = (y - y0) / (y1 - y0),
        x =
          banksAt(area, y)[0] +
          offset +
          Math.sin(t * Math.PI) * bow +
          0.7 * Math.sin(t * Math.PI * 3);
      points.push([x, y]);
    }
    g.line(curve(points), 'rgba(255,252,227,.93)', 0.95);
    const [x, y] = points.at(-1)!;
    g.ellipse(x + 0.6, y + 1.7, 0.72, 0.44, '#fff3d8');
    g.ellipse(x + 1.4, y + 3.2, 0.43, 0.33, '#edf4dd');
  }
}

function waterDetails(g: Paint, area: Area, rand: Rand) {
  const coast = waterKind(area) === 'coast';
  if (coast) coveSurf(g, area);
  const cols = coast ? 21 : 10,
    rows = coast ? 13 : 9;
  for (let y = 3; y < H; y += rows) {
    for (let x = 1; x < W; x += cols) {
      const px = x + rand() * cols,
        py = y + rand() * rows;
      const depth = waterDepth(area.id, px, py);
      if (
        depth < 5 ||
        waterDepth(area.id, px + 6, py) < 2 ||
        waterDepth(area.id, px - 6, py) < 2 ||
        rand() < 0.3
      )
        continue;
      const near = depth < 12;
      wave(
        g,
        px,
        py,
        0.52 + rand() * (coast ? 1.05 : 0.72),
        near ? 'rgba(244,255,224,.7)' : 'rgba(225,255,238,.63)',
        rand() > 0.62,
      );
    }
  }
  if (coast) {
    for (const [x, y, s] of [
      [306, 43, 0.67],
      [390, 144, 0.77],
      [353, 186, 0.67],
    ] as const) {
      if (waterDepth(area.id, x, y) < 7) continue;
      g.local(x, y, s, s, () =>
        g.path('M-5 .1Q-1.4-2.5 2.6-.5L5.2-1.8 4.9 2 2.6.8Q-1.5 2.4-5 .1Z', 'rgba(74,173,181,.56)'),
      );
    }
    for (const [y, n] of [
      [16, 3],
      [43, 2],
      [69, 4],
      [103, 3],
      [162, 2],
      [189, 3],
      [213, 3],
    ] as const) {
      const [x] = banksAt(area, y);
      for (let i = 0; i < n; i++)
        stone(g, x - 5.1 - rand() * 4, y + i * 2.4, 0.39 + rand() * 0.5, '#cfb5aa', '#fff0d1');
    }
  } else {
    const [cx, cy] = area.water?.center ?? [335, 56],
      [rx, ry] = area.water?.radii ?? [42, 20];
    const pads: [number, number, number, number][] =
      waterKind(area) === 'river'
        ? (
            [
              [45, 0.59, 0.76, 1],
              [70, 0.65, 0.55, 0],
              [154, 0.51, 0.69, 1],
              [211, 0.47, 0.83, 0],
            ] as const
          ).map(([y, f, size, b]) => {
            const [a, z] = banksAt(area, y);
            return [a + (z - a) * f, y, size, b] as [number, number, number, number];
          })
        : (
            [
              [-0.5, -0.1, 0.96, 1],
              [-0.33, 0.05, 0.59, 0],
              [0.26, 0.5, 0.84, 1],
              [0.48, 0.15, 0.68, 0],
            ] as const
          ).map(
            ([u, v, size, b]) =>
              [cx + u * rx, cy + v * ry, size, b] as [number, number, number, number],
          );
    for (const [x, y, s, b] of pads) {
      if (waterDepth(area.id, x, y) < 3) continue;
      lily(g, x, y, s, b);
      if (s > 0.7) lily(g, x + 5.1, y + 2.7, s * 0.63, false);
    }
  }
}

function crossing(g: Paint, area: Area, rand: Rand) {
  for (const [x, y, w, h] of area.bridges) {
    const dock = waterKind(area) === 'coast',
      n = dock ? 12 : 9,
      plank = w / n;
    g.rect(x + 1.6, y + 3.1, w + 1.3, h + 1.9, 2.7, 'rgba(47,112,114,.25)');
    g.rect(x - 0.7, y + 0.7, w + 1.4, h + 1.5, 2.2, '#ab7854', '#8d654d', 0.9);
    const boundary = new Path2D();
    boundary.roundRect(x - 0.1, y - 0.25, w + 0.2, h + 0.15, 1.6);
    g.ctx.save();
    g.ctx.clip(boundary);
    const boards = ['#e6b173', '#f1c185', '#eebb79', '#f6c88c'];
    for (let i = 0; i < n; i++) {
      const px = x + i * plank;
      const grainTint = g.grad(
        0,
        y,
        0,
        y + h,
        '#f9cf93',
        boards[(i + area.seed) % boards.length]!,
        '#ddaa6c',
      );
      g.rect(px - 0.1, y - 0.3, plank + 0.14, h + 0.2, 0.62, grainTint, '#b18159', 0.64);
      g.line(
        curve([
          [px + 0.7, y + 1],
          [px + plank * 0.5, y + 0.7],
          [px + plank - 0.7, y + 1],
        ]),
        '#ffdda6',
        0.68,
      );
      const grainTop = y + 3 + rand() * 4,
        grainEnd = y + h - 1 - rand() * 3;
      g.line(
        curve([
          [px + plank * 0.29, grainTop],
          [px + plank * 0.25, (grainTop + grainEnd) * 0.5],
          [px + plank * 0.42, grainEnd],
        ]),
        '#d4a574',
        0.59,
      );
      if (i % 3 === 1) {
        g.ellipse(px + plank * 0.67, y + h * 0.44, 0.62, 1.45, '#d9aa78', null, 0, 0.1);
        g.ellipse(px + plank * 0.67, y + h * 0.41, 0.24, 0.68, '#efc493');
      }
      g.ellipse(px + plank * 0.5, y + 2, 0.5, 0.38, '#ac8265');
      g.ellipse(px + plank * 0.5, y + h - 2, 0.5, 0.38, '#ac8265');
    }
    g.ctx.restore();
    g.line(
      curve([
        [x + 0.8, y + h - 0.6],
        [x + w * 0.46, y + h - 0.3],
        [x + w - 0.8, y + h - 0.6],
      ]),
      '#e8b783',
      0.88,
    );
    if (dock) g.rect(x + w - 1.5, y - 0.15, 2.1, h + 0.7, 0.8, '#d7aa7d', '#b58b6a', 0.55);
  }
}

export function ground(areaId: string): HTMLCanvasElement {
  if (cache.has(areaId)) return cache.get(areaId)!;
  const area = AREAS[areaId]!,
    colors = terrain[themeOf(area)] ?? terrain.village!,
    rand = randomGenerator(area.seed * 709);
  const g = painting(W, H);
  lawns(g, area, colors, rand);
  trails(g, area, colors, rand);
  vegetation(g, area, colors, rand);
  if (waterKind(area)) {
    waterBands(g, area);
    waterDetails(g, area, rand);
  }
  crossing(g, area, rand);
  cache.set(areaId, g.canvas);
  return g.canvas;
}
