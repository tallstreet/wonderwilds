export const IDLE_ANTIC_DELAY_MS = 3000;

export type IdleAnticKind =
  | 'tail-chase'
  | 'sleepy-float'
  | 'wave-bob'
  | 'snowflake-sneeze'
  | 'sunbeam-pounce'
  | 'starlight-bob'
  | 'vine-twirl'
  | 'rock-tap'
  | 'gust-swirl'
  | 'mist-sway'
  | 'prism-orbit';

export interface IdleBubble {
  text: string;
  color: string;
  dx: number;
  dy: number;
  alpha: number;
}

export interface IdlePose {
  active: boolean;
  antic: IdleAnticKind;
  dx: number;
  dy: number;
  rotation: number;
  scaleX: number;
  scaleY: number;
  flipOverride?: boolean;
  bubble: IdleBubble | null;
}

const ANTIC_BY_COMPANION: Record<string, IdleAnticKind> = {
  pip: 'tail-chase',
  mochi: 'sleepy-float',
  skipper: 'wave-bob',
  frost: 'snowflake-sneeze',
  maple: 'sunbeam-pounce',
  luma: 'starlight-bob',
  clover: 'vine-twirl',
  pebble: 'rock-tap',
  breeze: 'gust-swirl',
  moss: 'mist-sway',
  glimmer: 'prism-orbit',
};

export function anticForCompanion(companionId: string): IdleAnticKind {
  return ANTIC_BY_COMPANION[companionId] ?? 'tail-chase';
}

const NEUTRAL_POSE = (antic: IdleAnticKind): IdlePose => ({
  active: false,
  antic,
  dx: 0,
  dy: 0,
  rotation: 0,
  scaleX: 1,
  scaleY: 1,
  bubble: null,
});

/**
 * Computes a personality-matched procedural idle pose for the active companion
 * after the player has stood still for ~3 seconds. Disabled under reduced motion.
 */
export function computeIdlePose(
  companionId: string,
  idleMs: number,
  reducedMotion: boolean,
): IdlePose {
  const antic = anticForCompanion(companionId);
  if (reducedMotion || idleMs < IDLE_ANTIC_DELAY_MS) {
    return NEUTRAL_POSE(antic);
  }
  const t = (idleMs - IDLE_ANTIC_DELAY_MS) / 1000;

  switch (antic) {
    case 'tail-chase': {
      // Pip: playful little tail-chase hop & spin
      const cycle = t % 2.4;
      const hop = Math.abs(Math.sin(cycle * Math.PI * 2.5)) * 2.8;
      const orbit = Math.sin(cycle * Math.PI * 2) * 2.6;
      return {
        active: true,
        antic,
        dx: orbit,
        dy: -hop,
        rotation: Math.sin(cycle * Math.PI * 2.5) * 0.14,
        scaleX: 1,
        scaleY: 1 + hop * 0.02,
        flipOverride: Math.cos(cycle * Math.PI * 2) < 0,
        bubble:
          cycle < 1.1
            ? {
                text: '♪',
                color: '#558357',
                dx: 5,
                dy: -16 - Math.sin(cycle * Math.PI) * 3,
                alpha: 0.9,
              }
            : null,
      };
    }
    case 'sleepy-float': {
      // Mochi: dreamy slow float with tiny drifting zZz
      const floatY = -1.6 - Math.sin(t * 2.1) * 1.4;
      const zCycle = t % 2.2;
      return {
        active: true,
        antic,
        dx: Math.sin(t * 1.1) * 0.9,
        dy: floatY,
        rotation: Math.sin(t * 1.4) * 0.06,
        scaleX: 1 + Math.sin(t * 2.1) * 0.03,
        scaleY: 1 - Math.sin(t * 2.1) * 0.03,
        bubble: {
          text: zCycle < 0.8 ? 'z' : zCycle < 1.5 ? 'zZ' : 'zZz',
          color: '#7e60a3',
          dx: 6 + zCycle * 1.4,
          dy: -16 - zCycle * 3.2,
          alpha: Math.max(0.25, 1 - zCycle / 2.4),
        },
      };
    }
    case 'wave-bob': {
      // Skipper: cheerful harbor wave-bob sway
      const sway = Math.sin(t * 3.2);
      const bob = Math.sin(t * 6.4) * 1.1;
      return {
        active: true,
        antic,
        dx: sway * 1.5,
        dy: -Math.abs(bob) - 0.5,
        rotation: sway * 0.12,
        scaleX: 1,
        scaleY: 1,
        bubble:
          Math.sin(t * 1.6) > 0.2
            ? {
                text: '~',
                color: '#3f839c',
                dx: -6,
                dy: -14 - Math.abs(sway) * 2.5,
                alpha: 0.85,
              }
            : null,
      };
    }
    case 'snowflake-sneeze': {
      // Frost: tiny inhale squish then hop-sneeze with a little snowflake
      const cycle = t % 3.2;
      if (cycle < 0.7) {
        // Inhale squish
        const p = cycle / 0.7;
        return {
          active: true,
          antic,
          dx: 0,
          dy: p * 0.6,
          rotation: -0.05 * p,
          scaleX: 1 + 0.07 * p,
          scaleY: 1 - 0.08 * p,
          bubble: null,
        };
      }
      if (cycle < 1.4) {
        // Tiny snowflake sneeze!
        const p = (cycle - 0.7) / 0.7;
        const hop = Math.sin(p * Math.PI) * 3.2;
        return {
          active: true,
          antic,
          dx: Math.sin(p * Math.PI) * 1.6,
          dy: -hop,
          rotation: Math.sin(p * Math.PI) * 0.18,
          scaleX: 1 - 0.04 * Math.sin(p * Math.PI),
          scaleY: 1 + 0.06 * Math.sin(p * Math.PI),
          bubble: {
            text: '❄',
            color: '#5c9ad4',
            dx: 7 + p * 5,
            dy: -13 - p * 4,
            alpha: Math.max(0.15, 1 - p),
          },
        };
      }
      return {
        active: true,
        antic,
        dx: 0,
        dy: -Math.abs(Math.sin(t * 2)) * 0.4,
        rotation: 0,
        scaleX: 1,
        scaleY: 1,
        bubble: null,
      };
    }
    case 'prism-orbit':
    case 'starlight-bob': {
      const floatY = -1.2 - Math.sin(t * 2.8) * 1.5;
      return {
        active: true,
        antic,
        dx: Math.cos(t * 2.2) * 1.8,
        dy: floatY,
        rotation: Math.sin(t * 2.2) * 0.08,
        scaleX: 1,
        scaleY: 1,
        bubble: {
          text: antic === 'prism-orbit' ? '✦' : '★',
          color: antic === 'prism-orbit' ? '#7b6be6' : '#4d6fb5',
          dx: Math.sin(t * 3) * 6,
          dy: -17 - Math.cos(t * 3) * 2.5,
          alpha: 0.85,
        },
      };
    }
    default: {
      // Gentle cheerful wiggle/hop for Maple, Clover, Pebble, Breeze, Moss
      const hop = Math.abs(Math.sin(t * 3.4)) * 1.8;
      return {
        active: true,
        antic,
        dx: Math.sin(t * 2.4) * 1.2,
        dy: -hop,
        rotation: Math.sin(t * 2.4) * 0.09,
        scaleX: 1,
        scaleY: 1 + hop * 0.015,
        bubble: null,
      };
    }
  }
}
