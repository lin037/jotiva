import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import editorRelease from "./node_modules/@jot-md/editor/package.json" with { type: "json" };

const sibling = new URL("../packages/editor/", import.meta.url);
const dist = new URL("dist/", sibling);

function localEditorAliases() {
  const pkg = JSON.parse(readFileSync(new URL("package.json", sibling), "utf8"));
  return Object.entries<string | { import: string }>(pkg.exports)
    .map(([entry, target]) => ({
      find: pkg.name + entry.slice(1),
      replacement: fileURLToPath(new URL(typeof target === "string" ? target : target.import, sibling)),
    }))
    .sort((a, b) => b.find.length - a.find.length);
}

export default defineConfig(({ command, isPreview }) => {
  // A neighboring checkout must never change the contents of a release.
  const local = command === "serve" && !isPreview && process.env.JOT_EDITOR !== "registry" &&
    ["artifact-manifest.json", "index.js", "worker/index.js", "wasm/editor_wasm.js", "wasm/editor_wasm_bg.wasm"]
      .every(file => existsSync(new URL(file, dist)));
  const worker = ["@jot-md/editor/worker", "@jot-md/editor/wasm"];
  return {
    resolve: { alias: local ? localEditorAliases() : [] },
    clearScreen: false,
    cacheDir: `node_modules/.vite/editor-${local ? "local" : editorRelease.version}`,
    // Serve rebuilt local worker modules directly, even when the package version is unchanged.
    optimizeDeps: {
      include: ["mermaid", "@mermaid-js/layout-elk", ...(local ? [] : worker)],
      exclude: local ? worker : [],
    },
    build: {
      // Ship KaTeX fonts as same-origin assets under the desktop CSP.
      assetsInlineLimit: path => /\.(woff2?|ttf)$/.test(path) ? false : undefined,
    },
    server: {
      host: "127.0.0.1",
      port: 1420,
      strictPort: true,
      // The Wasm loader fetches a binary relative to its module, outside the app root.
      fs: local ? { allow: [fileURLToPath(new URL(".", import.meta.url)), fileURLToPath(dist)] } : undefined,
      watch: { ignored: ["**/src-tauri/**"] },
    },
    worker: { format: "es" },
  };
});
