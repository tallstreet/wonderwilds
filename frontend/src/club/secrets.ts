import type { ClubView } from './view.ts';

export const MYTHIC_COMPANION_ID = 'glimmer';
export const GLIMMER_REQUIRED_FRIEND = 'luma';
export const GLIMMER_REQUIRED_PATCHES = 5;

export interface CurioMeta {
  id: string;
  name: string;
  description: string;
  scene: string;
}

export interface SecretHotspot {
  secretId: string;
  scene: string;
  label: string;
  x: number;
  y: number;
  radius: number;
  kind: 'stump' | 'pier' | 'stone' | 'starlight';
}

export const CURIOS: Record<string, CurioMeta> = {
  melody_curio: {
    id: 'melody_curio',
    name: 'Melody Curio',
    description: 'A wind-tuned blossom charm woken by playing the meadow chimes in reverse.',
    scene: 'meadow',
  },
  firefly_lantern: {
    id: 'firefly_lantern',
    name: 'Firefly Lantern',
    description: 'A tiny warm keepsake gifted by the golden firefly under Starfall Pier.',
    scene: 'cove',
  },
  sprout_sprite: {
    id: 'sprout_sprite',
    name: 'Sprout Sprite',
    description: 'A cheerful pocket sprout gifted after knocking on the mossy stump three times.',
    scene: 'village',
  },
  orchard_crest: {
    id: 'orchard_crest',
    name: 'Orchard Crest',
    description: 'A sun-stamped keepsake revealed by the harmonic tune of the Echo Stone.',
    scene: 'orchard',
  },
  prism_starlight: {
    id: 'prism_starlight',
    name: 'Prism Starlight',
    description: 'A shimmering prism left along Glimmer’s hidden trail in Whispering Glade.',
    scene: 'glade',
  },
};

export const SECRET_HOTSPOTS: readonly SecretHotspot[] = [
  {
    secretId: 'wishing_stump',
    scene: 'village',
    label: 'Inspect mossy stump',
    x: 269,
    y: 187,
    radius: 26,
    kind: 'stump',
  },
  {
    secretId: 'golden_firefly',
    scene: 'cove',
    label: 'Peek under harbor pier',
    x: 278,
    y: 140,
    radius: 28,
    kind: 'pier',
  },
  {
    secretId: 'echo_stone',
    scene: 'orchard',
    label: 'Tap the Echo Stone',
    x: 154,
    y: 162,
    radius: 26,
    kind: 'stone',
  },
  {
    secretId: 'mythic_glimmer',
    scene: 'glade',
    label: 'Follow starlight trail',
    x: 148,
    y: 136,
    radius: 28,
    kind: 'starlight',
  },
];

export interface SecretView {
  activeFriend: { id: string };
  patches: number;
  secretsFound: readonly string[];
}

export function secretKey(scene: string, secretId: string): string {
  return `${scene}:${secretId}`;
}

export function canRevealGlimmerTrail(view: SecretView): boolean {
  return (
    view.activeFriend.id === GLIMMER_REQUIRED_FRIEND &&
    view.patches >= GLIMMER_REQUIRED_PATCHES &&
    !view.secretsFound.includes(secretKey('glade', 'mythic_glimmer'))
  );
}

export function visibleSecretHotspots(sceneId: string, view: SecretView): SecretHotspot[] {
  return SECRET_HOTSPOTS.filter((spot) => {
    if (spot.scene !== sceneId) return false;
    if (spot.secretId === 'mythic_glimmer') return canRevealGlimmerTrail(view);
    return true;
  });
}

export function fieldGuideSlotNumber(friendId: string, friends: readonly { id: string }[]): number {
  if (friendId === MYTHIC_COMPANION_ID) return 11;
  const baseIndex = friends
    .filter((f) => f.id !== MYTHIC_COMPANION_ID)
    .findIndex((f) => f.id === friendId);
  return baseIndex >= 0 ? baseIndex + 1 : friends.length;
}

export type SecretAction =
  | { kind: 'none' }
  | { kind: 'hint'; text: string; sound?: string }
  | { kind: 'unlock'; scene: string; secretId: string; sound: string };

