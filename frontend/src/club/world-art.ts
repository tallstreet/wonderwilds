import { painting, pawShape, bloom, type Paint } from './world-paint.ts';
import { randomGenerator } from './world-map.ts';

type ArtAsset = Paint & { ox: number; oy: number };

const cache = new Map<string, ArtAsset>();
const done = (g: Paint, ox: number, oy: number): ArtAsset => ({ ...g, ox, oy });

function tree(v: number): ArtAsset {
  const wide = v === 4,
    blossom = v === 3;
  const w = wide ? 53 : 45,
    h = wide ? 52 : 47,
    g = painting(w, h);
  const { path: p, line: l, grad, shadow } = g;
  g.ctx.scale(w / 45, h / 47);
  shadow(24, 42, 16, 3.1, 0.23);
  p(
    'M16.3 29C18.4 33.4 18.6 37.8 16.8 40.8L13.8 43Q15 44.4 20.1 42.7Q21.8 46.1 23.5 43Q26 43.9 29.5 42.8Q25.2 39.7 25.7 32L29 26Z',
    grad(17, 32, 26, 43, '#d39959', '#b17c49', '#9c6947'),
    '#917646',
    0.7,
  );
  l('M19.7 33Q21.4 38.8 18.9 41.2', '#e3af6f', 1.1);
  l('M23.9 35Q22.7 39.2 24.6 41.4', '#9b714e', 0.65);
  const palettes = [
    ['#368c67', '#56aa63', '#78c461', '#99d86d', '#b6e979', '#d6f397'],
    ['#378c69', '#4da66a', '#6bbd67', '#8dd66f', '#ade477', '#c8f291'],
    ['#4b995b', '#6ab460', '#8bc75f', '#a5db66', '#c4e679', '#e1f398'],
    ['#bb7994', '#d989a3', '#ed9eb3', '#f5acc0', '#ffc6cf', '#ffdbd7'],
  ];
  const [outline, deep, mid, light, sun, shine] = palettes[wide ? 1 : v % 4]!;
  const crown =
    'M6.5 30.5C2 30.8 .8 26.5 3.3 23.4C.2 19.7 2.6 15 6.2 14.2Q5.5 8.7 11.5 7.5Q13 2.3 18.7 3.7Q22.8 -.2 27.1 3.8Q33.2 2.9 34.7 8.3Q40.4 8.4 40.4 14.1Q45 16.4 41.7 21.5Q45.2 25.9 40.1 29Q40.8 34.4 35.4 34.8Q33.3 39.6 28.7 37.7Q25.1 42 20.9 38.5Q16.5 41.4 13.5 37.5Q7.8 37.7 7.5 33.9Q4.8 34 6.5 30.5Z';
  p(crown, grad(15, 2, 26, 39, sun, mid, deep), outline, 0.87);
  p(
    'M3.8 23Q6 26.7 10 24.3Q13.7 29.1 18.3 26.6Q22.3 30.8 26.8 26.8Q32.2 29 34.1 23.5Q40.6 24.1 40.5 17Q43.1 19.4 40.7 22Q43.7 25.1 39.2 28.1Q39.5 32.9 34.7 33.2Q32.7 38.2 28.1 36.2Q24.9 39.6 20.8 37.1Q16.3 39.6 13.5 36.1Q8.1 35.9 8.2 32.1Q3.3 32 5.3 28.7Q2.2 27.5 3.8 23Z',
    deep,
  );
  p(
    'M5.2 15.8Q8.7 15.7 9.6 11.7Q13.8 12.4 14.9 8.7Q18.4 10.3 21.5 7.4Q26 9.1 29.2 5.2Q29.4 11.1 23.7 12Q23.5 16.6 18.3 16.9Q16.3 20.6 12.5 19.3Q10 22.5 6.4 20.5Q3.6 19.4 5.2 15.8Z',
    light,
  );
  p(
    'M13 8Q15.1 4.2 20 5.3Q22.3 2.3 26.8 5.1Q24.9 7.7 22.1 6.8Q19.8 10.1 16.6 8.8Q14.4 10.5 13 8.9Z',
    sun,
  );
  p(
    'M14.8 23.2Q18.7 24 20.3 20.8Q24.8 22.8 27.4 18.1Q31.7 19.8 34.4 15.7Q36.2 18.3 33.9 20.5Q32.2 24.3 28.1 22.9Q25.2 26.5 21.6 24.3Q17.8 27.1 14.8 23.2Z',
    mid,
  );
  l('M8.2 14.5Q8 11.4 11.9 10.5M15.5 7.4Q17.3 5.3 19.2 6.1M22.1 4.6Q24.4 3.4 26.1 4.9', shine, 1.1);
  const rand = randomGenerator(148 + v * 331);
  for (let i = 0; i < 15; i++) {
    const x = 8 + rand() * 28,
      y = 11 + rand() * 21;
    g.ellipse(x, y, 1.4, 0.5, i % 3 ? light : sun, null, 0, -0.4 + rand() * 0.75);
  }
  if (blossom)
    for (const [x, y] of [
      [8, 20],
      [16, 11],
      [24, 7],
      [33, 18],
      [22, 28],
      [13, 29],
    ] as const)
      bloom(g, x, y, 1.1, 0);
  return done(g, w * 0.49, h * 0.925);
}

