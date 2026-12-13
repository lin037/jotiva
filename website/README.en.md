# Jotiva website

[Website](https://lin037.github.io/jotiva/en/) · [简体中文](README.md)

The Chinese site uses `/jotiva/` and the English site uses `/jotiva/en/`. The [same template](page.mjs) generates both pages. The editor demo can run separately at `/jot-md-engine/` under the same GitHub Pages account.

## Build and preview

Run these commands from the Jotiva repository root.

```sh
pnpm install --frozen-lockfile
node website/build.mjs
python3 -m http.server 5180 --bind 127.0.0.1 --directory website/dist
```

Open the [Chinese page](http://127.0.0.1:5180/) or the [English page](http://127.0.0.1:5180/en/). To test links between the two projects, serve their outputs in sibling directories named `jotiva` and `jot-md-engine`. Canonical links use `https://lin037.github.io`.

Local builds only generate static files. When website changes land on `main`, the [publishing workflow](../.github/workflows/pages.yml) deploys `website/dist/` to GitHub Pages. You can also run the workflow manually on `main`. The site requires an HTTP server that serves JavaScript modules and WebAssembly. Visitors can use the editor without installing Jotiva.

## Editor and keyboard tour

The browser uses the desktop app’s pinned version of `@jot-md/editor`, a dedicated Worker and the bundled WASM. [samples.js](samples.js) provides six sample documents. Drafts and undo history stay in memory until you reload or change languages. Choose **Save .md** first to keep a copy.

The keyboard tour simulates desktop actions. It cannot inspect open windows, call AI services or register system shortcuts. Keep [shortcuts.js](shortcuts.js) in sync with the [desktop shortcuts](../docs/en/shortcuts.md).

The browser’s platform hints determine the initial shortcuts and installer list. The fallback is macOS. Selecting a different platform updates both. The tour handles matching keys only while the practice area is active and focused. Visitors can also click, tap or scroll.

## Downloads, media and benchmarks

Both pages read the desktop version from the root `package.json`. Deployment waits for that version to become the [latest GitHub release](https://github.com/lin037/jotiva/releases/latest) so the links point to published files. Check all six installer links on both pages against the release assets. The README cover opens the [landscape player](https://lin037.github.io/jotiva/en/watch/). The [portrait player](https://lin037.github.io/jotiva/en/watch/portrait/) uses the same language. Both are static pages with native video controls. Link to the player pages, as GitHub may serve `?raw=1` links as binary downloads.

The build copies the two landscape films from `website/assets/` and the two portrait films from `docs/assets/films/`. Each page loads only the selected film. All four films use fictional book swap materials. The background is a compressed copy of `晨曦雪山映湖光.png`.

The snapshots in `data/` cover the editor’s first-edit and static-tables benchmarks and the desktop app’s WebKit tab-switching test. The three headline medians share a start time in an editor that is already running. They exclude app launch. The long-document test uses a separate sample. When replacing a snapshot, verify the environment, test method and captions in both languages.
