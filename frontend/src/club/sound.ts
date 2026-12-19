const SOUND_KEY = 'wonderwilds.sound';
const LEGACY_SOUND_KEY = 'pawbound.sound';
const REDUCED_AUDIO_KEY = 'wonderwilds.reducedAudio';

export interface ChiptuneNote {
  /** Frequency in Hz (0 for rest). */
  freq: number;
  /** Note length in beats. */
  beats: number;
  /** Optional harmony / bass note in Hz. */
  harmony?: number;
}

export interface ChiptuneMotif {
  tempo: number;
  wave: OscillatorType;
  harmonyWave?: OscillatorType;
  gain?: number;
  notes: readonly ChiptuneNote[];
}

// Note frequency helpers (equal temperament A4 = 440Hz)
const N = {
  R: 0,
  G3: 196.0,
  A3: 220.0,
  B3: 246.94,
  C4: 261.63,
  D4: 293.66,
  E4: 329.63,
  F4: 349.23,
  Fs4: 369.99,
  G4: 392.0,
  Gs4: 415.3,
  A4: 440.0,
  Bb4: 466.16,
  B4: 493.88,
  C5: 523.25,
  Cs5: 554.37,
  D5: 587.33,
  Eb5: 622.25,
  E5: 659.25,
  F5: 698.46,
  Fs5: 739.99,
  G5: 783.99,
  Gs5: 830.61,
  A5: 880.0,
  B5: 987.77,
  C6: 1046.5,
} as const;

let context: AudioContext | null = null;
let enabled = true;
let reducedAudioPref: boolean | null = null;

try {
  enabled = (localStorage.getItem(SOUND_KEY) ?? localStorage.getItem(LEGACY_SOUND_KEY)) !== 'off';
  const storedReduced = localStorage.getItem(REDUCED_AUDIO_KEY);
  if (storedReduced === 'on') reducedAudioPref = true;
  else if (storedReduced === 'off') reducedAudioPref = false;
} catch {}

export function soundEnabled() {
  return enabled;
}

export function setSoundEnabled(value: boolean) {
  enabled = value;
  try {
    localStorage.setItem(SOUND_KEY, enabled ? 'on' : 'off');
    localStorage.removeItem(LEGACY_SOUND_KEY);
  } catch {}
  return enabled;
}

export function toggleSound() {
  setSoundEnabled(!enabled);
  if (enabled) playSound('select');
  return enabled;
}

export function reducedAudioEnabled(): boolean {
  if (reducedAudioPref !== null) return reducedAudioPref;
  try {
    return globalThis.window?.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
  } catch {
    return false;
  }
}

export function setReducedAudio(value: boolean | null) {
  reducedAudioPref = value;
  try {
    if (value === null) localStorage.removeItem(REDUCED_AUDIO_KEY);
    else localStorage.setItem(REDUCED_AUDIO_KEY, value ? 'on' : 'off');
  } catch {}
}

/** Short UI cues (classic triangle beeps). */
const tunes: Record<string, number[]> = {
  select: [587.33],
  collect: [659.25, 880],
  reward: [523.25, 659.25, 783.99, 1046.5],
  travel: [392, 493.88, 587.33],
  talk: [523.25, 587.33],
  cue0: [440],
  cue1: [554.37],
  cue2: [659.25],
};

/**
 * Cheerful 4–8 bar 8-bit chiptune regional welcome motifs & special fanfares.
 * Synthesized purely with WebAudio oscillators — zero external audio assets.
 */
