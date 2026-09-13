// Extension bundler: esbuild the three entry points next to the
// manifest, ready to load as an unpacked MV3 extension.
import { build } from "esbuild";
import { cp, mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.join(root, "dist");

await mkdir(outDir, { recursive: true });

for (const entry of ["content", "background", "popup"]) {
  await build({
    entryPoints: [path.join(root, "src", `${entry}.ts`)],
    bundle: true,
    format: entry === "background" ? "esm" : "iife",
    target: "chrome120",
    outfile: path.join(outDir, `${entry}.js`),
    logLevel: "info",
  });
}

await cp(path.join(root, "src/manifest.json"), path.join(outDir, "manifest.json"));
await cp(path.join(root, "src/popup.html"), path.join(outDir, "popup.html"));
console.log("extension built ->", outDir);
