import { escapeHtml } from '../html.ts';
import { ART_BASE, CLUB } from './content.ts';

export const htmlText = escapeHtml;

const paw = `<g fill="currentColor" stroke="none">
  <ellipse cx="4.9" cy="10.3" rx="2.1" ry="2.9" transform="rotate(-24 4.9 10.3)"/>
  <ellipse cx="9.4" cy="6.3" rx="2.2" ry="3.1" transform="rotate(-9 9.4 6.3)"/>
  <ellipse cx="14.9" cy="6.3" rx="2.2" ry="3.1" transform="rotate(10 14.9 6.3)"/>
  <ellipse cx="19.3" cy="10.3" rx="2.1" ry="2.9" transform="rotate(24 19.3 10.3)"/>
  <path d="M12 10.7c2.5 0 3.1 2.4 5.2 4.3 1.7 1.5 2.1 3.7.5 5-1.6 1.3-3.8-.3-5.7-.3s-4.1 1.6-5.7.3c-1.6-1.3-1.2-3.5.5-5 2.1-1.9 2.7-4.3 5.2-4.3Z"/>
</g>`;

const speaker =
  '<path d="M3.9 9h3.4l4.3-3.7c.7-.6 1.5-.3 1.5.7v12c0 1-.8 1.3-1.5.7L7.3 15H3.9c-.7 0-1.3-.6-1.3-1.3v-3.4c0-.7.6-1.3 1.3-1.3Z"/>';

