const SOUND_KEY = 'wonderwilds.sound';
const LEGACY_SOUND_KEY = 'pawbound.sound';

let context: AudioContext | null = null;
let enabled = true;
try {
  enabled = (localStorage.getItem(SOUND_KEY) ?? localStorage.getItem(LEGACY_SOUND_KEY)) !== 'off';
} catch {}

export function soundEnabled() {
  return enabled;
}

export function toggleSound() {
  enabled = !enabled;
  try {
    localStorage.setItem(SOUND_KEY, enabled ? 'on' : 'off');
    localStorage.removeItem(LEGACY_SOUND_KEY);
  } catch {}
  if (enabled) playSound('select');
  return enabled;
}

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

export function playSound(name: string) {
  if (!enabled) return;
  const Audio =
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Audio) return;
  try {
    context ??= new Audio();
    if (context.state === 'suspended') void context.resume().catch(() => {});
    const start = context.currentTime;
    for (const [index, frequency] of (tunes[name] ?? tunes.select!).entries()) {
      const time = start + index * 0.078;
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      oscillator.type = 'triangle';
      oscillator.frequency.value = frequency;
      gain.gain.setValueAtTime(0.0001, time);
      gain.gain.exponentialRampToValueAtTime(0.061, time + 0.009);
      gain.gain.exponentialRampToValueAtTime(0.0001, time + 0.14);
      oscillator.connect(gain).connect(context.destination);
      oscillator.start(time);
      oscillator.stop(time + 0.15);
      oscillator.onended = () => {
        oscillator.disconnect();
        gain.disconnect();
      };
    }
  } catch {}
}
