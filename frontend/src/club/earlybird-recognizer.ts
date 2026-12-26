import {
  EARLYBIRD_SAMPLE_RATE,
  computeRms,
  concatFloat32,
  resampleTo16kMono,
  trimSilence,
} from "./earlybird-decode";
import type {
  SoundSwapRecognizer,
  SoundSwapRecognizerCallbacks,
} from "./sound-swap";

export const DEFAULT_EARLYBIRD_MODEL_URL = "/assets/models/earlybird";

const SPEECH_RMS_THRESHOLD = 0.015;
const SILENCE_HANGOVER_MS = 550;
const MAX_CAPTURE_MS = 3200;
const MIN_CAPTURE_MS = 280;

export interface EarlybirdTranscriptResult {
  text: string;
  confidence: number;
  durationMs: number;
}

export interface EarlybirdWorkerClient {
  init(): Promise<string>;
  transcribe(
    pcm16k: Float32Array,
    maxTokens?: number,
  ): Promise<EarlybirdTranscriptResult>;
  dispose(): void;
}

type WorkerResponse =
  | { id: number; type: "ready"; modelId: string }
  | {
      id: number;
      type: "result";
      text: string;
      confidence: number;
      durationMs: number;
    }
  | { id: number; type: "error"; message: string };

export function resolveEarlybirdModelUrl(
  override?: string,
  baseUrl?: string,
): string {
  if (override && override.trim().length > 0) return override.trim();
  const env = (
    import.meta as unknown as { env?: Record<string, string | undefined> }
  ).env;
  const envUrl = env?.VITE_EARLYBIRD_MODEL_URL;
  if (envUrl && envUrl.trim().length > 0) return envUrl.trim();
  const base = baseUrl ?? env?.BASE_URL ?? "/";
  const cleanBase = base.trim() || "/";
  const prefix = cleanBase.endsWith("/") ? cleanBase : `${cleanBase}/`;
  return `${prefix}/models/earlybird`;
}

export function createEarlybirdWorkerClient(
  modelBaseUrl = resolveEarlybirdModelUrl(),
): EarlybirdWorkerClient {
  let worker: Worker | null = null;
  let nextId = 1;
  const pending = new Map<
    number,
    { resolve: (value: WorkerResponse) => void; reject: (err: Error) => void }
  >();
  let readyPromise: Promise<string> | null = null;

  function ensureWorker(): Worker {
    if (worker) return worker;
    const w = new Worker(new URL("./earlybird-worker.ts", import.meta.url), {
      type: "module",
    });
    w.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const msg = event.data;
      const entry = pending.get(msg.id);
      if (!entry) return;
      pending.delete(msg.id);
      if (msg.type === "error") {
        entry.reject(new Error(msg.message));
      } else {
        entry.resolve(msg);
      }
    };
    w.onerror = (event) => {
      const err = new Error(event.message || "Earlybird worker failed");
      for (const entry of pending.values()) entry.reject(err);
      pending.clear();
      readyPromise = null;
      worker = null;
    };
    worker = w;
    return w;
  }

  function send(
    payload: Record<string, unknown>,
    transfer?: Transferable[],
  ): Promise<WorkerResponse> {
    const w = ensureWorker();
    const id = nextId++;
    return new Promise<WorkerResponse>((resolve, reject) => {
      pending.set(id, { resolve, reject });
      if (transfer && transfer.length > 0) {
        w.postMessage({ id, ...payload }, transfer);
      } else {
        w.postMessage({ id, ...payload });
      }
    });
  }

  return {
    init() {
      if (readyPromise) return readyPromise;
      readyPromise = send({ type: "init", modelBaseUrl })
        .then((res) => {
          if (res.type !== "ready")
            throw new Error("Unexpected Earlybird init response");
          return res.modelId;
        })
        .catch((err) => {
          readyPromise = null;
          throw err;
        });
      return readyPromise;
    },
    async transcribe(pcm16k: Float32Array, maxTokens = 16) {
      await this.init();
      const copy = pcm16k.slice();
      const res = await send({ type: "transcribe", pcm: copy, maxTokens }, [
        copy.buffer,
      ]);
      if (res.type !== "result")
        throw new Error("Unexpected Earlybird transcription response");
      return {
        text: res.text,
        confidence: res.confidence,
        durationMs: res.durationMs,
      };
    },
    dispose() {
      if (worker) {
        worker.terminate();
        worker = null;
      }
      for (const entry of pending.values()) {
        entry.reject(new Error("Earlybird worker disposed"));
      }
      pending.clear();
      readyPromise = null;
    },
  };
}

function canCaptureAudio(): boolean {
  return (
    typeof Worker !== "undefined" &&
    typeof navigator !== "undefined" &&
    typeof navigator.mediaDevices?.getUserMedia === "function" &&
    typeof AudioContext !== "undefined"
  );
}

export interface EarlybirdRecognizerOptions {
  modelBaseUrl?: string;
  fallback?: SoundSwapRecognizer;
  client?: EarlybirdWorkerClient;
}

/**
 * On-device Earlybird-29M ONNX speech recognizer running in a Web Worker.
 * Keeps child audio strictly inside the browser; falls back gracefully when
 * model assets are unavailable.
 */