const roofs: Record<string, string[]> = {
  coral: ['#b75755', '#df6961', '#f58a72', '#ffaf89', '#ffd1a2'],
  teal: ['#308b91', '#44a5aa', '#63c0bd', '#86d6cb', '#b8efda'],
  gold: ['#ba8851', '#dca35c', '#edba71', '#f7d18d', '#ffe4a8'],
};
function roof(g: Paint, x: number, y: number, w: number, h: number, pal: string[]) {
  const [edge, shade, body, lite, shine] = pal,
    { path: p, line: l, ctx } = g;
  const d =
    'M' +
    (x + 1) +
    ' ' +
    (y + h - 4) +
    'Q' +
    (x + 5) +
    ' ' +
    (y + h - 10) +
    ' ' +
    (x + 9) +
    ' ' +
    (y + 4) +
    'Q' +
    (x + 10) +
    ' ' +
    y +
    ' ' +
    (x + 14) +
    ' ' +
    y +
    'Q' +
    (x + w / 2) +
    ' ' +
    (y + 1.65) +
    ' ' +
    (x + w - 14) +
    ' ' +
    y +
    'Q' +
    (x + w - 10) +
    ' ' +
    y +
    ' ' +
    (x + w - 9) +
    ' ' +
    (y + 4) +
    'Q' +
    (x + w - 5) +
    ' ' +
    (y + h - 10) +
    ' ' +
    (x + w - 1) +
    ' ' +
    (y + h - 4) +
    'Q' +
    (x + w + 1) +
    ' ' +
    (y + h - 0.7) +
    ' ' +
    (x + w - 3) +
    ' ' +
    (y + h) +
    'Q' +
    (x + w / 2) +
    ' ' +
    (y + h + 1.4) +
    ' ' +
    (x + 3) +
    ' ' +
    (y + h) +
    'Q' +
    (x - 0.7) +
    ' ' +
    (y + h - 0.2) +
    ' ' +
    (x + 1) +
    ' ' +
    (y + h - 4) +
    'Z';
  p(d, g.grad(x, y, x + w * 0.6, y + h, lite!, body!, shade!), edge, 1.15);
  ctx.save();
  ctx.clip(new Path2D(d));
  for (let yy = y + 2, row = 0; yy < y + h + 3; yy += 5.2, row++)
    for (let xx = x - 8 + (row % 2) * 4.7; xx < x + w + 4; xx += 9.4) {
      l('M' + xx + ' ' + yy + 'q1 3.8 4.8 3.85q4.1 .05 4.6 -3.8', shade!, 1.15);
      l('M' + (xx + 1.35) + ' ' + (yy + 0.1) + 'q.6 1.8 2.4 2.2', lite!, 0.85);
    }
  ctx.restore();
  l(
    'M' +
      (x + 13) +
      ' ' +
      (y + 0.8) +
      'Q' +
      (x + w * 0.5) +
      ' ' +
      (y + 2.1) +
      ' ' +
      (x + w - 13) +
      ' ' +
      (y + 0.8),
    shine!,
    1.5,
  );
  l(
    'M' +
      (x + 2) +
      ' ' +
      (y + h - 1.4) +
      'Q' +
      (x + w / 2) +
      ' ' +
      (y + h + 0.2) +
      ' ' +
      (x + w - 2) +
      ' ' +
      (y + h - 1.4),
    lite!,
    2,
  );
}
function windowPane(g: Paint, x: number, y: number, w: number, h: number, flowers = true) {
  const { rect: r, line: l } = g;
  r(x - 1.3, y - 1.4, w + 2.6, h + 2.6, 2.3, '#d7ab76');
  r(x, y, w, h, 1.8, '#fff3ce');
  r(
    x + 1,
    y + 1,
    w - 2,
    h - 2,
    1.4,
    g.grad(x, y, x + w, y + h, '#91dcda', '#53adc0'),
    '#6ea6a1',
    0.55,
  );
  l('M' + (x + 1.4) + ' ' + (y + h * 0.65) + 'l' + w * 0.37 + ' ' + -h * 0.43, '#bcebe2', 0.9);
  l(
    'M' +
      (x + w * 0.5) +
      ' ' +
      (y + 0.3) +
      'v' +
      (h - 0.5) +
      'M' +
      (x + 0.5) +
      ' ' +
      (y + h * 0.5) +
      'h' +
      (w - 1),
    '#fff0c5',
    1.2,
  );
  r(x - 1.7, y + h, w + 3.4, 2.4, 0.9, '#bf9065');
  if (flowers) {
    r(x - 0.2, y + h + 1, w + 0.4, 2.7, 1.1, '#e19874');
    for (let a = 1; a < w; a += 3) {
      bloom(g, x + a, y + h - 0.45, 1.35, a % 2 ? 1 : 3);
    }
  }
}
function door(g: Paint, x: number, y: number, w: number, h: number, body = '#4aa9a5') {
  g.rect(x - 1.5, y - 1.5, w + 3, h + 3, w * 0.48, '#bf976b');
  g.rect(x - 0.6, y - 0.8, w + 1.2, h + 1.7, w * 0.46, '#fff0c8');
  const d =
    'M' +
    x +
    ' ' +
    (y + h) +
    'V' +
    (y + w * 0.43) +
    'Q' +
    x +
    ' ' +
    y +
    ' ' +
    (x + w * 0.5) +
    ' ' +
    y +
    'Q' +
    (x + w) +
    ' ' +
    y +
    ' ' +
    (x + w) +
    ' ' +
    (y + w * 0.45) +
    'V' +
    (y + h) +
    'Z';
  g.path(d, g.grad(x, y, x + w, y + h, body, '#49958f'), '#598f84', 0.85);
  g.rect(x + w * 0.2, y + 3, w * 0.6, h * 0.27, 2, '#99d8d2', '#6ba6a0', 0.6);
  g.line('M' + (x + w * 0.25) + ' ' + (y + 6) + 'l' + w * 0.27 + ' -2.1', '#ddf2dc', 0.8);
  g.line('M' + (x + 2) + ' ' + (y + h * 0.61) + 'h' + (w - 4), '#69b9ac', 0.8);
  g.dot(x + w - 2.5, y + h * 0.71, 1.1, '#fbd079');
}
function cottage(market = false, small = false): ArtAsset {
  const g = painting(80, 69),
    { path: p, rect: r, ellipse: e, line: l, grad } = g;
  g.shadow(42, 63, 36, 3.6, 0.19);
  r(8, 25, 64, 36, 3.4, grad(14, 30, 63, 62, '#fff1cb', '#f8dca4', '#e6bd86'), '#b8885d', 1);
  p('M9 35Q39 32 71 35V40Q41 37 9 39Z', '#e4bc88');
  r(8.7, 56, 62, 5.3, 1.2, '#e2b98c');
  l('M10 58Q35 57.5 69 58', '#f1d3a0', 1.2);
  r(10.4, 36.2, 2.2, 19.7, 1, '#d4a978');
  r(66, 36, 2.2, 20.2, 1, '#c7986f');
  const rand = randomGenerator(market ? 73 : 51);
  for (let i = 0; i < 18; i++) {
    const xx = 11 + rand() * 58,
      yy = 42 + rand() * 16;
    r(xx, yy, 1.3 + rand() * 2.8, 0.75, 0.35, 'rgba(193,147,98,.28)');
  }
  if (market) {
    windowPane(g, 16, 42, 17, 11, false);
    door(g, 49, 41, 13, 19, '#66c5af');
    r(10.5, 52.8, 27, 3.5, 1.2, '#c48859');
    r(11.5, 52.4, 25, 1.6, 0.65, '#f0bb7a');
    for (let i = 0; i < 5; i++) {
      e(14 + i * 4.3, 52, 1.8, 1.35, i % 2 ? '#fa9a67' : '#b6d775');
    }
  } else {
    windowPane(g, 15, 40.5, 12.2, 11.2);
    windowPane(g, 51.8, 40.5, 12, 11.2);
    door(g, 33.6, 40, 13.5, 21, '#68bfb1');
  }
  const a = market ? 54 : 59;
  r(a, 4, 7.5, 16, 1.1, '#d68e75', '#a66e60', 0.82);
  r(a + 0.4, 4.5, 2.1, 13, 0.7, '#ecad87');
  l('M' + a + ' 9h7.4m-5.2 3.8h5.1m-4.1-3.6v2.8', '#bf7e68', 0.7);
  r(a - 1.2, 2.6, 10, 4, 1.15, '#f5b99b', '#a77768', 0.75);
  r(a + 0.15, 3.2, 7.1, 1.25, 0.52, '#a67f74');
  roof(g, 2, 10.4, 74, 27.8, market ? roofs.teal! : roofs.coral!);
  if (!market) {
    p(
      'M24.7 31Q29.5 25.9 36.4 18.7Q38.1 16.8 40 18.7L52.8 30.8Q53.8 32.4 51.8 32.8H25.6Q23.7 33 24.7 31Z',
      '#f9cf97',
      '#ba6d55',
      1.1,
    );
    l('M24.6 31.1L37.5 18.3Q38.4 17.5 39.4 18.3L52.8 31.1', '#ee9271', 2.25);
    l('M26.8 29.6L37.4 19.2', '#ffcb90', 0.9);
    r(32.8, 26, 11.7, 10, 2.2, '#68ada0', '#a07d58', 1.1);
    pawShape(g, 35.1, 27.5, 1.02, '#fff0b8');
  } else {
    const aw =
      'M9.6 37.4H36.7L40.3 43.3Q39.9 46.8 37.8 46.2Q35.5 46.5 34.5 44.7Q32 47 29.4 45Q26.8 46.7 24 45Q21.6 47 18.6 45Q15.5 46.9 13.3 45Q10.2 46.7 7.8 44.5Q7.3 43.6 7.7 42.7Z';
    p(aw, '#fff2c9', '#79a596', 0.65);
    g.ctx.save();
    g.ctx.clip(new Path2D(aw));
    for (let i = 0; i < 3; i++) p('M' + (10 + i * 10) + ' 36.8h4.8l.8 10h-5.3Z', '#78c7ad');
    g.ctx.restore();
    l('M9.6 46v7.8m29.2-7.8v7.8', '#c09368', 0.8);
    l('M63.6 40h5v5.5', '#a97e58', 1.3);
    r(64.1, 44, 7.3, 6.8, 1.4, '#efba73', '#bc925d', 0.7);
    pawShape(g, 65.8, 45.1, 0.56, '#fff0b6');
  }
  const dx = market ? 47 : 31;
  r(dx, 60.2, 19.5, 3.35, 1.2, '#bca885');
  r(dx - 0.8, 61, 20.8, 1.45, 0.68, '#f3d9af');
  if (small) {
    const s = painting(48, 45);
    s.ctx.drawImage(g.canvas, 0, 0, 48, 42);
    return done(s, 24, 38.6);
  }
  return done(g, 40, 62);
}

