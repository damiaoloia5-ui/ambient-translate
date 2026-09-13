/**
 * Shared DOM adapter (docs/07 web translation plan; consumed by the
 * Chrome/Edge extension and, concept-for-concept, Safari).
 *
 * Platform-neutral: the scanner walks a `DomNode` interface, not the
 * live browser DOM, so tests and any JS-capable host (Safari content
 * scripts, WebView readers) reuse the exact logic. The adapter only
 * EXTRACTS text with structural evidence; semantics stay in the shared
 * Core (docs/03).
 */

import type {
  ProtectedSpan,
  SemanticRole,
  TranslationSegment,
} from "@ambient/contracts";
import { utf8ByteOffset } from "@ambient/contracts";

export interface DomTextNode {
  kind: "text";
  data: string;
  parent: DomElement;
}

export interface DomElement {
  kind: "element";
  tag: string; // lowercase
  attrs: Record<string, string>;
  children: DomNode[];
  parent?: DomElement;
}

export type DomNode = DomTextNode | DomElement;

/** Live handle registry: adapters keep real nodes here; protocol
 * segments carry only opaque ids (docs/05). */
export interface ScanContext {
  sessionId: string;
  documentId: string;
  originScope?: string;
  frameId?: string;
  epoch: number;
  /** Registration hook the host implements (weakmap, runtime id, ...). */
  register: (node: DomTextNode) => string;
}

const SKIP_TAGS = new Set([
  "script", "style", "noscript", "template", "code", "kbd", "samp",
  "pre", "textarea", "input", "select", "option",
]);

const CODE_TAGS = new Set(["code", "kbd", "samp", "pre", "tt"]);

const SENSITIVE_INPUT_TYPES = new Set([
  "password", "hidden", "checkbox", "radio", "file", "submit", "button", "image",
]);

const INLINE_TAGS = new Set([
  "a", "abbr", "b", "em", "i", "strong", "span", "u", "small", "mark",
  "sub", "sup", "time", "bdi", "bdo", "cite", "q", "s", "del", "ins",
]);

const BLOCK_TAGS = new Set([
  "p", "div", "li", "td", "th", "h1", "h2", "h3", "h4", "h5", "h6",
  "figcaption", "caption", "dt", "dd", "blockquote", "article",
  "section", "main", "aside", "nav", "header", "footer", "ul", "ol",
  "table", "tr", "tbody", "figure", "button", "label", "pre",
]);

/** Never collected as inline content even inside a block walk. */
const INLINE_SKIP_TAGS = new Set([
  "script", "style", "noscript", "template", "textarea", "input",
  "select", "option", "form",
]);

export interface ScannedSegment {
  segment: TranslationSegment;
  /** Opaque handle into the adapter's node registry. */
  nodeId: string;
  /** Inline code-family child ranges (char ranges within rawText). */
  inlineCodeRanges: { start: number; end: number }[];
}

export interface ScanOptions {
  context: ScanContext;
  /** Text shorter than this stays untranslated (single characters). */
  minChars?: number;
}

function roleFor(el: DomElement): SemanticRole {
  const t = el.tag;
  if (t.startsWith("h")) return "HEADING";
  if (t === "a") return "NAVIGATION";
  if (t === "button") return "BUTTON";
  if (t === "label") return "LABEL";
  if (t === "th" || t === "td") return "TABLE_CELL";
  if (t === "figcaption" || t === "caption") return "CAPTION";
  const role = el.attrs["role"];
  if (role === "navigation") return "NAVIGATION";
  if (role === "tooltip") return "TOOLTIP";
  if (role === "alert" || role === "alertdialog") return "ERROR_MESSAGE";
  return "BODY";
}

/** Sensitive fields are filtered at the ADAPTER (docs/06 step 1):
 * password/hidden inputs and their labels never become segments. */
export function isSensitiveSubtree(el: DomElement): boolean {
  if (el.tag === "input") {
    const type = (el.attrs["type"] ?? "text").toLowerCase();
    if (SENSITIVE_INPUT_TYPES.has(type)) return true;
  }
  if (el.attrs["aria-hidden"] === "true" && !el.attrs["aria-label"]) {
    return el.children.length === 0;
  }
  return false;
}

function isBlockish(el: DomElement): boolean {
  return BLOCK_TAGS.has(el.tag);
}

/** Inline subtree collection: gathers text under inline elements with
 * code-family ranges; stops at nested block boundaries (those become
 * their own segments on the outer walk). */
function collectInline(
  node: DomNode,
  parts: string[],
  nodes: DomTextNode[],
  codeRanges: { start: number; end: number }[],
  inCode: boolean,
): void {
  if (node.kind === "text") {
    if (!node.data.trim()) return;
    const start = parts.reduce((n, p) => n + p.length, 0);
    parts.push(node.data);
    nodes.push(node);
    if (inCode) {
      const lead = node.data.length - node.data.trimStart().length;
      const trimmed = node.data.trim();
      codeRanges.push({ start: start + lead, end: start + lead + trimmed.length });
    }
    return;
  }
  const code = inCode || CODE_TAGS.has(node.tag);
  for (const child of node.children) {
    if (child.kind === "element") {
      if (isBlockish(child) || INLINE_SKIP_TAGS.has(child.tag)) continue;
    }
    collectInline(child, parts, nodes, codeRanges, code);
  }
}