const glyphs: Record<string, string> = {
  paw,
  compass:
    '<circle cx="12" cy="12" r="9.1"/><path fill="currentColor" stroke-width="1.2" d="m16.5 7.5-2.8 6.2-6.2 2.8 2.8-6.2Z"/>',
  bag: '<path d="M8.3 7V5.9c0-4 7.4-4 7.4 0V7M6.2 7.3h11.6a2.6 2.6 0 0 1 2.6 2.4l.8 8.7c.1 1.5-.9 2.5-2.4 2.5H5.2c-1.5 0-2.5-1-2.4-2.5l.8-8.7a2.6 2.6 0 0 1 2.6-2.4Z"/><path d="M3.8 11.5c2.3 1.2 4.9 1.7 7 1.8m2.4 0c2.3-.1 4.9-.6 7-1.8"/><rect x="10.5" y="11.7" width="3" height="3.4" rx=".9" fill="currentColor" stroke="none"/>',
  book: '<path d="M12 6.8C9.6 5 6.9 4.4 3.8 4.7c-.7.1-1.1.5-1.1 1.2v11.9c0 .7.5 1.1 1.2 1 3.1-.3 5.8.3 8.1 1.9 2.3-1.6 5-2.2 8.1-1.9.7.1 1.2-.3 1.2-1V5.9c0-.7-.4-1.1-1.1-1.2-3.1-.3-5.8.3-8.2 2.1Zm0 0v13.5"/>',
  map: '<path d="m8.8 4.4 6.4 2.5 4.4-2c.8-.4 1.5.1 1.5 1v12.8l-5.9 2.7-6.4-2.6-4.4 2c-.8.4-1.5-.1-1.5-1V7.1Z"/><path d="M8.8 4.9v13.4m6.4-10.9v13.4"/>',
  pin: '<path d="M19.4 9.9c0 5.2-6 10.3-7.1 11.1a.5.5 0 0 1-.6 0c-1.1-.8-7.1-5.9-7.1-11.1a7.4 7.4 0 1 1 14.8 0Z"/><circle cx="12" cy="9.6" r="2.5"/>',
  sun: '<circle cx="12" cy="12" r="4.6" fill="currentColor" stroke="none"/><path d="M12 2.1v2.1m0 15.6v2.1M2.1 12h2.1m15.6 0h2.1M5 5l1.5 1.5m11 11L19 19M19 5l-1.5 1.5m-11 11L5 19"/>',
  moon: '<path fill="currentColor" stroke-width="1.2" d="M20 15.4a8.9 8.9 0 0 1-11.5-12c.2-.5-.1-.8-.6-.6A9.6 9.6 0 1 0 20.7 16c.2-.5-.2-.8-.7-.6Z"/>',
  wind: '<path d="M3 8.2h10.2a2.8 2.8 0 1 0-2.5-4.1M2 12.4h16.7a2.8 2.8 0 1 0-2.5-4.1M5.1 16.7h8.1a2.5 2.5 0 1 1-2.2 3.6"/>',
  volume: speaker + '<path d="M16.3 8.6a5.2 5.2 0 0 1 0 6.8m2.7-9.6a9.3 9.3 0 0 1 0 12.4"/>',
  muted: speaker + '<path d="m16.5 9.2 4.8 5.6m0-5.6-4.8 5.6"/>',
  help: '<path stroke-width="2.6" d="M7.5 8c.5-2.2 2.2-3.6 4.7-3.6 2.8 0 4.6 1.6 4.6 3.8 0 1.7-1.1 2.8-2.8 3.9-1.5.9-2.2 1.7-2.2 3.2"/><circle cx="11.8" cy="19.5" r="1.4" fill="currentColor" stroke="none"/>',
  leaf: '<path d="M5.8 16.7c-3.3-6.8 1.5-10.4 7.1-11.2 3.4-.5 5.5-1.3 7.4-2.4.5 8.4-3.4 15.8-10 15.8-1.6 0-3.2-.6-4.5-2.2Z"/><path d="M3 21c2.7-4.4 6.4-7.6 11.7-11.1"/>',
  heart:
    '<path fill="currentColor" stroke-width="1.3" d="M12 20.2c-.2 0-.5-.1-.8-.3-2.2-1.7-8.6-6-8.6-11 0-2.8 2.2-5 5.1-5 1.9 0 3.5.9 4.3 2.4.8-1.5 2.4-2.4 4.3-2.4 2.9 0 5.1 2.2 5.1 5 0 5-6.4 9.3-8.6 11-.3.2-.6.3-.8.3Z"/>',
  star: '<path fill="currentColor" stroke-width="1.2" d="M11.2 3.7c.3-.7 1.3-.7 1.6 0L15 8.3l5 .7c.8.1 1.1 1.1.5 1.7L16.9 14l.8 5.1c.1.8-.7 1.4-1.4 1l-4.3-2.4-4.3 2.4c-.7.4-1.5-.2-1.4-1l.8-5.1-3.6-3.3c-.6-.6-.3-1.6.5-1.7l5-.7Z"/>',
  spark:
    '<path d="M10 3.5c1.1 4.6 2.9 6.5 7.5 7.6-4.6 1.1-6.4 3-7.5 7.6-1.1-4.6-3-6.5-7.5-7.6 4.5-1.1 6.4-3 7.5-7.6Z" fill="currentColor" stroke-width="1.2"/><path d="M18.6 2.9v4.6m-2.3-2.3h4.6m-1.8 10.7v3.3m-1.7-1.7h3.4" stroke-width="1.7"/>',
  drop: '<path d="M12 2.8c1.4 2.2 7 7.8 7 12a7 7 0 0 1-14 0c0-4.2 5.6-9.8 7-12Z"/><path d="M8.3 14.8c.1 1.7 1 2.8 2.6 3.2"/>',
  flag: '<path d="M4.4 21V4.1c2.8-1.6 5.3-1.3 8 .2 2.5 1.3 4.9 1.5 7.3.4v9c-2.7 1-5 .8-7.6-.6-2.4-1.3-4.9-1.5-7.7.1"/>',
  arrow: '<path stroke-width="2.4" d="M3.5 12h16.7m-6.3-6.3 6.3 6.3-6.3 6.3"/>',
  next: '<path stroke-width="2.6" d="m9 5.6 6.4 6.4L9 18.4"/>',
  expand: '<path d="M8.6 3.8H3.8v4.8m11.6-4.8h4.8v4.8M3.8 15.4v4.8h4.8m11.6-4.8v4.8h-4.8"/>',
  shrink: '<path d="M8.6 3.8v4.8H3.8m11.6-4.8v4.8h4.8M3.8 15.4h4.8v4.8m11.6-4.8h-4.8v4.8"/>',
  players:
    '<circle cx="9" cy="7" r="3.2"/><path d="M2.5 20v-1.5a6.5 6.5 0 0 1 13 0V20m1.2-16a3.2 3.2 0 0 1 0 6.2m1 3.1a5.7 5.7 0 0 1 3.8 5.4V20"/>',
  signout:
    '<path d="M9.5 4.2H6.2A2.2 2.2 0 0 0 4 6.4v11.2a2.2 2.2 0 0 0 2.2 2.2h3.3M15.5 7.8 20 12l-4.5 4.2M20 12H9.5"/>',
  pointer:
    '<path d="M5.2 3.7c0-.6.6-.9 1.1-.5L19 13.3c.5.4.3 1.1-.3 1.2l-5.3.7 2.6 5-2.8 1.3-2.6-5.1-3.7 3.5c-.5.4-1.1.1-1.1-.5Z"/>',
  cross: '<path stroke-width="2.5" d="m5.8 5.8 12.4 12.4m0-12.4L5.8 18.2"/>',
  menu: '<path stroke-width="2.4" d="M4 6.5h16M4 12h16M4 17.5h16"/>',
  check: '<path stroke-width="2.8" d="m3.8 12.3 5.4 5.4 11-11.3"/>',
  lock: '<rect x="4.5" y="10" width="15" height="11" rx="2.7"/><path d="M7.8 9.7V7a4.2 4.2 0 0 1 8.4 0v2.7m-4.2 4.1v3.1"/>',
  talk: '<path d="M20.8 11.1c0 4.7-3.8 7.6-8.9 7.6-.9 0-1.7-.1-2.5-.3l-4.6 2.1.9-4.2c-1.6-1.4-2.5-3-2.5-5.2 0-4.6 3.8-7.7 8.7-7.7 5.1 0 8.9 3.1 8.9 7.7Z"/><g fill="currentColor" stroke="none"><circle cx="8" cy="11.1" r="1"/><circle cx="12" cy="11.1" r="1"/><circle cx="16" cy="11.1" r="1"/></g>',
  loop: '<path d="M20.4 10.1A8.6 8.6 0 1 0 20 16m.5-11v5.4h-5.4"/>',
  crest:
    '<path d="M12 2.8c2.9 1.7 5.4 2.4 8.1 2.8v6.1c0 4.6-3.9 7.9-8.1 9.8-4.2-1.9-8.1-5.2-8.1-9.8V5.6c2.7-.4 5.2-1.1 8.1-2.8Z"/><path d="m8.5 11.8 2.4 2.4 4.6-4.6"/>',
};

