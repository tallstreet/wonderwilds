// Paint in map units, then cache the illustration at four samples per unit.
export const ART_SCALE = 4;

export type Paint = ReturnType<typeof painting>;

export function painting(width: number, height: number) {
  const canvas = document.createElement('canvas');
  canvas.width = Math.ceil(width * ART_SCALE);
  canvas.height = Math.ceil(height * ART_SCALE);
  const ctx = canvas.getContext('2d')!;
  ctx.scale(ART_SCALE, ART_SCALE);
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  const render = (
    path: Path2D,
    fill?: string | CanvasGradient | null,
    stroke?: string | CanvasGradient | null,
    weight = 0.8,
  ) => {
    if (fill) {
      ctx.fillStyle = fill;
      ctx.fill(path);
    }
    if (stroke) {
      ctx.strokeStyle = stroke;
      ctx.lineWidth = weight;
      ctx.stroke(path);
    }
  };
  function path(
    d: string | Path2D,
    fill?: string | CanvasGradient | null,
    stroke?: string | CanvasGradient | null,
    weight?: number,
  ) {
    render(typeof d === 'string' ? new Path2D(d) : d, fill, stroke, weight);
  }
  function ellipse(
    x: number,
    y: number,
    rx: number,
    ry: number,
    fill?: string | CanvasGradient | null,
    stroke?: string | CanvasGradient | null,
    weight = 0.8,
    rotation = 0,
  ) {
    const p = new Path2D();
    p.ellipse(x, y, Math.max(0.01, rx), Math.max(0.01, ry), rotation, 0, Math.PI * 2);
    render(p, fill, stroke, weight);
  }
  function rect(
    x: number,
    y: number,
    w: number,
    h: number,
    r: number,
    fill?: string | CanvasGradient | null,
    stroke?: string | CanvasGradient | null,
    weight = 0.8,
  ) {
    const p = new Path2D();
    p.roundRect(x, y, w, h, Math.min(r, w / 2, h / 2));
    render(p, fill, stroke, weight);
  }
  function grad(x: number, y: number, u: number, v: number, ...colors: string[]) {
    const g = ctx.createLinearGradient(x, y, u, v);
    colors.forEach((c, i) => g.addColorStop(i / (colors.length - 1), c));
    return g;
  }
  function shadow(x: number, y: number, rx: number, ry: number, opacity = 0.18) {
    ellipse(x, y, rx, ry, 'rgba(34,108,77,' + opacity + ')');
  }
  function line(d: string | Path2D, c: string | CanvasGradient, w = 1) {
    path(d, null, c, w);
  }
  function dot(x: number, y: number, r: number, c: string) {
    ellipse(x, y, r, r, c);
  }
  function local(x: number, y: number, sx: number, sy: number, draw: () => void) {
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(sx, sy);
    draw();
    ctx.restore();
  }
  return { canvas, ctx, width, height, path, line, ellipse, rect, grad, shadow, dot, local };
}

export function pawShape(g: Paint, x: number, y: number, scale: number, color: string) {
  g.local(x, y, scale, scale, () => {
    g.path(
      'M1.4 5.8C1 4.8 2.6 4.2 2.9 3.6Q3.8 2.6 4.6 3.7C5 4.3 6.5 4.8 6 5.8Q5.5 6.6 4.1 6.1Q2.2 6.7 1.4 5.8Z',
      color,
    );
    for (const [a, b, rx, ry, rot] of [
      [0.9, 3, 0.8, 1, -0.45],
      [2.5, 1.4, 0.8, 1.1, -0.2],
      [4.5, 1.2, 0.8, 1.1, 0.2],
      [6.1, 2.8, 0.75, 1, 0.5],
    ] as const)
      g.ellipse(a, b, rx, ry, color, null, 0, rot);
  });
}

export function bloom(g: Paint, x: number, y: number, size: number, k = 0) {
  const colors = [
    ['#fff9d7', '#ffcb64'],
    ['#ff9b9b', '#ffdda0'],
    ['#dabcfb', '#ffe195'],
    ['#ffcf68', '#f4a05e'],
  ];
  const [petal, center] = colors[k % colors.length]!;
  g.line(
    'M' +
      x +
      ' ' +
      (y + size * 1.9) +
      'Q' +
      (x + size * 0.1) +
      ' ' +
      (y + size) +
      ' ' +
      x +
      ' ' +
      y,
    '#6cb775',
    size * 0.33,
  );
  for (let i = 0; i < 5; i++) {
    const t = (i * Math.PI * 2) / 5;
    g.ellipse(
      x + Math.cos(t) * size * 0.57,
      y + Math.sin(t) * size * 0.49,
      size * 0.49,
      size * 0.36,
      petal,
      null,
      0,
      t,
    );
  }
  g.ellipse(x, y, size * 0.33, size * 0.29, center);
}