export const CHIPTUNE_MOTIFS: Record<string, ChiptuneMotif> = {
  // 1. Clover Valley — sunny pastoral C-major bounce (4 bars)
  'region:clover_valley': {
    tempo: 152,
    wave: 'square',
    harmonyWave: 'triangle',
    gain: 0.042,
    notes: [
      { freq: N.C5, beats: 0.5, harmony: N.C4 },
      { freq: N.E5, beats: 0.5, harmony: N.G4 },
      { freq: N.G5, beats: 0.5, harmony: N.C4 },
      { freq: N.E5, beats: 0.5, harmony: N.G4 },
      { freq: N.A5, beats: 1, harmony: N.F4 },
      { freq: N.G5, beats: 1, harmony: N.E4 },
      { freq: N.F5, beats: 0.5, harmony: N.D4 },
      { freq: N.E5, beats: 0.5, harmony: N.G4 },
      { freq: N.D5, beats: 0.5, harmony: N.B3 },
      { freq: N.E5, beats: 0.5, harmony: N.G4 },
      { freq: N.C5, beats: 1.5, harmony: N.C4 },
    ],
  },
  // 2. Emerald Pinewoods — cozy G-major woodland lilt (4 bars)
  'region:pinewoods': {
    tempo: 138,
    wave: 'triangle',
    harmonyWave: 'sine',
    gain: 0.052,
    notes: [
      { freq: N.G4, beats: 0.5, harmony: N.G3 },
      { freq: N.B4, beats: 0.5, harmony: N.D4 },
      { freq: N.D5, beats: 1, harmony: N.G4 },
      { freq: N.E5, beats: 0.5, harmony: N.C4 },
      { freq: N.D5, beats: 0.5, harmony: N.B3 },
      { freq: N.B4, beats: 1, harmony: N.G3 },
      { freq: N.A4, beats: 0.5, harmony: N.D4 },
      { freq: N.B4, beats: 0.5, harmony: N.Fs4 },
      { freq: N.D5, beats: 0.5, harmony: N.A4 },
      { freq: N.Fs5, beats: 0.5, harmony: N.D4 },
      { freq: N.G5, beats: 1.5, harmony: N.G4 },
    ],
  },
  // 3. Sunstone Canyons — upbeat warm D-major canyon trot (4 bars)
  'region:canyons': {
    tempo: 158,
    wave: 'square',
    harmonyWave: 'triangle',
    gain: 0.038,
    notes: [
      { freq: N.D5, beats: 0.5, harmony: N.D4 },
      { freq: N.Fs5, beats: 0.5, harmony: N.A4 },
      { freq: N.A5, beats: 0.5, harmony: N.D4 },
      { freq: N.G5, beats: 0.5, harmony: N.C4 },
      { freq: N.Fs5, beats: 1, harmony: N.D4 },
      { freq: N.E5, beats: 0.5, harmony: N.A3 },
      { freq: N.D5, beats: 0.5, harmony: N.A3 },
      { freq: N.E5, beats: 0.5, harmony: N.G4 },
      { freq: N.Fs5, beats: 0.5, harmony: N.A4 },
      { freq: N.A5, beats: 0.5, harmony: N.C4 },
      { freq: N.D5, beats: 1.5, harmony: N.D4 },
    ],
  },
  // 4. Breezebell Highlands — airy F-major hilltop bell chime (4 bars)
  'region:highlands': {
    tempo: 146,
    wave: 'triangle',
    harmonyWave: 'square',
    gain: 0.044,
    notes: [
      { freq: N.F5, beats: 0.5, harmony: N.F4 },
      { freq: N.A5, beats: 0.5, harmony: N.C4 },
      { freq: N.G5, beats: 0.5, harmony: N.C4 },
      { freq: N.F5, beats: 0.5, harmony: N.A4 },
      { freq: N.D5, beats: 1, harmony: N.Bb4 },
      { freq: N.C5, beats: 1, harmony: N.A4 },
      { freq: N.D5, beats: 0.5, harmony: N.G4 },
      { freq: N.F5, beats: 0.5, harmony: N.A4 },
      { freq: N.G5, beats: 0.5, harmony: N.C4 },
      { freq: N.A5, beats: 0.5, harmony: N.E4 },
      { freq: N.F5, beats: 1.5, harmony: N.F4 },
    ],
  },
  // 5. Tidewater Marshes — playful coastal marimba-chip motif (4 bars)
  'region:marshes': {
    tempo: 142,
    wave: 'triangle',
    harmonyWave: 'triangle',
    gain: 0.05,
    notes: [
      { freq: N.A4, beats: 0.5, harmony: N.A3 },
      { freq: N.C5, beats: 0.5, harmony: N.E4 },
      { freq: N.E5, beats: 0.5, harmony: N.A3 },
      { freq: N.D5, beats: 0.5, harmony: N.G4 },
      { freq: N.C5, beats: 1, harmony: N.E4 },
      { freq: N.G4, beats: 0.5, harmony: N.G3 },
      { freq: N.A4, beats: 0.5, harmony: N.D4 },
      { freq: N.C5, beats: 0.5, harmony: N.E4 },
      { freq: N.D5, beats: 0.5, harmony: N.G4 },
      { freq: N.E5, beats: 0.5, harmony: N.B3 },
      { freq: N.A5, beats: 1.5, harmony: N.A4 },
    ],
  },
  // 6. Silverpeak Alpine — crisp crystalline E-major summit bells (4 bars)
  'region:alpine': {
    tempo: 148,
    wave: 'sine',
    harmonyWave: 'triangle',
    gain: 0.052,
    notes: [
      { freq: N.E5, beats: 0.5, harmony: N.E4 },
      { freq: N.Gs5, beats: 0.5, harmony: N.B3 },
      { freq: N.B5, beats: 0.5, harmony: N.E4 },
      { freq: N.A5, beats: 0.5, harmony: N.A4 },
      { freq: N.Gs5, beats: 1, harmony: N.E4 },
      { freq: N.Fs5, beats: 0.5, harmony: N.B3 },
      { freq: N.Gs5, beats: 0.5, harmony: N.E4 },
      { freq: N.A5, beats: 0.5, harmony: N.Cs5 },
      { freq: N.B5, beats: 0.5, harmony: N.Gs4 },
      { freq: N.E5, beats: 1.5, harmony: N.E4 },
    ],
  },
  // Distinct evolution / stage-up fanfare
  evolution: {
    tempo: 168,
    wave: 'square',
    harmonyWave: 'triangle',
    gain: 0.045,
    notes: [
      { freq: N.C5, beats: 0.5, harmony: N.C4 },
      { freq: N.E5, beats: 0.5, harmony: N.G4 },
      { freq: N.G5, beats: 0.5, harmony: N.C4 },
      { freq: N.C6, beats: 1, harmony: N.E4 },
      { freq: N.A5, beats: 0.5, harmony: N.F4 },
      { freq: N.B5, beats: 0.5, harmony: N.G4 },
      { freq: N.C6, beats: 2, harmony: N.C5 },
    ],
  },
  // Unlisted secret-discovery magical chime
  secret: {
    tempo: 176,
    wave: 'triangle',
    harmonyWave: 'sine',
    gain: 0.055,
    notes: [
      { freq: N.G5, beats: 0.35, harmony: N.D4 },
      { freq: N.Fs5, beats: 0.35, harmony: N.D4 },
      { freq: N.Eb5, beats: 0.35, harmony: N.B3 },
      { freq: N.A4, beats: 0.35, harmony: N.E4 },
      { freq: N.Gs4, beats: 0.35, harmony: N.E4 },
      { freq: N.E5, beats: 0.4, harmony: N.A4 },
      { freq: N.Gs5, beats: 0.45, harmony: N.B4 },
      { freq: N.C6, beats: 1.4, harmony: N.E5 },
    ],
  },
  // Echo Stone warm harmonic chord
  echoChord: {
    tempo: 132,
    wave: 'sine',
    harmonyWave: 'triangle',
    gain: 0.052,
    notes: [
      { freq: N.D5, beats: 0.6, harmony: N.A4 },
      { freq: N.Fs5, beats: 0.6, harmony: N.D5 },
      { freq: N.A5, beats: 0.8, harmony: N.Fs5 },
      { freq: N.D5, beats: 1.2, harmony: N.A4 },
    ],
  },
  // Encounter start & friendship success jingles
  encounterStart: {
    tempo: 184,
    wave: 'square',
    harmonyWave: 'triangle',
    gain: 0.04,
    notes: [
      { freq: N.E5, beats: 0.35, harmony: N.E4 },
      { freq: N.G5, beats: 0.35, harmony: N.B3 },
      { freq: N.A5, beats: 0.35, harmony: N.C4 },
      { freq: N.B5, beats: 0.7, harmony: N.E4 },
      { freq: N.G5, beats: 0.35, harmony: N.B3 },
      { freq: N.E5, beats: 0.9, harmony: N.E4 },
    ],
  },
  encounterSuccess: {
    tempo: 164,
    wave: 'triangle',
    harmonyWave: 'square',
    gain: 0.046,
    notes: [
      { freq: N.G5, beats: 0.4, harmony: N.G4 },
      { freq: N.A5, beats: 0.4, harmony: N.F4 },
      { freq: N.B5, beats: 0.4, harmony: N.G4 },
      { freq: N.C6, beats: 1.4, harmony: N.E4 },
    ],
  },
};

