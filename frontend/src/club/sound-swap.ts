import { createEarlybirdRecognizer } from './earlybird-recognizer.ts';
import { playSound, soundEnabled } from './sound.ts';

export interface SoundSwapStateView {
  missionId: string;
  scene: string;
  step: number;
  total: number;
  tiles: string[];
  changedIndex?: number;
  previousTile?: string;
  missed?: boolean;
  highlightIndex?: number;
  soundHint?: string;
}

export interface SoundSwapRecognizerCallbacks {
  onTranscript: (spoken: string, isFinal: boolean) => void;
  onStateChange: (listening: boolean) => void;
  onError: (message: string) => void;
}

/**
 * Pluggable speech recognizer boundary so Web Speech API can be replaced or
 * paired with a local in-browser ONNX phoneme/ASR model without touching UI or
 * server-authoritative game logic.
 */
export interface SoundSwapRecognizer {
  readonly supported: boolean;
  start(callbacks: SoundSwapRecognizerCallbacks): void;
  stop(): void;
  dispose?(): void;
}

interface SpeechRecognitionEventLike {
  results: {
    length: number;
    [index: number]: {
      isFinal: boolean;
      [index: number]: { transcript: string } | undefined;
    };
  };
}

interface SpeechRecognitionLike {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  maxAlternatives: number;
  onstart: (() => void) | null;
  onend: (() => void) | null;
  onerror: ((event: { error?: string }) => void) | null;
  onresult: ((event: SpeechRecognitionEventLike) => void) | null;
  start(): void;
  stop(): void;
  abort(): void;
}

type SpeechRecognitionCtor = new () => SpeechRecognitionLike;

function getSpeechRecognitionCtor(): SpeechRecognitionCtor | null {
  const win = globalThis as unknown as {
    SpeechRecognition?: SpeechRecognitionCtor;
    webkitSpeechRecognition?: SpeechRecognitionCtor;
  };
  return win.SpeechRecognition ?? win.webkitSpeechRecognition ?? null;
}

export function createWebSpeechRecognizer(): SoundSwapRecognizer {
  const Ctor = getSpeechRecognitionCtor();
  let recognition: SpeechRecognitionLike | null = null;

  return {
    get supported() {
      return Ctor !== null;
    },
    start(callbacks) {
      if (!Ctor) {
        callbacks.onError(
          'Microphone listening is not available in this browser. Type the word below.',
        );
        return;
      }
      if (recognition) {
        try {
          recognition.abort();
        } catch {}
        recognition = null;
      }
      const rec = new Ctor();
      rec.lang = 'en-US';
      rec.continuous = false;
      rec.interimResults = true;
      rec.maxAlternatives = 3;
      recognition = rec;
      rec.onstart = () => {
        callbacks.onStateChange(true);
      };
      rec.onend = () => {
        callbacks.onStateChange(false);
      };
      rec.onerror = (event) => {
        callbacks.onStateChange(false);
        const code = event.error ?? 'error';
        if (code === 'not-allowed' || code === 'service-not-allowed') {
          callbacks.onError(
            'Microphone permission was blocked. You can type the word below instead.',
          );
        } else if (code !== 'no-speech' && code !== 'aborted') {
          callbacks.onError('Could not hear clearly — tap the mic again or type the word below.');
        }
      };
      rec.onresult = (event) => {
        let latest = '';
        let isFinal = false;
        for (let i = 0; i < event.results.length; i += 1) {
          const result = event.results[i];
          const alt = result?.[0];
          if (alt?.transcript) {
            latest = alt.transcript.trim();
            isFinal = Boolean(result.isFinal);
          }
        }
        if (latest) callbacks.onTranscript(latest, isFinal);
      };
      try {
        rec.start();
      } catch {
        callbacks.onStateChange(false);
        callbacks.onError('Could not start microphone. Type the word below instead.');
      }
    },
    stop() {
      if (!recognition) return;
      const rec = recognition;
      recognition = null;
      rec.onstart = null;
      rec.onend = null;
      rec.onerror = null;
      rec.onresult = null;
      try {
        rec.abort();
      } catch {}
    },
  };
}

