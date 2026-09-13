import { describe, expect, it } from "vitest";
import {
  CONTRACT_SCHEMA_VERSION,
  utf8ByteOffset,
  utf8CharIndex,
} from "../src/index.js";

describe("utf8 offset conversion (docs/05: JS indices never cross FFI)", () => {
  it("ascii is identity", () => {
    expect(utf8ByteOffset("hello world", 6)).toBe(6);
    expect(utf8CharIndex("hello world", 6)).toBe(6);
  });

  it("emoji surrogate pairs count as 4 bytes", () => {
    const text = "a🎉b";
    // 'a' = 1 byte, '🎉' = 4 bytes.
    expect(utf8ByteOffset(text, 2)).toBe(5);
    // JS index after the surrogate pair is 3 ('b'), not 2.
    expect(utf8CharIndex(text, 5)).toBe(3);
  });

  it("cjk counts 3 bytes", () => {
    const text = "中文字";
    expect(utf8ByteOffset(text, 2)).toBe(6);
    expect(utf8CharIndex(text, 6)).toBe(2);
  });

  it("roundtrips over code-point boundaries", () => {
    const text = "Run 🚀 npm install — 中文 test 🎉 end";
    for (let i = 0; i <= text.length; i++) {
      // Skip positions inside a surrogate pair (never byte boundaries).
      const code = text.charCodeAt(i);
      if (code >= 0xdc00 && code <= 0xdfff) continue;
      const b = utf8ByteOffset(text, i);
      expect(utf8CharIndex(text, b)).toBe(i);
    }
  });

  it("npm install span in the canonical example is [4,15)", () => {
    const raw = "Run npm install before starting the project.";
    const start = raw.indexOf("npm install");
    const byteStart = utf8ByteOffset(raw, start);
    expect(byteStart).toBe(4);
    expect(byteStart + "npm install".length).toBe(15);
  });
});

describe("contract version", () => {
  it("is v1.0", () => {
    expect(CONTRACT_SCHEMA_VERSION).toBe("1.0");
  });
});
