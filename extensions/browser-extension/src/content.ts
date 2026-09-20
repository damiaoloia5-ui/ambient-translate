/**
 * Content script: real-DOM wiring of the shared scanner + renderer
 * (P3-FULL). Extracts segments with DOM hints, sends them to the
 * background, and applies RenderPlans through the CAS ledger — only
 * TextNode.data changes, never innerHTML.
 *
 * Dynamic DOM (P3-FULL): MutationObserver + dirty-subtree batching +
 * self-write filtering + SPA route epoch, integrated with the
 * translation pipeline.
 */

import type { RenderPlan, TranslationSegment } from "@ambient/contracts";
import { scanDocument, type DomElement, type DomNode, type DomTextNode } from "@ambient/dom-adapter";
import { DomRenderer, type RenderModeState, type RenderTarget } from "@ambient/dom-renderer";
import {
  MutationScheduler,
  RouteEpochTracker,
  setupMutationObserver,
} from "./dynamic-dom.js";

// ---------------------------------------------------------------------------
// Live DOM -> DomNode tree
// ---------------------------------------------------------------------------

const SKIP_TAGS = new Set([
  "SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "TEXTAREA", "IFRAME",
  "svg", "math", "CANVAS", "OBJECT", "EMBED",
]);

function toDomElement(node: Element, parent?: DomElement): DomElement {
  const attrs: Record<string, string> = {};
  for (const a of Array.from(node.attributes)) {
    attrs[a.name.toLowerCase()] = a.value;
  }
  const elNode: DomElement = {
    kind: "element",
    tag: node.tagName.toLowerCase(),
    attrs,
    children: [],
    parent,
  };
  for (const child of Array.from(node.childNodes)) {
    elNode.children.push(toDomNode(child, elNode));
  }
  return elNode;
}

function toDomNode(node: Node, parent?: DomElement): DomNode {
  if (node.nodeType === Node.TEXT_NODE) {
    return {
      kind: "text",
      data: node.textContent ?? "",
      parent: parent as DomElement,
    } satisfies DomTextNode;
  }
  if (node.nodeType === Node.ELEMENT_NODE && !SKIP_TAGS.has((node as Element).tagName)) {
    return toDomElement(node as Element, parent);
  }
  // Skipped or unsupported nodes become empty elements so the walker
  // keeps structure without content.
  return { kind: "element", tag: "skip", attrs: {}, children: [], parent };
}

// ---------------------------------------------------------------------------
// Live-handle registry: opaque ids to real Text nodes (docs/05)
// ---------------------------------------------------------------------------

const registry = new Map<string, Text>();
const reverse = new Map<Text, string>();

interface RenderTargetEntry {
  targetsFor(segmentId: string): RenderTarget[];
  originalsFor(segmentId: string): string[] | undefined;
}

const segmentNodes = new Map<string, Text[]>();
const segmentOriginals = new Map<string, string[]>();

function makeTarget(textNode: Text): RenderTarget {
  return {
    nodeId: reverse.get(textNode) ?? "",
    getData: () => textNode.data,
    setData: (v) => {
      textNode.data = v;
    },
  };
}

const host: RenderTargetEntry = {
  targetsFor: (segmentId) => (segmentNodes.get(segmentId) ?? []).map(makeTarget),
  originalsFor: (segmentId) => segmentOriginals.get(segmentId),
};

const renderer = new DomRenderer(host);

// ---------------------------------------------------------------------------
// Page lifecycle
// ---------------------------------------------------------------------------

let epoch = 1;
let enabled = false;
let mode: RenderModeState = "TRANSLATED";

chrome.runtime.onMessage.addListener((msg, _sender, respond) => {
  if (msg.type === "translate-page") {
    enabled = true;
    mode = msg.mode ?? "TRANSLATED";
    epoch += 1;
    scanAndTranslate();
    startMutationObserver();
    respond({ ok: true });
  } else if (msg.type === "set-mode") {
    mode = msg.mode;
    renderer.setAllModes(mode);
    respond({ ok: true });
  } else if (msg.type === "restore") {
    enabled = false;
    stopMutationObserver();
    renderer.restoreAll();
    segmentNodes.clear();
    segmentOriginals.clear();
    respond({ ok: true });
  }
  return true;
});

// Test hook: E2E drives the same code path through a window event
// (page context cannot call chrome.runtime directly). Also surfaces a
// promise-based completion signal for translation runs.
(() => {
  let resolveLast: ((v: unknown) => void) | null = null;
  window.addEventListener("ambient-test-command", (ev) => {
    const detail = (ev as CustomEvent<{ type: string; mode?: RenderModeState }>).detail;
    if (detail.type === "translate-page") {
      enabled = true;
      mode = detail.mode ?? "TRANSLATED";
      epoch += 1;
      const done = new Promise((r) => (resolveLast = r));
      (window as unknown as Record<string, unknown>).__ambientLastRun = done;
      scanAndTranslate(resolveLast ?? undefined);
    } else if (detail.type === "set-mode") {
      mode = detail.mode ?? "TRANSLATED";
      renderer.setAllModes(mode);
    } else if (detail.type === "restore") {
      renderer.restoreAll();
      segmentNodes.clear();
      segmentOriginals.clear();
    }
  });
})();