const UNVOICED_CONSONANTS: Record<
  string,
  { freq: number; q: number; duration: number; gain: number; attack: number }
> = {
  sh: { freq: 2700, q: 1.6, duration: 0.24, gain: 0.22, attack: 0.03 },
  h: { freq: 1350, q: 0.9, duration: 0.14, gain: 0.18, attack: 0.02 },
  p: { freq: 900, q: 1.1, duration: 0.055, gain: 0.24, attack: 0.004 },
  t: { freq: 4400, q: 2.2, duration: 0.05, gain: 0.22, attack: 0.003 },
};

const VOWEL_SPEECH: Record<string, string> = {
  o: 'ah',
  u: 'uh',
};

let phonemeAudioCtx: AudioContext | null = null;

function synthesizeConsonantPhoneme(key: string): boolean {
  const spec = UNVOICED_CONSONANTS[key];
  if (!spec) return false;
  const AudioCtx =
    globalThis.AudioContext ??
    (globalThis as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AudioCtx) return false;
  try {
    phonemeAudioCtx ??= new AudioCtx();
    const ctx = phonemeAudioCtx;
    if (ctx.state === 'suspended') void ctx.resume();
    const sampleCount = Math.max(1, Math.floor(ctx.sampleRate * spec.duration));
    const buffer = ctx.createBuffer(1, sampleCount, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < sampleCount; i += 1) {
      data[i] = Math.random() * 2 - 1;
    }
    const source = ctx.createBufferSource();
    source.buffer = buffer;

    const filter = ctx.createBiquadFilter();
    filter.type = 'bandpass';
    filter.frequency.value = spec.freq;
    filter.Q.value = spec.q;

    const gain = ctx.createGain();
    const now = ctx.currentTime;
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.linearRampToValueAtTime(spec.gain, now + spec.attack);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + spec.duration);

    source.connect(filter);
    filter.connect(gain);
    gain.connect(ctx.destination);
    source.start(now);
    source.stop(now + spec.duration + 0.01);
    return true;
  } catch {
    return false;
  }
}

export function phonemeCueFor(tile: string): string {
  const key = tile.trim().toLowerCase();
  if (key in UNVOICED_CONSONANTS) return key;
  return VOWEL_SPEECH[key] ?? key;
}

export function playTileSound(tile: string) {
  if (!soundEnabled()) return;
  const key = tile.trim().toLowerCase();
  playSound('select');
  if (synthesizeConsonantPhoneme(key)) return;
  try {
    const synth = globalThis.speechSynthesis;
    if (!synth || typeof SpeechSynthesisUtterance === 'undefined') return;
    synth.cancel();
    const utterance = new SpeechSynthesisUtterance(phonemeCueFor(key));
    utterance.lang = 'en-US';
    utterance.rate = 0.78;
    utterance.pitch = 1.08;
    synth.speak(utterance);
  } catch {}
}

