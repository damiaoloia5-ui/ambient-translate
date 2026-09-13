import { describe, expect, it } from "vitest";
import type { RenderPlan, TranslationSegment } from "@ambient/contracts";
import { DomRenderer, type RenderTarget } from "../src/index.js";

function fixture() {
  const data = { value: "Run npm install before starting." };
  const target: RenderTarget = {
    nodeId: "n0",
    getData: () => data.value,
    setData: (v) => {
      data.value = v;
    },
  };
  const host = { targetsFor: (id: string) => (id === "seg1" ? [target] : []) };
  const seg = {
    id: "seg1",
    revision: 3,
    rawText: "Run npm install before starting.",
  } as unknown as TranslationSegment;
  const plan: RenderPlan = {
    segmentId: "seg1",
    expectedRevision: 3,
    expectedSourceDigest: "x",
    mode: "REPLACE_TEXT",
    runs: [
      { text: "运行 ", isProtected: false },
      { text: "npm install", isProtected: true },
      { text: " 之前。", isProtected: false },
    ],
    geometryVersion: 0,
    restoreToken: "rt1",
  };
  return { data, target, host, seg, plan, renderer: new DomRenderer(host) };
}

describe("dom renderer", () => {
  it("applies a plan and restores byte-exact original", () => {
    const { data, seg, plan, renderer } = fixture();
    const r = renderer.applyPlan(seg, plan);
    expect(r.applied).toBe(true);
    expect(data.value).toContain("npm install");
    expect(data.value).toContain("运行");

    renderer.restoreOriginal("seg1");
    expect(data.value).toBe("Run npm install before starting.");
  });

  it("rejects stale revisions", () => {
    const { seg, plan, renderer } = fixture();
    const stale = { ...plan, expectedRevision: 2 };
    const r = renderer.applyPlan(seg, stale);
    expect(r.applied).toBe(false);
    expect(r.reason).toBe("STALE_REVISION");
    expect(renderer.conflictCount()).toBe(1);
  });

  it("CAS rejects when the page changed the node text", () => {
    const { data, seg, plan, renderer } = fixture();
    data.value = "Edited by page script";
    const r = renderer.applyPlan(seg, plan);
    expect(r.applied).toBe(false);
    expect(r.reason).toBe("CAS_CONFLICT");
    // The page's new text is never overwritten.
    expect(data.value).toBe("Edited by page script");
  });

  it("bilingual mode shows original and translation", () => {
    const { data, seg, plan, renderer } = fixture();
    renderer.applyPlan(seg, plan);
    renderer.setMode("seg1", "BILINGUAL");
    expect(data.value).toContain("Run npm install before starting.");
    expect(data.value).toContain("运行");
  });

  it("invalidateIfChanged drops entries whose live data diverged", () => {
    const { data, seg, plan, renderer } = fixture();
    renderer.applyPlan(seg, plan);
    data.value = "totally new page text";
    expect(renderer.invalidateIfChanged("seg1")).toBe(true);
    expect(renderer.size()).toBe(0);
  });

  it("restoreAll returns every tracked node to its original", () => {
    const { data, seg, plan, renderer } = fixture();
    renderer.applyPlan(seg, plan);
    renderer.restoreAll();
    expect(data.value).toBe("Run npm install before starting.");
    expect(renderer.size()).toBe(0);
  });
});