export function icon(name: string, classes = '') {
  return `<svg class="icon ${classes}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${glyphs[name] ?? paw}</svg>`;
}

export const typeIcons: Record<string, string> = {
  Grove: 'leaf',
  Dream: 'star',
  Tide: 'drop',
  Sun: 'sun',
  Star: 'moon',
  Fern: 'leaf',
  Stone: 'pin',
  Sky: 'wind',
  Mist: 'drop',
  Ice: 'spark',
};

export type CompanionVisualForm = 'rookie' | 'scout' | 'guardian' | 'keepsake';

export function companionVisualForm(friend: {
  stage?: string;
  equippedForm?: string | null;
}): CompanionVisualForm {
  const form = friend.equippedForm?.toLowerCase();
  if (form === 'rookie' || form === 'scout' || form === 'guardian' || form === 'keepsake') {
    return form;
  }
  const stage = friend.stage?.toLowerCase();
  if (stage === 'guardian') return 'guardian';
  if (stage === 'scout') return 'scout';
  return 'rookie';
}

function formOverlay(form: CompanionVisualForm) {
  if (form === 'scout') {
    return `<svg class="stage-accessory form-scout" viewBox="0 0 64 64" aria-hidden="true" focusable="false">
      <path d="M16 47q16 9 32 0l-4 8q-12 5-24 0Z" fill="#e86f4a" stroke="#7c321c" stroke-width="2" stroke-linejoin="round"/>
      <path d="M38 50l9 7-6 3-5-7Z" fill="#f39a54" stroke="#7c321c" stroke-width="1.6" stroke-linejoin="round"/>
      <circle cx="32" cy="52" r="3.4" fill="#ffe27a" stroke="#8a5a18" stroke-width="1.5"/>
    </svg>`;
  }
  if (form === 'guardian') {
    return `<svg class="stage-accessory form-guardian" viewBox="0 0 64 64" aria-hidden="true" focusable="false">
      <circle cx="32" cy="32" r="29" fill="none" stroke="#ffd86b" stroke-width="2.2" stroke-dasharray="5 3" opacity="0.9"/>
      <path d="M11 45q21 12 42 0l-3 14q-18 6-36 0Z" fill="#5e5ce6" fill-opacity="0.86" stroke="#ffd86b" stroke-width="2" stroke-linejoin="round"/>
      <path d="M32 45l3 5 5 1-4 4 1 5-5-3-5 3 1-5-4-4 5-1Z" fill="#fff099" stroke="#996b18" stroke-width="1.2"/>
    </svg>`;
  }
  if (form === 'keepsake') {
    return `<svg class="stage-accessory form-keepsake" viewBox="0 0 64 64" aria-hidden="true" focusable="false">
      <path d="M18 48q14 7 28 0l-3 7q-11 4-22 0Z" fill="#d96b98" stroke="#6f2848" stroke-width="1.8" stroke-linejoin="round"/>
      <circle cx="32" cy="52" r="4.2" fill="#ffe580" stroke="#8a5b16" stroke-width="1.5"/>
      <path d="M32 49.5l.9 1.8 2 .3-1.4 1.4.3 2-1.8-.9-1.8.9.3-2-1.4-1.4 2-.3Z" fill="#fff9d6"/>
    </svg>`;
  }
  return '';
}

