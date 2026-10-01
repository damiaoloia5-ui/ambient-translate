/**
 * Node-API facade of the shared translation core (HarmonyOS NEXT).
 * Source: core/bindings/napi-ohos/src/lib.rs — mirrors the UniFFI
 * facade used by Android (same JSON envelopes). Default-import
 * pattern per the DevEco CNapi template.
 */
export interface AmbientCore {
  version(): string;
  contractVersion(): string;
  analyzeJson(segmentJson: string): string;
  prepareJson(inputJson: string): string;
  acceptJson(inputJson: string): string;
  foldRepetition(text: string): string;
  /** Load a SentencePiece model from a SANDBOX FILE PATH (copy the
   * rawfile out first). Returns a handle, 0 on failure. */
  spmLoad(pathInSandbox: string): number;
  spmEncode(handle: number, text: string, withEos: boolean): Array<number>;
  /** Piece STRINGS (mapped through vocab.json by the caller — spm ids
   * are NOT Marian vocab ids). */
  spmEncodePieces(handle: number, text: string, unused: boolean): Array<string>;
  spmDecode(handle: number, ids: Array<number>): string;
  spmInfo(handle: number): string;
  spmFree(handle: number): void;
  /** Direct MindSpore Lite NDK probe: load+predict a .ms with zero
   * inputs; returns JSON {ok, loadMs, predictMs, nIn, nOut, firstOut}. */
  mslProbe(path: string, threadNum: number): string;
}
export const version: () => string;
export const contractVersion: () => string;
export const analyzeJson: (segmentJson: string) => string;
export const prepareJson: (inputJson: string) => string;
export const acceptJson: (inputJson: string) => string;
export const foldRepetition: (text: string) => string;
export const spmLoad: (pathInSandbox: string) => number;
export const spmEncode: (handle: number, text: string, withEos: boolean) => Array<number>;
export const spmEncodePieces: (handle: number, text: string, unused: boolean) => Array<string>;
export const spmDecode: (handle: number, ids: Array<number>) => string;
export const spmInfo: (handle: number) => string;
export const spmFree: (handle: number) => void;
export const mslProbe: (path: string, threadNum: number) => string;
/** Load the NMT engine (enc/dec .ms + source.spm + vocab.json from
 * filesDir). Returns "" on success or an error description. */
export const nmtInit: (filesDir: string, threadNum: number) => string;
/** Full on-device translation; returns Chinese text ('' on failure). */
export const nmtTranslate: (text: string) => string;
/** Async line (Rust worker thread — the main thread freezes the app
 * watchdog on long predicts). Returns a job id; poll nmtFetch(job):
 * '' = running, ''+text = done, '' = unknown job. */
export const nmtTranslateAsync: (text: string) => number;
export const nmtFetch: (job: string) => string;
export const asrInit: (filesDir: string, threadNum: number) => string;
export const asrFeedWavAsync: (wavPath: string) => number;
/** '' running | ''+text done | ''+err failed | '' no job */
export const asrFetch: (job: string) => string;
/** Create + chmod-777 a push dir under filesDir; returns its path. */
export const smokeSetup: (filesDir: string) => string;
/** Stream PCM16 mono 16k into the ASR; returns NEW token count. */
export const asrFeedPcm: (pcm: ArrayBuffer) => number;
/** Current streaming transcript. */
export const asrTranscript: () => string;
/** Reset the streaming ASR state. */
export const asrReset: () => void;
