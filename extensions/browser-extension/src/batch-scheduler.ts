// Batch scheduler for large pages (P3 scalability): python.org showed
// 231 segments in ONE provider request that never completes inside a
// 30s poll. This module chunks segments into bounded batches ordered
// by viewport priority (visible -> near -> background), sends them
// sequentially with cancellation, and drops replies from a superseded
// epoch (SPA route change / re-scan).
//
// Pure logic + a tiny driver; unit-tested in batch-scheduler.test.ts.

export interface BatchableSegment {
  id: string;
  text: string;
  /** Live node rect in viewport coordinates (from
   * getBoundingClientRect); undefined when unavailable. */
  rect?: { top: number; bottom: number };
}

export interface Batch {
  segments: BatchableSegment[];
  /** Viewport priority tier: 0 = visible, 1 = near, 2 = background. */
  tier: 0 | 1 | 2;
}

export interface BatchLimits {
  maxSegments: number;
  maxBytes: number;
}

export const DEFAULT_LIMITS: BatchLimits = {
  maxSegments: 24,
  maxBytes: 6144,
};

/** Viewport classification. `viewportHeight` in CSS pixels. */
export function tierOf(
  seg: BatchableSegment,
  viewportHeight: number,
): 0 | 1 | 2 {
  if (!seg.rect) return 2;
  const { top, bottom } = seg.rect;
  if (bottom >= 0 && top <= viewportHeight) return 0; // visible
  if (bottom >= -viewportHeight && top <= viewportHeight * 2) return 1; // near
  return 2;
}

/**
 * Order and chunk segments: tier 0 first (document order), then 1,
 * then 2. Each batch never exceeds the segment or byte limit. Empty
 * input yields no batches.
 */
export function planBatches(
  segments: BatchableSegment[],
  viewportHeight: number,
  limits: BatchLimits = DEFAULT_LIMITS,
): Batch[] {
  const tiers: BatchableSegment[][] = [[], [], []];
  for (const s of segments) {
    const tier = tiers[tierOf(s, viewportHeight)]!;
    tier.push(s);
  }

  const batches: Batch[] = [];
  for (const tier of [0, 1, 2] as const) {
    let cur: BatchableSegment[] = [];
    let curBytes = 0;
    const flush = () => {
      if (cur.length > 0) batches.push({ segments: cur, tier });
      cur = [];
      curBytes = 0;
    };
    for (const s of tiers[tier] ?? []) {
      const bytes = new TextEncoder().encode(s.text).length;
      if (
        cur.length > 0 &&
        (cur.length + 1 > limits.maxSegments || curBytes + bytes > limits.maxBytes)
      ) {
        flush();
      }
      cur.push(s);
      curBytes += bytes;
    }
    flush();
  }
  return batches;
}

/**
 * Drive batches sequentially through `send`, stopping early when
 * `isCancelled()` turns true (epoch superseded). Returns the number of
 * batches whose replies were accepted. `send` must resolve to the
 * reply object (or null on failure); reply handling belongs to the
 * caller-supplied callback so rendering stays in the content script.
 */
export async function runBatches<TReply>(
  batches: Batch[],
  send: (batch: Batch) => Promise<TReply | null>,
  onReply: (reply: TReply, batch: Batch) => void,
  isCancelled: () => boolean,
): Promise<number> {
  let accepted = 0;
  for (const batch of batches) {
    if (isCancelled()) break;
    const reply = await send(batch);
    if (isCancelled()) break; // reply raced a re-scan: drop it
    if (reply !== null) {
      onReply(reply, batch);
      accepted++;
    }
  }
  return accepted;
}
