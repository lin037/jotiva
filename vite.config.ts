import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import editorRelease from "./node_modules/@jot-md/editor/package.json" with { type: "json" };

// In a combined checkout use one build for the UI, worker and Wasm. A standalone
// checkout still resolves the pinned registry dependency through its package exports.
const sibling = new URL("../packages/editor/", import.meta.url);
const local = process.env.JOT_EDITOR !== "registry" &&
  existsSync(new URL("dist/artifact-manifest.json", sibling));
const aliases: Record<string, string> = {};
if (local) {
  const pkg = JSON.parse(readFileSync(new URL("package.json", sibling), "utf8"));
  for (const [entry, target] of Object.entries<string | { import: string }>(pkg.exports)) {
    aliases[pkg.name + entry.slice(1)] = fileURLToPath(new URL(typeof target === "string" ? target : target.import, sibling));
  }
}

export default defineConfig({
  resolve: { alias: Object.entries(aliases).sort(([a], [b]) => b.length - a.length).map(([find, replacement]) => ({ find, replacement })) },
  clearScreen: false,
  cacheDir: `node_modules/.vite/editor-${local ? "local" : editorRelease.version}`,
  // Avoid a development reload when opening the first editor or Mermaid block.
  optimizeDeps: { include: ["@jot-md/editor/worker", "@jot-md/editor/wasm", "mermaid", "@mermaid-js/layout-elk"] },
  build: {
    // Ship KaTeX fonts as same-origin assets under the desktop CSP.
    assetsInlineLimit: path => /\.(woff2?|ttf)$/.test(path) ? false : undefined,
  },
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  worker: { format: "es" },
});
