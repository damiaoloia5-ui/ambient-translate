/**
 * Contract v1 TypeScript types (docs/05-translation-segment-contract).
 *
 * Field names and enums mirror the JSON Schemas in
 * core/contracts/schemas; the Rust implementation is authoritative and
 * the schema-equality test keeps this file from drifting.
 */

export const CONTRACT_SCHEMA_VERSION = "1.0";

export type SourceType = "DOM" | "UIA" | "OCR" | "ASR" | "MANUAL";

export type SemanticKind =
  | "PROSE"
  | "MIXED_CONTENT"
  | "CODE"
  | "IDENTIFIER"
  | "LOCATOR"
  | "NUMERIC"
  | "FORMULA"
  | "NAMED_ENTITY"
  | "UNKNOWN";

export type SemanticRole =
  | "BODY"
  | "HEADING"
  | "NAVIGATION"
  | "BUTTON"
  | "LABEL"
  | "TOOLTIP"
  | "FORM_TEXT"
  | "ERROR_MESSAGE"
  | "TABLE_CELL"
  | "CAPTION"
  | "SUBTITLE"
  | "NONE";

export type EntityType =
  | "INLINE_CODE"
  | "COMMAND"
  | "PATH"
  | "URL"
  | "EMAIL"
  | "IP_ADDRESS"
  | "DOMAIN"
  | "VERSION"
  | "HASH"
  | "UUID"
  | "API_NAME"
  | "FUNCTION_NAME"
  | "CLASS_NAME"
  | "VARIABLE_NAME"
  | "PACKAGE_NAME"
  | "LATEX"
  | "PERSON_NAME"
  | "BRAND"
  | "PRODUCT_NAME"
  | "OTHER";

export type ProtectedSpanType =
  | "INLINE_CODE"
  | "COMMAND"
  | "PATH"
  | "URL"
  | "EMAIL"
  | "IP_ADDRESS"
  | "DOMAIN"
  | "VERSION"
  | "HASH"
  | "UUID"
  | "API_NAME"
  | "FUNCTION_NAME"
  | "CLASS_NAME"
  | "VARIABLE_NAME"
  | "PACKAGE_NAME"
  | "LATEX"
  | "NUMBER"
  | "FORMULA"
  | "ENTITY"
  | "OTHER";

export type ProtectedSpanStrategy = "EXACT" | "GLOSSARY" | "BILINGUAL_NAME";

/** Byte offsets are UTF-8 half-open ranges into rawText (contract law:
 * never JS string indices). */
export interface ProtectedSpan {
  id: string;
  startByte: number;
  endByte: number;
  type: ProtectedSpanType;
  original: string;
  strategy: ProtectedSpanStrategy;
  evidence: string[];
  confidence: number;
}

export type Action =
  | "TRANSLATE"
  | "PARTIAL_TRANSLATE"
  | "KEEP"
  | "DEFER"
  | "BLOCK";

export type SensitivityStatus = "SAFE" | "SENSITIVE" | "UNKNOWN";

export interface Sensitivity {
  status: SensitivityStatus;
  reasons: string[];
  scope: string;
}

export type RenderHint =
  | "ORIGINAL"
  | "REPLACE_TEXT"
  | "BILINGUAL"
  | "BUBBLE"
  | "OVERLAY"
  | "SIDE_PANEL"
  | "SUBTITLE";

export interface Geometry {
  space: "DOM_CSS_PX" | "SCREEN_PHYSICAL_PX" | "WINDOW_PHYSICAL_PX" | "IMAGE_PX";
  sourceId: string;
  rect: { x: number; y: number; width: number; height: number };
  polygon?: [number, number][];
  captureFrameId: string;
  transformVersion: number;
}

export interface TranslationSegment {
  schemaVersion: string;
  id: string;
  stableKey: string;
  sessionId: string;
  documentEpoch: number;
  revision: number;
  sourceType: SourceType;
  sourceApp?: { adapterId: string };
  sourceDocument?: {
    documentId: string;
    originScope?: string;
    frameId?: string;
    windowId?: string;
  };
  sourceLanguage: {
    tag: string;
    status: "DETECTED" | "EXPLICIT" | "UNKNOWN";
    confidence?: number;
  };
  targetLanguage: string;
  rawText: string;
  normalizedText: string;
  semantic: {
    kind: SemanticKind;
    role: SemanticRole;
    entityType?: EntityType;
    confidence: number;
    evidence: string[];
  };
  protectedSpans: ProtectedSpan[];
  contextRef: {
    groupId: string;
    version: number;
    beforeIds: string[];
    afterIds: string[];
  };
  bounds?: Geometry[];
  renderHint: RenderHint;
  sensitive: Sensitivity;
  metadata: Record<string, string>;
}

export interface PreparedRun {
  segmentId: string;
  runIndex: number;
  text: string;
  tokenMap: Record<string, string>;
  nonce: string;
}

export interface TranslationRequest {
  requestId: string;
  profileId: string;
  segmentIds: string[];
  preparedRuns: PreparedRun[];
  glossarySnapshotId: string;
  localePair: [string, string];
  deadlineMonoMs: number;
  policyVersion: string;
}

export interface TranslationResponse {
  requestId: string;
  providerId: string;
  modelRevision: string;
  segments: {
    id: string;
    sourceRevision: number;
    textOrRuns: string;
    status: "OK" | "ERRORED";
    error?: string;
  }[];
  error?: string;
}

export type RenderMode = "REPLACE_TEXT" | "BILINGUAL" | "SIDE_PANEL" | "SUBTITLE";

export interface RenderPlan {
  segmentId: string;
  expectedRevision: number;
  expectedSourceDigest: string;
  mode: RenderMode;
  runs: { text: string; isProtected: boolean }[];
  geometryVersion: number;
  restoreToken: string;
}

/** JS string index -> UTF-8 byte offset (surrogate pairs are 4 bytes). */
export function utf8ByteOffset(text: string, charIndex: number): number {
  let bytes = 0;
  for (let i = 0; i < charIndex && i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
      // High surrogate: the pair encodes 4 UTF-8 bytes together.
      bytes += 4;
      i++;
    } else if (code >= 0x800) {
      bytes += 3;
    } else if (code >= 0x80) {
      bytes += 2;
    } else {
      bytes += 1;
    }
  }
  return bytes;
}

/** UTF-8 byte offset -> JS string index (inverse of utf8ByteOffset). */
export function utf8CharIndex(text: string, byteOffset: number): number {
  let bytes = 0;
  for (let i = 0; i < text.length; i++) {
    if (bytes >= byteOffset) return i;
    const code = text.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
      bytes += 4;
      i++;
    } else if (code >= 0x800) bytes += 3;
    else if (code >= 0x80) bytes += 2;
    else bytes += 1;
  }
  return text.length;
}
