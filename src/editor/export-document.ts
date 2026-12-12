import { EditorDocumentSession, type EditorDocumentSessionOptions } from "@jot-md/editor/adapter";
import { createKaTeXRenderer } from "@jot-md/editor/math";
import { createMermaidPlugin } from "@jot-md/editor/mermaid";
import { adaptiveFlowcharts } from "@jot-md/editor/mermaid/elk";
import { StaticDocumentRenderer, type RenderRuntimeOptions } from "@jot-md/editor/render";
import "@jot-md/editor/math.css";
import { t } from "../i18n";
import type { ExportInput, ExportSnapshot, ExportLayout } from "../api/exports";
import { noteImages } from "./images";
import { documentTableOptions } from "./table-widths";
import { documentSyntax } from "./document-syntax";
import { applyExportAppearance } from "./export-appearance";
import { diagramTheme } from "./diagram-theme";
import "./export-document.css";

const renderMath = createKaTeXRenderer();
type PrintPresentation = {
  renderMath?: typeof renderMath;
  mode?: "visual" | "semantic";
  resolveImageSrc?: RenderRuntimeOptions["resolveImageSrc"];
};
const mermaidPlugin = createMermaidPlugin({ ...adaptiveFlowcharts, theme: "base", themeVariables: diagramTheme });
const PROJECTION_BATCH_SIZE = 512;
const PROJECTION_DEPTH = 96;
const ASSET_WAIT_MS = 8_000;
const ANALYSIS_IDLE_TIMEOUT_MS = 120_000;
const COLUMN_GAP_MM = 8;
// Reserve space for surrounding Markdown when an image or diagram fills the page.
const MEDIA_HEIGHT_RATIO = .88;

function whenAnalyzed(session: EditorDocumentSession, signal: AbortSignal) {
  return new Promise<void>((resolve, reject) => {
    const abort = () => finish(() => reject(signal.reason));
    const finish = (settle: () => void) => {
      unsubscribe();
      signal.removeEventListener("abort", abort);
      settle();
    };
    const update = () => {
      const state = session.adapter.analysis?.state;
      if (state === "complete") finish(resolve);
      else if (state === "failed" || state === "cancelled") finish(() => reject(new Error("Print analysis failed")));
    };
    const unsubscribe = session.subscribe(update);
    signal.addEventListener("abort", abort, { once: true });
    if (signal.aborted) abort();
    else update();
  });
}

async function projectPages(root: HTMLElement, { source, noteId }: ExportSnapshot, syntaxProfile: EditorDocumentSessionOptions["syntaxProfile"],
  resolveImageSrc: RenderRuntimeOptions["resolveImageSrc"], signal: AbortSignal, activity: () => void,
  presentation: PrintPresentation) {
  const worker = new Worker(new URL("./export.worker.ts", import.meta.url), { type: "module" });
  const session = new EditorDocumentSession({
    endpoint: worker, documentId: "export" as EditorDocumentSessionOptions["documentId"],
    generation: 1, source, mode: "preview", syntaxProfile,
  });
  const stop = () => session.dispose();
  const unsubscribe = session.subscribe(activity);
  signal.addEventListener("abort", stop, { once: true });
  let renderer: StaticDocumentRenderer;
  try {
    const [, table] = await Promise.all([
      session.open({ visibleRanges: [] }).then(() => whenAnalyzed(session, signal)),
      documentTableOptions(noteId, source, () => session.adapter),
    ]);
    signal.throwIfAborted();
    renderer = new StaticDocumentRenderer({
      root, table, source: session.adapter.text.text, resolveImageSrc,
      renderMath: presentation.renderMath ?? renderMath,
      plugins: presentation.mode === "semantic" ? [] : [mermaidPlugin],
    });
    let from = 0;
    let total = 1;
    while (from < total) {
      const effect = await session.projectRoot(from, from + PROJECTION_BATCH_SIZE, PROJECTION_DEPTH);
      const span = effect.renderPatch?.operations.find(operation =>
        operation.parentId === "0" && operation.axis === "syntax-children");
      if (!span || (span.inserted.length === 0 && from < span.totalChildren)) {
        throw new Error("Incomplete print projection");
      }
      for (const node of span.inserted) {
        if (node.kind !== "blank-line") root.append(renderer.mount(node));
      }
      total = span.totalChildren;
      from += span.inserted.length;
    }
  } finally {
    signal.removeEventListener("abort", stop);
    unsubscribe();
    session.dispose();
    worker.terminate();
  }
  return {
    assets: () => [renderer.prepare(signal)],
    refreshDiagrams: (owner: AbortSignal) => renderer.refreshDiagrams(owner),
    layout: () => renderer.layout(),
  };
}

