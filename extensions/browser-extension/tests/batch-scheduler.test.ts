import { describe, expect, it } from "vitest";
import {
  DEFAULT_LIMITS,
  planBatches,
  runBatches,
  tierOf,
  type BatchableSegment,
} from "../src/batch-scheduler.js";

function seg(id: string, text: string, top?: number, bottom?: number): BatchableSegment {
  return bottom === undefined || top === undefined
    ? { id, text }
    : { id, text, rect: { top, bottom } };
}

describe("batch scheduler", () => {
  it("classifies viewport tiers", () => {
    expect(tierOf(seg("a", "x", 100, 200), 800)).toBe(0); // visible
    expect(tierOf(seg("b", "x", -100, 50), 800)).toBe(0); // straddles top
    expect(tierOf(seg("c", "x", 900, 1200), 800)).toBe(1); // near below
    expect(tierOf(seg("d", "x", -1500, -700), 800)).toBe(1); // near above
    expect(tierOf(seg("e", "x", 5000, 6000), 800)).toBe(2); // background
    expect(tierOf(seg("f", "x"), 800)).toBe(2); // no rect
  });

  it("orders visible first and chunks by limits", () => {
    const segs: BatchableSegment[] = [];
    // 30 background segments
    for (let i = 0; i < 30; i++) segs.push(seg(`bg${i}`, "background text", 5000, 5200));
    // 5 visible segments
    for (let i = 0; i < 5; i++) segs.push(seg(`vi${i}`, "visible text", 10 + i * 20, 30 + i * 20));

    const batches = planBatches(segs, 800, { maxSegments: 24, maxBytes: 100000 });
    expect(batches[0]!.tier).toBe(0);
    expect(batches[0]!.segments.every(s => s.id.startsWith("vi"))).toBe(true);
    expect(batches[1]!.tier).toBe(2);
    expect(batches[1]!.segments).toHaveLength(24);
    expect(batches[2]!.segments).toHaveLength(6);
  });

  it("splits on the byte limit", () => {
    const long = "x".repeat(3000);
    const segs = [seg("a", long), seg("b", long), seg("c", long)];
    const batches = planBatches(segs, 800, { maxSegments: 24, maxBytes: 6144 });
    // 3000 + 3000 <= 6144 fits; third overflows into a new batch.
    expect(batches).toHaveLength(2);
    expect(batches[0]!.segments.map(s => s.id)).toEqual(["a", "b"]);
    expect(batches[1]!.segments.map(s => s.id)).toEqual(["c"]);
  });

  it("runBatches applies replies in order and accepts all", async () => {
    const batches = planBatches(
      [seg("a", "one"), seg("b", "two"), seg("c", "three")],
      800,
      { maxSegments: 1, maxBytes: 100000 },
    );
    const seen: string[] = [];
    const n = await runBatches(
      batches,
      async b => ({ got: b.segments[0]!.id }),
      (r: { got: string }) => void seen.push(r.got),
      () => false,
    );
    expect(n).toBe(3);
    expect(seen).toEqual(["a", "b", "c"]);
  });

  it("runBatches stops when cancelled mid-run and drops racing replies", async () => {
    const batches = planBatches(
      [seg("a", "one"), seg("b", "two"), seg("c", "three")],
      800,
      { maxSegments: 1, maxBytes: 100000 },
    );
    let call = 0;
    let cancelled = false;
    const seen: string[] = [];
    const n = await runBatches(
      batches,
      async b => {
        call++;
        if (call === 2) cancelled = true; // route flips while b is in flight
        return { got: b.segments[0]!.id };
      },
      (r: { got: string }) => void seen.push(r.got),
      () => cancelled,
    );
    // batch 1 accepted; batch 2's reply arrives but is dropped; batch 3 never sent.
    expect(n).toBe(1);
    expect(seen).toEqual(["a"]);
  });

  it("empty input yields no batches", () => {
    expect(planBatches([], 800)).toEqual([]);
  });

  it("default limits stay bounded for a python.org-scale page", () => {
    const segs: BatchableSegment[] = [];
    for (let i = 0; i < 231; i++) segs.push(seg(`s${i}`, "Article item number with some English text content."));
    const batches = planBatches(segs, 800);
    for (const b of batches) {
      expect(b.segments.length).toBeLessThanOrEqual(DEFAULT_LIMITS.maxSegments);
      const bytes = b.segments.reduce((n, s) => n + new TextEncoder().encode(s.text).length, 0);
      expect(bytes).toBeLessThanOrEqual(DEFAULT_LIMITS.maxBytes);
    }
    expect(batches.length).toBeGreaterThanOrEqual(10);
  });
});
