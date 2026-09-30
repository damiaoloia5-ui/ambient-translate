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