export function artImage(file: string, classes = '', alt = '', format = 'png') {
  return `<img class="game-art ${classes}" src="${ART_BASE}${file}.${format}" alt="${htmlText(alt)}" draggable="false">`;
}

export function portrait(friend: { id: string; name: string; art?: string }, classes = '') {
  return artImage('portrait-' + (friend.art ?? friend.id), classes, friend.name, 'webp');
}

export function stagedPortrait(
  friend: { id: string; name: string; art?: string; stage?: string; equippedForm?: string | null },
  options?: { silhouette?: boolean; classes?: string },
) {
  const form = companionVisualForm(friend);
  const silhouette = Boolean(options?.silhouette);
  const classes = options?.classes ?? '';
  return `<span class="staged-portrait form-${form}${silhouette ? ' is-silhouette' : ''}${classes ? ` ${classes}` : ''}">${portrait(friend)}${silhouette ? '' : formOverlay(form)}</span>`;
}

export function itemImage(id: string, classes = '') {
  const item = CLUB.items[id];
  if (item?.art) return artImage('item-' + item.art, classes);
  return patchIcon(id === CLUB.patchItem ? 'berries' : 'crest', true, classes);
}

type PatchPalette = {
  edge: string;
  ribbon: string;
  stitch: string;
  ring: string;
  face: string;
  mark: string;
  accent: string;
};
const patchColors: Record<string, PatchPalette> = {
  berries: {
    edge: '#874658',
    ribbon: '#ec7791',
    stitch: '#ffe0ba',
    ring: '#ffba55',
    face: '#fff0c8',
    mark: '#f47770',
    accent: '#64ad79',
  },
  chimes: {
    edge: '#635085',
    ribbon: '#a087d6',
    stitch: '#f3dbff',
    ring: '#c299ea',
    face: '#f8e8ff',
    mark: '#ad78db',
    accent: '#ffc967',
  },
  lantern: {
    edge: '#3d697e',
    ribbon: '#4fabb9',
    stitch: '#d5f6e5',
    ring: '#78c9c4',
    face: '#dcf8ee',
    mark: '#70b9d1',
    accent: '#ffd575',
  },
  'orchard-harvest': {
    edge: '#8a5524',
    ribbon: '#f29e4c',
    stitch: '#fff0c4',
    ring: '#ffbe55',
    face: '#fff6d6',
    mark: '#f2a93b',
    accent: '#63a96b',
  },
  'glade-lights': {
    edge: '#364d85',
    ribbon: '#5d84d4',
    stitch: '#dceeff',
    ring: '#7baef2',
    face: '#e8f5ff',
    mark: '#66a9e8',
    accent: '#ff8cb3',
  },
  'garden-potion': {
    edge: '#346648',
    ribbon: '#62bf82',
    stitch: '#e3ffe9',
    ring: '#93de9f',
    face: '#f1fff2',
    mark: '#48ab6c',
    accent: '#ffd45c',
  },
  'sound-swap': {
    edge: '#7a3b2a',
    ribbon: '#f36c3d',
    stitch: '#fff2e4',
    ring: '#f7a072',
    face: '#fbf8f2',
    mark: '#f36c3d',
    accent: '#6fa8e8',
  },
  bellkeeper: {
    edge: '#7c5328',
    ribbon: '#e8a246',
    stitch: '#fff2cc',
    ring: '#f2c14e',
    face: '#fff7db',
    mark: '#df9c35',
    accent: '#9f7bd8',
  },
  'star-chart': {
    edge: '#2d4d6e',
    ribbon: '#4d87b8',
    stitch: '#dff2ff',
    ring: '#72b1e0',
    face: '#ebf7ff',
    mark: '#3d79ad',
    accent: '#ffd166',
  },
  'time-capsule': {
    edge: '#5a436e',
    ribbon: '#8c69b5',
    stitch: '#f1e4ff',
    ring: '#b38ce0',
    face: '#f7f0ff',
    mark: '#7653a3',
    accent: '#f4b956',
  },
  crest: {
    edge: '#886037',
    ribbon: '#f59865',
    stitch: '#fff2b3',
    ring: '#ffcc55',
    face: '#fff3ad',
    mark: '#ac6a43',
    accent: '#f5ac4f',
  },
  'saga-compass': {
    edge: '#234066',
    ribbon: '#3b73b0',
    stitch: '#d9ecff',
    ring: '#69a7e0',
    face: '#edf6ff',
    mark: '#2e629c',
    accent: '#f6c84f',
  },
  'saga-roots': {
    edge: '#27593d',
    ribbon: '#4aa16c',
    stitch: '#dffce8',
    ring: '#74c98e',
    face: '#eefcf2',
    mark: '#358555',
    accent: '#f2c14e',
  },
  'saga-clockmaker': {
    edge: '#6b4423',
    ribbon: '#c97e38',
    stitch: '#ffefd6',
    ring: '#eba754',
    face: '#fff6e8',
    mark: '#a86125',
    accent: '#63b4d1',
  },
  'saga-guardian': {
    edge: '#5a3269',
    ribbon: '#9953b8',
    stitch: '#f7e3ff',
    ring: '#c97de8',
    face: '#fbf2ff',
    mark: '#7a3b96',
    accent: '#ffd15c',
  },
};

