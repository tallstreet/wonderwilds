import Phaser from 'phaser';
import {
  AREAS,
  WORLD_WIDTH,
  WORLD_HEIGHT,
  canWalk,
  waterDepth,
  randomGenerator,
  interactionReach as reach,
  type Area,
} from './world-map.ts';
import { art, marker } from './world-art.ts';
import { ground } from './world-ground.ts';
import { painting, pawShape } from './world-paint.ts';
import { clearStep, nearestWalkable, routeTo } from './world-walking.ts';
import {
  SCENERY,
  FLOOR_PROPS,
  CROWNED_FORMS,
  SHORTCUT_SPRITES,
  PROP_SPRITES,
  resolveCompanionForm,
  shortcutTextureKey,
  sceneryFor,
  harvestFor,
  type CompanionSpriteForm,
} from './world-scenery.ts';
import { ART_BASE, CLUB, SCENES } from './content.ts';
import type { ClubEntity } from './content.ts';
import {
  parseShortcutEntityId,
  sceneShortcuts,
  shortcutKey,
  shortcutLabel,
  shortcutToEntity,
} from './hm-world.ts';
import { IDLE_ANTIC_DELAY_MS, computeIdlePose } from './idle-antics.ts';
import type { RemoteExplorer } from './presence.ts';
import type { SecretHotspot } from './secrets.ts';

const COMPANIONS = CLUB.companions;
const companionArt = (id: string) => COMPANIONS[id]?.art || id;
const CAT_ART = new Set(Object.keys(COMPANIONS).map(companionArt));
const PLAYER_ART = CLUB.playerSprite || 'player';
const STAGES = CLUB.stages.map((stage) => stage.name);
const KEYS: Record<string, [number, number]> = {
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  KeyW: [0, -1],
  KeyS: [0, 1],
  KeyA: [-1, 0],
  KeyD: [1, 0],
};
const DIRECTIONS: Record<string, [number, number]> = {
  up: [0, -1],
  north: [0, -1],
  down: [0, 1],
  south: [0, 1],
  left: [-1, 0],
  west: [-1, 0],
  right: [1, 0],
  east: [1, 0],
};

type Point = { x: number; y: number };
type Resident = ClubEntity & {
  image: Phaser.GameObjects.Image | null;
  shadow: Phaser.GameObjects.Image | null;
};
type RemoteActor = {
  profileId: string;
  name: string;
  foot: Point;
  target: Point;
  path: Point[];
  facing: string;
  stepTime: number;
  moving: boolean;
  image: Phaser.GameObjects.Image | null;
  shadow: Phaser.GameObjects.Image | null;
  label: Phaser.GameObjects.Text | null;
};

interface WorldOptions {
  initial?: { area?: string; position?: Point | null; arrivalFrom?: string | null };
  companion?: string;
  stage?: string;
  form?: string;
  speedMultiplier?: number;
  partner?: string | null;
  partnerStage?: string | null;
  partnerForm?: string | null;
  collected?: string[];
  unlockedShortcuts?: string[];
  objective?: string | string[] | null;
  onMove?(point: { area: string; x: number; y: number }): void;
  onWalkTarget?(target: {
    area: string;
    x: number;
    y: number;
    targetX: number;
    targetY: number;
    facing: string;
  }): void;
  onNear?(near: { id: string; label: string } | null): void;
  onReady?(): void;
  onInteract?(id: string): void;
  onSecretInspect?(scene: string, secretId: string): void;
}
export interface ClubWorld {
  ready: Promise<void>;
  setArea(id: string, position?: { from?: string } | Point): void;
  setCompanion(id: string, growth?: string, form?: string): void;
  setSpeedMultiplier?(multiplier: number): void;
  setPartner(id: string | null, growth?: string | null, form?: string | null): void;
  setCollected(ids: string[] | undefined): void;
  setUnlockedShortcuts(ids: string[] | undefined): void;
  setObjective(id: string | string[] | null): void;
  setSecretHotspots(hotspots: SecretHotspot[]): void;
  setRemoteExplorers(explorers: RemoteExplorer[]): void;
  upsertRemoteExplorer(explorer: RemoteExplorer): void;
  removeRemoteExplorer(profileId: string): void;
  setPaused(value: boolean): void;
  interact(): void;
  walkToEntity(id: string): boolean;
  move(direction: string): void;
  focus(): void;
  getPosition(): { area: string; x: number; y: number };
  destroy(): void;
}

function isResource(entity: ClubEntity) {
  return Boolean(harvestFor(entity, CLUB.items));
}

function isResident(entity: ClubEntity) {
  return entity.kind === 'person';
}

function residentSprite(entity: ClubEntity) {
  return entity.sprite || companionArt(entity.id);
}

function campFriend(entity: ClubEntity) {
  return entity.friend || entity.companion || entity.id;
}

function facingTexture(
  scene: Phaser.Scene,
  stem: string,
  facing: string,
  form: CompanionSpriteForm = 'rookie',
) {
  const suffix = facing === 'up' ? '-back' : facing === 'left' || facing === 'right' ? '-side' : '';
  if (form !== 'rookie') {
    const crownedKey = 'actor-' + stem + '-' + form + suffix;
    if (scene.textures.exists(crownedKey)) return crownedKey;
    const crownedFrontKey = 'actor-' + stem + '-' + form;
    if (scene.textures.exists(crownedFrontKey)) return crownedFrontKey;
  }
  return scene.textures.exists('actor-' + stem + suffix)
    ? 'actor-' + stem + suffix
    : actorTexture(scene, stem);
}

function hasCrownedTexture(scene: Phaser.Scene, stem: string, form: CompanionSpriteForm) {
  return form !== 'rookie' && scene.textures.exists('actor-' + stem + '-' + form);
}

function finitePoint(point: unknown): point is Point {
  return (
    typeof point === 'object' &&
    point !== null &&
    Number.isFinite((point as Point).x) &&
    Number.isFinite((point as Point).y)
  );
}

const FX_SIZE: Record<string, [number, number]> = {
  'foot-shadow': [18, 6],
  destination: [17, 9],
  ripple: [13, 5],
  petal: [4, 3],
  smoke: [8, 7],
  'badge-scout': [8, 7],
  'badge-guardian': [12, 10],
  'badge-keepsake': [9, 8],
  'friend-camp': [17, 22],
};

function fx(scene: Phaser.Scene, x: number, y: number, name: string) {
  return scene.add.image(x, y, name).setDisplaySize(...FX_SIZE[name]!);
}

