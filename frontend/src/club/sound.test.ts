import assert from 'node:assert/strict';
import test from 'node:test';
import {
  CHIPTUNE_MOTIFS,
  getMotifNotes,
  playMotif,
  playRegionMotif,
  regionMotifKey,
  setReducedAudio,
  setSoundEnabled,
} from './sound.ts';

function fakeAudioContext() {
  const scheduled: { wave: OscillatorType; freq: number; start: number; stop: number }[] = [];
  const ctx = {
    state: 'running',
    currentTime: 0,
    destination: {},
    resume: () => Promise.resolve(),
    createOscillator() {
      const osc = {
        type: 'sine' as OscillatorType,
        frequency: { value: 0 },
        onended: null as (() => void) | null,
        connect(target: unknown) {
          return target;
        },
        disconnect() {},
        start(t: number) {
          scheduled.push({ wave: osc.type, freq: osc.frequency.value, start: t, stop: t });
        },
        stop(t: number) {
          const last = scheduled.at(-1);
          if (last) last.stop = t;
        },
      };
      return osc;
    },
    createGain() {
      return {
        gain: {
          setValueAtTime() {},
          exponentialRampToValueAtTime() {},
        },
        connect(target: unknown) {
          return target;
        },
        disconnect() {},
      };
    },
  } as unknown as AudioContext;
  return { ctx, scheduled };
}

test('all 6 regions map to distinct chiptune motifs with 10+ notes', () => {
  const regions = [
    'Clover Valley',
    'Emerald Pinewoods',
    'Sunstone Canyons',
    'Breezebell Highlands',
    'Tidewater Marshes',
    'Silverpeak Alpine',
  ];
  const keys = new Set(regions.map(regionMotifKey));
  assert.equal(keys.size, 6);
  for (const key of keys) {
    const notes = getMotifNotes(key);
    assert.ok(notes && notes.length >= 10, `expected melody for ${key}`);
  }
  assert.ok(CHIPTUNE_MOTIFS.evolution);
  assert.ok(CHIPTUNE_MOTIFS.secret);
  assert.ok(CHIPTUNE_MOTIFS.echoChord);
  assert.ok(CHIPTUNE_MOTIFS.encounterStart);
  assert.ok(CHIPTUNE_MOTIFS.encounterSuccess);
});

test('playRegionMotif respects mute toggle and reduced-audio mode', () => {
  setReducedAudio(false);
  setSoundEnabled(false);
  const muted = fakeAudioContext();
  assert.equal(playRegionMotif('Clover Valley', muted.ctx), false);
  assert.equal(muted.scheduled.length, 0);

  setSoundEnabled(true);
  const normal = fakeAudioContext();
  assert.equal(playRegionMotif('Silverpeak Alpine', normal.ctx), true);
  assert.ok(normal.scheduled.length > 4);

  setReducedAudio(true);
  const reduced = fakeAudioContext();
  assert.equal(playMotif('evolution', reduced.ctx), true);
  assert.equal(reduced.scheduled.length, 2);

  // Restore defaults
  setReducedAudio(null);
  setSoundEnabled(true);
});