const quietPatch: PatchPalette = {
  edge: '#81788b',
  ribbon: '#b5aebd',
  stitch: '#f1ecf1',
  ring: '#c7c0cd',
  face: '#eae5ed',
  mark: '#b4a8bd',
  accent: '#d2c6d6',
};

function patchEmblem(id: string, colors: PatchPalette) {
  const { edge, mark, accent, face } = colors;
  if (id === 'berries')
    return `<g stroke="${edge}" stroke-width="1.5">
    <path fill="${mark}" d="M27.9 23c4.4-3.3 11-1.1 10.2 4.5-.6 4.9-5.8 10.6-10.1 10.6s-9.5-5.7-10.1-10.6c-.8-5.4 5.8-7.8 10-4.5Z"/>
    <path fill="${accent}" d="M27.4 23.7c-3.5.9-6.6-.4-8.2-2.5 2.1-1 4.7-.9 6.5-.4-.8-1.4-1.1-3-.7-4.5 2.4.6 4 2.5 4.4 4.6 1.8-1.4 4.1-2 6.5-1.6-.6 2.5-3.1 4.4-6.1 4.6l-1 2.4Z"/>
    <path d="m23 28.8.5 1m5.1 1.5.1 1.1m4.4-4.6-.5 1" stroke="${face}" stroke-width="1.7"/>
  </g>`;
  if (id === 'chimes')
    return `<g stroke="${edge}" stroke-width="1.5">
    <path d="M27.7 20c-.3-2.7 1.3-4.8 4.2-5.1" fill="none"/>
    <path d="M25.8 32.4c-.5 2.2.9 4 3 4s3.5-1.8 3-4" fill="${accent}"/>
    <path d="M19.1 29.5c3-2.4 2.4-5.5 4.3-8.1 1.2-1.6 2.7-2.2 4.7-2.2 3.5 0 5.7 2.6 6.3 6.6.3 1.6 1.1 2.9 2.6 4.2.8.7.6 1.7-.4 2.3-1.5.9-3.1.8-4.6 0-1.2 1.6-3.3 2.1-5.2.7-1.5.9-3.4.7-4.6-.5-1.3.5-2.6.3-3.5-.4-.8-.7-.6-1.7.4-2.6Z" fill="${mark}"/>
    <path d="M25.6 23.1c-1.4 1.3-1.6 3.2-1.9 4.2" fill="none" stroke="${face}" stroke-width="1.8"/>
  </g>`;
  if (id === 'lantern')
    return `<g stroke="${edge}" stroke-width="1.6">
    <path d="M24.8 20.9v-2.3a3.2 3.2 0 0 1 6.4 0v2.3" fill="none"/>
    <path d="M21.8 23.5h12.4l-1.4 10.2h-9.5Z" fill="${accent}"/>
    <path d="M23.9 20.6h8.2l3.8 3c.7.6.3 1.6-.5 1.6H20.6c-.8 0-1.2-1-.5-1.6Zm-.6 12.6h9.4l1.6 2.3c.5.7 0 1.3-.8 1.3h-11c-.8 0-1.3-.6-.8-1.3Z" fill="${mark}"/>
    <path d="m28 26.6.7 1.1 1.4.4-1 .9-.1 1.4-1-.7-1.1.7.1-1.4-.9-.9 1.3-.4Z" fill="${edge}" stroke-width=".6"/>
  </g>`;
  if (id === 'orchard-harvest')
    return `<g stroke="${edge}" stroke-width="1.5">
    <circle cx="28" cy="27.5" r="9.2" fill="${mark}"/>
    <path d="M27.6 18.2c-2.6-2.8-5.4-3-7.5-1.9 1.6 2.1 4.1 3 7.5 1.9Zm.8 0c2.6-2.8 5.4-3 7.5-1.9-1.6 2.1-4.1 3-7.5 1.9Z" fill="${accent}"/>
    <path d="M24.2 24.5a4.8 4.8 0 0 1 3.6-2.2" fill="none" stroke="${face}" stroke-width="1.7"/>
  </g>`;
  if (id === 'glade-lights')
    return `<g stroke="${edge}" stroke-width="1.5">
    <circle cx="28" cy="18.5" r="4.5" fill="${mark}"/>
    <circle cx="34.5" cy="23.5" r="4.5" fill="${mark}"/>
    <circle cx="32" cy="31" r="4.5" fill="${mark}"/>
    <circle cx="24" cy="31" r="4.5" fill="${mark}"/>
    <circle cx="21.5" cy="23.5" r="4.5" fill="${mark}"/>
    <circle cx="28" cy="25.5" r="4.2" fill="${accent}"/>
  </g>`;
  if (id === 'garden-potion')
    return `<g stroke="${edge}" stroke-width="1.5">
    <path d="M26 35.5v-8.5h4v8.5Z" fill="#a8764c"/>
    <circle cx="28" cy="22.5" r="7.2" fill="${mark}"/>
    <circle cx="22.5" cy="26" r="4.6" fill="${mark}"/>
    <circle cx="33.5" cy="26" r="4.6" fill="${mark}"/>
    <path d="m28 11.8 1.5 3.4 3.4 1.5-3.4 1.5-1.5 3.4-1.5-3.4-3.4-1.5 3.4-1.5Z" fill="${accent}"/>
  </g>`;
  if (id === 'sound-swap')
    return `<g stroke="${edge}" stroke-width="1.4" stroke-linejoin="round">
    <rect x="17.5" y="18" width="11" height="14" rx="2.6" fill="${accent}"/>
    <rect x="27.5" y="21" width="11" height="14" rx="2.6" fill="${face}"/>
    <ellipse cx="28" cy="17.5" rx="5.5" ry="3.6" fill="${mark}"/>
    <circle cx="25.5" cy="14" r="1.7" fill="#fff"/>
    <circle cx="30.5" cy="14" r="1.7" fill="#fff"/>
  </g>`;
  if (id === 'bellkeeper')
    return `<g stroke="${edge}" stroke-width="1.5">
    <path d="M28 16.5c-4.3 0-7.2 3.1-7.6 7.5l-.9 6.2h17l-.9-6.2c-.4-4.4-3.3-7.5-7.6-7.5Z" fill="${mark}"/>
    <circle cx="28" cy="32.8" r="2.7" fill="${accent}"/>
    <path d="M25.2 16.8a2.8 2.8 0 0 1 5.6 0" fill="none"/>
  </g>`;
  if (id === 'star-chart')
    return `<g stroke="${edge}" stroke-width="1.4">
    <circle cx="28" cy="25" r="9.5" fill="${face}"/>
    <path d="m28 16.2 2.4 6.4 6.4 2.4-6.4 2.4-2.4 6.4-2.4-6.4-6.4-2.4 6.4-2.4Z" fill="${mark}"/>
    <circle cx="28" cy="25" r="2.4" fill="${accent}"/>
  </g>`;
  if (id === 'time-capsule')
    return `<g stroke="${edge}" stroke-width="1.5">
    <circle cx="26.2" cy="23.5" r="6.8" fill="${face}"/>
    <circle cx="26.2" cy="23.5" r="4.2" fill="${accent}"/>
    <path d="m31.2 28.5 5.4 5.4" stroke="${mark}" stroke-width="3.2"/>
  </g>`;
  if (id === 'saga-compass')
    return `<g stroke="${edge}" stroke-width="1.4">
    <circle cx="28" cy="25" r="9.6" fill="${face}"/>
    <path d="m28 15.6 2.5 6.9 6.9 2.5-6.9 2.5-2.5 6.9-2.5-6.9-6.9-2.5 6.9-2.5Z" fill="${mark}"/>
    <circle cx="28" cy="25" r="2.8" fill="${accent}"/>
  </g>`;
  if (id === 'saga-roots')
    return `<g stroke="${edge}" stroke-width="1.5">
    <path d="M28 34.5v-11m0 11c-3.2 0-5.4 1.2-6.8 2.4m6.8-2.4c3.2 0 5.4 1.2 6.8 2.4" fill="none" stroke="${edge}" stroke-width="2"/>
    <path d="M28 24.5c-5.8 0-8.8-3.8-8.2-8.2 4.6-.4 8.2 2.4 8.2 8.2Zm0 0c5.8 0 8.8-3.8 8.2-8.2-4.6-.4-8.2 2.4-8.2 8.2Z" fill="${mark}"/>
    <circle cx="28" cy="18.2" r="2.6" fill="${accent}"/>
  </g>`;
  if (id === 'saga-clockmaker')
    return `<g stroke="${edge}" stroke-width="1.5">
    <circle cx="28" cy="25" r="9.4" fill="${accent}"/>
    <circle cx="28" cy="25" r="6.8" fill="${face}"/>
    <path d="M28 25v-5m0 5 4.2 2.1" fill="none" stroke="${mark}" stroke-width="2.1"/>
    <circle cx="28" cy="25" r="1.8" fill="${mark}"/>
  </g>`;
  if (id === 'saga-guardian')
    return `<g stroke="${edge}" stroke-width="1.5">
    <path d="M18.4 31.8 17 20.5l5.4 4.2L28 16.8l5.6 7.9 5.4-4.2-1.4 11.3Z" fill="${mark}"/>
    <circle cx="28" cy="16.4" r="2.1" fill="${accent}"/>
    <circle cx="22.4" cy="27.8" r="1.4" fill="${accent}"/>
    <circle cx="28" cy="27.8" r="1.6" fill="${accent}"/>
    <circle cx="33.6" cy="27.8" r="1.4" fill="${accent}"/>
  </g>`;
  return `<g color="${mark}" transform="translate(14.7 13.8) scale(1.1)">${paw}</g>`;
}