function utilityTextures(scene: Phaser.Scene) {
  function make(name: string, draw: (g: ReturnType<typeof painting>) => void) {
    if (scene.textures.exists(name)) return;
    const g = painting(...FX_SIZE[name]!);
    draw(g);
    scene.textures.addCanvas(name, g.canvas);
  }
  make('foot-shadow', (g) => g.ellipse(9, 3, 7.8, 2, 'rgba(43,107,84,.22)'));
  make('destination', (g) => g.ellipse(8.5, 4.5, 6.9, 2.9, null, '#fff0ab', 0.8));
  make('ripple', (g) => {
    g.line('M.9 1.3Q6.2 4 12.1 1.1', '#c3f3df', 0.72);
  });
  make('petal', (g) => g.ellipse(2, 1.5, 1.5, 0.65, '#ffdfae', null, 0, -0.42));
  make('smoke', (g) => {
    g.path(
      'M.8 4.6Q.2 2.7 2.3 2.5Q3-.1 5.2 1.4Q7.4 1.6 7.2 3.7Q6.9 5.8 4.7 5.2Q2.8 7 .8 4.6Z',
      '#fff0d6',
    );
  });
  make('badge-scout', (g) => {
    // Scout bandana scarf + star pin
    g.path('M.8 3.1q3.2 2.2 6.4 0l-.9 2.3q-2.3 1.2-4.6 0Z', '#e86f4a', '#7c321c', 0.45);
    g.path(
      'M4 0.3q.4 1.4 1.8 1.6Q4.7 2.6 5 3.9L4 3.2l-1.2.7.1-1.3Q2.1 2.2 1.9 1.8Q3.5 1.7 4 0.3Z',
      '#ffe28b',
      '#b8832c',
      0.3,
    );
  });
  make('badge-guardian', (g) => {
    // Glowing Guardian cloak mantle & starlight aura
    g.ellipse(6, 5.2, 5.2, 4.1, 'rgba(255, 224, 128, 0.28)', '#ffd86b', 0.5);
    g.path('M1.2 4.6q4.8 2.8 9.6 0l-.8 3.8q-4 1.4-8 0Z', '#5e5ce6', '#ffd86b', 0.55);
    g.path('M2.5 2.1l2 1.7L6 1l1.6 2.7L9.5 2.1l-.7 3.8H3.2Z', '#ffdb81', '#b6832f', 0.45);
    g.dot(6, 4.8, 0.7, '#fff2b2');
  });
  make('badge-keepsake', (g) => {
    g.path('M1 3.4q3.5 2.2 7 0l-.8 2.8q-2.7 1.1-5.4 0Z', '#d96b98', '#6f2848', 0.45);
    g.dot(4.5, 4.4, 1.3, '#ffe580');
  });
  make('friend-camp', (g) => {
    g.shadow(8, 20, 6, 1.6);
    g.line('M5.7 19.8V2.8', '#b18c62', 1.3);
    g.path('M6.2 3.7Q8.8 2.8 10.6 4.2q2.4 1.6 5 1v7.4q-2.5 1.1-5.1-.7q-2.1-1.9-4.3-.7Z', '#85bbab');
    pawShape(g, 8.2, 5.5, 0.75, '#fff0bd');
  });
  if (!scene.textures.exists('quest-talk')) scene.textures.addCanvas('quest-talk', marker('talk'));
  if (!scene.textures.exists('pickup-glint'))
    scene.textures.addCanvas('pickup-glint', marker('glint'));
}

function actorTexture(scene: Phaser.Scene, id: string) {
  if (scene.textures.exists('actor-' + id)) return 'actor-' + id;
  // CDN-less local builds normally use the bundled sprite. A soft silhouette also
  // keeps an interrupted asset load interactive.
  const key = 'actor-fallback-' + id;
  if (!scene.textures.exists(key)) {
    const g = painting(24, 28),
      cat = CAT_ART.has(id);
    if (cat) {
      g.path(
        'M3 14Q2.2 8.2 3.7 3.3L9.4 7.8Q12.6 6 15 7.7L21 3.5Q21.8 8.3 20.3 13.2Q22.7 17.3 20.4 21.4Q18.4 23.5 17.8 25.9H7.1L6 22.5Q2 20 3 14Z',
        '#f3a770',
        '#a9775b',
        0.85,
      );
      g.path(
        'M4.3 12Q9 10.5 12.1 12.3Q16.7 10 20 12.6L18.8 16.5Q15.2 18.7 12 15.5Q7.9 18.5 5.2 16Z',
        '#76bca7',
      );
      g.ellipse(8.4, 14.5, 1.1, 1.5, '#465c60');
      g.ellipse(15.6, 14.5, 1.1, 1.5, '#465c60');
    } else {
      g.ellipse(12, 9, 5.8, 6.4, '#eabe94');
      g.path('M6 9q-.8-8.7 6.2-7.8q6.7-1.5 6.3 7.2q-3.8-1.2-4.6-3.3Q10.5 8.5 6 9Z', '#996e56');
      g.rect(6.8, 15.2, 10.8, 9.1, 3.3, '#73b5aa');
      g.rect(7.7, 22.8, 3.4, 3.7, 1.3, '#9b7a5d');
      g.rect(13.8, 22.8, 3.4, 3.7, 1.3, '#9b7a5d');
    }
    scene.textures.addCanvas(key, g.canvas);
  }
  return key;
}

function decorate(
  scene: Phaser.Scene,
  spec: { kind: string; x: number; y: number; variant: number },
) {
  const { kind, x, y, variant } = spec;
  const landmark = sceneryFor(spec);
  if (landmark && scene.textures.exists('illustration-' + landmark.name)) {
    const key = 'illustration-' + landmark.name;
    fx(scene, x + landmark.width * 0.035, y + 0.3, 'foot-shadow')
      .setDisplaySize(landmark.width * 0.79, Math.max(3.8, landmark.width * 0.125))
      .setDepth(y - 0.55)
      .setAlpha(0.85);
    return scene.add
      .image(x, y, key)
      .setDisplaySize(landmark.width, landmark.height)
      .setOrigin(0.5, landmark.origin)
      .setFlipX(landmark.flip)
      .setDepth(y);
  }
  const asset = art(kind, variant),
    key = 'land-' + kind + '-' + variant;
  if (!scene.textures.exists(key)) scene.textures.addCanvas(key, asset.canvas);
  const image = scene.add
    .image(x, y, key)
    .setDisplaySize(asset.width, asset.height)
    .setOrigin(asset.ox / asset.width, asset.oy / asset.height);
  return image.setDepth(FLOOR_PROPS.has(kind) ? -80 : y);
}

function localPosition(area: Area, position: unknown, from?: string | null) {
  if (finitePoint(position)) return nearestWalkable(area, position.x, position.y);
  const where = (from ? area.arrivals?.[from] : undefined) ?? area.spawn;
  return nearestWalkable(area, where[0], where[1]);
}

