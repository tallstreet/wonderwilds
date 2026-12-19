import type { ClubEntity, ClubItem } from './content.ts';

// Physical anchors and scale are shared by the playable scene and region postcards.
export const SCENERY: Record<string, [number, number, number, number]> = {
  cottage: [415, 367, 77, 0.958],
  market: [417, 326, 71, 0.96],
  shed: [320, 348, 38, 0.963],
  tent: [384, 404, 40.5, 0.96],
  lighthouse: [315, 426, 48.5, 0.957],
  well: [333, 380, 25, 0.96],
  'tree-emerald': [392, 364, 45, 0.963],
  'tree-lime': [371, 361, 45, 0.963],
  'tree-blossom': [394, 365, 45, 0.963],
};

export const FLOOR_PROPS = new Set(['garden', 'beachmat']);
export const CROWNED_FORMS = ['scout', 'guardian', 'keepsake'] as const;
export type CompanionSpriteForm = 'rookie' | (typeof CROWNED_FORMS)[number];
export const SHORTCUT_SPRITES = new Set([
  'shortcut-vines',
  'shortcut-frost',
  'shortcut-sandstone',
  'shortcut-wind',
  'shortcut-runes',
]);
export const PROP_SPRITES = new Set(['practice']);

export function resolveCompanionForm(
  stage: string,
  form: string | null | undefined,
  stages: readonly string[],
): CompanionSpriteForm {
  if (form === 'keepsake' || form === 'guardian' || form === 'scout' || form === 'rookie') {
    return form;
  }
  const rank = Math.max(0, stages.indexOf(stage));
  if (rank > 1) return 'guardian';
  if (rank > 0) return 'scout';
  return 'rookie';
}

export function shortcutTextureKey(kind: string, unlocked: boolean): string | null {
  if (!SHORTCUT_SPRITES.has(kind)) return null;
  return unlocked ? `${kind}-open` : kind;
}

const harvestKinds: Record<string, string> = {
  berry: 'sunberry',
  flower: 'moonflower',
  shell: 'starshell',
};

export function harvestFor(entity: ClubEntity, itemBook: Record<string, ClubItem>) {
  if (!entity.item && !Object.hasOwn(harvestKinds, entity.kind)) return null;
  const art =
    entity.sprite ||
    (entity.item ? itemBook[entity.item]?.art : undefined) ||
    harvestKinds[entity.kind] ||
    entity.item;
  return (art && harvestKinds[art]) || art || null;
}

export function sceneryFor({
  kind,
  variant = 0,
  x = 0,
  y = 0,
}: {
  kind: string;
  variant?: number;
  x?: number;
  y?: number;
}) {
  let name = kind;
  const tree = kind === 'tree';
  if (tree)
    name =
      variant === 3
        ? 'tree-blossom'
        : variant === 2
          ? 'tree-lime'
          : variant === 1
            ? 'tree-emerald'
            : (Math.round(x + y) & 3) === 1
              ? 'tree-lime'
              : 'tree-emerald';
  if (!Object.hasOwn(SCENERY, name)) return null;
  const [pw, ph, base, origin] = SCENERY[name]!;
  const width = tree ? base * (variant === 4 ? 1.18 : variant === 1 ? 0.94 : 1) : base;
  return {
    name,
    width,
    height: (width * ph) / pw,
    origin,
    flip: tree && Math.abs(Math.round(x * 1.5 + y)) % 5 === 0,
  };
}
