import * as ort from 'onnxruntime-web/wasm';
import ortWasmUrl from 'onnxruntime-web/ort-wasm-simd-threaded.wasm?url';
import {
  argmaxWithProb,
  decodeEarlybirdTokens,
  isEarlybirdManifest,
  type EarlybirdManifest,
} from './earlybird-decode';

ort.env.wasm.numThreads = 1;
ort.env.wasm.wasmPaths = { wasm: ortWasmUrl };

const CACHE_NAME = 'wonderwilds-earlybird-v1';
const MIN_SAMPLES = 1280; // 80 ms at 16 kHz
const MAX_SAMPLES = 160000; // 10 s at 16 kHz
const DEFAULT_MAX_TOKENS = 16;

type WorkerRequest =
  | { id: number; type: 'init'; modelBaseUrl: string }
  | { id: number; type: 'transcribe'; pcm: Float32Array; maxTokens?: number };

type WorkerResponse =
  | { id: number; type: 'ready'; modelId: string }
  | { id: number; type: 'result'; text: string; confidence: number; durationMs: number }
  | { id: number; type: 'error'; message: string };

interface LoadedModel {
  baseUrl: string;
  manifest: EarlybirdManifest;
  vocab: string[];
  encoder: ort.InferenceSession;
  decoder: ort.InferenceSession;
}

let loaded: LoadedModel | null = null;
let loadingPromise: Promise<LoadedModel> | null = null;

function joinBase(baseUrl: string, relPath: string): string {
  const cleanBase = baseUrl.replace(/\/+$/, '');
  const cleanRel = relPath.replace(/^\/+/, '');
  return `${cleanBase}/${cleanRel}`;
}

async function sha256Hex(buffer: ArrayBuffer): Promise<string | null> {
  if (typeof crypto === 'undefined' || !crypto.subtle) return null;
  const digest = await crypto.subtle.digest('SHA-256', buffer);
  const bytes = new Uint8Array(digest);
  let hex = '';
  for (let i = 0; i < bytes.length; i += 1) {
    hex += bytes[i]!.toString(16).padStart(2, '0');
  }
  return hex;
}

function buildCacheKey(url: string, sha256: string): string {
  const sep = url.includes('?') ? '&' : '?';
  return `${url}${sep}sha256=${encodeURIComponent(sha256)}`;
}

async function fetchCachedArrayBuffer(url: string, expectedSha256: string): Promise<ArrayBuffer> {
  const normalizedSha256 = expectedSha256.toLowerCase();
  const cacheKey = buildCacheKey(url, normalizedSha256);
  if (typeof caches !== 'undefined') {
    try {
      const cache = await caches.open(CACHE_NAME);
      const cached = await cache.match(cacheKey);
      if (cached?.ok) {
        const cachedBuf = await cached.arrayBuffer();
        const actual = await sha256Hex(cachedBuf);
        if (actual === null || actual === normalizedSha256) {
          return cachedBuf;
        }
        await cache.delete(cacheKey);
      }
      const res = await fetch(url, { cache: 'no-cache' });
      if (!res.ok) throw new Error(`HTTP ${res.status} fetching ${url}`);
      const buf = await res.arrayBuffer();
      const actual = await sha256Hex(buf);
      if (actual !== null && actual !== normalizedSha256) {
        throw new Error(`SHA-256 mismatch for ${url}`);
      }
      void cache.put(cacheKey, new Response(buf.slice(0), { status: 200 }));
      return buf;
    } catch (err) {
      if (err instanceof Error && err.message.startsWith('SHA-256 mismatch')) {
        throw err;
      }
      // Fall through to plain fetch if Cache API is blocked (e.g. private browsing).
    }
  }
  const res = await fetch(url, { cache: 'no-cache' });
  if (!res.ok) throw new Error(`HTTP ${res.status} fetching ${url}`);
  const buf = await res.arrayBuffer();
  const actual = await sha256Hex(buf);
  if (actual !== null && actual !== normalizedSha256) {
    throw new Error(`SHA-256 mismatch for ${url}`);
  }
  return buf;
}

