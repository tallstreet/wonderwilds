import { ART_BASE, CLUB, type ClubEntity } from './content.ts';
import { AREAS, WORLD_WIDTH, WORLD_HEIGHT, type Area } from './world-map.ts';
import { ground } from './world-ground.ts';
import { art } from './world-art.ts';
import { FLOOR_PROPS, sceneryFor, harvestFor } from './world-scenery.ts';

const postcards = new Map<string, Promise<string>>();
const images = new Map<string, Promise<HTMLImageElement | null>>();

type Drawable = { depth: number; draw(ctx: CanvasRenderingContext2D): void };

function imageFor(path: string) {
  if (!images.has(path)) {
    const loading = new Promise<HTMLImageElement | null>((resolve) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = () => resolve(null);
      image.src = ART_BASE + path;
    });
    images.set(path, loading);
  }
  return images.get(path)!;
}

async function drawables(
  spec: ClubEntity | { kind: string; x: number; y: number; variant?: number },
): Promise<Drawable[]> {
  const { x, y, kind } = spec,
    variant = 'variant' in spec ? (spec.variant ?? 0) : 0;
  const landmark = sceneryFor(spec);
  if (landmark) {
    const image = await imageFor('scenery/' + landmark.name + '.webp');
    if (image) {
      const { width, height, origin, flip } = landmark;
      return [
        {
          depth: y - 0.55,
          draw(ctx) {
            ctx.fillStyle = 'rgba(43,107,84,.187)';
            ctx.beginPath();
            ctx.ellipse(
              x + width * 0.035,
              y + 0.3,
              (width * 0.79 * 7.8) / 18,
              Math.max(3.8, width * 0.125) / 3,
              0,
              0,
              Math.PI * 2,
            );
            ctx.fill();
          },
        },
        {
          depth: y,
          draw(ctx) {
            ctx.save();
            ctx.translate(x, y);
            if (flip) ctx.scale(-1, 1);
            ctx.drawImage(image, -width / 2, -height * origin, width, height);
            ctx.restore();
          },
        },
      ];
    }
  }
  const harvest = 'id' in spec ? harvestFor(spec, CLUB.items) : null;
  if (harvest) {
    const image = await imageFor('harvest-' + harvest + '.png');
    if (image) return [{ depth: y, draw: (ctx) => ctx.drawImage(image, x - 12, y - 23, 24, 23) }];
  }
  const asset = art(kind, variant);
  return [
    {
      depth: FLOOR_PROPS.has(kind) ? -80 : y,
      draw: (ctx) =>
        ctx.drawImage(asset.canvas, x - asset.ox, y - asset.oy, asset.width, asset.height),
    },
  ];
}

async function render(area: Area) {
  const canvas = document.createElement('canvas');
  // Two samples per map unit keep guide cards sharp on high-density displays.
  canvas.width = WORLD_WIDTH * 2;
  canvas.height = WORLD_HEIGHT * 2;
  const ctx = canvas.getContext('2d')!;
  ctx.scale(2, 2);
  ctx.imageSmoothingEnabled = true;
  ctx.drawImage(ground(area.id), 0, 0, WORLD_WIDTH, WORLD_HEIGHT);
  const scenery = [...area.props, ...area.entities.filter((entity) => entity.kind !== 'person')];
  const layers = (await Promise.all(scenery.map(drawables))).flat();
  for (const layer of layers.sort((a, b) => a.depth - b.depth)) layer.draw(ctx);
  return canvas.toDataURL('image/webp', 0.9);
}

export async function scenePostcard(sceneId: string) {
  const area = AREAS[sceneId];
  if (!area) throw new Error('Unknown scene ' + sceneId);
  if (!postcards.has(sceneId)) {
    const pending = render(area).catch((error) => {
      postcards.delete(sceneId);
      throw error;
    });
    postcards.set(sceneId, pending);
  }
  return postcards.get(sceneId)!;
}