function largeProp(kind: string): ArtAsset {
  const g = painting(kind === 'lighthouse' ? 44 : 56, kind === 'lighthouse' ? 76 : 44);
  const { path: p, ellipse: e, line: l, rect: r, grad } = g;
  if (kind === 'well') {
    g.shadow(28, 37, 13, 2.7);
    r(17, 29, 21, 8.5, 4.3, '#a8b6a4', '#829a89', 0.8);
    e(27.6, 30, 10.7, 4.2, '#d4d5ae', '#92a894', 0.8);
    e(27.6, 29.7, 7.3, 2.25, '#649991');
    l('M19 34q2.8 1.5 5 .9m1 2q3.5.4 5.5-.3m.4-2.2q4 .3 5.6-1.2', '#e3dec0', 0.8);
    r(20.4, 20, 2, 11, 0.65, '#b4895d');
    r(33.1, 20, 2, 11, 0.65, '#9e7a54');
    l('M22 23.2h12', '#c79963', 1.8);
    l('M28.5 23v6', '#cfac75', 0.7);
    roof(g, 13, 11, 29, 11, roofs.teal!);
    return done(g, 27.5, 36.7);
  }
  if (kind === 'lighthouse') {
    g.shadow(23, 69, 17, 3.5);
    e(22, 67, 15, 4.2, '#abbaa7', '#88a496', 0.7);
    e(22, 65.6, 14.5, 3.2, '#dfd9b7');
    const tower = 'M8 64Q11.6 47.7 13.8 25H30.2Q32.1 46.2 36 64.5Q22 69 8 64Z';
    p(tower, grad(9, 32, 34, 61, '#fff9dd', '#fff1ca', '#e8d4ab'), '#bd9e81', 1);
    g.ctx.save();
    g.ctx.clip(new Path2D(tower));
    p('M10 30Q24 33.4 32 29.5V36.6Q22 40 10 36.4Z', '#ff8a7c');
    p('M8 47Q20.8 51 35 46V55Q22 59 8 54.9Z', '#ef7d73');
    g.ctx.restore();
    door(g, 18.5, 54.5, 7.9, 11, '#6dbfb9');
    r(19.8, 38, 4.2, 6, 2, '#70bcc5', '#c0ac86', 0.85);
    l('M21.2 40.3l1.1-1.1', '#d2edde', 0.7);
    r(10.2, 22.6, 24, 3.7, 1.7, '#bb9d7a');
    r(10.1, 21.7, 24, 1.9, 0.9, '#ffe6bd');
    r(14.1, 11.8, 16, 10.4, 1.4, '#80ada2', '#6b9489', 0.75);
    r(15.6, 12.5, 13, 8.4, 1.3, grad(16, 12, 28, 21, '#fff3bc', '#ffcc70'));
    l('M21.5 12.4v8.7m-8.2-2.5h17.6', '#acb099', 0.8);
    p(
      'M9.7 12.5Q16.4 8.8 20.8 4.4Q21.9 3.6 23.3 4.7Q27 8.1 34 12.2Q34.8 14.5 31.8 14.5H12Q9.5 14.3 9.7 12.5Z',
      grad(14, 5, 29, 15, '#86d2bf', '#51a99e'),
      '#699990',
      0.85,
    );
    l('M13.5 11.8l7.5-5.4', '#c8e9c9', 0.9);
    l('M22 4.5V.7', '#bc9b71', 0.92);
    p('M22.7.8q2.5-1 5.4.7l-2.4 1.1q-1.6 1.3-3 .25Z', '#ff9c82');
    return done(g, 22, 69);
  }
  if (kind === 'tent') {
    g.shadow(28, 37, 23, 3);
    p(
      'M4 35Q11 22 18.7 8Q20.3 6.5 22.4 7L34.7 6.3Q43.7 23 51 34.8Q29 38.9 4 35Z',
      '#edbc79',
      '#bd915e',
      0.9,
    );
    p('M20.5 8.2L34 7Q26.5 16.5 18.2 34.8L6.2 34.3Z', '#ffdb93');
    for (let i = 0; i < 3; i++)
      p('M' + (8 + i * 4.4) + ' ' + (29 - i * 7.6) + 'l2.8-4.8l14.6-.5l-2.7 4.8Z', '#f29b79');
    p('M22.7 34.6Q29 20.9 34.2 15Q39.8 26.4 44.7 34.2Z', '#9c7356');
    l('M19 34.5q7.5-16.6 14.8-27.1M35 8.1q8.2 16.1 14.6 26.2', '#ffdda4', 1);
    l('M9 28l-6.3 10.2m42.6-11l6 9.9', '#ad8c60', 0.8);
    return done(g, 27.5, 36.5);
  }
  // Curved gunwales and a little turquoise seat make the cove dinghy readable from above.
  g.shadow(28, 30, 18, 3, 0.14);
  p(
    'M7.2 27.7Q17.6 21 42.5 18.7Q49.3 18 47 23.4Q42.3 30.2 19 33Q11 33.4 7.2 27.7Z',
    '#c99459',
    '#9b7758',
    1,
  );
  p('M9.8 27.7Q24.4 19.9 44.6 20.5Q40.7 26 17.8 30.1Q12.6 30.5 9.8 27.7Z', '#f5c28a');
  p('M14 27.4Q27.5 22.4 41.8 21.7Q35.2 26.1 18.1 28.6Z', '#b78a62');
  l('M20.5 24.8l4.2 4.2m7.5-7.1l4 4', '#99c9b1', 1.95);
  l('M17.5 17.8l19 17.5', '#b99569', 1);
  p('M33 30q3.6.6 5 4.8q-.2 1.2-1.6.7Z', '#d6ad78');
  return done(g, 27, 28);
}