async function ensureModel(modelBaseUrl: string): Promise<LoadedModel> {
  if (loaded && loaded.baseUrl === modelBaseUrl) return loaded;
  if (loadingPromise) return loadingPromise;

  loadingPromise = (async () => {
    const manifestRes = await fetch(joinBase(modelBaseUrl, 'manifest.json'), { cache: 'no-cache' });
    if (!manifestRes.ok) {
      throw new Error(`Earlybird manifest unavailable (HTTP ${manifestRes.status})`);
    }
    const manifestJson: unknown = await manifestRes.json();
    if (!isEarlybirdManifest(manifestJson)) {
      throw new Error('Earlybird manifest failed validation');
    }

    const [vocabBuf, encBuf, decBuf] = await Promise.all([
      fetchCachedArrayBuffer(
        joinBase(modelBaseUrl, manifestJson.files.vocab.path),
        manifestJson.files.vocab.sha256,
      ),
      fetchCachedArrayBuffer(
        joinBase(modelBaseUrl, manifestJson.files.encoder.path),
        manifestJson.files.encoder.sha256,
      ),
      fetchCachedArrayBuffer(
        joinBase(modelBaseUrl, manifestJson.files.decoder.path),
        manifestJson.files.decoder.sha256,
      ),
    ]);

    const vocabJson: unknown = JSON.parse(new TextDecoder().decode(vocabBuf));
    if (!Array.isArray(vocabJson) || vocabJson.length !== manifestJson.vocabSize) {
      throw new Error('Earlybird vocabulary size mismatch');
    }

    const sessionOptions: ort.InferenceSession.SessionOptions = {
      executionProviders: ['wasm'],
      graphOptimizationLevel: 'all',
    };
    const [encoder, decoder] = await Promise.all([
      ort.InferenceSession.create(new Uint8Array(encBuf), sessionOptions),
      ort.InferenceSession.create(new Uint8Array(decBuf), sessionOptions),
    ]);

    loaded = {
      baseUrl: modelBaseUrl,
      manifest: manifestJson,
      vocab: vocabJson as string[],
      encoder,
      decoder,
    };
    return loaded;
  })().finally(() => {
    loadingPromise = null;
  });

  return loadingPromise;
}

async function transcribe(
  pcm: Float32Array,
  maxTokens = DEFAULT_MAX_TOKENS,
): Promise<{ text: string; confidence: number; durationMs: number }> {
  if (!loaded) throw new Error('Earlybird model is not initialized');
  const startMs = performance.now();

  let samples = pcm;
  if (samples.length < MIN_SAMPLES) {
    const padded = new Float32Array(MIN_SAMPLES);
    padded.set(samples);
    samples = padded;
  } else if (samples.length > MAX_SAMPLES) {
    samples = samples.subarray(0, MAX_SAMPLES);
  }

  const encFeed = {
    input_values: new ort.Tensor('float32', samples, [1, samples.length]),
  };
  const encOutputs = await loaded.encoder.run(encFeed);
  const encHidden = encOutputs.encoder_hidden_states;
  if (!encHidden) throw new Error('Earlybird encoder returned no hidden states');

  const { bosTokenId, eosTokenId, padTokenId, vocabSize } = loaded.manifest;
  const specialIds = new Set([padTokenId, bosTokenId, eosTokenId]);
  const ids: number[] = [bosTokenId];
  let confidence = 1;

  for (let step = 0; step < maxTokens; step += 1) {
    const idArray = BigInt64Array.from(ids, (v) => BigInt(v));
    const decOutputs = await loaded.decoder.run({
      input_ids: new ort.Tensor('int64', idArray, [1, ids.length]),
      encoder_hidden_states: encHidden,
    });
    const logitsTensor = decOutputs.logits;
    if (!logitsTensor) throw new Error('Earlybird decoder returned no logits');
    const logits = logitsTensor.data as Float32Array;
    const lastRowOffset = (ids.length - 1) * vocabSize;
    const { tokenId, prob } = argmaxWithProb(logits, lastRowOffset, vocabSize);
    if (tokenId === eosTokenId) break;
    ids.push(tokenId);
    confidence *= prob;
  }

  const text = decodeEarlybirdTokens(ids.slice(1), loaded.vocab, specialIds);
  return {
    text,
    confidence: ids.length > 1 ? confidence : 0,
    durationMs: Math.round(performance.now() - startMs),
  };
}

const workerScope = self as unknown as {
  onmessage: ((event: MessageEvent<WorkerRequest>) => void) | null;
  postMessage: (message: WorkerResponse) => void;
};

workerScope.onmessage = (event) => {
  const req = event.data;
  void (async () => {
    try {
      if (req.type === 'init') {
        const model = await ensureModel(req.modelBaseUrl);
        workerScope.postMessage({ id: req.id, type: 'ready', modelId: model.manifest.modelId });
      } else if (req.type === 'transcribe') {
        const result = await transcribe(req.pcm, req.maxTokens);
        workerScope.postMessage({ id: req.id, type: 'result', ...result });
      }
    } catch (err) {
      workerScope.postMessage({
        id: req.id,
        type: 'error',
        message: err instanceof Error ? err.message : String(err),
      });
    }
  })();
};