const REGION_MOTIF_MAP: Record<string, string> = {
  'clover valley': 'region:clover_valley',
  'emerald pinewoods': 'region:pinewoods',
  pinewoods: 'region:pinewoods',
  'sunstone canyons': 'region:canyons',
  canyons: 'region:canyons',
  'breezebell highlands': 'region:highlands',
  highlands: 'region:highlands',
  'tidewater marshes': 'region:marshes',
  marshes: 'region:marshes',
  'silverpeak alpine': 'region:alpine',
  alpine: 'region:alpine',
};

export function regionMotifKey(regionName: string): string {
  return REGION_MOTIF_MAP[regionName.trim().toLowerCase()] ?? 'region:clover_valley';
}

export function getMotifNotes(name: string): readonly ChiptuneNote[] | null {
  return CHIPTUNE_MOTIFS[name]?.notes ?? null;
}

function getAudioConstructor(): typeof AudioContext | undefined {
  const win = globalThis.window as
    | { AudioContext?: typeof AudioContext; webkitAudioContext?: typeof AudioContext }
    | undefined;
  return win?.AudioContext ?? win?.webkitAudioContext;
}

function scheduleTone(
  ctx: AudioContext,
  frequency: number,
  startTime: number,
  duration: number,
  wave: OscillatorType,
  peakGain: number,
) {
  if (frequency <= 0) return;
  const oscillator = ctx.createOscillator();
  const gain = ctx.createGain();
  oscillator.type = wave;
  oscillator.frequency.value = frequency;
  gain.gain.setValueAtTime(0.0001, startTime);
  gain.gain.exponentialRampToValueAtTime(peakGain, startTime + Math.min(0.012, duration * 0.25));
  gain.gain.exponentialRampToValueAtTime(0.0001, startTime + Math.max(0.04, duration * 0.94));
  oscillator.connect(gain).connect(ctx.destination);
  oscillator.start(startTime);
  oscillator.stop(startTime + duration + 0.015);
  oscillator.onended = () => {
    oscillator.disconnect();
    gain.disconnect();
  };
}