function crabSvg(): string {
  return `<svg class="ss-crab-svg" viewBox="0 0 96 76" width="84" height="66" aria-hidden="true">
    <g stroke="#4b2e35" stroke-width="4" stroke-linecap="round" stroke-linejoin="round">
      <path d="M22 44 C10 38 7 24 14 14 C19 9 25 14 23 22 C28 16 32 23 27 31" fill="#f36c3d"/>
      <path d="M74 44 C86 38 89 24 82 14 C77 9 71 14 73 22 C68 16 64 23 69 31" fill="#f36c3d"/>
      <path d="M24 54 C14 58 10 64 11 70" fill="none"/>
      <path d="M31 59 C23 64 21 69 23 73" fill="none"/>
      <path d="M72 54 C82 58 86 64 85 70" fill="none"/>
      <path d="M65 59 C73 64 75 69 73 73" fill="none"/>
      <ellipse cx="48" cy="46" rx="26" ry="20" fill="#f47244"/>
      <ellipse cx="48" cy="53" rx="16" ry="11" fill="#fde3c4" stroke="none"/>
      <circle cx="37" cy="24" r="9.5" fill="#fff"/>
      <circle cx="59" cy="24" r="9.5" fill="#fff"/>
      <circle cx="38.5" cy="24.5" r="4.8" fill="#2c222a" stroke="none"/>
      <circle cx="57.5" cy="24.5" r="4.8" fill="#2c222a" stroke="none"/>
      <circle cx="36.5" cy="22" r="2" fill="#fff" stroke="none"/>
      <circle cx="55.5" cy="22" r="2" fill="#fff" stroke="none"/>
      <path d="M40 48 Q48 55 56 48" fill="none" stroke-width="3.2"/>
    </g>
    <ellipse cx="30" cy="49" rx="4.2" ry="2.5" fill="#ff9eb5" opacity="0.8"/>
    <ellipse cx="66" cy="49" rx="4.2" ry="2.5" fill="#ff9eb5" opacity="0.8"/>
  </svg>`;
}

export interface SoundSwapMountOptions {
  host: HTMLElement;
  state: SoundSwapStateView | null;
  completed?: boolean;
  busy?: boolean;
  recognizer?: SoundSwapRecognizer;
  onSubmitSpoken: (spoken: string) => void;
  onReplay: () => void;
  onClose: () => void;
}

export interface SoundSwapController {
  update(next: { state: SoundSwapStateView | null; completed?: boolean; busy?: boolean }): void;
  destroy(): void;
}