function waitForAssets(page: HTMLElement, diagrams: Promise<void>[], signal: AbortSignal) {
  const images = Array.from(page.querySelectorAll("img"));
  return new Promise<void>((resolve, reject) => {
    const abort = () => finish(() => reject(signal.reason));
    const finish = (settle: () => void) => {
      window.clearTimeout(timer);
      signal.removeEventListener("abort", abort);
      settle();
    };
    const timer = window.setTimeout(() => finish(resolve), ASSET_WAIT_MS);
    signal.addEventListener("abort", abort, { once: true });
    if (signal.aborted) { abort(); return; }
    void Promise.allSettled([...diagrams, document.fonts.ready, ...images.map(image => image.decode())])
      .then(() => finish(resolve));
  }).then(() => {
    for (const image of images) {
      if (image.complete && image.naturalWidth) continue;
      const alternative = document.createElement("span");
      alternative.textContent = image.alt || t("图片无法加载");
      image.replaceWith(alternative);
    }
  });
}

export function applyExportLayout(page: HTMLElement, layout: ExportLayout) {
  const { width, height, fontSize, margin, leading, heading, columns } = layout;
  page.style.setProperty("--jot-export-width", `${width - 2 * margin}mm`);
  page.style.setProperty("--jot-export-column-gap", `${COLUMN_GAP_MM}mm`);
  page.style.setProperty("--jot-export-column-width", `${(width - 2 * margin - (columns - 1) * COLUMN_GAP_MM) / columns}mm`);
  page.style.setProperty("--jot-export-media-height", `${(height - 2 * margin) * MEDIA_HEIGHT_RATIO}mm`);
  page.style.setProperty("--jot-export-size", `${fontSize}pt`);
  page.style.setProperty("--jot-export-leading", String(leading));
  page.style.setProperty("--jot-export-heading", String(heading));
  page.style.setProperty("--jot-export-columns", String(columns));
  page.dataset.columns = String(columns);
  page.toggleAttribute("data-jot-export-paper", layout.paperStyle === true);
}

export async function prepareExportPage(page: HTMLElement, snapshot: ExportSnapshot,
  owner: AbortSignal, mount: () => void, presentation: PrintPresentation = {}) {
  owner.throwIfAborted();
  const lifetime = new AbortController();
  const { signal } = lifetime;
  const cancel = () => lifetime.abort(owner.reason);
  owner.addEventListener("abort", cancel, { once: true });
  let watchdog = 0;
  const activity = () => {
    clearTimeout(watchdog);
    watchdog = window.setTimeout(() => lifetime.abort(new Error("Print analysis stopped responding")), ANALYSIS_IDLE_TIMEOUT_MS);
  };
  activity();
  try {
    const rendered = await projectPages(page, snapshot, documentSyntax,
      presentation.resolveImageSrc ?? noteImages(snapshot.noteId).resolveImageSrc, signal, activity, presentation);
    clearTimeout(watchdog);
    mount();
    if (presentation.mode !== "semantic") {
      await waitForAssets(page, rendered.assets(), signal);
      signal.throwIfAborted();
      rendered.layout();
    }
    return rendered;
  } finally {
    clearTimeout(watchdog);
    owner.removeEventListener("abort", cancel);
    lifetime.abort();
  }
}

export async function mountExportDocument(snapshot: ExportInput, owner: AbortSignal) {
  owner.throwIfAborted();
  const { title, format, layout } = snapshot;
  const { width, height, margin } = layout;
  const page = document.createElement("article");
  page.className = "jot-export-content jot-export-document";
  const continuous = format === "long";
  applyExportAppearance(document.documentElement, snapshot.appearance);
  applyExportAppearance(page, snapshot.appearance);
  applyExportLayout(page, layout);
  const sheet = document.createElement("style");
  const pageRule = (pageHeight: number) => `@media print { @page { size: ${width}mm ${pageHeight}mm; margin: ${margin}mm; background: var(--jot-color-bg); } }`;
  sheet.textContent = pageRule(height);
  if (title) document.title = title;
  await prepareExportPage(page, snapshot, owner, () => {
    document.head.append(sheet);
    document.body.append(page);
  });
  if (continuous) {
    return {
      height: Math.max(25.4, Math.ceil(page.scrollHeight + 2) * 25.4 / 96 + margin * 2),
      setHeight: (height: number) => { sheet.textContent = pageRule(height); },
    };
  }
}