function foliage(g: Paint, variant: number) {
  const { path: p, grad, line: l } = g;
  p(
    'M3.4 27.4Q2.1 23.9 6.1 22.3Q5.5 18 9.9 18Q11.8 13.3 16.3 15.7Q21.8 13.3 23.3 18.3Q28.1 18.4 27.4 22.8Q31 26.7 26.6 28.7Q20.8 31.7 15.5 29.6Q9.7 32 6.8 29.2Q4 30 3.4 27.4Z',
    grad(11, 16, 19, 31, variant ? '#b9e674' : '#a4e17b', '#79c56f', '#52a66b'),
    '#579d69',
    0.65,
  );
  p(
    'M5.6 24.5Q8.7 25.8 10.4 23.5Q13.2 25.8 16.6 22.4Q20 24 23.2 20.9Q22.5 25.8 18.3 25.5Q14.8 29.2 10.8 26.6Q7.1 28.1 5.6 24.5Z',
    '#74bd6a',
  );
  l('M8.2 21Q8.4 18.7 11.3 18.8M13.3 17.7q1.8-1.4 3.2-.4', '#d4ef91', 0.9);
}
function smallProp(kind: string, variant = 0): ArtAsset {
  const g = painting(32, 34),
    { path: p, line: l, rect: r, ellipse: e, grad, dot } = g;
  const shadow = (rx = 7) => g.shadow(16.7, 29.2, rx, 1.8);
  const post = (x: number, end = 30) => {
    r(x, 16, 3, end - 16, 1.1, '#b68c5b', '#a08056', 0.54);
    l('M' + (x + 0.72) + ' 17.5v' + (end - 19), '#e6bb7c', 0.65);
  };
  switch (kind) {
    case 'bush':
      shadow(12);
      foliage(g, variant);
      break;
    case 'stone':
      g.local(variant ? 4 : 0, variant ? 4 : 0, variant ? 0.76 : 1, variant ? 0.83 : 1, () => {
        shadow(9);
        p(
          'M6.8 27.8Q8.2 22.7 11.7 21.7Q15 18.2 18.2 20.4Q23.3 19.9 25.4 26.3Q26 29.2 22 29.7H10.6Q7.5 29.7 6.8 27.8Z',
          grad(11, 20, 22, 30, '#dbe3c8', '#b8cdb9', '#91b2a3'),
          '#89a798',
          0.7,
        );
        l('M11.1 24.5q1.7-3 4.2-2.8', '#eff0cd', 0.95);
      });
      break;
    case 'lamppost':
    case 'lantern':
      shadow(5.5);
      r(13, 27, 6.3, 3, 1.2, '#a69d78');
      r(14.7, 13.7, 2.7, 14.2, 1, '#b18b5e');
      l('M15.4 15.1V26', '#e5bb79', 0.65);
      p(
        'M11.8 9.4Q15.8 7.8 20 9.4L18.9 15.6Q16.3 18.1 13.2 15.8Z',
        grad(13, 9, 20, 15, '#fff0aa', '#ffd16e'),
        '#779d81',
        0.95,
      );
      l('M16 9.6v6.7', '#dcb973', 0.64);
      p(
        'M10.5 9.3Q14 7.7 15 5.2Q16 4 17.1 5.2Q18.3 7.6 21.2 9.2Q16.1 10.7 10.5 9.3Z',
        '#63ab96',
        '#619981',
        0.7,
      );
      break;
    case 'pot':
      shadow(6);
      p(
        'M10.3 22H21.4L20.2 28.2Q19.6 30.7 16 30.4Q12.7 30.7 12 28.5Z',
        grad(11, 22, 21, 30, '#f4b687', '#dc8c6e'),
        '#bf8c65',
        0.6,
      );
      r(9.5, 21.7, 12.6, 2.7, 1.2, '#f3ac83');
      for (const [x, y, k] of [
        [12, 20, 0],
        [15.7, 18.2, 1],
        [19.5, 20, 3],
      ] as const)
        bloom(g, x, y, 2, variant ? (k + variant) % 4 : k);
      break;
    case 'basket':
      shadow();
      l('M11.6 24.1Q12.1 14.5 18 18.8q2.5 1.3 2.8 5.6', '#c29561', 1.25);
      p(
        'M9.1 23Q16 21.8 22.9 23L21.6 27.6Q20 30 16.1 29.9Q11 29.9 10.3 27.8Z',
        grad(12, 22, 19, 30, '#e6b878', '#c8985a'),
        '#af8658',
        0.65,
      );
      l('M10.3 23.7q5.6 1 11.3 0m-10.1 2.8q4.7.7 9.2 0', '#f4cb88', 0.85);
      for (const [x, y] of [
        [12.7, 22.3],
        [16.3, 21.4],
        [19.2, 22.6],
      ] as const) {
        e(x, y, 1.75, 1.4, '#f99b75');
        dot(x - 0.45, y - 0.48, 0.38, '#ffe0a0');
      }
      break;
    case 'watercan':
      shadow();
      r(11.5, 22, 10, 7.5, 2.5, '#78bec4', '#69a5a7', 0.65);
      e(16.5, 22.6, 4.4, 1.5, '#9bd4cf');
      l('M20.7 22.7q5.3-3.4 4.5 2.9q-.9 2.7-3.8 1.2M11.8 27.2l-5.2-4', '#6aa6ac', 1.5);
      e(6.5, 22.6, 2.3, 1.25, '#9ed1cd', null, 0, -0.3);
      break;
    case 'barrel':
      shadow();
      p(
        'M10.8 18Q16 15.2 21.9 18Q24 24 21.7 28.9Q16.1 31.4 10.7 28.7Q9 23 10.8 18Z',
        grad(10, 20, 22, 28, '#e5b87f', '#c49362'),
        '#ab825a',
        0.7,
      );
      e(16.4, 18.2, 5.8, 2.1, '#e7bd87', '#af895e', 0.65);
      l('M10.1 21q6.7 2.2 12.7.1m-12.6 5q6.3 2.3 12.3-.1', '#8ca99a', 1.2);
      break;
    case 'crates':
      shadow(9);
      for (const [x, y] of [
        [15, 17.3],
        [7.6, 21.3],
      ] as const) {
        r(x, y, 10.8, 8.7, 1.25, '#d3a36d', '#b98b5e', 0.8);
        l('M' + (x + 0.8) + ' ' + (y + 1) + 'h9m-8 6l7.3-4.9', '#f1c78b', 1.1);
      }
      break;
    case 'table':
    case 'bench':
      shadow(12);
      r(6.5, 23, 2.7, 7.3, 0.9, '#b58b60');
      r(23, 23, 2.7, 7.3, 0.9, '#aa8057');
      r(4.8, 21.6, 23, 4.2, 1.5, grad(5, 21, 26, 25, '#f3c37f', '#d2a269'), '#b68a5a', 0.7);
      if (kind === 'bench') {
        r(6.3, 17.2, 2.3, 6.2, 0.8, '#bd9262');
        r(23.7, 17.2, 2.1, 6.2, 0.8, '#ae8159');
        r(4.4, 15.9, 23.8, 4.6, 1.4, '#e3af70', '#bc905e', 0.66);
        l('M6.3 17.2h19', '#f8ce8e', 0.75);
      } else
        for (const [x, y, c] of [
          [10.6, 20.4, '#9ed576'],
          [16, 19.7, '#f19b70'],
          [20.8, 20.3, '#ffb477'],
        ] as const) {
          e(x, y, 2.5, 2.2, c);
          l('M' + x + ' ' + (y - 1.8) + 'q.4-1.4 1.7-1.5', '#78ab74', 0.8);
        }
      break;
    case 'mailbox':
      shadow(5);
      post(14.8);
      p('M8.4 20.6v-4.4q.3-3.2 4-3.2h6.7q3.2.2 4.1 3.4v4.2Z', '#7bc0b9', '#669e94', 0.8);
      l('M10.3 16.9h6.8', '#559d95', 0.75);
      l('M18.1 18.4v-7.1', '#c77b65', 0.9);
      r(18, 11.4, 5, 2.7, 0.8, '#ff9782');
      break;
    case 'stump':
    case 'log':
      shadow(kind === 'log' ? 10 : 8);
      if (kind === 'stump') {
        p(
          'M9.1 21.1h13.5L23 27l2 2.5q-3.4 1.2-6.1-.2q-4 1.8-7 .2q-3.1 1.3-4.3-.2l2-2.4Z',
          '#c99966',
          '#ae845e',
          0.7,
        );
        e(15.9, 21.1, 7, 3.2, '#f0cb91', '#af885f', 0.7);
        e(16, 21.1, 4.1, 1.6, null, '#d4aa74', 0.63);
      } else {
        r(7.6, 21.7, 19, 7.2, 3.4, '#d3a06b', '#b3875e', 0.8);
        e(8.5, 25.4, 3.3, 3.7, '#ecc48a', '#b58c62', 0.7);
        l('M13.6 23.1q4.9-1.2 9.3.2', '#efbd81', 0.73);
      }
      break;
    case 'reeds':
      for (const [x, y, h] of [
        [10, 29, 7],
        [13.2, 30, 10.3],
        [16.8, 29.4, 12.4],
        [20, 29.2, 8.4],
        [22.6, 29.5, 6.4],
      ] as const) {
        p(
          'M' +
            x +
            ' ' +
            y +
            'q-3.2-' +
            h * 0.45 +
            '-2.9-' +
            h +
            'q2.9 ' +
            h * 0.43 +
            ' 3.5 ' +
            h +
            'Z',
          '#83b878',
        );
        l('M' + x + ' ' + y + 'q1.6-' + h * 0.5 + ' .9-' + h, '#91b96e', 0.65);
        if (h > 10) e(x + 1, y - h, 1, 2.5, '#ccaa78');
      }
      break;
    case 'flag':
      shadow(4.6);
      l('M15 29.6V7.6', '#bd9562', 1.55);
      dot(15, 7.5, 1.15, '#f1c583');
      p(
        'M15.7 9.2Q19.4 7.8 22.6 10.2Q25.4 12.3 28.4 11.1L25.8 15.1L28.1 17Q24.6 19 21.2 16.6Q18.7 14.8 15.7 16Z',
        ['#ff9a86', '#f5bd6e', '#80d5c9'][variant % 3],
      );
      break;
    case 'practice':
      shadow(11);
      r(4.6, 27.7, 23, 3, 1.5, '#8dcbb8', '#598f83', 0.7);
      l('M9 27.5l3-7.4m10.9 7.4l-3.4-7.5', '#aa7951', 1.8);
      e(16, 18, 7.7, 8.45, null, '#b56a63', 3.35);
      e(16, 17.65, 7.65, 8.15, null, '#f5907b', 2.45);
      l('M9.2 15.9q1.2-3.8 4.6-4.9', '#ffd0a0', 1.25);
      l('M17.7 9.8l-.2 2.4', '#e4b265', 0.9);
      p('M14.2 11.9q3.3.9 6.7 0l-.6 4.6-2.9 2.1-2.7-2.3Z', '#65af9e', '#57978c', 0.55);
      pawShape(g, 15.5, 12.55, 0.55, '#fff0af');
      break;
    case 'sign':
    case 'east':
    case 'west':
      shadow(7);
      post(14.5);
      if (kind === 'east' || kind === 'west') {
        g.local(kind === 'west' ? 32 : 0, 0, kind === 'west' ? -1 : 1, 1, () => {
          p(
            'M5.4 16.8Q5.3 16 6.7 16H20V14.4Q20.3 13.5 21.3 14.3L27.2 19.3Q28.3 20.3 27 21.3L21.2 25.8Q20.2 26.6 20 25.4V23.6H6.6Q5.2 23.7 5.2 22.4Z',
            '#eec185',
            '#be925e',
            0.85,
          );
          l('M8.1 17.8h11m-9.5 2.4h11.1m-2-1.7l2.3 1.7-2.3 1.6', '#b68a59', 0.65);
        });
      } else {
        r(6.5, 15.2, 19.5, 10.3, 1.9, '#e9bb7e', '#b78c59', 0.85);
        r(7.4, 15.8, 17.7, 1.25, 0.65, '#ffdb9d');
        l('M9.7 19.2h9.8m-9.8 2.3h12.7', '#a77b52', 0.85);
      }
      break;
    case 'hive':
      shadow(9);
      r(9.5, 24.8, 2.7, 5.2, 0.95, '#af8052');
      r(21, 24.8, 2.6, 5.2, 0.95, '#a67a4c');
      r(7, 25.3, 19.2, 2.7, 1.1, '#bb935a', '#a17a4e', 0.6);
      for (const [x, y, w, h] of [
        [8.7, 20.3, 15.8, 5.6],
        [9, 17.3, 15.2, 5.2],
        [10, 14.6, 13.1, 4.7],
        [11.8, 12.7, 9.6, 3.7],
        [14.4, 11.2, 4.7, 2.9],
      ] as const) {
        r(
          x,
          y,
          w,
          h,
          h * 0.43,
          grad(x, y, x + w * 0.2, y + h, '#ffe297', '#f7c66c', '#e5ae57'),
          '#c19859',
          0.54,
        );
        l(
          'M' + (x + 1.7) + ' ' + (y + 1.3) + 'q' + w * 0.23 + '-.65 ' + w * 0.43 + '-.4',
          '#fff0b4',
          0.58,
        );
      }
      p('M13.9 25.1v-1.6q.2-2.1 2.3-2.2q2.25 0 2.4 2.1v1.7Z', '#9e744a');
      e(24.6, 14.8, 1.1, 0.7, '#efb85e');
      e(24.2, 13.9, 0.8, 0.55, '#e4f5dd');
      l('M24.7 14.4v.75', '#9d7f52', 0.38);
      break;
    case 'dockpost':
      shadow(4);
      r(13.4, 15.7, 5.5, 14.3, 1.5, '#c59768', '#ae845c', 0.7);
      e(16.2, 15.8, 2.95, 1.65, '#e8c594', '#b68f66', 0.6);
      l('M13.8 21q2.3 1.2 4.6 0', '#f2d49c', 1);
      break;
    case 'umbrella':
      shadow(9);
      l('M16.1 29.5V14.8', '#c5a374', 1.6);
      p(
        'M1.3 16.6Q4.5 11 10.9 8Q15.7 3.4 20.1 6.9Q27.7 10.3 31 15.9Q28 19 24.3 17.4Q20.5 19.5 16.3 17.6Q12 19.3 8.7 17.3Q4.9 19 1.3 16.6Z',
        '#ff9f8b',
        '#d58f7e',
        0.75,
      );
      p(
        'M9 17Q10.6 10.9 16.9 6.5Q14.7 12.4 16.2 17.6Q12 19 9 17ZM22.4 17.9Q22.4 12.7 17.1 6.5Q24.3 9.8 27.2 17.9Q24.8 18.8 22.4 17.9Z',
        '#fff2c9',
      );
      break;
    case 'beachmat':
      p('M4.8 21.8H22L28 28.9H10.7Z', '#ffe4b1', '#dab589', 0.55);
      l('M9 23.8h14m-12.3 2.5h14.1', '#87cab9', 1.1);
      break;
    case 'buoy':
      e(16, 28, 6.1, 1.5, 'rgba(197,252,234,.6)');
      p('M13.7 27.8l1-6.5q1.7-1.7 3.3 0l1.1 6.6Z', '#f39483', '#d38372', 0.55);
      r(14.3, 23.6, 4.3, 1.8, 0.6, '#fff0c6');
      break;
    case 'shortcut-vines':
      shadow(12);
      if (variant) {
        // Opened braided vine bridge + sunberry cache glow
        r(3, 21, 6, 8, 1.5, '#b87e49', '#694326', 0.7);
        r(23, 21, 6, 8, 1.5, '#b87e49', '#694326', 0.7);
        e(16, 15.5, 6.2, 4.6, 'rgba(255,233,153,.55)');
        p('M11 19Q12 12 18 12Q22 14 21 19Z', '#4ca158', '#245238', 0.75);
        e(14.5, 16.5, 2.2, 2.2, '#e85b5b', '#7f2b36', 0.55);
        e(17.8, 16.3, 2.2, 2.2, '#e85b5b', '#7f2b36', 0.55);
        p('M4 22Q16 17 28 22V26.5Q16 22 4 26.5Z', '#78c960', '#235237', 0.85);
        l('M5 19Q16 13.5 27 19', '#6cb354', 1.25);
        l('M9 21.8v3.2m4.5-4.3v3.5m5-3.5v3.5m4.5-2.4v3.2', '#2d663f', 0.7);
      } else {
        // Thick overgrown vine mound blocking alcove
        p('M4 27C2 23 3 16 7 15Q9 9 16 9Q23 9 25 15C29 16 30 23 28 27Z', '#3e8c54', '#234f38', 0.9);
        p('M6 22Q8 14 16 14Q24 14 26 22Q16 25 6 22Z', '#5cb55c');
        p('M11 27Q11 20 16 20Q21 20 21 27Z', '#1f4a33');
        l('M6 26Q14 17 24 13M26 26Q18 17 8 14M6 20Q16 24 26 20', '#82cc60', 1.7);
        e(10, 14, 2.6, 1.8, '#a6e66d', '#245238', 0.55, -0.4);
        e(22, 13, 2.6, 1.8, '#a6e66d', '#245238', 0.55, 0.35);
        e(16, 18, 2.4, 1.6, '#90d862', '#245238', 0.5, 0.2);
        e(13.5, 22, 1.6, 1.6, '#ef5f5f', '#7d2c36', 0.45);
        e(19.5, 16.5, 1.5, 1.5, '#ef5f5f', '#7d2c36', 0.45);
      }
      break;
    case 'shortcut-sandstone':
      shadow(12);
      if (variant) {
        // Opened sandstone alcove with amberfig glow
        p(
          'M4 28C3 20 5 11 10 9Q16 5 22 9C27 11 29 20 28 28H22V19q-2-4-6-4q-4 0-6 4v9Z',
          '#de8f52',
          '#6e3e21',
          0.9,
        );
        p('M10 28V19q2-4 6-4q4 0 6 4v9Z', '#3b2114', '#522c18', 0.65);
        e(16, 23, 5.2, 4.4, 'rgba(255,220,120,.45)');
        e(16, 23.5, 2.7, 2.9, '#ea9a3f', '#733919', 0.5);
        e(5.5, 26.5, 2.4, 1.5, '#f0b77c', '#6e3e21', 0.55);
        e(26.5, 26.5, 2.5, 1.6, '#d98a4e', '#6e3e21', 0.55);
      } else {
        // Cracked sandstone wall with hollow echo fissure
        p('M4 28C3 20 5 11 10 9Q16 5 22 9C27 11 29 20 28 28Z', '#de8f52', '#6e3e21', 0.95);
        l('M6 15q10-1.5 20 0M5 21.5q11-1.5 22 0', '#9e582e', 0.75);
        p(
          'M15.5 9l-1.5 4.5 2.5 3-2.5 4.5 1.8 3.5-1 3.5h2l.8-4-1.8-3 2.5-4.5-2.5-3 1-4.5Z',
          '#4d2915',
        );
        l('M13.5 14l-3 2m9 1.5l3 2', '#5c341d', 0.85);
      }
      break;
    case 'shortcut-mist':
      shadow(11);
      if (variant) {
        // Clear stepping-stones + pearl shimmer
        e(9, 25, 4.5, 2.6, '#b7d4cc', '#5b8a82', 0.8);
        e(17, 21.5, 4.5, 2.6, '#cbe6df', '#5b8a82', 0.8);
        e(23.5, 17.5, 4.2, 2.4, '#dcf4ee', '#5b8a82', 0.8);
        e(23.5, 14.5, 2.4, 2.4, '#fff4c8', '#78c3ba', 0.7);
      } else {
        // Swirling fog over hidden stones
        e(11, 24, 6.5, 4, 'rgba(195,235,232,.82)', '#74aba6', 0.65);
        e(19, 20, 7.5, 4.5, 'rgba(218,247,244,.86)', '#74aba6', 0.65);
        e(15, 16, 6, 3.6, 'rgba(235,252,250,.9)');
      }
      break;
    case 'shortcut-runes':
      shadow(11);
      if (variant) {
        // Lit star-rune archway + moonflower shrine
        p('M6 28V15q2-7 10-7q8 0 10 7v13h-4V16q-1-4-6-4q-5 0-6 4v12Z', '#7b8ec7', '#425285', 0.9);
        e(16, 10.5, 2.2, 2.2, '#fff09c');
        e(9, 17, 1.3, 1.3, '#c8e4ff');
        e(23, 17, 1.3, 1.3, '#c8e4ff');
        e(16, 22, 3.2, 2.4, '#d9c6ff', '#876bb3', 0.6);
      } else {
        // Faded mossy star-rune archway
        p('M6 28V15q2-7 10-7q8 0 10 7v13h-4V16q-1-4-6-4q-5 0-6 4v12Z', '#8c949e', '#58606b', 0.9);
        l('M14 10.5h4m-2-2v4m-8 5h2m12 0h2', '#b9c6d6', 0.85);
      }
      break;
    case 'shortcut-wind':
      shadow(11);
      if (variant) {
        // Active highland gust updraft ledge
        p('M5 28l4-8h14l4 8Z', '#8fb68e', '#537a55', 0.85);
        l('M9 21q7-4 14 0m-12-5q5-4 10 0m-8-5q3-3 6 0', '#dff5ff', 1.35);
        e(16, 11, 2.4, 2.4, '#fff4b8');
      } else {
        // Quiet wind-ledge with faint air currents
        p('M5 28l4-8h14l4 8Z', '#8a9c89', '#566858', 0.85);
        l('M10 18q6-3 12 0m-9-4q4-2 8 0', '#a9cde0', 0.95);
      }
      break;
    case 'shortcut-frost':
      shadow(11);
      if (variant) {
        // Shimmering crystal frost-bridge
        l('M5.5 20Q16 13.5 26.5 20', '#79c8f2', 1.35);
        p('M4 22.5Q16 17.5 28 22.5V27Q16 22.5 4 27Z', '#a8e4ff', '#336996', 0.85);
        p('M3 27V18.5L5.2 14L7.4 18.5V27Z', '#b8ebff', '#336996', 0.75);
        p('M24.6 27V18.5L26.8 14L29 18.5V27Z', '#b8ebff', '#336996', 0.75);
        l('M7 22Q16 18 25 22', '#ffffff', 0.95);
      } else {
        // Faceted ice crystal cluster & frosted stones
        e(9.5, 25.5, 4.2, 2.8, '#9eb0c9', '#4e5f7a', 0.75);
        e(22.5, 25.5, 4.2, 2.8, '#9eb0c9', '#4e5f7a', 0.75);
        p('M9.5 24L8 14L12.5 10L15 24Z', '#9ee0ff', '#356896', 0.8);
        p('M18 24L19.5 13L23.5 11.5L24 24Z', '#9ee0ff', '#356896', 0.8);
        p('M12 25L12.5 13L16 6.5L19.8 13L20 25Z', '#c9f0ff', '#31618e', 0.85);
        p('M5 26.5Q10 22 16 23.5Q22 22 27 26.5Q16 29 5 26.5Z', '#e4f7ff', '#3d79ad', 0.75);
        l('M13.5 14L15.6 9.5', '#ffffff', 1.1);
      }
      break;
  }
  return done(g, 16, 30);
}