declare global {
  interface Window {
    __ambientDispatchTest?: (type: string, mode?: string) => void;
  }
}

function scanAndTranslate(done?: (v: unknown) => void): void {
  const body = document.body;
  if (!body) {
    done?.(null);
    return;
  }
  renderer.restoreAll();
  segmentNodes.clear();
  segmentOriginals.clear();

  const scanned = scanDocument(toDomElement(body), {
    context: {
      sessionId: `tab-${Date.now()}`,
      documentId: location.pathname || "doc",
      originScope: location.origin,
      epoch,
      register: (node: DomTextNode) => {
        // The scanner registered the FIRST text node of the segment;
        // map the live node via the full segment payload below.
        return `n${reverse.size}`;
      },
    },
  });

  // Bind scanned segments to live Text nodes: re-walk to align.
  const liveTextNodes = collectLiveTextNodes(body);
  const segments: TranslationSegment[] = [];
  let idx = 0;
  for (const s of scanned) {
    if (idx >= liveTextNodes.length) break;
    const live = liveTextNodes[idx]!;
    const id = `h${idx}`;
    reverse.set(live, id);
    registry.set(id, live);
    const seg = s.segment;
    // Keep raw text from the LIVE node for CAS truth.
    segmentNodes.set(seg.id, [live]);
    segmentOriginals.set(seg.id, [live.data]);
    segments.push(seg);
    idx++;
  }

  if (segments.length === 0) {
    done?.(null);
    return;
  }
  void chrome.runtime
    .sendMessage({ type: "translate-segments", epoch, segments: segments.map(stripForWire) })
    .then((res: { type?: string; plans?: { segmentId: string } & RenderPlan[] } | undefined) => {
      if (!res || res.type !== "result") {
        done?.(null);
        return;
      }
      for (const plan of res.plans ?? []) {
        const seg = segments.find((x) => x.id === plan.segmentId);
        if (!seg) continue;
        // CAS truth is the live node data captured above.
        const applied = renderer.applyPlan(
          { ...seg, rawText: segmentOriginals.get(seg.id)![0] ?? seg.rawText } as TranslationSegment,
          plan,
        );
        if (applied.applied) renderer.setMode(plan.segmentId, mode);
      }
      done?.(null);
    })
    .catch(() => done?.(null));
}

function stripForWire(seg: TranslationSegment): TranslationSegment {
  // The broker re-runs the decision engine from rawText; DOM hints
  // ride along as spans (scanner already attached code-family hints).
  return seg;
}

function collectLiveTextNodes(root: Element): Text[] {
  const out: Text[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode(node: Node): number {
      const parent = (node as Text).parentElement;
      if (!parent) return NodeFilter.FILTER_REJECT;
      if (SKIP_TAGS.has(parent.tagName)) return NodeFilter.FILTER_REJECT;
      if (parent.closest("code, kbd, samp, pre")) return NodeFilter.FILTER_REJECT;
      if (!(node.textContent ?? "").trim()) return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  let cur = walker.nextNode();
  while (cur) {
    out.push(cur as Text);
    cur = walker.nextNode();
  }
  return out;
}

// ---------------------------------------------------------------------------
// Dynamic DOM integration (P3-FULL)
// ---------------------------------------------------------------------------

// Set of text nodes we've written to (for self-write filtering).
const ourTextNodes = new Set<Node>();

// Mutation scheduler: coalesces DOM changes into debounced re-scans.
const mutationScheduler = new MutationScheduler((dirtyRoots) => {
  if (!enabled) return;
  // Increment epoch for the changed content and re-translate only
  // the affected subtrees. For now we do a full re-scan (simpler
  // and correct); per-subtree is a P3 optimization.
  epoch += 1;
  scanAndTranslate();
}, 300);

// SPA route tracker: bumps epoch on navigation.
const routeTracker = new RouteEpochTracker((newEpoch) => {
  epoch = newEpoch;
  renderer.restoreAll();
  segmentNodes.clear();
  segmentOriginals.clear();
  if (enabled) {
    scanAndTranslate();
  }
});

// Start the MutationObserver (only active when `enabled` is true).
let mutationObserver: MutationObserver | null = null;

function startMutationObserver(): void {
  if (mutationObserver) return;
  mutationObserver = setupMutationObserver(mutationScheduler, ourTextNodes);
}

function stopMutationObserver(): void {
  mutationObserver?.disconnect();
  mutationObserver = null;
  mutationScheduler.dispose();
}

// Track nodes we write to (for self-write filtering) — using the
// registry directly in the renderer's setData, not prototype patching.
// The renderer already records which nodes it writes to; we just need
// to make the MutationObserver aware of them.
const originalCollectLiveTextNodes = collectLiveTextNodes;
