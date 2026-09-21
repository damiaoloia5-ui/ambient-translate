// Firefox (P7C) build: same sources, IIFE background (Firefox MV3
// event page, no module service worker), firefox manifest overlay.
import { build } from "esbuild";
import { cp, mkdir } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.join(root, "dist-firefox");

await mkdir(outDir, { recursive: true });

for (const entry of ["content", "background", "popup"]) {
  await build({
    entryPoints: [path.join(root, "src", `${entry}.ts`)],
    bundle: true,
    format: "iife",
    target: "firefox128",
    outfile: path.join(outDir, `${entry}.js`),
    logLevel: "info",
  });
}

await cp(path.join(root, "src/manifest.firefox.json"), path.join(outDir, "manifest.json"));
await cp(path.join(root, "src/popup.html"), path.join(outDir, "popup.html"));
console.log("firefox extension built ->", outDir);