export function art(kind: string, variant = 0): ArtAsset {
  const key = kind + '-' + variant;
  if (cache.has(key)) return cache.get(key)!;
  let a: ArtAsset;
  if (kind === 'tree') a = tree(variant);
  else if (kind === 'cottage' || kind === 'market' || kind === 'shed')
    a = cottage(kind === 'market' || (kind === 'shed' && variant === 1), kind === 'shed');
  else if (['tent', 'boat', 'well', 'lighthouse'].includes(kind)) a = largeProp(kind);
  else if (
    [
      'berry',
      'flower',
      'shell',
      'garden',
      'fence',
      'endpost',
      'gateNorth',
      'gateSouth',
      'bunting',
      'villageFlags',
    ].includes(kind)
  )
    a = arrangement(kind, variant);
  else a = smallProp(kind, variant);
  cache.set(key, a);
  return a;
}

export function marker(kind: 'talk' | 'glint') {
  const g = painting(13, 13);
  if (kind === 'talk') {
    g.path(
      'M3.4 1.1h5.9q2.8 0 2.8 2.8v3.5q0 2.4-2.6 2.4H7l-2.3 2.1-.5-2.2h-.8q-2.6 0-2.6-2.7V3.9q0-2.8 2.6-2.8Z',
      '#fff3b5',
      '#9f8456',
      0.75,
    );
    g.rect(5.6, 3.1, 1.7, 3.3, 0.85, '#b68650');
    g.dot(6.45, 7.8, 0.78, '#b68650');
  } else {
    g.path('M6.5 1.2Q7 5.7 11.7 6.5Q7 7.2 6.5 11.8Q5.9 7.2 1.2 6.5Q5.9 5.7 6.5 1.2Z', '#fff4b4');
  }
  return g.canvas;
}

