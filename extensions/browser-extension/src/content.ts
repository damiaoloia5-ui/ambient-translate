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
import { planBatches, runBatches } from "./batch-scheduler.js";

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
  // OPEN shadow roots: traverse after light children (same-origin
  // cross-boundary; closed roots are inaccessible by design and stay
  // UNSUPPORTED). collectLiveTextNodes MUST use the same order.
  const shadow = (node as Element & { shadowRoot?: ShadowRoot | null }).shadowRoot;
  if (shadow) {
    for (const child of Array.from(shadow.childNodes)) {
      elNode.children.push(toDomNode(child, elNode));
    }
  }
  // Same-origin iframes: traverse the embedded document body the same
  // way. Cross-origin frames have null contentDocument and are skipped
  // (graceful unsupported - never bypass browser security).
  // tagName check, NOT instanceof: content scripts live in an
  // isolated realm where cross-realm instanceof fails.
  if (node.tagName === 'IFRAME') {
    const doc = (node as HTMLIFrameElement).contentDocument;
    if (doc?.body) {
      for (const child of Array.from(doc.body.childNodes)) {
        elNode.children.push(toDomNode(child, elNode));
      }
    }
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
  if (node.nodeType === Node.ELEMENT_NODE &&
      ((node as Element).tagName === 'IFRAME' || !SKIP_TAGS.has((node as Element).tagName))) {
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
      // Record our own writes so the MutationObserver can filter them
      // (self-write filtering, docs/05); otherwise every paint triggers
      // a re-scan loop.
      ourTextNodes.add(textNode);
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
    try {
      scanAndTranslate();
    } catch (e) {
      // A page DOM the scanner chokes on must never kill the listener.
      console.error("[ambient] scan failed:", e);
    }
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
  console.info(
    "[ambient] scan:", scanned.length, "live:", liveTextNodes.length,
    "bound:", segments.length,
    segments[0] && JSON.stringify(segments[0]!.rawText).slice(0, 80),
  );

  if (segments.length === 0) {
    done?.(null);
    return;
  }

  // --- Large-page batching (P3 scalability): python.org = 231 segments
  // in one request never completed in 30s. Chunk by viewport priority;
  // the epoch check cancels superseded batches on re-scan/route flip. ---
  const runEpoch = epoch;
  const liveById = new Map(segments.map((s) => [s.id, segmentNodes.get(s.id)![0]!]));
  const batchable = segments.map((s) => {
    const live = liveById.get(s.id);
    const rect = live?.parentElement?.getBoundingClientRect();
    return {
      id: s.id,
      text: s.rawText,
      rect: rect ? { top: rect.top + window.scrollY, bottom: rect.bottom + window.scrollY } : undefined,
    };
  });
  const batches = planBatches(batchable, window.innerHeight || 800);
  console.info("[ambient] batches:", batches.length,
    "tiers:", batches.map((b) => b.segments.length).join(","));

  const applyReply = (
    res: {
      type?: string;
      results?: { id: string; action?: string; plan?: RenderPlan }[];
      message?: string;
    } | undefined,
  ) => {
    if (!res || res.type !== "result" || !Array.isArray(res.results)) return;
    for (const r of res.results) {
      const plan = r.plan;
      if (!plan) continue; // KEEP/BLOCK results carry no plan
      const seg = segments.find((x) => x.id === r.id);
      if (!seg) continue;
      // CAS truth is the live node data captured above.
      const applied = renderer.applyPlan(
        { ...seg, rawText: segmentOriginals.get(seg.id)![0] ?? seg.rawText } as TranslationSegment,
        plan,
      );
      if (applied.applied) renderer.setMode(plan.segmentId, mode);
    }
  };

  void runBatches(
    batches,
    (batch) =>
      chrome.runtime
        .sendMessage({
          type: "translate-segments",
          epoch: runEpoch,
          segments: batch.segments.map((b) => stripForWire(segments.find((s) => s.id === b.id)!)),
        })
        .then((res) => res as never)
        .catch((e: unknown) => {
          console.warn("[ambient] batch send failed:", e);
          return null;
        }),
    applyReply,
    () => runEpoch !== epoch,
  ).then((accepted) => {
    console.info("[ambient] batches accepted:", accepted, "/", batches.length,
      runEpoch !== epoch ? "(superseded)" : "");
    done?.(null);
  });
}

function stripForWire(seg: TranslationSegment): TranslationSegment {
  // The broker re-runs the decision engine from rawText; DOM hints
  // ride along as spans (scanner already attached code-family hints).
  return seg;
}

function collectLiveTextNodes(root: Element | ShadowRoot | Document): Text[] {
  // Explicit recursion (NOT TreeWalker - it stops at shadow/iframe
  // boundaries). Order MUST match toDomElement: light children first,
  // then open shadow root children, then same-origin iframe bodies.
  const out: Text[] = [];
  const visit = (node: Node): void => {
    if (node.nodeType === Node.TEXT_NODE) {
      const parent = (node as Text).parentElement;
      if (!parent) return;
      if (SKIP_TAGS.has(parent.tagName)) return;
      if (parent.closest("code, kbd, samp, pre")) return;
      if (!(node.textContent ?? "").trim()) return;
      out.push(node as Text);
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    const el = node as Element;
    // IFRAME light children are skipped, but the same-origin document
    // body IS traversed (before the generic skip, which contains
    // IFRAME).
    if (el.tagName !== 'IFRAME' && SKIP_TAGS.has(el.tagName)) return;
    if (el.tagName !== 'IFRAME') {
      for (const child of Array.from(el.childNodes)) visit(child);
    }
    const shadow = (el as Element & { shadowRoot?: ShadowRoot | null }).shadowRoot;
    if (shadow) {
      for (const child of Array.from(shadow.childNodes)) visit(child);
    }
    if (el.tagName === 'IFRAME') {
      const doc = (el as HTMLIFrameElement).contentDocument;
      if (doc?.body) {
        for (const child of Array.from(doc.body.childNodes)) visit(child);
      }
    }
  };
  visit(root);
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