export function mountSoundSwapActivity(options: SoundSwapMountOptions): SoundSwapController {
  const recognizer =
    options.recognizer ?? createEarlybirdRecognizer({ fallback: createWebSpeechRecognizer() });
  let currentState = options.state;
  let completed = Boolean(options.completed);
  let busy = Boolean(options.busy);
  let listening = false;
  let destroyed = false;
  let heardText = '';
  let statusNote = '';
  let submissionSeq = 0;
  let lastHintKey = '';

  const card = document.createElement('div');
  card.className = 'ss-card';
  card.setAttribute('role', 'dialog');
  card.setAttribute('aria-modal', 'true');
  card.setAttribute('aria-label', 'Scuttle’s Sound-Swap');

  const top = document.createElement('div');
  top.className = 'ss-top';

  const dots = document.createElement('div');
  dots.className = 'ss-dots';
  dots.setAttribute('aria-label', 'Word chain progress');

  const closeBtn = document.createElement('button');
  closeBtn.type = 'button';
  closeBtn.className = 'ss-close';
  closeBtn.setAttribute('aria-label', 'Close Sound-Swap');
  closeBtn.textContent = '×';
  closeBtn.addEventListener('click', () => {
    recognizer.stop();
    listening = false;
    options.onClose();
  });

  top.append(dots, closeBtn);

  const stage = document.createElement('div');
  stage.className = 'ss-stage';

  const crabTrack = document.createElement('div');
  crabTrack.className = 'ss-crab-track';
  const crab = document.createElement('div');
  crab.className = 'ss-crab';
  crab.innerHTML = crabSvg();
  crabTrack.append(crab);

  const tilesRow = document.createElement('div');
  tilesRow.className = 'ss-tiles';
  tilesRow.setAttribute('role', 'group');
  tilesRow.setAttribute('aria-label', 'Sound tiles');

  const hintBanner = document.createElement('p');
  hintBanner.className = 'ss-hint';
  hintBanner.setAttribute('aria-live', 'polite');

  stage.append(crabTrack, tilesRow, hintBanner);

  const controls = document.createElement('div');
  controls.className = 'ss-controls';

  const micBtn = document.createElement('button');
  micBtn.type = 'button';
  micBtn.className = 'ss-mic';
  micBtn.innerHTML = `<svg viewBox="0 0 24 24" width="28" height="28" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10a7 7 0 0 0 14 0"/><path d="M12 17v4"/><path d="M8 21h8"/></svg>`;
  micBtn.setAttribute('aria-label', 'Read word out loud');

  const micLabel = document.createElement('p');
  micLabel.className = 'ss-mic-label';
  micLabel.setAttribute('aria-live', 'polite');

  const form = document.createElement('form');
  form.className = 'ss-fallback';
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 'ss-input';
  input.placeholder = 'Or type what you read…';
  input.autocomplete = 'off';
  input.spellcheck = false;
  input.setAttribute('aria-label', 'Type the word you read');
  const submitBtn = document.createElement('button');
  submitBtn.type = 'submit';
  submitBtn.className = 'ss-submit';
  submitBtn.textContent = 'Read';
  form.append(input, submitBtn);

  form.addEventListener('submit', (event) => {
    event.preventDefault();
    if (destroyed || busy || completed) return;
    const value = input.value.trim();
    if (!value) return;
    recognizer.stop();
    listening = false;
    heardText = value;
    statusNote = '';
    input.value = '';
    renderControls();
    options.onSubmitSpoken(value);
  });

  micBtn.addEventListener('click', () => {
    if (destroyed || busy || completed) return;
    if (listening) {
      recognizer.stop();
      listening = false;
      renderControls();
      return;
    }
    statusNote = '';
    heardText = '';
    recognizer.start({
      onStateChange(nextListening) {
        if (destroyed) return;
        listening = nextListening;
        renderControls();
      },
      onTranscript(spoken, isFinal) {
        if (destroyed) return;
        heardText = spoken;
        renderControls();
        if (isFinal && !busy && !completed) {
          recognizer.stop();
          listening = false;
          options.onSubmitSpoken(spoken);
        }
      },
      onError(message) {
        if (destroyed) return;
        statusNote = message;
        renderControls();
      },
    });
  });

  controls.append(micBtn, micLabel, form);

  const doneBox = document.createElement('div');
  doneBox.className = 'ss-done';
  doneBox.hidden = true;
  const doneTitle = document.createElement('h2');
  doneTitle.className = 'ss-done-title';
  doneTitle.textContent = 'Chain done.';
  const doneSub = document.createElement('p');
  doneSub.className = 'ss-done-sub';
  doneSub.textContent = 'shop · hop · hot · shot · shut';
  const doneActions = document.createElement('div');
  doneActions.className = 'ss-done-actions';
  const replayBtn = document.createElement('button');
  replayBtn.type = 'button';
  replayBtn.className = 'ss-btn ss-btn--primary';
  replayBtn.textContent = 'Play again';
  replayBtn.addEventListener('click', () => options.onReplay());
  const backBtn = document.createElement('button');
  backBtn.type = 'button';
  backBtn.className = 'ss-btn';
  backBtn.textContent = 'Back to village';
  backBtn.addEventListener('click', () => options.onClose());
  doneActions.append(replayBtn, backBtn);
  doneBox.append(doneTitle, doneSub, doneActions);

  card.append(top, stage, controls, doneBox);
  options.host.replaceChildren(card);

  function renderDots() {
    const total = currentState?.total ?? 5;
    const filled = completed ? total : (currentState?.step ?? 0);
    dots.replaceChildren();
    for (let i = 0; i < total; i += 1) {
      const dot = document.createElement('span');
      dot.className =
        i < filled
          ? 'ss-dot ss-dot--done'
          : i === filled && !completed
            ? 'ss-dot ss-dot--now'
            : 'ss-dot';
      dot.dataset.soundSwapDot = String(i);
      dots.append(dot);
    }
  }

  function renderStage() {
    if (completed || !currentState) {
      tilesRow.hidden = true;
      hintBanner.hidden = true;
      doneBox.hidden = false;
      controls.hidden = true;
      crab.style.setProperty('--crab-offset', '0%');
      crab.classList.add('ss-crab--celebrate');
      return;
    }

    tilesRow.hidden = false;
    hintBanner.hidden = false;
    doneBox.hidden = true;
    controls.hidden = false;
    crab.classList.remove('ss-crab--celebrate');

    const { tiles, changedIndex, highlightIndex, missed, soundHint, step } = currentState;
    const focusIndex = missed
      ? (highlightIndex ?? changedIndex ?? 0)
      : (changedIndex ?? Math.floor(tiles.length / 2));

    tilesRow.replaceChildren();
    let focusBtn: HTMLButtonElement | null = null;
    tiles.forEach((tile, idx) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'ss-tile';
      if (tile.length > 1) btn.classList.add('ss-tile--digraph');
      if (changedIndex === idx && !missed) btn.classList.add('ss-tile--changed');
      if (missed && highlightIndex === idx) btn.classList.add('ss-tile--hint');
      btn.dataset.tileIndex = String(idx);
      btn.dataset.tile = tile;
      btn.setAttribute('aria-label', `Sound tile ${tile}. Tap to hear this sound.`);
      btn.textContent = tile;
      btn.addEventListener('click', () => playTileSound(tile));
      if (idx === focusIndex) focusBtn = btn;
      tilesRow.append(btn);
    });

    const alignCrabToTile = () => {
      if (destroyed) return;
      const trackRect = crabTrack.getBoundingClientRect();
      const tileRect = focusBtn?.getBoundingClientRect();
      if (trackRect.width > 0 && tileRect && tileRect.width > 0) {
        const trackCenter = trackRect.left + trackRect.width / 2;
        const tileCenter = tileRect.left + tileRect.width / 2;
        crab.style.setProperty('--crab-offset', `${(tileCenter - trackCenter).toFixed(1)}px`);
      } else {
        const fallbackPx = tiles.length <= 1 ? 0 : ((focusIndex / (tiles.length - 1)) * 2 - 1) * 92;
        crab.style.setProperty('--crab-offset', `${fallbackPx.toFixed(1)}px`);
      }
    };
    alignCrabToTile();
    requestAnimationFrame(alignCrabToTile);

    if (missed && soundHint) {
      hintBanner.textContent = `Listen to the changed sound: “${soundHint}” — tap the glowing tile to hear it again.`;
      if (!busy) {
        const hintKey = `${step}:${highlightIndex ?? 0}:${soundHint}:${submissionSeq}`;
        if (hintKey !== lastHintKey) {
          lastHintKey = hintKey;
          playTileSound(soundHint);
        }
      }
    } else if (changedIndex !== undefined && currentState.previousTile) {
      hintBanner.textContent = 'Scuttle swapped one sound tile. Read the new word out loud!';
    } else {
      hintBanner.textContent = 'Read this word out loud to start the chain.';
    }
  }

  function renderControls() {
    micBtn.disabled = busy || completed;
    micBtn.classList.toggle('ss-mic--listening', listening);
    micBtn.setAttribute('aria-pressed', String(listening));
    input.disabled = busy || completed;
    submitBtn.disabled = busy || completed;

    if (statusNote) {
      micLabel.textContent = statusNote;
    } else if (busy) {
      micLabel.textContent = 'Checking…';
    } else if (listening) {
      micLabel.textContent = heardText ? `Listening… “${heardText}”` : 'Listening…';
    } else if (!recognizer.supported) {
      micLabel.textContent = 'Type the word you read below, or tap any tile to hear its sound.';
    } else if (heardText) {
      micLabel.textContent = `Heard “${heardText}” — tap the mic to read again.`;
    } else {
      micLabel.textContent = 'Tap the mic and read the word out loud';
    }
  }

  function renderAll() {
    renderDots();
    renderStage();
    renderControls();
  }

  renderAll();

  return {
    update(next) {
      const nextBusy = Boolean(next.busy);
      if (nextBusy && !busy) submissionSeq += 1;
      currentState = next.state;
      completed = Boolean(next.completed);
      busy = nextBusy;
      if (!next.state?.missed) {
        heardText = '';
        statusNote = '';
      }
      renderAll();
    },
    destroy() {
      destroyed = true;
      listening = false;
      recognizer.stop();
      recognizer.dispose?.();
      options.host.replaceChildren();
    },
  };
}