function arrangement(kind: string, variant: number): ArtAsset {
  if (kind === 'garden') {
    const g = painting(36, 21);
    g.rect(0.4, 2.2, 35, 17, 3.1, '#a9bb6c');
    g.rect(1.4, 2.3, 33, 15.6, 3, '#c79465');
    for (let i = 0; i < 3; i++) {
      const y = 5 + i * 4.8;
      g.line('M3.6 ' + y + 'Q17.1 ' + (y - 1.2) + ' 32.7 ' + y, '#e6b67d', 1.85);
      if (i === 2)
        for (let j = 0; j < 6; j++) {
          const x = 4 + j * 5;
          g.path(
            'M' +
              x +
              ' ' +
              (y + 0.9) +
              'q-1.9-1.5-2-3.1q2.3.5 2.7 2.6q.8-2.5 2.4-2.9q0 2.6-2.9 3.4Z',
            '#82b76d',
          );
        }
    }
    return done(g, 18, 17);
  }
  if (kind === 'fence' || kind === 'endpost' || kind.startsWith('gate')) {
    const rail = kind.startsWith('gate'),
      w = rail ? 60 : 28,
      g = painting(w, 18);
    function post(x: number) {
      g.rect(
        x,
        6,
        4.5,
        9.5,
        1.1,
        g.grad(x, 6, x + 4, 15, '#efbb7b', '#d69c60', '#b88153'),
        '#9a704f',
        0.7,
      );
      g.rect(x - 0.25, 5.1, 5.1, 2.6, 1.25, '#e8b87b', '#ae8057', 0.58);
      g.line('M' + (x + 1.2) + ' 8.7v4.3', '#e8bc81', 0.6);
    }
    if (kind !== 'endpost') {
      g.shadow(w * 0.52, 14.7, w * 0.47, 1.7, 0.12);
      g.rect(1, 7.3, w - 1.8, 3, 1.05, '#d69d65', '#a77b55', 0.65);
      g.line('M2.3 8.1h' + (w - 4.6), '#f4ca88', 0.65);
      if (!rail) g.rect(1, 11.3, w - 2, 2.35, 0.8, '#dda971', '#af835a', 0.58);
    }
    if (rail) {
      for (const x of [1, 19, 38, 55]) post(x);
      return done(g, 29, 12);
    }
    post(kind === 'endpost' ? 12 : 1);
    return done(g, kind === 'endpost' ? 14 : 13, 15);
  }
  if (kind === 'bunting' || kind === 'villageFlags') {
    const wide = kind === 'villageFlags',
      w = wide ? 66 : 48,
      h = wide ? 33 : 28,
      g = painting(w, h);
    for (const x of [2, w - 3]) {
      g.line('M' + x + ' 4v' + (h - 7), '#b68d5e', 1.25);
      g.dot(x, 3.2, 1.27, '#f2c787');
    }
    g.line('M2 5Q' + w * 0.5 + ' ' + (wide ? 16 : 14) + ' ' + (w - 3) + ' 5', '#a38f69', 0.68);
    const colors = ['#ff927c', '#ffd17b', '#74cabe', '#f4a6ba'];
    for (let x = 5, i = 0; x < w - 7; x += 8, i++) {
      const t = (x - 2) / (w - 5),
        y = 5 + (wide ? 22 : 18) * t * (1 - t);
      g.path(
        'M' + x + ' ' + y + 'l5.4.3q-1.1 4.3-3.2 6.5q-1.3-2.5-2.2-6.8Z',
        colors[(i + variant) % 4],
      );
      g.line('M' + (x + 0.7) + ' ' + (y + 0.6) + 'l3.5.1', 'rgba(255,243,182,.65)', 0.55);
    }
    return done(g, w * 0.5, h - 3);
  }
  const g = painting(24, 23),
    { path: p, ellipse: e, line: l, dot } = g;
  if (kind === 'berry') {
    g.shadow(12, 18.8, 9.1, 2);
    p(
      'M2.7 15.7q.5-3.3 3.8-3.4q-.1-3.6 3.9-3.2q2.4-4.2 5.2-1.4q2.9 2.1 2.2 4q4.9.3 4.3 4q0 3.7-4.1 3q-3.7 3-6 .4q-4.1 2.8-6.8-.4q-3.2 1-2.5-3Z',
      g.grad(6, 7, 17, 20, '#a0d871', '#79b966', '#569c66'),
      '#5e9e65',
      0.65,
    );
    if (!variant)
      for (const [x, y] of [
        [6.9, 14.4],
        [11.6, 11.4],
        [16.9, 13.8],
        [12.9, 16.5],
      ] as const) {
        p(
          'M' +
            (x - 2.25) +
            ' ' +
            y +
            'q-.6-2.2 1.1-2.4l1.4.2q2.7-.7 2.8 1.6q-.2 2.5-2.7 3.2q-2-.3-2.6-2.6Z',
          '#ff8b74',
          '#cb735d',
          0.5,
        );
        e(x - 0.65, y - 0.98, 0.72, 0.37, '#ffdfb4', null, 0, -0.4);
        l('M' + x + ' ' + (y - 2) + 'q.8-1.1 1.9-1', '#69a16a', 0.6);
      }
  } else if (kind === 'flower') {
    g.shadow(12, 19.2, 8, 1.5);
    for (const [x, y, h] of [
      [5, 19, 7],
      [10, 20, 12],
      [15, 20, 9],
      [19, 20, 6],
    ] as const) {
      l('M' + x + ' ' + y + 'q.8-' + h * 0.5 + ' .8-' + h, '#72af76', 0.8);
      p('M' + x + ' ' + (y - 2) + 'q-3.1-.5-3.9-3.5q2.9.2 4 3.5Z', '#88c77c');
      if (!variant) {
        const a = x + 0.8,
          b = y - h;
        p(
          'M' +
            (a - 2.8) +
            ' ' +
            b +
            'q.6-2.5 1.4-3.3q1.5-1.5 3 .2q.8.9 1.4 3.1q-1 .9-1.6.1q-.9 1.1-1.9.1q-1.9 1.1-2.3-.2Z',
          '#c7afea',
          '#a995c8',
          0.55,
        );
        dot(a - 0.65, b - 2.1, 0.59, '#f2e1ff');
        dot(a, b + 0.45, 0.64, '#ffdc91');
      }
    }
  } else if (!variant) {
    g.shadow(12, 18.9, 6.5, 1.6, 0.13);
    p(
      'M7.2 17.3q-3.7-3.3-1.1-4.8q.1-2.4 2.6-2.2q1.1-2.1 3.2-1.2q1.7-1.4 3.4.4q2.4-.5 3.1 1.8q2.7.4 1.9 2.8q-.2 2.3-4.5 3.7l-3.4 2.1q-2.4.2-3.1-.9Z',
      g.grad(8, 9, 15, 20, '#ffe1c5', '#ffbea9', '#e59c92'),
      '#c79389',
      0.65,
    );
    for (const d of [
      'M7.7 13.1q1.2 3 4.5 4.7',
      'M10.6 10.6l2.1 6.6',
      'M14.9 10.5l-1.5 6.9',
      'M18.1 12.5l-4.2 5.2',
    ])
      l(d, '#efaa9a', 0.7);
  }
  return done(g, 12, 19);
}
