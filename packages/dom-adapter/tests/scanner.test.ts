import { describe, expect, it } from "vitest";
import { el, scanDocument, text, type DomTextNode } from "../src/index.js";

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

describe("dom scanner", () => {
  it("extracts prose with BODY role and no spans", () => {
    const { context } = makeContext();
    const doc = el("div", {}, [el("p", {}, [text("The museum opens after sunrise.")])]);
    const scanned = scanDocument(doc, { context });
    expect(scanned.length).toBeGreaterThan(0);
    const seg = scanned[0]!.segment;
    expect(seg.rawText).toBe("The museum opens after sunrise.");
    expect(seg.semantic.role).toBe("BODY");
    expect(seg.protectedSpans).toHaveLength(0);
  });

  it("maps headings and buttons to roles", () => {
    const { context } = makeContext();
    const doc = el("div", {}, [
      el("h1", {}, [text("Getting started")]),
      el("button", {}, [text("Submit")]),
    ]);
    const roles = scanDocument(doc, { context }).map((s) => s.segment.semantic.role);
    expect(roles).toContain("HEADING");
    expect(roles).toContain("BUTTON");
  });

  it("attaches inline-code DOM hints with byte offsets", () => {
    const { context } = makeContext();
    // The scanner collects direct text children of role elements; a
    // <code> child inside a paragraph is skipped as a source, so mixed
    // inline code surfaces through the parent paragraph walk.
    const doc = el("div", {}, [
      el("p", {}, [text("Run "), el("code", {}, [text("npm install")]), text(" before starting.")]),
    ]);
    const scanned = scanDocument(doc, { context });
    const seg = scanned.map((s) => s.segment).find((s) => s.rawText.includes("npm"))!;
    expect(seg).toBeDefined();
    expect(seg.protectedSpans.length).toBeGreaterThan(0);
    const span = seg.protectedSpans[0]!;
    expect(span.original).toBe("npm install");
    expect(span.startByte).toBe(4);
    expect(span.endByte).toBe(15);
    expect(seg.semantic.kind).toBe("MIXED_CONTENT");
  });

  it("never extracts script/style/password content", () => {
    const { context } = makeContext();
    const doc = el("div", {}, [
      el("script", {}, [text("var secret = 'x';")]),
      el("style", {}, [text("body { color: red; }")]),
      el("input", { type: "password" }, []),
      el("p", {}, [text("Visible text only.")]),
    ]);
    const scanned = scanDocument(doc, { context });
    const texts = scanned.map((s) => s.segment.rawText);
    expect(texts.some((t) => t.includes("secret"))).toBe(false);
    expect(texts.some((t) => t.includes("color"))).toBe(false);
    expect(texts).toContain("Visible text only.");
  });

  it("skips code-family elements as translation sources", () => {
    const { context } = makeContext();
    const doc = el("div", {}, [
      el("pre", {}, [text("const [count, setCount] = useState(0);")]),
    ]);
    const scanned = scanDocument(doc, { context });
    expect(scanned).toHaveLength(0);
  });

  it("segments are stable-keyed per document and tag", () => {
    const { context } = makeContext();
    const doc = el("div", {}, [el("p", {}, [text("Same text.")])]);
    const a = scanDocument(doc, { context });
    const b = scanDocument(doc, { context });
    expect(a[0]!.segment.stableKey).toBe(b[0]!.segment.stableKey);
  });

  it("language hint from lang attribute is EXPLICIT", () => {
    const { context } = makeContext();
    const doc = el("div", { lang: "en" }, [el("p", {}, [text("Hello.")])]);
    const seg = scanDocument(doc, { context })[0]!.segment;
    expect(seg.sourceLanguage.tag).toBe("en");
    expect(seg.sourceLanguage.status).toBe("EXPLICIT");
  });

  it("emoji text gets valid byte offsets", () => {
    const { context } = makeContext();
    const doc = el("div", {}, [
      el("p", {}, [text("Ship it 🚀 "), el("code", {}, [text("v2.0.0")]), text(" now")]),
    ]);
    const seg = scanDocument(doc, { context })
      .map((s) => s.segment)
      .find((s) => s.rawText.includes("v2.0.0"))!;
    const span = seg.protectedSpans[0]!;
    // Slice must reproduce the original exactly.
    const bytes = new TextEncoder().encode(seg.rawText);
    const decoded = new TextDecoder().decode(bytes.slice(span.startByte, span.endByte));
    expect(decoded).toBe("v2.0.0");
  });
});