/**
 * Walk the tree: each block element emits one segment from its inline
 * text content (descending through inline/code elements with
 * evidence); nested blocks recurse as their own segments.
 */
export function scanDocument(root: DomElement, opts: ScanOptions): ScannedSegment[] {
  const out: ScannedSegment[] = [];
  const minChars = opts.minChars ?? 2;
  const context = opts.context;
  let counter = 0;

  const emitBlock = (el: DomElement): void => {
    const role = roleFor(el);
    const parts: string[] = [];
    const codeRanges: { start: number; end: number }[] = [];
    const textNodes: DomTextNode[] = [];
    for (const child of el.children) {
      if (child.kind === "element" && (isBlockish(child) || INLINE_SKIP_TAGS.has(child.tag))) continue;
      collectInline(child, parts, textNodes, codeRanges, false);
    }
    const raw = parts.join("");
    if (raw.trim().length < minChars || textNodes.length === 0) return;

    const spans: ProtectedSpan[] = [];
    let spanIdx = 0;
    for (const r of codeRanges) {
      const piece = raw.slice(r.start, r.end);
      const startByte = utf8ByteOffset(raw, r.start);
      const lenBytes = new TextEncoder().encode(piece).length;
      spans.push({
        id: `d${spanIdx++}`,
        startByte,
        endByte: startByte + lenBytes,
        type: "INLINE_CODE",
        original: piece,
        strategy: "EXACT",
        evidence: ["dom:code-family"],
        confidence: 1.0,
      });
    }
    const id = `seg-${context.documentId}-${counter++}`;
    const nodeId = context.register(textNodes[0]!);
    out.push({
      nodeId,
      inlineCodeRanges: codeRanges,
      segment: {
        schemaVersion: "1.0",
        id,
        stableKey: `${context.documentId}:${el.tag}:${raw.slice(0, 48)}`,
        sessionId: context.sessionId,
        documentEpoch: context.epoch,
        revision: 1,
        sourceType: "DOM",
        sourceApp: { adapterId: "dom-adapter-v1" },
        sourceDocument: {
          documentId: context.documentId,
          originScope: context.originScope,
          frameId: context.frameId,
        },
        sourceLanguage: (() => {
          // Inherited DOM lang counts as explicit evidence (docs/06).
          const lang = nearestLang(el);
          return {
            tag: lang ?? "und",
            status: lang ? ("EXPLICIT" as const) : ("UNKNOWN" as const),
          };
        })(),
        targetLanguage: "zh-Hans",
        rawText: raw,
        normalizedText: raw,
        semantic: {
          kind: spans.length > 0 ? "MIXED_CONTENT" : "PROSE",
          role,
          confidence: 0.95,
          evidence: [`dom:${el.tag}`],
        },
        protectedSpans: spans,
        contextRef: {
          groupId: `${context.documentId}:${blockGroupId(el)}`,
          version: 1,
          beforeIds: [],
          afterIds: [],
        },
        renderHint: "REPLACE_TEXT",
        sensitive: { status: "SAFE", reasons: [], scope: "" },
        metadata: { "dom.tag": el.tag },
      },
    });
  };

  const walk = (el: DomElement): void => {
    if (SKIP_TAGS.has(el.tag)) return;
    if (isSensitiveSubtree(el)) return;
    if (isBlockish(el)) emitBlock(el);
    for (const child of el.children) {
      if (child.kind === "element") walk(child);
    }
  };

  walk(root);
  return out;
}

function nearestLang(el: DomElement | undefined): string | undefined {
  let cur = el;
  let depth = 0;
  while (cur && depth < 10) {
    if (cur.attrs["lang"]) return cur.attrs["lang"];
    cur = cur.parent;
    depth++;
  }
  return undefined;
}

function blockGroupId(el: DomElement): string {
  let cur: DomElement | undefined = el;
  let depth = 0;
  while (cur && depth < 10) {
    if (["article", "section", "table", "ul", "ol"].includes(cur.tag)) {
      return cur.attrs["id"] ?? cur.tag;
    }
    cur = cur.parent;
    depth++;
  }
  return "document";
}

/** Helpers for tests / hosts to build trees tersely. */
export function el(
  tag: string,
  attrs: Record<string, string> = {},
  children: DomNode[] = [],
  parent?: DomElement,
): DomElement {
  const node: DomElement = { kind: "element", tag, attrs, children, parent };
  for (const c of children) {
    c.parent = node;
  }
  return node;
}

export function text(data: string): DomTextNode {
  return { kind: "text", data, parent: undefined as unknown as DomElement };
}
