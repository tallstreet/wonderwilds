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

async function fetchCachedArrayBuffer(url: string): Promise<ArrayBuffer> {
  if (typeof caches !== 'undefined') {
    try {
      const cache = await caches.open(CACHE_NAME);
      const cached = await cache.match(url);
      if (cached?.ok) return await cached.arrayBuffer();
      const res = await fetch(url);
      if (!res.ok) throw new Error(`HTTP ${res.status} fetching ${url}`);
      void cache.put(url, res.clone());
      return await res.arrayBuffer();
    } catch {
      // Fall through to plain fetch if Cache API is blocked (e.g. private browsing).
    }
  }
  const res = await fetch(url);
  if (!res.ok) throw new Error(`HTTP ${res.status} fetching ${url}`);
  return await res.arrayBuffer();
}

async function ensureModel(modelBaseUrl: string): Promise<LoadedModel> {
  if (loaded && loaded.baseUrl === modelBaseUrl) return loaded;
  if (loadingPromise) return loadingPromise;

  loadingPromise = (async () => {
    const manifestRes = await fetch(joinBase(modelBaseUrl, 'manifest.json'));
    if (!manifestRes.ok) {
      throw new Error(`Earlybird manifest unavailable (HTTP ${manifestRes.status})`);
    }
    const manifestJson: unknown = await manifestRes.json();
    if (!isEarlybirdManifest(manifestJson)) {
      throw new Error('Earlybird manifest failed validation');
    }

    const [vocabBuf, encBuf, decBuf] = await Promise.all([
      fetchCachedArrayBuffer(joinBase(modelBaseUrl, manifestJson.files.vocab.path)),
      fetchCachedArrayBuffer(joinBase(modelBaseUrl, manifestJson.files.encoder.path)),
      fetchCachedArrayBuffer(joinBase(modelBaseUrl, manifestJson.files.decoder.path)),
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
