/**
 * Dynamic DOM support (P3-FULL): MutationObserver with dirty-subtree
 * batching, self-write filtering, SPA route epoch, and debounce.
 * Connected to the existing scanAndTranslate pipeline.
 */

import type { RenderModeState } from "@ambient/dom-renderer";

/** Filter out mutations caused by our own DOM writes. */
export function isSelfMutation(
  mutations: MutationRecord[],
  getKnownNodes: () => Set<Node>,
): boolean {
  return mutations.every((m) =>
    m.target.nodeType === Node.TEXT_NODE && getKnownNodes().has(m.target),
  );
}

/** Deduplicate mutation targets into dirty subtree roots. */
export function collectDirtyRoots(mutations: MutationRecord[]): Set<Element> {
  const dirty = new Set<Element>();
  for (const m of mutations) {
    // Only care about content changes, not attribute-only or our own writes.
    if (m.type === "childList" && m.addedNodes.length + m.removedNodes.length === 0) {
      continue;
    }
    if (m.type === "characterData") {
      const parent = m.target.parentElement;
      if (parent) dirty.add(parent);
      continue;
    }
    if (m.type === "childList") {
      if (m.target.nodeType === Node.ELEMENT_NODE) {
        dirty.add(m.target as Element);
      } else if (m.target.parentElement) {
        dirty.add(m.target.parentElement);
      }
    }
  }
  return dirty;
}

/** Debounced change scheduler: coalesces bursts into one scan. */
export class MutationScheduler {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private pendingRoots = new Set<Element>();

  constructor(
    private readonly callback: (roots: Set<Element>) => void,
    public debounceMs = 300,
  ) {}

  offer(roots: Set<Element>): void {
    for (const r of roots) {
      this.pendingRoots.add(r);
    }
    if (this.timer !== null) {
      clearTimeout(this.timer);
    }
    this.timer = setTimeout(() => {
      const batch = new Set(this.pendingRoots);
      this.pendingRoots.clear();
      this.timer = null;
      this.callback(batch);
    }, this.debounceMs);
  }

  flush(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    if (this.pendingRoots.size > 0) {
      const batch = new Set(this.pendingRoots);
      this.pendingRoots.clear();
      this.callback(batch);
    }
  }

  get pendingCount(): number {
    return this.pendingRoots.size;
  }

  dispose(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    this.pendingRoots.clear();
  }
}

/** SPA route detector: patches history API to bump the epoch. */
export class RouteEpochTracker {
  private _epoch = 1;
  private _lastPath = "";

  public readonly onEpochChange: (newEpoch: number) => void;

  constructor(onEpochChange: (newEpoch: number) => void) {
    this.onEpochChange = onEpochChange;
    this._lastPath = location.pathname + location.search;

    // Patch pushState / replaceState.
    const originalPush = history.pushState.bind(history);
    history.pushState = (...args: Parameters<typeof history.pushState>) => {
      originalPush(...args);
      this.checkRoute();
    };

    const originalReplace = history.replaceState.bind(history);
    history.replaceState = (...args: Parameters<typeof history.replaceState>) => {
      originalReplace(...args);
      this.checkRoute();
    };

    window.addEventListener("popstate", () => this.checkRoute());
  }

  private checkRoute(): void {
    const current = location.pathname + location.search;
    if (current !== this._lastPath) {
      this._lastPath = current;
      this._epoch += 1;
      this.onEpochChange(this._epoch);
    }
  }

  get epoch(): number {
    return this._epoch;
  }
}

/** Configure a MutationObserver that feeds the scheduler. */
export function setupMutationObserver(
  scheduler: MutationScheduler,
  knownNodes: Set<Node>,
): MutationObserver {
  const observer = new MutationObserver((mutations) => {
    // Self-write filter: skip mutations on nodes we translated.
    if (isSelfMutation(mutations, () => knownNodes)) {
      return;
    }
    const roots = collectDirtyRoots(mutations);
    if (roots.size > 0) {
      scheduler.offer(roots);
    }
  });

  observer.observe(document.body, {
    childList: true,
    characterData: true,
    subtree: true,
  });

  return observer;
}