const REVERSE_CHIME_ORDER = ['flower3', 'flower2', 'flower1'] as const;
const CHIME_SOUND: Record<string, string> = {
  flower3: 'cue2',
  flower2: 'cue1',
  flower1: 'cue0',
};

/**
 * Tracks client-side environmental curiosity for the 5 unlisted world secrets.
 * Actual progress, curios, and Glimmer recruitment are always committed by Rust
 * through `ClubCommand::RecordSecret`.
 */
export class SecretTracker {
  private chimeStep = 0;
  private stumpTaps = 0;

  onSceneChange(): void {
    this.chimeStep = 0;
    this.stumpTaps = 0;
  }

  onEntityInteract(
    scene: string,
    entityId: string,
    view: Pick<ClubView, 'secretsFound'>,
  ): SecretAction {
    if (scene !== 'meadow' || !Object.hasOwn(CHIME_SOUND, entityId)) {
      return { kind: 'none' };
    }
    if (view.secretsFound.includes(secretKey('meadow', 'reverse_chimes'))) {
      return { kind: 'none' };
    }
    const expected = REVERSE_CHIME_ORDER[this.chimeStep];
    if (entityId === expected) {
      this.chimeStep += 1;
      if (this.chimeStep === REVERSE_CHIME_ORDER.length) {
        this.chimeStep = 0;
        return {
          kind: 'unlock',
          scene: 'meadow',
          secretId: 'reverse_chimes',
          sound: 'secret',
        };
      }
      return {
        kind: 'hint',
        text: `A sweet reverse chime rings out... (${this.chimeStep}/3)`,
        sound: CHIME_SOUND[entityId],
      };
    }
    this.chimeStep = entityId === REVERSE_CHIME_ORDER[0] ? 1 : 0;
    return this.chimeStep === 1
      ? {
          kind: 'hint',
          text: 'A sweet reverse chime rings out... (1/3)',
          sound: CHIME_SOUND[entityId],
        }
      : { kind: 'none' };
  }

  onHotspotInspect(scene: string, secretId: string, view: SecretView): SecretAction {
    const key = secretKey(scene, secretId);
    if (view.secretsFound.includes(key)) {
      const curio = Object.values(CURIOS).find((item) => item.scene === scene);
      return {
        kind: 'hint',
        text: curio
          ? `This secret spot remembers your ${curio.name}.`
          : 'You already discovered this hidden secret.',
        sound: 'select',
      };
    }

    if (scene === 'village' && secretId === 'wishing_stump') {
      this.stumpTaps += 1;
      if (this.stumpTaps < 3) {
        return {
          kind: 'hint',
          text:
            this.stumpTaps === 1
              ? 'The old mossy stump hums softly... (1/3)'
              : 'Something tiny rustles inside the mossy stump... (2/3)',
          sound: this.stumpTaps === 1 ? 'cue0' : 'cue1',
        };
      }
      this.stumpTaps = 0;
      return {
        kind: 'unlock',
        scene: 'village',
        secretId: 'wishing_stump',
        sound: 'secret',
      };
    }

    if (scene === 'cove' && secretId === 'golden_firefly') {
      return {
        kind: 'unlock',
        scene: 'cove',
        secretId: 'golden_firefly',
        sound: 'secret',
      };
    }

    if (scene === 'orchard' && secretId === 'echo_stone') {
      return {
        kind: 'unlock',
        scene: 'orchard',
        secretId: 'echo_stone',
        sound: 'echoChord',
      };
    }

    if (scene === 'glade' && secretId === 'mythic_glimmer') {
      if (!canRevealGlimmerTrail(view)) {
        return {
          kind: 'hint',
          text: 'A faint prism glints, but only Luma can follow it once you have five rescue patches.',
          sound: 'select',
        };
      }
      return {
        kind: 'unlock',
        scene: 'glade',
        secretId: 'mythic_glimmer',
        sound: 'secret',
      };
    }

    return { kind: 'none' };
  }
}
