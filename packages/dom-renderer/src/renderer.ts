/**
 * Shared DOM renderer (docs/07): applies RenderPlans through a
 * transaction ledger with compare-and-swap on the ORIGINAL text of the
 * registered node. Never rebuilds innerHTML; only TextNode data of the
 * segment's own nodes changes; Original / Translated / Bilingual
 * switching restores byte-exact originals.
 */

import type { RenderPlan, TranslationSegment } from "@ambient/contracts";

/** Host view of a translatable text node (opaque handle + data CAS). */
export interface RenderTarget {
  nodeId: string;
  getData(): string;
  setData(value: string): void;
}

export interface RendererHost {
  /** Resolve the live targets for a segment (usually 1..n text nodes). */
  targetsFor(segmentId: string): RenderTarget[];
  /**
   * Scan-time originals per node. Optional: single-node segments are
   * CAS-checked against the segment's rawText directly. Multi-node
   * hosts must supply the captured originals.
   */
  originalsFor?(segmentId: string): string[] | undefined;
}

export type RenderModeState = "ORIGINAL" | "TRANSLATED" | "BILINGUAL";

interface LedgerEntry {
  segmentId: string;
  revision: number;
  /** Original data per node, in order, at capture time. */
  originals: string[];
  translated: string;
  mode: RenderModeState;
}

export class DomRenderer {
  private ledger = new Map<string, LedgerEntry>();
  private conflicts = 0;

  constructor(private host: RendererHost) {}

  /**
   * Apply a plan. The CAS guard: the live node data must still equal
   * the original we captured; if the page changed the text, the plan
   * is rejected (conflict) and nothing is written.
   */
  applyPlan(segment: TranslationSegment, plan: RenderPlan): {
    applied: boolean;
    reason?: "STALE_REVISION" | "CAS_CONFLICT" | "NO_TARGETS";
  } {
    if (plan.expectedRevision !== segment.revision) {
      this.conflicts++;
      return { applied: false, reason: "STALE_REVISION" };
    }
    const targets = this.host.targetsFor(segment.id);
    if (targets.length === 0) return { applied: false, reason: "NO_TARGETS" };

    const entry = this.ledger.get(segment.id);
    let originals: string[];
    if (entry) {
      originals = entry.originals;
    } else if (targets.length === 1) {
      // CAS against the scan-time original carried by the segment:
      // a page that edited the text since scanning must conflict.
      originals = [segment.rawText];
    } else {
      const captured = this.host.originalsFor?.(segment.id);
      if (!captured || captured.length !== targets.length) {
        return { applied: false, reason: "CAS_CONFLICT" };
      }
      originals = captured;
    }

    // CAS: expected originals must match live data exactly.
    for (let i = 0; i < targets.length; i++) {
      if (targets[i]!.getData() !== originals[i]) {
        this.conflicts++;
        return { applied: false, reason: "CAS_CONFLICT" };
      }
    }

    const translated = plan.runs.map((r) => r.text).join("");
    this.ledger.set(segment.id, {
      segmentId: segment.id,
      revision: plan.expectedRevision,
      originals,
      translated,
      mode: "TRANSLATED",
    });
    this.paint(segment.id, "TRANSLATED");
    return { applied: true };
  }

  /** Switch display mode for one segment. */
  setMode(segmentId: string, mode: RenderModeState): boolean {
    const entry = this.ledger.get(segmentId);
    if (!entry) return false;
    this.paint(segmentId, mode);
    return true;
  }

  /** Switch all ledger entries. */
  setAllModes(mode: RenderModeState): void {
    for (const id of this.ledger.keys()) this.paint(id, mode);
  }

  private paint(segmentId: string, mode: RenderModeState): void {
    const entry = this.ledger.get(segmentId)!;
    const targets = this.host.targetsFor(segmentId);
    entry.mode = mode;
    if (targets.length === 0) return;
    if (mode === "ORIGINAL") {
      targets.forEach((t, i) => t.setData(entry.originals[i] ?? ""));
      return;
    }
    if (targets.length === 1) {
      const t = targets[0]!;
      t.setData(mode === "TRANSLATED" ? entry.translated : `${entry.originals[0]} · ${entry.translated}`);
      return;
    }
    // Multi-node segments: put the translation on the first node and
    // blank the rest in TRANSLATED mode; restore all in ORIGINAL.
    if (mode === "TRANSLATED") {
      targets[0]!.setData(entry.translated);
      for (let i = 1; i < targets.length; i++) targets[i]!.setData("");
    } else {
      targets.forEach((t, i) => t.setData(entry.originals[i] ?? ""));
      if (mode === "BILINGUAL") {
        targets[0]!.setData(`${entry.originals[0]} · ${entry.translated}`);
      }
    }
  }

  /** Page mutation invalidation: drop ledger entries whose live data no
   * longer matches (external edit) so stale restores never run. */
  invalidateIfChanged(segmentId: string): boolean {
    const entry = this.ledger.get(segmentId);
    if (!entry) return false;
    const targets = this.host.targetsFor(segmentId);
    for (let i = 0; i < targets.length; i++) {
      const live = targets[i]!.getData();
      if (live !== entry.originals[i] && live !== entry.translated) {
        this.ledger.delete(segmentId);
        return true;
      }
    }
    return false;
  }

  restoreOriginal(segmentId: string): boolean {
    return this.setMode(segmentId, "ORIGINAL");
  }

  /** Restore everything (extension teardown / site disable). */
  restoreAll(): void {
    this.setAllModes("ORIGINAL");
    this.ledger.clear();
  }

  conflictCount(): number {
    return this.conflicts;
  }

  size(): number {
    return this.ledger.size;
  }
}