export function createEarlybirdRecognizer(
  options: EarlybirdRecognizerOptions = {},
): SoundSwapRecognizer {
  const modelBaseUrl = resolveEarlybirdModelUrl(options.modelBaseUrl);
  const fallback = options.fallback;
  let ownsClient = !options.client;
  let client =
    options.client ??
    (canCaptureAudio() ? createEarlybirdWorkerClient(modelBaseUrl) : null);

  let captureGen = 0;
  let activeStream: MediaStream | null = null;
  let activeCtx: AudioContext | null = null;
  let activeProcessor: ScriptProcessorNode | null = null;
  let activeSource: MediaStreamAudioSourceNode | null = null;
  let activeTimer: ReturnType<typeof setTimeout> | null = null;
  let usingFallback = false;
  let modelUnavailable = false;

  function teardownCapture() {
    if (activeTimer !== null) {
      clearTimeout(activeTimer);
      activeTimer = null;
    }
    if (activeProcessor) {
      activeProcessor.onaudioprocess = null;
      try {
        activeProcessor.disconnect();
      } catch {}
      activeProcessor = null;
    }
    if (activeSource) {
      try {
        activeSource.disconnect();
      } catch {}
      activeSource = null;
    }
    if (activeCtx) {
      void activeCtx.close().catch(() => {});
      activeCtx = null;
    }
    if (activeStream) {
      for (const track of activeStream.getTracks()) track.stop();
      activeStream = null;
    }
  }

  return {
    get supported() {
      if (!modelUnavailable && canCaptureAudio() && client !== null)
        return true;
      return Boolean(fallback?.supported);
    },

    start(callbacks: SoundSwapRecognizerCallbacks) {
      captureGen += 1;
      const gen = captureGen;
      teardownCapture();
      if (usingFallback) {
        fallback?.stop();
        usingFallback = false;
      }

      const activeClient = client;
      if (modelUnavailable || !canCaptureAudio() || !activeClient) {
        if (fallback?.supported) {
          usingFallback = true;
          fallback.start(callbacks);
        } else {
          callbacks.onError(
            "Microphone listening is not available in this browser. Type the word below.",
          );
        }
        return;
      }

      void (async () => {
        try {
          callbacks.onStateChange(true);
          await activeClient.init();
          if (gen !== captureGen) return;
        } catch {
          if (gen !== captureGen) return;
          modelUnavailable = true;
          callbacks.onStateChange(false);
          if (fallback?.supported) {
            usingFallback = true;
            fallback.start(callbacks);
          } else {
            callbacks.onError(
              "On-device voice model is not installed yet. Type the word below instead.",
            );
          }
          return;
        }

        let stream: MediaStream;
        try {
          stream = await navigator.mediaDevices.getUserMedia({
            audio: {
              channelCount: 1,
              echoCancellation: true,
              noiseSuppression: true,
              autoGainControl: true,
            },
          });
        } catch {
          if (gen !== captureGen) return;
          callbacks.onStateChange(false);
          callbacks.onError(
            "Microphone permission was blocked. You can type the word below instead.",
          );
          return;
        }

        if (gen !== captureGen) {
          for (const track of stream.getTracks()) track.stop();
          return;
        }

        const ctx = new AudioContext();
        activeStream = stream;
        activeCtx = ctx;
        const source = ctx.createMediaStreamSource(stream);
        activeSource = source;
        // ScriptProcessorNode works synchronously without extra AudioWorklet module hosting
        const processor = ctx.createScriptProcessor(2048, 1, 1);
        activeProcessor = processor;

        const chunks: Float32Array[] = [];
        const startedAt = performance.now();
        let heardSpeechAt: number | null = null;
        let lastSpeechAt: number | null = null;
        let finalized = false;

        const finishCapture = () => {
          if (finalized || gen !== captureGen) return;
          finalized = true;
          const sampleRate = ctx.sampleRate;
          teardownCapture();
          callbacks.onStateChange(false);

          const raw = concatFloat32(chunks);
          const pcm16k = trimSilence(
            resampleTo16kMono(raw, sampleRate, EARLYBIRD_SAMPLE_RATE),
            EARLYBIRD_SAMPLE_RATE,
          );
          if (pcm16k.length < 1280) {
            callbacks.onError(
              "Did not hear a word — tap the mic again or type below.",
            );
            return;
          }

          void activeClient
            .transcribe(pcm16k, 16)
            .then((result) => {
              if (gen !== captureGen) return;
              if (result.text) {
                callbacks.onTranscript(result.text, true);
              } else {
                callbacks.onError(
                  "Could not hear clearly — tap the mic again or type below.",
                );
              }
            })
            .catch(() => {
              if (gen !== captureGen) return;
              callbacks.onError(
                "Could not decode audio — tap the mic again or type below.",
              );
            });
        };

        processor.onaudioprocess = (event) => {
          if (finalized || gen !== captureGen) return;
          const input = event.inputBuffer.getChannelData(0);
          const copy = input.slice();
          chunks.push(copy);

          const now = performance.now();
          const rms = computeRms(copy);
          if (rms >= SPEECH_RMS_THRESHOLD) {
            if (heardSpeechAt === null) heardSpeechAt = now;
            lastSpeechAt = now;
          }

          if (
            heardSpeechAt !== null &&
            lastSpeechAt !== null &&
            now - startedAt >= MIN_CAPTURE_MS &&
            now - lastSpeechAt >= SILENCE_HANGOVER_MS
          ) {
            finishCapture();
          }
        };

        source.connect(processor);
        processor.connect(ctx.destination);
        activeTimer = setTimeout(finishCapture, MAX_CAPTURE_MS);
      })();
    },

    stop() {
      captureGen += 1;
      teardownCapture();
      if (usingFallback) {
        fallback?.stop();
        usingFallback = false;
      }
      if (ownsClient && modelUnavailable) {
        client?.dispose();
        client = null;
        ownsClient = false;
      }
    },

    dispose() {
      captureGen += 1;
      teardownCapture();
      if (usingFallback) {
        fallback?.stop();
        usingFallback = false;
      }
      fallback?.dispose?.();
      if (ownsClient) {
        client?.dispose();
        client = null;
        ownsClient = false;
      }
    },
  };
}