const ribbonTails =
  'M14.8 32.6 9.1 54.1c-.3 1.1.4 1.7 1.4 1.3l6.9-2.6 4.3 5.2c.6.8 1.6.6 1.9-.4l5-20.3Zm26.4 0 5.7 21.5c.3 1.1-.4 1.7-1.4 1.3l-6.9-2.6-4.3 5.2c-.6.8-1.6.6-1.9-.4l-5-20.3Z';
const rosette =
  'M28 3.6c2.7 0 4.1 1.8 6.3 2.4 2.4.6 4.6-.1 6.8 1.5 2.2 1.5 2.1 3.8 3.6 5.7 1.4 1.8 3.7 2.4 4.5 5 .8 2.5-.7 4.4-.7 6.8 0 2.3 1.5 4.2.7 6.8-.8 2.6-3.1 3.2-4.5 5-1.5 1.9-1.4 4.2-3.6 5.8-2.2 1.5-4.4.8-6.8 1.4-2.2.6-3.6 2.4-6.3 2.4s-4.1-1.8-6.3-2.4c-2.4-.6-4.6.1-6.8-1.4-2.2-1.6-2.1-3.9-3.6-5.8-1.4-1.8-3.7-2.4-4.5-5-.8-2.6.7-4.5.7-6.8 0-2.4-1.5-4.3-.7-6.8.8-2.6 3.1-3.2 4.5-5 1.5-1.9 1.4-4.2 3.6-5.7 2.2-1.6 4.4-.9 6.8-1.5 2.2-.6 3.6-2.4 6.3-2.4Z';

