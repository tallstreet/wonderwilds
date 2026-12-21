import assert from 'node:assert/strict';
import test from 'node:test';
import {
  EARLYBIRD_SAMPLE_RATE,
  argmaxWithProb,
  computeRms,
  concatFloat32,
  decodeEarlybirdTokens,
  isEarlybirdManifest,
  resampleTo16kMono,
  trimSilence,
} from './earlybird-decode.ts';
import { createEarlybirdRecognizer, resolveEarlybirdModelUrl } from './earlybird-recognizer.ts';
import type { SoundSwapRecognizer } from './sound-swap.ts';

test('decodeEarlybirdTokens strips special tokens and restores SentencePiece word boundaries', () => {
  const vocab = ['<unk>', '<s>', '</s>', '\u2581shop', '\u2581hop', '\u2581sh', 'ut'];
  assert.equal(decodeEarlybirdTokens([1, 3, 2], vocab), 'shop');
  assert.equal(decodeEarlybirdTokens([1, 4, 5, 6, 2], vocab), 'hop shut');
  assert.equal(decodeEarlybirdTokens([1, 2], vocab), '');
});

test('resampleTo16kMono downsamples 48 kHz PCM to 16 kHz accurately', () => {
  const input = new Float32Array(480);
  for (let i = 0; i < input.length; i += 1) {
    input[i] = Math.sin((2 * Math.PI * 440 * i) / 48000);
  }
  const out = resampleTo16kMono(input, 48000, EARLYBIRD_SAMPLE_RATE);
  assert.equal(out.length, 160);
  assert.ok(computeRms(out) > 0.65, 'preserves sine energy after resampling');
});

test('trimSilence removes dead air and returns empty array for silence', () => {
  const silence = new Float32Array(16000);
  assert.equal(trimSilence(silence).length, 0);

  const speech = new Float32Array(16000);
  for (let i = 6000; i < 10000; i += 1) speech[i] = 0.25;
  const trimmed = trimSilence(speech, 16000, 0.02, 100);
  assert.ok(trimmed.length < speech.length, 'trims outer silence');
  assert.ok(trimmed.length >= 4000, 'retains active speech segment');
});

test('concatFloat32 and argmaxWithProb compute exact outputs', () => {
  const merged = concatFloat32([new Float32Array([1, 2]), new Float32Array([3, 4])]);
  assert.deepEqual(Array.from(merged), [1, 2, 3, 4]);

  const logits = new Float32Array([0.1, 2.5, 0.2, -1.0, 0.5, 5.0]);
  const best = argmaxWithProb(logits, 3, 3);
  assert.equal(best.tokenId, 2);
  assert.ok(best.prob > 0.98);
});

test('isEarlybirdManifest validates schema bounds and rejects path traversal', () => {
  const valid = {
    schemaVersion: 1,
    modelId: 'sahilmahendrakar/Earlybird-29M',
    license: 'MIT',
    sampleRate: 16000,
    bosTokenId: 1,
    eosTokenId: 2,
    padTokenId: 0,
    vocabSize: 19007,
    files: {
      encoder: { path: 'encoder.onnx', bytes: 11000000, sha256: 'a'.repeat(64) },
      decoder: { path: 'decoder.onnx', bytes: 18800000, sha256: 'b'.repeat(64) },
      vocab: { path: 'vocab.json', bytes: 199000, sha256: 'c'.repeat(64) },
    },
  };
  assert.equal(isEarlybirdManifest(valid), true);

  const traversal = {
    ...valid,
    files: {
      ...valid.files,
      encoder: { ...valid.files.encoder, path: '../secret.onnx' },
    },
  };
  assert.equal(isEarlybirdManifest(traversal), false);
});

test('createEarlybirdRecognizer falls back cleanly when browser audio APIs are absent', () => {
  let started = false;
  let stopped = false;
  const fallback: SoundSwapRecognizer = {
    supported: true,
    start(cb) {
      started = true;
      cb.onTranscript('hop', true);
    },
    stop() {
      stopped = true;
    },
  };

  const recognizer = createEarlybirdRecognizer({ fallback });
  assert.equal(recognizer.supported, true);

  let received = '';
  recognizer.start({
    onStateChange() {},
    onTranscript(spoken) {
      received = spoken;
    },
    onError() {},
  });
  assert.equal(started, true);
  assert.equal(received, 'hop');

  recognizer.stop();
  assert.equal(stopped, true);
});

test('resolveEarlybirdModelUrl respects Vite subpath BASE_URL and explicit overrides', () => {
  assert.equal(resolveEarlybirdModelUrl(undefined, '/'), '/assets/models/earlybird');
  assert.equal(
    resolveEarlybirdModelUrl(undefined, '/wonderwilds/'),
    '/wonderwilds/assets/models/earlybird',
  );
  assert.equal(
    resolveEarlybirdModelUrl(undefined, '/wonderwilds'),
    '/wonderwilds/assets/models/earlybird',
  );
  assert.equal(
    resolveEarlybirdModelUrl('https://cdn.example.com/earlybird', '/wonderwilds/'),
    'https://cdn.example.com/earlybird',
  );
});
