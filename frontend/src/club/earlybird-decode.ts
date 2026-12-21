export const EARLYBIRD_SAMPLE_RATE = 16000;
export const EARLYBIRD_BOS_TOKEN_ID = 1;
export const EARLYBIRD_EOS_TOKEN_ID = 2;
export const EARLYBIRD_PAD_TOKEN_ID = 0;

export interface EarlybirdAssetFile {
  path: string;
  bytes: number;
  sha256: string;
}

export interface EarlybirdManifest {
  schemaVersion: number;
  modelId: string;
  license: string;
  sampleRate: number;
  bosTokenId: number;
  eosTokenId: number;
  padTokenId: number;
  vocabSize: number;
  files: {
    encoder: EarlybirdAssetFile;
    decoder: EarlybirdAssetFile;
    vocab: EarlybirdAssetFile;
  };
}

function isAssetFile(value: unknown): value is EarlybirdAssetFile {
  if (!value || typeof value !== 'object') return false;
  const v = value as Record<string, unknown>;
  return (
    typeof v.path === 'string' &&
    v.path.length > 0 &&
    !v.path.includes('..') &&
    !v.path.startsWith('/') &&
    typeof v.bytes === 'number' &&
    Number.isFinite(v.bytes) &&
    v.bytes > 0 &&
    typeof v.sha256 === 'string' &&
    /^[a-f0-9]{64}$/i.test(v.sha256)
  );
}

export function isEarlybirdManifest(value: unknown): value is EarlybirdManifest {
  if (!value || typeof value !== 'object') return false;
  const v = value as Record<string, unknown>;
  const files = v.files as Record<string, unknown> | undefined;
  return (
    v.schemaVersion === 1 &&
    typeof v.modelId === 'string' &&
    typeof v.license === 'string' &&
    v.sampleRate === EARLYBIRD_SAMPLE_RATE &&
    typeof v.bosTokenId === 'number' &&
    typeof v.eosTokenId === 'number' &&
    typeof v.padTokenId === 'number' &&
    typeof v.vocabSize === 'number' &&
    v.vocabSize > 0 &&
    Boolean(files) &&
    isAssetFile(files?.encoder) &&
    isAssetFile(files?.decoder) &&
    isAssetFile(files?.vocab)
  );
}

/**
 * Decodes Earlybird SentencePiece token IDs into plain text, skipping special tokens.
 */
export function decodeEarlybirdTokens(
  tokenIds: readonly number[],
  vocab: readonly string[],
  specialIds: ReadonlySet<number> = new Set([
    EARLYBIRD_PAD_TOKEN_ID,
    EARLYBIRD_BOS_TOKEN_ID,
    EARLYBIRD_EOS_TOKEN_ID,
  ]),
): string {
  let out = '';
  for (const id of tokenIds) {
    if (specialIds.has(id)) continue;
    const piece = vocab[id];
    if (piece !== undefined) out += piece;
  }
  return out
    .replace(/\u2581/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/**
 * Computes root-mean-square amplitude of a float32 PCM frame.
 */
export function computeRms(samples: Float32Array): number {
  if (samples.length === 0) return 0;
  let sum = 0;
  for (let i = 0; i < samples.length; i += 1) {
    const s = samples[i] ?? 0;
    sum += s * s;
  }
  return Math.sqrt(sum / samples.length);
}

/**
 * Linearly resamples mono float32 audio from `inputSampleRate` to 16 kHz.
 */
export function resampleTo16kMono(
  input: Float32Array,
  inputSampleRate: number,
  targetSampleRate = EARLYBIRD_SAMPLE_RATE,
): Float32Array {
  if (input.length === 0 || inputSampleRate <= 0) return new Float32Array(0);
  if (inputSampleRate === targetSampleRate) return input.slice();
  const ratio = inputSampleRate / targetSampleRate;
  const outLength = Math.max(1, Math.round(input.length / ratio));
  const out = new Float32Array(outLength);
  for (let i = 0; i < outLength; i += 1) {
    const srcPos = i * ratio;
    const lo = Math.floor(srcPos);
    const hi = Math.min(input.length - 1, lo + 1);
    const frac = srcPos - lo;
    const a = input[lo] ?? 0;
    const b = input[hi] ?? 0;
    out[i] = a + (b - a) * frac;
  }
  return out;
}

/**
 * Trims leading and trailing silence while retaining a small acoustic margin.
 */
export function trimSilence(
  samples: Float32Array,
  sampleRate = EARLYBIRD_SAMPLE_RATE,
  threshold = 0.012,
  padMs = 120,
): Float32Array {
  if (samples.length === 0) return samples;
  const frameLen = Math.max(1, Math.floor(sampleRate * 0.02));
  const padSamples = Math.floor((sampleRate * padMs) / 1000);
  let firstActive = -1;
  let lastActive = -1;

  for (let offset = 0; offset < samples.length; offset += frameLen) {
    const end = Math.min(samples.length, offset + frameLen);
    let peak = 0;
    for (let i = offset; i < end; i += 1) {
      const mag = Math.abs(samples[i] ?? 0);
      if (mag > peak) peak = mag;
    }
    if (peak >= threshold) {
      if (firstActive === -1) firstActive = offset;
      lastActive = end;
    }
  }

  if (firstActive === -1) return new Float32Array(0);
  const start = Math.max(0, firstActive - padSamples);
  const stop = Math.min(samples.length, lastActive + padSamples);
  return samples.slice(start, stop);
}

/**
 * Concatenates multiple PCM chunks into one contiguous Float32Array.
 */
export function concatFloat32(chunks: readonly Float32Array[]): Float32Array {
  let total = 0;
  for (const c of chunks) total += c.length;
  const out = new Float32Array(total);
  let offset = 0;
  for (const c of chunks) {
    out.set(c, offset);
    offset += c.length;
  }
  return out;
}

/**
 * Returns the argmax index and softmax probability of the winning logit for the last token row.
 */
export function argmaxWithProb(
  logits: Float32Array,
  rowOffset: number,
  vocabSize: number,
): { tokenId: number; prob: number } {
  let bestIdx = 0;
  let bestVal = -Infinity;
  for (let i = 0; i < vocabSize; i += 1) {
    const v = logits[rowOffset + i] ?? -Infinity;
    if (v > bestVal) {
      bestVal = v;
      bestIdx = i;
    }
  }
  let denom = 0;
  for (let i = 0; i < vocabSize; i += 1) {
    denom += Math.exp((logits[rowOffset + i] ?? -Infinity) - bestVal);
  }
  return {
    tokenId: bestIdx,
    prob: denom > 0 ? 1 / denom : 0,
  };
}