function hashId(id: string) {
  let h = 2166136261;
  for (let i = 0; i < id.length; i++) {
    h ^= id.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return Math.abs(h);
}

const extraPatchKeys = [
  'bellkeeper',
  'star-chart',
  'time-capsule',
  'glade-lights',
  'lantern',
  'orchard-harvest',
  'chimes',
  'berries',
];

function sagaPatchKey(id: string): string | null {
  if (id.startsWith('compass-')) return 'saga-compass';
  if (id.startsWith('root-song-')) return 'saga-roots';
  if (id.startsWith('clockmaker-')) return 'saga-clockmaker';
  if (id.startsWith('guardian-')) return 'saga-guardian';
  return null;
}

export function patchIcon(id: string, earned: boolean, classes = '') {
  const sagaKey = sagaPatchKey(id);
  const fallbackKey = extraPatchKeys[hashId(id) % extraPatchKeys.length]!;
  const resolvedKey = patchColors[id] ? id : (sagaKey ?? fallbackKey);
  const palette = patchColors[resolvedKey]!;
  const colors = earned ? palette : quietPatch;
  const emblemId = resolvedKey;
  const { edge, ribbon, stitch, ring, face } = colors;
  return `<svg class="patch-art ${classes}" viewBox="0 0 56 62" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">
    <path d="${ribbonTails}" fill="${ribbon}" stroke="${edge}" stroke-width="2"/>
    <path d="m17.9 38.7-3.2 11.7 3.1-1.2 2.7 3.2 2.7-10.6m14.9-3.1 3.2 11.7-3.1-1.2-2.7 3.2-2.7-10.6" fill="none" stroke="${stitch}" stroke-width="1.1" stroke-dasharray="1.9 2.2"/>
    <path d="${rosette}" fill="${ring}" stroke="${edge}" stroke-width="2.1"/>
    <circle cx="28" cy="25" r="16.4" fill="${face}" stroke="${edge}" stroke-width="1.35"/>
    <circle cx="28" cy="25" r="18.8" fill="none" stroke="${stitch}" stroke-width="1.35" stroke-dasharray="2.2 2.7"/>
    ${patchEmblem(emblemId, colors)}
  </svg>`;
}
