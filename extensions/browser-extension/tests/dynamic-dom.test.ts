import { describe, expect, it, vi } from "vitest";
import {
  collectDirtyRoots,
  isSelfMutation,
  MutationScheduler,
  RouteEpochTracker,
} from "../src/dynamic-dom.js";

// jsdom-like environment for MutationRecord tests.
type FakeMutationRecord = {
  type: string;
  target: Node;
  addedNodes: NodeList;
  removedNodes: NodeList;
};

describe("dynamic DOM: self-mutation filtering", () => {
  it("returns true when all mutations are on known text nodes", () => {
    const textNode = document.createTextNode("translated");
    const known = new Set([textNode]);
    const records = [
      {
        type: "characterData",
        target: textNode,
        addedNodes: document.createDocumentFragment().childNodes,
        removedNodes: document.createDocumentFragment().childNodes,
      } as unknown as MutationRecord,
    ];
    expect(isSelfMutation(records, () => known)).toBe(true);
  });

  it("returns false when mutation is on an unknown node", () => {
    const unknownNode = document.createTextNode("page text");
    const records = [
      {
        type: "characterData",
        target: unknownNode,
        addedNodes: document.createDocumentFragment().childNodes,
        removedNodes: document.createDocumentFragment().childNodes,
      } as unknown as MutationRecord,
    ];
    expect(isSelfMutation(records, () => new Set())).toBe(false);
  });

  it("returns false for childList mutations (page additions)", () => {
    const div = document.createElement("div");
    const records = [
      {
        type: "childList",
        target: div,
        addedNodes: { length: 1 } as NodeList,
        removedNodes: { length: 0 } as NodeList,
      } as unknown as MutationRecord,
    ];
    expect(isSelfMutation(records, () => new Set())).toBe(false);
  });
});

describe("dynamic DOM: dirty root collection", () => {
  it("collects parent elements for characterData changes", () => {
    const p = document.createElement("p");
    const text = document.createTextNode("changed");
    p.appendChild(text);
    const records = [
      {
        type: "characterData",
        target: text,
        addedNodes: document.createDocumentFragment().childNodes,
        removedNodes: document.createDocumentFragment().childNodes,
      } as unknown as MutationRecord,
    ];
    const roots = collectDirtyRoots(records);
    expect(roots.size).toBe(1);
    expect(roots.has(p)).toBe(true);
  });

  it("collects element targets for childList changes", () => {
    const div = document.createElement("div");
    const records = [
      {
        type: "childList",
        target: div,
        addedNodes: { length: 1 } as NodeList,
        removedNodes: { length: 0 } as NodeList,
      } as unknown as MutationRecord,
    ];
    const roots = collectDirtyRoots(records);
    expect(roots.has(div)).toBe(true);
  });

  it("skips empty childList mutations", () => {
    const div = document.createElement("div");
    const records = [
      {
        type: "childList",
        target: div,
        addedNodes: { length: 0 } as NodeList,
        removedNodes: { length: 0 } as NodeList,
      } as unknown as MutationRecord,
    ];
    const roots = collectDirtyRoots(records);
    expect(roots.size).toBe(0);
  });

  it("deduplicates same parent across multiple mutations", () => {
    const p = document.createElement("p");
    const text1 = document.createTextNode("a");
    const text2 = document.createTextNode("b");
    p.appendChild(text1);
    p.appendChild(text2);
    const records = [
      { type: "characterData", target: text1, addedNodes: { length: 0 } as NodeList, removedNodes: { length: 0 } as NodeList },
      { type: "characterData", target: text2, addedNodes: { length: 0 } as NodeList, removedNodes: { length: 0 } as NodeList },
    ] as unknown as MutationRecord[];
    const roots = collectDirtyRoots(records);
    expect(roots.size).toBe(1);
  });
});

describe("dynamic DOM: mutation scheduler", () => {
  it("debounces bursts into one callback", () => {
    vi.useFakeTimers();
    const callback = vi.fn();
    const scheduler = new MutationScheduler(callback, 100);

    const root1 = document.createElement("div");
    const root2 = document.createElement("span");
    scheduler.offer(new Set([root1]));
    scheduler.offer(new Set([root2]));

    expect(callback).not.toHaveBeenCalled();
    vi.advanceTimersByTime(150);

    expect(callback).toHaveBeenCalledTimes(1);
    const arg = callback.mock.calls[0]?.[0] as Set<Element>;
    expect(arg.size).toBe(2);
    vi.useRealTimers();
  });

  it("coalesces overlapping offers", () => {
    vi.useFakeTimers();
    const callback = vi.fn();
    const scheduler = new MutationScheduler(callback, 50);

    const root = document.createElement("div");
    scheduler.offer(new Set([root]));
    vi.advanceTimersByTime(30);
    scheduler.offer(new Set([root])); // Same root, reset timer.
    vi.advanceTimersByTime(30);
    expect(callback).not.toHaveBeenCalled(); // Timer was reset.
    vi.advanceTimersByTime(30);
    expect(callback).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });

  it("flush invokes immediately with pending roots", () => {
    vi.useFakeTimers();
    const callback = vi.fn();
    const scheduler = new MutationScheduler(callback, 1000);

    const root = document.createElement("div");
    scheduler.offer(new Set([root]));
    scheduler.flush();

    expect(callback).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });
});

describe("dynamic DOM: SPA route epoch", () => {
  it("starts at epoch 1", () => {
    const tracker = new RouteEpochTracker(() => {});
    expect(tracker.epoch).toBe(1);
  });

  it("increments epoch on route change", () => {
    let observedEpoch = 0;
    const tracker = new RouteEpochTracker((e) => {
      observedEpoch = e;
    });
    const initial = tracker.epoch;

    // Simulate a navigation.
    history.pushState({}, "", "/new-route");
    expect(tracker.epoch).toBe(initial + 1);
    expect(observedEpoch).toBe(tracker.epoch);

    // Clean up: go back.
    history.back();
  });

  it("does not increment for same route", () => {
    const tracker = new RouteEpochTracker(() => {});
    const initial = tracker.epoch;
    // pushState to the same URL should not bump epoch.
    history.replaceState({}, "", location.pathname + location.search);
    expect(tracker.epoch).toBe(initial);
  });
});
