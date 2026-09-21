// P3 bug 07_table_data investigation: reproduce the duplicated-cell
// output seen in the browser matrix. Logs what the scanner emits for a
// table so the segment/translation/render layer can be isolated.
import { describe, expect, it } from "vitest";
import { el, scanDocument, text } from "../src/index.js";
import type { DomTextNode } from "../src/index.js";

function makeContext() {
  const nodes = new Map<string, DomTextNode>();
  let n = 0;
  return {
    context: {
      sessionId: "s1",
      documentId: "doc1",
      originScope: "https://example.com",
      epoch: 1,
      register: (node: DomTextNode) => {
        const id = `n${n++}`;
        nodes.set(id, node);
        return id;
      },
    },
    nodes,
  };
}

describe("table scanning (bug 07 investigation)", () => {
  it("one segment per cell, no duplicated cell text", () => {
    const { context } = makeContext();
    // Same structure the browser produces: implicit tbody + rows.
    const doc = el("div", {}, [
      el("h1", {}, [text("System Requirements")]),
      el("table", {}, [
        el("tbody", {}, [
          el("tr", {}, [
            el("th", {}, [text("Component")]),
            el("th", {}, [text("Minimum")]),
            el("th", {}, [text("Recommended")]),
          ]),
          el("tr", {}, [
            el("td", {}, [text("Processor")]),
            el("td", {}, [text("Dual-core 2.0 GHz")]),
            el("td", {}, [text("Quad-core 3.0 GHz")]),
          ]),
        ]),
      ]),
    ]);

    const scanned = scanDocument(doc, { context });
    const raws = scanned.map((s) => s.segment.rawText);
    console.log("segments:", JSON.stringify(raws, null, 1));

    // Each cell appears exactly once as its own segment.
    for (const cell of ["Component", "Minimum", "Recommended",
                        "Processor", "Dual-core 2.0 GHz", "Quad-core 3.0 GHz"]) {
      const exact = raws.filter((r) => r === cell);
      expect(exact, `cell '${cell}' should appear once, got ${exact.length}`).toHaveLength(1);
    }
    // No segment may contain any cell text more than once (the browser
    // bug showed '构成部分'x6 inside one rendered line).
    for (const r of raws) {
      for (const cell of ["Component", "Minimum", "Processor"]) {
        const occurrences = r.split(cell).length - 1;
        expect(occurrences, `'${r}' contains '${cell}' ${occurrences}x`).toBeLessThan(2);
      }
    }
    // Table container walks must not emit aggregate segments.
    expect(raws.some((r) => r.includes("Processor") && r.includes("Memory"))).toBe(false);
  });
});
