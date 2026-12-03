import { EditorDocumentSession, type EditorDocumentSessionOptions } from "@jot-md/editor/adapter";
import { createKaTeXRenderer } from "@jot-md/editor/math";
import { createMermaidPlugin } from "@jot-md/editor/mermaid";
import { adaptiveFlowcharts } from "@jot-md/editor/mermaid/elk";
import { RenderRuntime, type RenderRuntimeOptions } from "@jot-md/editor/render";
import "@jot-md/editor/math.css";
import { t } from "../i18n";
import type { ExportSnapshot, ExportLayout } from "../api/exports";
import { noteImages } from "./images";
import { documentSyntax } from "./document-syntax";
import "./export-document.css";

type Projection = NonNullable<Awaited<ReturnType<EditorDocumentSession["projectRoot"]>>["renderPatch"]>;
type PrintNode = Projection["operations"][number]["inserted"][number];
type Attribute = PrintNode["attributes"][number]["value"];
const renderMath = createKaTeXRenderer();
const mermaid = createMermaidPlugin({ ...adaptiveFlowcharts, theme: "neutral" })
  .codeBlocks?.[0];
const PROJECTION_BATCH_SIZE = 512;
const PROJECTION_DEPTH = 96;
const ASSET_WAIT_MS = 8_000;
const ANALYSIS_IDLE_TIMEOUT_MS = 120_000;
const COLUMN_GAP_MM = 8;
// Reserve space for surrounding Markdown when an image or diagram fills the page.
const MEDIA_HEIGHT_RATIO = .88;

function attribute(node: PrintNode, name: string): Attribute | undefined {
  return node.attributes.find(attribute => attribute.name === name)?.value;
}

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

function sourceContent(node: PrintNode, source: string) {
  const range = attribute(node, "contentRange");
  const { from, to } = range?.type === "range" ? range.value : node.sourceRange;
  const content = source.slice(Number(from), Number(to)).replace(/\n$/u, "");
  const depth = attribute(node, "quoteDepth");
  if (depth?.type !== "number" || depth.value < 1) return content;
  // The first line already starts after the enclosing quote markers.
  const prefix = new RegExp(`^(?: {0,3}>[ \\t]?){${depth.value}}`, "u");
  return content.split("\n").map((line, index) => index ? line.replace(prefix, "") : line).join("\n");
}

function mountPrintNode(node: PrintNode, runtime: RenderRuntime, pending: Promise<void>[], signal: AbortSignal): Node {
  const { root, session } = runtime.options;
  const mount = (child: PrintNode) => mountPrintNode(child, runtime, pending, signal);
  const children = node.content.type === "structured" ? node.content.children : [];
  if (node.kind === "table") {
    // Use a paginatable table with every row. The editor's grid mounts only visible rows.
    const table = document.createElement("table");
    const body = table.createTBody();
    for (const row of children) {
      if (row.content.type !== "structured") throw new Error("Incomplete print table");
      const header = attribute(row, "header")?.value === true;
      const tr = (header ? table.createTHead() : body).insertRow();
      for (const cell of row.content.children) {
        if (cell.content.type !== "structured") throw new Error("Incomplete print cell");
        const td = document.createElement(header ? "th" : "td");
        const align = attribute(cell, "alignment")?.value;
        if (align === "left" || align === "right" || align === "center") td.style.textAlign = align;
        td.append(...cell.content.children.map(mount));
        tr.append(td);
      }
    }
    return table;
  }
  if (node.kind === "math-block" || node.kind === "fenced-code") {
    const source = sourceContent(node, session.adapter.text.text);
    if (node.kind === "math-block") return renderMath(source, true, document);
    const host = document.createElement("div");
    const pre = document.createElement("pre");
    pre.textContent = source;
    host.append(pre);
    const language = attribute(node, "language");
    if (language?.type === "string" && language.value.toLowerCase() === "mermaid" &&
        mermaid && source.length <= (mermaid.maxSourceLength ?? Infinity)) {
      pending.push(Promise.resolve().then(() => mermaid.render({
        source, language: "mermaid", document, element: host, nodeId: node.id, cacheScope: root, signal,
      })).then(diagram => {
        if (!signal.aborted) host.replaceChildren(diagram);
      }).catch(() => { /* Print the readable fence source if the diagram cannot render. */ }));
    }
    return host;
  }
  if (node.content.type === "deferred") throw new Error(`Incomplete print projection: ${node.kind}`);
  if (node.content.type !== "structured" || !children.length) return runtime.mount(node);
  const element = runtime.mount({ ...node, content: { type: "structured", children: [] } });
  element.append(...children.filter(child => child.kind !== "blank-line").map(mount));
  return element;
}

async function projectPages(root: HTMLElement, source: string, syntaxProfile: EditorDocumentSessionOptions["syntaxProfile"],
  resolveImageSrc: RenderRuntimeOptions["resolveImageSrc"], signal: AbortSignal, activity: () => void) {
  const worker = new Worker(new URL("./export.worker.ts", import.meta.url), { type: "module" });
  const session = new EditorDocumentSession({
    endpoint: worker, documentId: "export" as EditorDocumentSessionOptions["documentId"],
    generation: 1, source, mode: "preview", syntaxProfile,
  });
  const stop = () => session.dispose();
  const unsubscribe = session.subscribe(activity);
  signal.addEventListener("abort", stop, { once: true });
  const diagrams: Promise<void>[] = [];
  try {
    const runtime = new RenderRuntime({ root, session, renderMath, resolveImageSrc });
    await session.open({ visibleRanges: [] });
    await whenAnalyzed(session, signal);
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
        if (node.kind !== "blank-line") root.append(mountPrintNode(node, runtime, diagrams, signal));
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
  return diagrams;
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
}

export async function prepareExportPage(page: HTMLElement, { source, noteId }: ExportSnapshot,
  owner: AbortSignal, mount: () => void) {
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
    const diagrams = await projectPages(page, source, documentSyntax, noteImages(noteId).resolveImageSrc, signal, activity);
    clearTimeout(watchdog);
    mount();
    await waitForAssets(page, diagrams, signal);
    signal.throwIfAborted();
  } finally {
    clearTimeout(watchdog);
    owner.removeEventListener("abort", cancel);
    lifetime.abort();
  }
}

export async function mountExportDocument(snapshot: ExportSnapshot, layout: ExportLayout, owner: AbortSignal) {
  owner.throwIfAborted();
  const { title } = snapshot;
  const { width, height, margin } = layout;
  const page = document.createElement("article");
  page.className = "jot-export-content jot-export-document";
  applyExportLayout(page, layout);
  const sheet = document.createElement("style");
  sheet.textContent = `@media print { @page { size: ${width}mm ${height}mm; margin: ${margin}mm; } }`;
  if (title) document.title = title;
  await prepareExportPage(page, snapshot, owner, () => {
    document.head.append(sheet);
    document.body.append(page);
  });
}