export function playMotif(name: string, audioCtx?: AudioContext): boolean {
  if (!enabled) return false;
  const motif = CHIPTUNE_MOTIFS[name];
  if (!motif) return false;
  const ctx =
    audioCtx ??
    context ??
    (() => {
      const AudioCtor = getAudioConstructor();
      if (!AudioCtor) return null;
      context = new AudioCtor();
      return context;
    })();
  if (!ctx) return false;

  try {
    if (ctx.state === 'suspended') void ctx.resume().catch(() => {});
    const reduced = reducedAudioEnabled();
    // Respect reduced-audio by playing only a gentle 2-note preview at soft volume
    const notes = reduced ? motif.notes.slice(0, 2) : motif.notes;
    const beatSecs = 60 / motif.tempo;
    const leadGain = (motif.gain ?? 0.045) * (reduced ? 0.55 : 1);
    let cursor = ctx.currentTime;
    for (const note of notes) {
      const duration = Math.max(0.06, note.beats * beatSecs);
      scheduleTone(ctx, note.freq, cursor, duration, motif.wave, leadGain);
      if (!reduced && note.harmony) {
        scheduleTone(
          ctx,
          note.harmony,
          cursor,
          duration,
          motif.harmonyWave ?? 'triangle',
          leadGain * 0.55,
        );
      }
      cursor += duration;
    }
    return true;
  } catch {
    return false;
  }
}

export function playRegionMotif(regionName: string, audioCtx?: AudioContext): boolean {
  return playMotif(regionMotifKey(regionName), audioCtx);
}

export function playSound(name: string, audioCtx?: AudioContext) {
  if (!enabled) return;
  if (Object.hasOwn(CHIPTUNE_MOTIFS, name)) {
    playMotif(name, audioCtx);
    return;
  }
  const ctx =
    audioCtx ??
    context ??
    (() => {
      const AudioCtor = getAudioConstructor();
      if (!AudioCtor) return null;
      context = new AudioCtor();
      return context;
    })();
  if (!ctx) return;
  try {
    if (ctx.state === 'suspended') void ctx.resume().catch(() => {});
    const start = ctx.currentTime;
    const peak = reducedAudioEnabled() ? 0.032 : 0.061;
    for (const [index, frequency] of (tunes[name] ?? tunes.select!).entries()) {
      const time = start + index * 0.078;
      scheduleTone(ctx, frequency, time, 0.14, 'triangle', peak);
    }
  } catch {}
}