export function createWorld(parent: string | HTMLElement, options: WorldOptions = {}): ClubWorld {
  const host = typeof parent === 'string' ? document.getElementById(parent)! : parent;
  const initial = options.initial ?? {};
  let area =
    (initial.area && Object.hasOwn(AREAS, initial.area) ? AREAS[initial.area] : undefined) ??
    AREAS[CLUB.startScene]!;
  let foot = localPosition(area, initial.position, initial.arrivalFrom);
  let catId =
    options.companion && Object.hasOwn(COMPANIONS, options.companion)
      ? options.companion
      : CLUB.starterFriend;
  let stage = options.stage ?? STAGES[0]!;
  let companionForm = options.form ?? '';
  let speedMultiplier = options.speedMultiplier ?? 1;
  let partnerId: string | null =
    options.partner && Object.hasOwn(COMPANIONS, options.partner) && options.partner !== catId
      ? options.partner
      : null;
  let partnerStage = options.partnerStage ?? STAGES[0]!;
  let partnerForm = options.partnerForm ?? '';
  let collected = new Set(options.collected ?? []);
  let unlockedShortcuts = new Set(options.unlockedShortcuts ?? []);
  let objective = options.objective ?? null;
  let paused = false,
    destroyed = false,
    scene: Phaser.Scene | null = null,
    game: Phaser.Game | null = null,
    resizeObserver: ResizeObserver | null = null;
  let pressed = new Set<string>(),
    path: Point[] = [],
    target: Resident | null = null;
  const attachScene = (value: Phaser.Scene) => {
    scene = value;
  };
  let player: Phaser.GameObjects.Image | null = null,
    companion: Phaser.GameObjects.Image | null = null,
    partner: Phaser.GameObjects.Image | null = null,
    playerShadow: Phaser.GameObjects.Image | null = null,
    catShadow: Phaser.GameObjects.Image | null = null,
    partnerShadow: Phaser.GameObjects.Image | null = null,
    badge: Phaser.GameObjects.Image | null = null,
    partnerBadge: Phaser.GameObjects.Image | null = null,
    idleBubble: Phaser.GameObjects.Text | null = null,
    waypoint: Phaser.GameObjects.Image | null = null;
  let residents: Resident[] = [],
    glints: { image: Phaser.GameObjects.Image; phase: number }[] = [],
    secretHotspots: SecretHotspot[] = [],
    secretMarkers: { image: Phaser.GameObjects.Image; spot: SecretHotspot }[] = [],
    ambient: {
      image: Phaser.GameObjects.Image;
      x: number;
      y: number;
      phase: number;
      duration: number;
      type: string;
    }[] = [],
    questMarkers: { image: Phaser.GameObjects.Image; y: number; id: string }[] = [];
  let catFoot: Point = { ...foot },
    partnerFoot: Point = { ...foot },
    breadcrumbs: Point[] = [],
    facing = 'down',
    catFacing = 'down',
    partnerFacing = 'down',
    stepTime = 0,
    idleTime = 0;
  let lastReported: { area: string; x: number; y: number } | null = null,
    lastNear: string | null = null,
    wasMoving = false,
    lastWalkEmitAt = 0;
  const remoteActors = new Map<string, RemoteActor>();
  const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
  let resolveReady!: () => void;
  const ready = new Promise<void>((resolve) => {
    resolveReady = resolve;
  });

  function reportPosition() {
    const point = { area: area.id, x: Math.round(foot.x), y: Math.round(foot.y) };
    if (
      lastReported &&
      lastReported.area === point.area &&
      lastReported.x === point.x &&
      lastReported.y === point.y
    )
      return;
    lastReported = point;
    options.onMove?.(point);
  }
  function reportWalkTarget(targetX: number, targetY: number, dir = facing) {
    lastWalkEmitAt = performance.now();
    options.onWalkTarget?.({
      area: area.id,
      x: foot.x,
      y: foot.y,
      targetX,
      targetY,
      facing: dir,
    });
  }
  function destroyRemoteObjects(actor: RemoteActor) {
    actor.image?.destroy();
    actor.shadow?.destroy();
    actor.label?.destroy();
    actor.image = null;
    actor.shadow = null;
    actor.label = null;
  }
  function mountRemoteActor(actor: RemoteActor) {
    if (!scene || destroyed) return;
    destroyRemoteObjects(actor);
    actor.shadow = fx(scene, actor.foot.x, actor.foot.y, 'foot-shadow').setOrigin(0.5, 0.55);
    actor.image = scene.add.image(actor.foot.x, actor.foot.y, actorTexture(scene, PLAYER_ART));
    actor.label = scene.add
      .text(actor.foot.x, actor.foot.y - 30, actor.name, {
        fontFamily: 'system-ui, -apple-system, sans-serif',
        fontSize: '24px',
        fontStyle: '700',
        color: '#1f3b30',
        backgroundColor: 'rgba(244, 255, 234, 0.92)',
        padding: { x: 8, y: 3 },
      })
      .setScale(0.2)
      .setOrigin(0.5, 1);
    syncRemoteActor(actor);
  }
  function syncRemoteActor(actor: RemoteActor) {
    if (!scene || !actor.image || !actor.shadow || !actor.label) return;
    const jump =
      !reducedMotion && actor.moving ? Math.abs(Math.sin(actor.stepTime * 0.016)) * 0.67 : 0;
    const key = facingTexture(scene, PLAYER_ART, actor.facing);
    if (actor.image.texture.key !== key) actor.image.setTexture(key);
    actor.image
      .setDisplaySize(24, 28)
      .setOrigin(0.5, 0.96)
      .setFlipX(actor.facing === 'left')
      .setPosition(actor.foot.x, actor.foot.y - jump)
      .setDepth(actor.foot.y + 0.14);
    actor.shadow.setPosition(actor.foot.x, actor.foot.y).setDepth(actor.foot.y - 0.36);
    actor.label
      .setText(actor.name)
      .setPosition(actor.foot.x, actor.foot.y - 30 - jump)
      .setDepth(actor.foot.y + 0.5);
  }
  function stepRemoteActors(dt: number) {
    if (!scene || destroyed || remoteActors.size === 0) return;
    const speed = (60 * Math.min(dt, 80)) / 1000;
    for (const actor of remoteActors.values()) {
      if (!actor.image) mountRemoteActor(actor);
      let moved = false;
      if (actor.path.length > 0) {
        const next = actor.path[0]!;
        const dx = next.x - actor.foot.x;
        const dy = next.y - actor.foot.y;
        const dist = Math.hypot(dx, dy);
        if (dist <= 0.25) {
          actor.foot = { ...next };
          actor.path.shift();
          moved = actor.path.length > 0;
        } else {
          const step = Math.min(dist, speed);
          actor.foot = {
            x: actor.foot.x + (dx / dist) * step,
            y: actor.foot.y + (dy / dist) * step,
          };
          actor.facing =
            Math.abs(dx) >= Math.abs(dy) ? (dx < 0 ? 'left' : 'right') : dy < 0 ? 'up' : 'down';
          actor.stepTime += dt;
          moved = true;
          if (Math.hypot(actor.foot.x - next.x, actor.foot.y - next.y) < 0.25) {
            actor.foot = { ...next };
            actor.path.shift();
          }
        }
      }
      const changed = moved || actor.moving;
      actor.moving = moved;
      if (changed) syncRemoteActor(actor);
    }
  }
  function applyRemoteExplorer(explorer: RemoteExplorer) {
    const start = nearestWalkable(area, explorer.x, explorer.y);
    const goal = nearestWalkable(area, explorer.targetX, explorer.targetY);
    const existing = remoteActors.get(explorer.profileId);
    if (existing) {
      existing.name = explorer.name;
      existing.target = goal;
      if (Math.hypot(existing.foot.x - start.x, existing.foot.y - start.y) > 90) {
        existing.foot = start;
      }
      const nextPath =
        Math.hypot(goal.x - existing.foot.x, goal.y - existing.foot.y) > 0.5
          ? routeTo(area, existing.foot, goal)
          : [];
      existing.path =
        nextPath.length > 0
          ? nextPath
          : Math.hypot(goal.x - existing.foot.x, goal.y - existing.foot.y) > 0.5
            ? [goal]
            : [];
      if (existing.path.length === 0) existing.facing = explorer.facing || existing.facing;
      if (scene && !existing.image) mountRemoteActor(existing);
      else syncRemoteActor(existing);
      return;
    }
    const nextPath =
      Math.hypot(goal.x - start.x, goal.y - start.y) > 0.5 ? routeTo(area, start, goal) : [];
    const actor: RemoteActor = {
      profileId: explorer.profileId,
      name: explorer.name,
      foot: start,
      target: goal,
      path:
        nextPath.length > 0
          ? nextPath
          : Math.hypot(goal.x - start.x, goal.y - start.y) > 0.5
            ? [goal]
            : [],
      facing: explorer.facing || 'down',
      stepTime: 0,
      moving: false,
      image: null,
      shadow: null,
      label: null,
    };
    remoteActors.set(explorer.profileId, actor);
    if (scene) mountRemoteActor(actor);
  }
  function label(e: ClubEntity) {
    if (isResident(e) && campFriend(e) === catId)
      return 'Visit ' + (e.name || COMPANIONS[catId]!.name) + '’s camp';
    return e.label ?? '';
  }
  function nearby() {
    let best: Resident | null = null,
      dist = Infinity;
    for (const e of residents) {
      if (isResource(e) && collected.has(e.id)) continue;
      const d = Math.hypot(e.x - foot.x, e.y - foot.y);
      if (d <= reach(e) && d < dist) {
        best = e;
        dist = d;
      }
    }
    return best;
  }
  function nearbySecret(): SecretHotspot | null {
    let best: SecretHotspot | null = null,
      bestDist = Infinity;
    for (const spot of secretHotspots) {
      if (spot.scene !== area.id) continue;
      const dist = Math.hypot(foot.x - spot.x, foot.y - spot.y);
      if (dist <= spot.radius && dist < bestDist) {
        best = spot;
        bestDist = dist;
      }
    }
    return best;
  }
  function reportNear() {
    const e = nearby();
    if (e) {
      const next = e.id + ' ' + label(e);
      if (next === lastNear) return;
      lastNear = next;
      options.onNear?.({ id: e.id, label: label(e) });
      return;
    }
    const spot = nearbySecret();
    const next = spot ? `secret:${spot.secretId} ${spot.label}` : '';
    if (next === lastNear) return;
    lastNear = next;
    options.onNear?.(spot ? { id: `secret:${spot.secretId}`, label: spot.label } : null);
  }
  function sendInteract(e: Resident | null) {
    if (!e || paused || destroyed) return;
    const hadWalk = wasMoving || path.length > 0;
    path = [];
    target = null;
    wasMoving = false;
    reportPosition();
    if (hadWalk) reportWalkTarget(foot.x, foot.y, facing);
    options.onInteract?.(e.id);
  }
  function clearWalk() {
    pressed.clear();
    const hadWalk = wasMoving || path.length > 0;
    path = [];
    target = null;
    if (waypoint) waypoint.setVisible(false);
    if (hadWalk) {
      wasMoving = false;
      reportPosition();
      reportWalkTarget(foot.x, foot.y, facing);
    }
  }
  function selectAt(x: number, y: number) {
    const bubble = questMarkers.find(
      (m) => Math.abs(x - m.image.x) <= 7 && y >= m.image.y - 13 && y <= m.image.y + 1,
    );
    if (bubble) return residents.find((e) => e.id === bubble.id) ?? null;
    let best: Resident | null = null,
      bestDistance = Infinity;
    for (const e of residents) {
      if (isResource(e) && collected.has(e.id)) continue;
      const person = isResident(e),
        ry = person ? 24 : 13,
        rx = person ? 12 : isResource(e) ? 11 : 13;
      if (Math.abs(e.x - x) > rx || y < e.y - ry - (e.id === objective ? 8 : 0) || y > e.y + 4)
        continue;
      const dist = Math.hypot(x - e.x, (y - (e.y - ry * 0.45)) * 0.75);
      if (dist < bestDistance) {
        best = e;
        bestDistance = dist;
      }
    }
    return best;
  }
  function walkTo(x: number, y: number, e: Resident | null = null) {
    if (paused || destroyed || !scene) return false;
    pressed.clear();
    if (e && Math.hypot(e.x - foot.x, e.y - foot.y) <= reach(e)) {
      sendInteract(e);
      return true;
    }
    const goal = e ? { x: e.x, y: e.y + 7 } : { x, y };
    path = routeTo(area, foot, goal);
    const end = path.at(-1);
    if (!end || (e && Math.hypot(end.x - e.x, end.y - e.y) > reach(e))) {
      path = [];
      target = null;
      waypoint?.setVisible(false);
      return false;
    }
    target = e;
    waypoint?.setPosition(end.x, end.y).setVisible(true).setAlpha(0.95);
    const dx = end.x - foot.x,
      dy = end.y - foot.y;
    const nextFacing =
      Math.hypot(dx, dy) > 0.1
        ? Math.abs(dx) >= Math.abs(dy)
          ? dx < 0
            ? 'left'
            : 'right'
          : dy < 0
            ? 'up'
            : 'down'
        : facing;
    reportWalkTarget(end.x, end.y, nextFacing);
    return true;
  }
  function use() {
    if (paused || !scene || destroyed) return;
    const nearEntity = nearby();
    if (nearEntity) {
      sendInteract(nearEntity);
      return;
    }
    const spot = nearbySecret();
    if (spot) options.onSecretInspect?.(spot.scene, spot.secretId);
  }
  function renderSecretMarkers() {
    secretMarkers.forEach(({ image }) => image.destroy());
    secretMarkers = [];
    if (!scene) return;
    for (const spot of secretHotspots) {
      if (spot.scene !== area.id) continue;
      const image = scene.add
        .image(spot.x, spot.y - 6, 'pickup-glint')
        .setDisplaySize(spot.kind === 'starlight' ? 11 : 7, spot.kind === 'starlight' ? 11 : 7)
        .setAlpha(spot.kind === 'starlight' ? 0.85 : 0.45)
        .setDepth(spot.y + 0.4);
      if (spot.kind === 'starlight') image.setTint(0xd8c8ff);
      secretMarkers.push({ image, spot });
    }
  }
  function setObjectiveMarkers() {
    questMarkers.forEach((m) => m.image.destroy());
    questMarkers = [];
    const wanted = new Set(Array.isArray(objective) ? objective : objective ? [objective] : []);
    for (const e of residents) {
      if (!wanted.has(e.id) || collected.has(e.id)) continue;
      const isPerson = isResident(e);
      const y = e.y - (isPerson && !CAT_ART.has(residentSprite(e)) ? 32 : 23);
      const image = scene!.add
        .image(e.x + (isPerson ? 2 : 0), y, 'quest-talk')
        .setDisplaySize(13, 13)
        .setOrigin(0.5, 1)
        .setDepth(e.y + 0.6);
      questMarkers.push({ image, y, id: e.id });
    }
  }
  function updateResidentImages() {
    if (!scene) return;
    glints.forEach(({ image }) => image.destroy());
    glints = [];
    for (const e of residents) {
      if (e.image) e.image.destroy();
      if (e.shadow) e.shadow.destroy();
      e.shadow = null;
      if (isResident(e)) {
        const campId = campFriend(e);
        const atCamp = campId === catId || (partnerId !== null && campId === partnerId);
        if (!atCamp)
          e.shadow = fx(scene, e.x, e.y, 'foot-shadow')
            .setDepth(e.y - 0.4)
            .setOrigin(0.5, 0.55);
        e.image = (
          atCamp
            ? fx(scene, e.x, e.y, 'friend-camp')
            : scene.add.image(e.x, e.y, actorTexture(scene, residentSprite(e)))
        )
          .setOrigin(0.5, atCamp ? 0.88 : 0.96)
          .setDepth(e.y + 0.1);
        if (!atCamp)
          e.image.setDisplaySize(
            CAT_ART.has(residentSprite(e)) ? 17 : 24,
            CAT_ART.has(residentSprite(e)) ? 20 : 28,
          );
      } else if (e.kind.startsWith('shortcut-')) {
        const scId = parseShortcutEntityId(e.id);
        const unlocked = Boolean(scId && unlockedShortcuts.has(shortcutKey(area.id, scId)));
        const shortcutTex = shortcutTextureKey(e.kind, unlocked);
        e.image =
          shortcutTex && scene.textures.exists(shortcutTex)
            ? scene.add
                .image(e.x, e.y, shortcutTex)
                .setDisplaySize(32, 30)
                .setOrigin(0.5, 0.94)
                .setDepth(e.y)
            : decorate(scene, { kind: e.kind, x: e.x, y: e.y, variant: unlocked ? 1 : 0 });
        const image = scene.add
          .image(e.x + 5, e.y - 16, 'pickup-glint')
          .setDisplaySize(unlocked ? 10 : 8, unlocked ? 10 : 8)
          .setOrigin(0.5)
          .setDepth(e.y + 0.3)
          .setAlpha(0);
        glints.push({ image, phase: e.x * 0.025 + e.y * 0.019 });
      } else {
        const resource = isResource(e),
          picked = resource && collected.has(e.id);
        const harvestKey = resource
          ? 'harvest-' + harvestFor(e, CLUB.items) + (picked ? '-picked' : '')
          : null;
        e.image =
          resource && harvestKey && scene.textures.exists(harvestKey)
            ? scene.add
                .image(e.x, e.y, harvestKey)
                .setDisplaySize(24, 23)
                .setOrigin(0.5, 1)
                .setDepth(e.y)
            : PROP_SPRITES.has(e.kind) && scene.textures.exists(e.kind)
              ? scene.add
                  .image(e.x, e.y, e.kind)
                  .setDisplaySize(32, 30)
                  .setOrigin(0.5, 0.94)
                  .setDepth(e.y)
              : decorate(scene, { kind: e.kind, x: e.x, y: e.y, variant: picked ? 1 : 0 });
        if (resource && !picked) {
          const image = scene.add
            .image(e.x + 5, e.y - 15, 'pickup-glint')
            .setDisplaySize(9, 9)
            .setOrigin(0.5)
            .setDepth(e.y + 0.3)
            .setAlpha(0);
          glints.push({ image, phase: e.x * 0.031 + e.y * 0.015 });
        }
      }
    }
    setObjectiveMarkers();
    reportNear();
  }
  function updateCat() {
    if (!scene || !companion) return;
    const stem = companionArt(catId);
    const effectiveForm = resolveCompanionForm(stage, companionForm, STAGES);
    companion.setTexture(facingTexture(scene, stem, catFacing, effectiveForm)).setOrigin(0.5, 0.96);
    const rank = Math.max(0, STAGES.indexOf(stage));
    const height = 15 + Math.min(2, rank);
    companion.setDisplaySize((height * 24) / 28, height);
    if (badge) badge.destroy();
    const badgeTexture = hasCrownedTexture(scene, stem, effectiveForm)
      ? null
      : effectiveForm === 'keepsake'
        ? 'badge-keepsake'
        : effectiveForm === 'guardian'
          ? 'badge-guardian'
          : effectiveForm === 'scout'
            ? 'badge-scout'
            : null;
    badge = badgeTexture ? fx(scene, catFoot.x, catFoot.y - 19, badgeTexture).setOrigin(0.5) : null;
    updateResidentImages();
  }
  function updatePartner() {
    if (!scene) return;
    if (!partnerId) {
      partner?.destroy();
      partnerShadow?.destroy();
      partnerBadge?.destroy();
      partner = null;
      partnerShadow = null;
      partnerBadge = null;
      updateResidentImages();
      return;
    }
    const stem = companionArt(partnerId);
    const effectiveForm = resolveCompanionForm(partnerStage, partnerForm, STAGES);
    if (!partnerShadow) {
      partnerShadow = fx(scene, partnerFoot.x, partnerFoot.y, 'foot-shadow')
        .setOrigin(0.5, 0.55)
        .setDisplaySize(9.5, 3.3);
    }
    if (!partner) {
      partner = scene.add.image(
        partnerFoot.x,
        partnerFoot.y,
        facingTexture(scene, stem, partnerFacing, effectiveForm),
      );
    }
    partner
      .setTexture(facingTexture(scene, stem, partnerFacing, effectiveForm))
      .setOrigin(0.5, 0.96);
    const rank = Math.max(0, STAGES.indexOf(partnerStage));
    const height = 15 + Math.min(2, rank);
    partner.setDisplaySize((height * 24) / 28, height);
    if (partnerBadge) partnerBadge.destroy();
    const partnerBadgeTexture = hasCrownedTexture(scene, stem, effectiveForm)
      ? null
      : effectiveForm === 'keepsake'
        ? 'badge-keepsake'
        : effectiveForm === 'guardian'
          ? 'badge-guardian'
          : effectiveForm === 'scout'
            ? 'badge-scout'
            : null;
    partnerBadge = partnerBadgeTexture
      ? fx(scene, partnerFoot.x, partnerFoot.y - 19, partnerBadgeTexture).setOrigin(0.5)
      : null;
    updateResidentImages();
  }
  function makeAmbient() {
    const rand = randomGenerator(area.seed + 30);
    const waterSpots: [number, number][] = [];
    for (let n = 0; n < 350 && waterSpots.length < 9; n++) {
      const x = Math.floor(rand() * (WORLD_WIDTH - 15)),
        y = Math.floor(rand() * WORLD_HEIGHT);
      if (
        waterDepth(area.id, x, y) > 9 &&
        waterDepth(area.id, x + 7, y) > 6 &&
        !area.bridges.some(
          ([a, b, w, h]) => x > a - 8 && x < a + w + 8 && y > b - 6 && y < b + h + 6,
        )
      ) {
        waterSpots.push([x, y]);
      }
    }
    for (const [x, y] of waterSpots) {
      const image = fx(scene!, x, y, 'ripple').setDepth(-87).setAlpha(0);
      ambient.push({ image, x, y, phase: rand() * 8, duration: 3 + rand() * 3, type: 'water' });
    }
    for (const cottage of area.props.filter((prop) => prop.kind === 'cottage')) {
      const x = cottage.x - 16.2,
        y = cottage.y - 63.2;
      for (let i = 0; i < 2; i++) {
        const image = fx(scene!, x, y, 'smoke')
          .setDepth(y + 3)
          .setAlpha(0);
        ambient.push({ image, x, y, phase: i * 2 + 0.2, duration: 4, type: 'smoke' });
      }
    }
    for (let n = 0; n < 5; n++) {
      const x = 15 + rand() * (WORLD_WIDTH - 30),
        y = 25 + rand() * (WORLD_HEIGHT - 60);
      const image = fx(scene!, x, y, 'petal').setDepth(260).setAlpha(0);
      ambient.push({ image, x, y, phase: n * 1.78, duration: 7 + rand() * 4, type: 'petal' });
    }
  }
  function sortActors(moving = false) {
    if (!player || !scene) return;
    const jump = !reducedMotion && moving ? Math.abs(Math.sin(stepTime * 0.016)) * 0.67 : 0;
    const playerKey = facingTexture(scene, PLAYER_ART, facing);
    if (player.texture.key !== playerKey) player.setTexture(playerKey);
    player
      .setDisplaySize(24, 28)
      .setOrigin(0.5, 0.96)
      .setFlipX(facing === 'left')
      .setPosition(foot.x, foot.y - jump)
      .setDepth(foot.y + 0.15);
    playerShadow!.setPosition(foot.x, foot.y).setDepth(foot.y - 0.35);
    const idlePose = moving ? null : computeIdlePose(catId, idleTime, reducedMotion);
    const cy =
      catFoot.y -
      (moving && !reducedMotion ? Math.abs(Math.sin(stepTime * 0.02 + 1.5)) * 0.55 : 0) +
      (idlePose?.active ? idlePose.dy : 0);
    const cx = catFoot.x + (idlePose?.active ? idlePose.dx : 0);
    const effectiveCatForm = resolveCompanionForm(stage, companionForm, STAGES);
    const companionKey = facingTexture(scene, companionArt(catId), catFacing, effectiveCatForm);
    if (companion!.texture.key !== companionKey) companion!.setTexture(companionKey);
    const catBaseHeight = STAGES.indexOf(stage) > 1 ? 18 : 16;
    const catBaseWidth = (catBaseHeight * 24) / 28;
    companion!
      .setDisplaySize(
        catBaseWidth * (idlePose?.active ? idlePose.scaleX : 1),
        catBaseHeight * (idlePose?.active ? idlePose.scaleY : 1),
      )
      .setRotation(idlePose?.active ? idlePose.rotation : 0)
      .setPosition(cx, cy)
      .setFlipX(
        idlePose?.active && idlePose.flipOverride !== undefined
          ? idlePose.flipOverride
          : catFacing === 'left',
      )
      .setDepth(catFoot.y + 0.12);
    catShadow!.setPosition(cx, catFoot.y).setDepth(catFoot.y - 0.4);
    if (idleBubble) {
      if (idlePose?.active && idlePose.bubble) {
        idleBubble
          .setText(idlePose.bubble.text)
          .setColor(idlePose.bubble.color)
          .setAlpha(idlePose.bubble.alpha)
          .setPosition(cx + idlePose.bubble.dx, cy + idlePose.bubble.dy)
          .setDepth(catFoot.y + 0.5)
          .setVisible(true);
      } else {
        idleBubble.setVisible(false);
      }
    }
    if (badge)
      badge
        .setPosition(
          cx + (catFacing === 'left' ? -5 : 5),
          cy - (STAGES.indexOf(stage) > 1 ? 14 : 12),
        )
        .setDepth(catFoot.y + 0.2);
    if (partner && partnerShadow && partnerId) {
      const py =
        partnerFoot.y -
        (moving && !reducedMotion ? Math.abs(Math.sin(stepTime * 0.02 + 3.0)) * 0.55 : 0);
      const effectivePartnerForm = resolveCompanionForm(partnerStage, partnerForm, STAGES);
      const partnerKey = facingTexture(
        scene,
        companionArt(partnerId),
        partnerFacing,
        effectivePartnerForm,
      );
      if (partner.texture.key !== partnerKey) partner.setTexture(partnerKey);
      partner
        .setPosition(partnerFoot.x, py)
        .setFlipX(partnerFacing === 'left')
        .setDepth(partnerFoot.y + 0.11);
      partnerShadow.setPosition(partnerFoot.x, partnerFoot.y).setDepth(partnerFoot.y - 0.41);
      if (partnerBadge)
        partnerBadge
          .setPosition(
            partnerFoot.x + (partnerFacing === 'left' ? -5 : 5),
            py - (STAGES.indexOf(partnerStage) > 1 ? 14 : 12),
          )
          .setDepth(partnerFoot.y + 0.19);
    }
    scene.cameras.main.centerOn(foot.x, foot.y);
  }
  function buildLevel(position?: unknown, from?: string) {
    if (!scene) return;
    for (const child of scene.children.list.slice()) child.destroy();
    for (const actor of remoteActors.values()) {
      actor.image = null;
      actor.shadow = null;
      actor.label = null;
    }
    residents = [];
    glints = [];
    secretMarkers = [];
    ambient = [];
    questMarkers = [];
    badge = null;
    partner = null;
    partnerShadow = null;
    partnerBadge = null;
    idleBubble = null;
    idleTime = 0;
    pressed.clear();
    path = [];
    target = null;
    wasMoving = false;
    facing = 'down';
    catFacing = 'down';
    partnerFacing = 'down';
    lastNear = null;
    foot = localPosition(area, position, from);
    lastReported = null;
    const key = 'ground-' + area.id;
    if (!scene.textures.exists(key)) scene.textures.addCanvas(key, ground(area.id));
    scene.game.canvas.setAttribute(
      'aria-label',
      (area.name || area.id) + '. Use arrows or W A S D to walk. Press E or Space to interact.',
    );
    scene.add
      .image(0, 0, key)
      .setDisplaySize(WORLD_WIDTH, WORLD_HEIGHT)
      .setOrigin(0)
      .setDepth(-100);
    for (const p of area.props) decorate(scene, p);
    residents = [
      ...area.entities.map((e) => ({ ...e, image: null, shadow: null })),
      ...sceneShortcuts(area).map((sc) => ({
        ...shortcutToEntity(sc, unlockedShortcuts.has(shortcutKey(area.id, sc.id))),
        image: null,
        shadow: null,
      })),
    ];
    let beside = { x: foot.x + 15, y: foot.y + 7 };
    if (!clearStep(area, foot.x, foot.y, beside.x, beside.y))
      beside = { x: foot.x - 13, y: foot.y + 5 };
    catFoot = nearestWalkable(area, beside.x, beside.y);
    let partnerBeside = { x: catFoot.x + 13, y: catFoot.y + 4 };
    if (!clearStep(area, catFoot.x, catFoot.y, partnerBeside.x, partnerBeside.y))
      partnerBeside = { x: catFoot.x - 13, y: catFoot.y + 4 };
    partnerFoot = nearestWalkable(area, partnerBeside.x, partnerBeside.y);
    breadcrumbs = [{ ...partnerFoot }, { ...catFoot }, { ...foot }];
    playerShadow = fx(scene, foot.x, foot.y, 'foot-shadow').setOrigin(0.5, 0.55);
    catShadow = fx(scene, catFoot.x, catFoot.y, 'foot-shadow')
      .setOrigin(0.5, 0.55)
      .setDisplaySize(9.5, 3.3);
    player = scene.add.image(foot.x, foot.y, actorTexture(scene, PLAYER_ART));
    companion = scene.add.image(catFoot.x, catFoot.y, actorTexture(scene, companionArt(catId)));
    idleBubble = scene.add
      .text(catFoot.x, catFoot.y - 16, '', {
        fontFamily: 'system-ui, sans-serif',
        fontSize: '7px',
        fontStyle: 'bold',
        color: '#558357',
        stroke: '#ffffff',
        strokeThickness: 2,
      })
      .setOrigin(0.5, 1)
      .setVisible(false);
    renderSecretMarkers();
    waypoint = fx(scene, 0, 0, 'destination').setDepth(-2).setVisible(false);
    makeAmbient();
    updateCat();
    updatePartner();
    for (const actor of remoteActors.values()) mountRemoteActor(actor);
    sortActors();
    reportNear();
    reportPosition();
  }
  function moveCat() {
    const tail = breadcrumbs[breadcrumbs.length - 1];
    if (!tail || Math.hypot(foot.x - tail.x, foot.y - tail.y) > 0.9) breadcrumbs.push({ ...foot });
    let distance = 0,
      keep = 0,
      foundLead = false,
      foundPartner = false;
    const leadSpacing = 15;
    const partnerSpacing = 30;
    for (let i = breadcrumbs.length - 1; i > 0; i--) {
      const a = breadcrumbs[i]!,
        b = breadcrumbs[i - 1]!,
        segment = Math.hypot(a.x - b.x, a.y - b.y);
      if (segment <= 0) continue;
      if (!foundLead && distance + segment >= leadSpacing) {
        const t = (leadSpacing - distance) / segment;
        const next = { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
        const dx = next.x - catFoot.x,
          dy = next.y - catFoot.y;
        if (Math.abs(dx) + Math.abs(dy) > 0.15)
          catFacing =
            Math.abs(dx) >= Math.abs(dy) ? (dx < 0 ? 'left' : 'right') : dy < 0 ? 'up' : 'down';
        catFoot = next;
        foundLead = true;
      }
      if (!foundPartner && distance + segment >= partnerSpacing) {
        const t = (partnerSpacing - distance) / segment;
        const next = { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
        const dx = next.x - partnerFoot.x,
          dy = next.y - partnerFoot.y;
        if (Math.abs(dx) + Math.abs(dy) > 0.15)
          partnerFacing =
            Math.abs(dx) >= Math.abs(dy) ? (dx < 0 ? 'left' : 'right') : dy < 0 ? 'up' : 'down';
        partnerFoot = next;
        foundPartner = true;
        keep = i - 1;
        break;
      }
      distance += segment;
    }
    if (keep > 0) breadcrumbs.splice(0, keep);
  }
  function animateAmbient(time: number) {
    if (reducedMotion) return;
    const seconds = time * 0.001;
    for (const a of ambient) {
      const t = ((seconds + a.phase) % a.duration) / a.duration;
      if (a.type === 'water') {
        a.image
          .setPosition(a.x + t * 3, a.y)
          .setAlpha(t < 0.6 ? Math.sin((t / 0.6) * Math.PI) * 0.72 : 0);
      } else if (a.type === 'smoke') {
        a.image
          .setPosition(a.x + 4 * t + Math.sin(t * 5) * 1.5, a.y - t * 12)
          .setAlpha(Math.sin(t * Math.PI) * 0.53);
      } else {
        a.image
          .setPosition(a.x + t * 12, a.y + t * 7 + 2 * Math.sin(t * 6))
          .setAlpha(t > 0.24 && t < 0.52 ? Math.sin(((t - 0.24) / 0.28) * Math.PI) * 0.72 : 0);
      }
    }
    for (const g of glints) {
      const t = (seconds + g.phase) % 3.8;
      g.image.setAlpha(t < 0.55 ? Math.sin((t / 0.55) * Math.PI) * 0.95 : 0);
    }
    for (const m of questMarkers) m.image.setY(m.y + 0.55 * Math.sin(seconds * 3));
    for (const [index, m] of secretMarkers.entries()) {
      const pulse = 0.35 + 0.55 * Math.abs(Math.sin(seconds * 2.1 + index));
      m.image.setAlpha(m.spot.kind === 'starlight' ? Math.max(0.5, pulse) : pulse * 0.7);
    }
  }
  function tick(time: number, dt: number) {
    if (!player || destroyed) return;
    stepRemoteActors(dt);
    if (paused) return;
    animateAmbient(time);
    let dx = 0,
      dy = 0;
    for (const k of pressed) {
      const direction = KEYS[k];
      if (direction) {
        dx += direction[0];
        dy += direction[1];
      }
    }
    const keyActive = dx !== 0 || dy !== 0;
    const oldFacing = facing;
    if (keyActive) {
      path = [];
      target = null;
      waypoint!.setVisible(false);
    }
    if (!keyActive && path.length) {
      dx = path[0]!.x - foot.x;
      dy = path[0]!.y - foot.y;
    }
    const length = Math.hypot(dx, dy);
    const speed = (60 * speedMultiplier * Math.min(dt, 80)) / 1000;
    let moved = false;
    if (length > 0.01) {
      const amount = keyActive ? speed : Math.min(length, speed);
      const tx = foot.x + (dx / length) * amount,
        ty = foot.y + (dy / length) * amount;
      const old = { ...foot };
      if (clearStep(area, foot.x, foot.y, tx, ty)) {
        foot = { x: tx, y: ty };
      } else if (keyActive) {
        if (canWalk(area, tx, foot.y)) foot.x = tx;
        if (canWalk(area, foot.x, ty)) foot.y = ty;
      } else {
        path = [];
        target = null;
      }
      moved = Math.hypot(foot.x - old.x, foot.y - old.y) > 0.01;
      if (moved) {
        stepTime += dt;
        moveCat();
        if (keyActive && performance.now() - lastWalkEmitAt >= 150) {
          reportWalkTarget(foot.x, foot.y, facing);
        }
      }
      facing = Math.abs(dx) >= Math.abs(dy) ? (dx < 0 ? 'left' : 'right') : dy < 0 ? 'up' : 'down';
      if (!keyActive && path.length && Math.hypot(foot.x - path[0]!.x, foot.y - path[0]!.y) < 0.1)
        path.shift();
    } else if (path.length) {
      path.shift();
    }
    if (moved || wasMoving || oldFacing !== facing) sortActors(moved);
    reportNear();
    if (moved) {
      const exitsEast = foot.x >= WORLD_WIDTH - 6 && dx > 0,
        exitsWest = foot.x <= 6 && dx < 0;
      const exitsNorth = foot.y <= 8 && dy < 0,
        exitsSouth = foot.y >= WORLD_HEIGHT - 4 && dy > 0;
      if (exitsEast || exitsWest || exitsNorth || exitsSouth) {
        const gate = residents.find(
          (e) =>
            e.to &&
            ((((exitsEast && e.x > WORLD_WIDTH - 35) || (exitsWest && e.x < 35)) &&
              Math.abs(e.y + 7 - foot.y) < 15) ||
              (((exitsNorth && e.y < 35) || (exitsSouth && e.y > WORLD_HEIGHT - 35)) &&
                Math.abs(e.x - foot.x) < 15)),
        );
        if (gate) {
          clearWalk();
          sendInteract(gate);
          return;
        }
      }
    }
    if (!path.length && waypoint!.visible) waypoint!.setVisible(false);
    let interacted = false;
    if (!keyActive && !path.length && target) {
      const e = target;
      target = null;
      if (Math.hypot(foot.x - e.x, foot.y - e.y) <= reach(e)) {
        interacted = true;
        sendInteract(e);
      }
    }
    if (wasMoving && !moved && !interacted) {
      reportPosition();
      reportWalkTarget(foot.x, foot.y, facing);
    }
    if (moved) {
      idleTime = 0;
    } else {
      idleTime += Math.min(dt, 80);
      if (!reducedMotion && idleTime >= IDLE_ANTIC_DELAY_MS) {
        sortActors(false);
      }
    }
    wasMoving = moved;
  }
  function keyDown(event: KeyboardEvent) {
    if (
      paused ||
      destroyed ||
      !scene ||
      event.defaultPrevented ||
      event.metaKey ||
      event.ctrlKey ||
      event.altKey
    )
      return;
    if (
      (event.target as HTMLElement | null)?.closest?.(
        'input,textarea,select,[contenteditable="true"]',
      )
    )
      return;
    const code = event.code;
    if (Object.hasOwn(KEYS, code)) {
      event.preventDefault();
      pressed.add(code);
    } else if ((code === 'Space' || code === 'KeyE' || code === 'Enter') && !event.repeat) {
      if (
        (code === 'Space' || code === 'Enter') &&
        (event.target as HTMLElement | null)?.closest?.('button,a,[role="button"]')
      )
        return;
      event.preventDefault();
      use();
    }
  }
  function keyUp(event: KeyboardEvent) {
    pressed.delete(event.code);
  }
  function visibility() {
    if (document.hidden) clearWalk();
  }
  function viewportSize() {
    const w = host.clientWidth || WORLD_WIDTH,
      h = host.clientHeight || WORLD_HEIGHT;
    const ratio = Math.min(window.devicePixelRatio || 1, 2, 2880 / w, 1920 / h);
    return { w: Math.round(w * ratio), h: Math.round(h * ratio) };
  }
  function resizeWorld() {
    if (!scene || destroyed || !host.clientWidth || !host.clientHeight) return;
    const { w, h } = viewportSize(),
      scale = scene.game.scale;
    if (scale.width !== w || scale.height !== h) scale.resize(w, h);
    else scale.refresh();
    const camera = scene.cameras.main;
    camera
      .setViewport(0, 0, w, h)
      .setZoom(Math.max(w / WORLD_WIDTH, h / WORLD_HEIGHT))
      .setBounds(0, 0, WORLD_WIDTH, WORLD_HEIGHT)
      .centerOn(foot.x, foot.y);
  }
  function installInput() {
    const canvas = scene!.game.canvas;
    canvas.setAttribute('tabindex', '0');
    canvas.style.imageRendering = 'auto';
    canvas.style.touchAction = 'none';
    canvas.style.width = '100%';
    canvas.style.height = '100%';
    canvas.style.display = 'block';
    resizeWorld();
    scene!.input.on('pointerdown', (pointer: Phaser.Input.Pointer) => {
      if (paused || destroyed) return;
      canvas.focus({ preventScroll: true });
      const { x, y } = scene!.cameras.main.getWorldPoint(pointer.x, pointer.y);
      const picked = selectAt(x, y);
      if (picked) {
        walkTo(x, y, picked);
        return;
      }
      const spot = secretHotspots.find(
        (s) => s.scene === area.id && Math.hypot(s.x - x, s.y - y) <= 15,
      );
      if (spot && Math.hypot(spot.x - foot.x, spot.y - foot.y) <= spot.radius) {
        options.onSecretInspect?.(spot.scene, spot.secretId);
        return;
      }
      walkTo(spot ? spot.x : x, spot ? spot.y : y, null);
    });
    scene!.input.on('pointermove', (pointer: Phaser.Input.Pointer) => {
      const point = scene!.cameras.main.getWorldPoint(pointer.x, pointer.y);
      if (!paused) canvas.style.cursor = selectAt(point.x, point.y) ? 'pointer' : 'default';
    });
    window.addEventListener('keydown', keyDown);
    window.addEventListener('keyup', keyUp);
    window.addEventListener('blur', clearWalk);
    window.addEventListener('pagehide', reportPosition);
    document.addEventListener('visibilitychange', visibility);
    // The parent may be resized by a sidebar as well as by the browser window.
    if (typeof ResizeObserver === 'function') {
      resizeObserver = new ResizeObserver(resizeWorld);
      resizeObserver.observe(host);
    }
  }

  class AdventureScene extends Phaser.Scene {
    constructor() {
      super('overworld');
    }
    preload() {
      const base = ART_BASE;
      const entities = Object.values(SCENES).flatMap((region) => region.entities ?? []);
      const actors = new Set([
        PLAYER_ART,
        ...CAT_ART,
        ...entities.filter(isResident).map(residentSprite),
      ]);
      for (const stem of [PLAYER_ART, ...CAT_ART]) {
        actors.add(stem + '-back');
        actors.add(stem + '-side');
      }
      for (const stem of CAT_ART) {
        for (const form of CROWNED_FORMS) {
          actors.add(stem + '-' + form);
          actors.add(stem + '-' + form + '-back');
          actors.add(stem + '-' + form + '-side');
        }
      }
      for (const name of actors) this.load.image('actor-' + name, base + 'sprite-' + name + '.png');
      for (const kind of SHORTCUT_SPRITES) {
        this.load.image(kind, base + kind + '.png');
        this.load.image(kind + '-open', base + kind + '-open.png');
      }
      for (const kind of PROP_SPRITES) {
        this.load.image(kind, base + kind + '.png');
      }
      const harvests = new Set(
        entities
          .map((entity) => harvestFor(entity, CLUB.items))
          .filter((h): h is string => Boolean(h)),
      );
      for (const harvest of harvests)
        for (const state of ['', '-picked']) {
          const key = 'harvest-' + harvest + state;
          this.load.image(key, base + key + '.png');
        }
      for (const name of Object.keys(SCENERY))
        this.load.image('illustration-' + name, base + 'scenery/' + name + '.webp');
    }
    create() {
      if (destroyed) {
        resolveReady();
        return;
      }
      attachScene(this);
      utilityTextures(this);
      this.cameras.main.roundPixels = false;
      buildLevel(foot);
      installInput();
      resolveReady();
      options.onReady?.();
    }
    update(time: number, dt: number) {
      tick(time, dt);
    }
  }
  game = new Phaser.Game({
    type: Phaser.CANVAS,
    parent: host,
    width: viewportSize().w,
    height: viewportSize().h,
    backgroundColor: '#9bd970',
    pixelArt: false,
    antialias: true,
    roundPixels: false,
    banner: false,
    scale: { mode: Phaser.Scale.NONE },
    input: { keyboard: false, gamepad: false },
    audio: { noAudio: true },
    fps: { target: 60 },
    scene: AdventureScene,
  });

  return {
    ready,
    setArea(id, position) {
      if (!Object.hasOwn(AREAS, id) || destroyed) return;
      const previous = area;
      const from = (position as { from?: string } | undefined)?.from ?? previous.id;
      if (id === previous.id && !finitePoint(position)) return;
      area = AREAS[id]!;
      foot = localPosition(area, position, from);
      if (scene) buildLevel(foot, from);
    },
    setCompanion(id, growth = STAGES[0]!, form = '') {
      if (
        !Object.hasOwn(COMPANIONS, id) ||
        destroyed ||
        (catId === id && stage === growth && companionForm === form)
      )
        return;
      catId = id;
      stage = growth;
      companionForm = form;
      if (partnerId === id) {
        partnerId = null;
        updatePartner();
      }
      idleTime = 0;
      updateCat();
      sortActors();
    },
    setSpeedMultiplier(multiplier: number) {
      speedMultiplier = Math.max(0.5, Math.min(2, multiplier));
    },
    setPartner(id, growth = STAGES[0]!, form = '') {
      const nextId = id && Object.hasOwn(COMPANIONS, id) && id !== catId ? id : null;
      const nextStage = growth ?? STAGES[0]!;
      const nextForm = form ?? '';
      if (
        destroyed ||
        (partnerId === nextId && partnerStage === nextStage && partnerForm === nextForm)
      )
        return;
      partnerId = nextId;
      partnerStage = nextStage;
      partnerForm = nextForm;
      updatePartner();
      sortActors();
    },
    setCollected(ids) {
      const next = new Set(ids ?? []);
      if (next.size === collected.size && [...next].every((n) => collected.has(n))) return;
      collected = next;
      updateResidentImages();
    },
    setUnlockedShortcuts(ids) {
      const next = new Set(ids ?? []);
      if (next.size === unlockedShortcuts.size && [...next].every((n) => unlockedShortcuts.has(n)))
        return;
      unlockedShortcuts = next;
      const byId = new Map(sceneShortcuts(area).map((sc) => [sc.id, sc]));
      for (const e of residents) {
        const scId = parseShortcutEntityId(e.id);
        const sc = scId ? byId.get(scId) : undefined;
        if (sc) e.label = shortcutLabel(sc, unlockedShortcuts.has(shortcutKey(area.id, sc.id)));
      }
      updateResidentImages();
    },
    setObjective(id) {
      const next = Array.isArray(id) ? id.slice() : (id ?? null);
      if (JSON.stringify(next) === JSON.stringify(objective)) return;
      objective = next;
      if (scene) setObjectiveMarkers();
    },
    setSecretHotspots(hotspots) {
      secretHotspots = hotspots.slice();
      renderSecretMarkers();
      reportNear();
    },
    setRemoteExplorers(explorers) {
      if (destroyed) return;
      const keep = new Set(explorers.map((item) => item.profileId));
      const entries = Array.from(remoteActors.entries());
      for (const [id, actor] of entries) {
        if (!keep.has(id)) {
          destroyRemoteObjects(actor);
          remoteActors.delete(id);
        }
      }
      for (const explorer of explorers) applyRemoteExplorer(explorer);
    },
    upsertRemoteExplorer(explorer) {
      if (destroyed) return;
      applyRemoteExplorer(explorer);
    },
    removeRemoteExplorer(profileId) {
      const actor = remoteActors.get(profileId);
      if (!actor) return;
      destroyRemoteObjects(actor);
      remoteActors.delete(profileId);
    },
    setPaused(value) {
      paused = Boolean(value);
      if (paused) clearWalk();
    },
    interact: use,
    walkToEntity(id) {
      if (!scene || paused || destroyed) return false;
      const entity = residents.find((e) => e.id === id);
      if (!entity || (isResource(entity) && collected.has(id))) return false;
      return walkTo(entity.x, entity.y, entity);
    },
    move(direction) {
      const unit = DIRECTIONS[direction];
      if (!unit || paused || !scene) return;
      const x = foot.x + unit[0] * 10,
        y = foot.y + unit[1] * 10;
      if (clearStep(area, foot.x, foot.y, x, y)) walkTo(x, y);
      else {
        facing = unit[0] < 0 ? 'left' : unit[0] > 0 ? 'right' : unit[1] < 0 ? 'up' : 'down';
        sortActors();
      }
    },
    focus() {
      if (!paused && !destroyed) game?.canvas.focus({ preventScroll: true });
    },
    getPosition() {
      return { area: area.id, x: Math.round(foot.x), y: Math.round(foot.y) };
    },
    destroy() {
      if (destroyed) return;
      reportPosition();
      destroyed = true;
      resizeObserver?.disconnect();
      window.removeEventListener('keydown', keyDown);
      window.removeEventListener('keyup', keyUp);
      window.removeEventListener('blur', clearWalk);
      window.removeEventListener('pagehide', reportPosition);
      document.removeEventListener('visibilitychange', visibility);
      game?.destroy(true);
      scene = null;
    },
  };
}
