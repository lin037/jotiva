import { EditorDocumentSession, type EditorDocumentSessionOptions } from "@jot-md/editor/adapter";
import { createKaTeXRenderer } from "@jot-md/editor/math";
import { createMermaidPlugin } from "@jot-md/editor/mermaid";
import { adaptiveFlowcharts } from "@jot-md/editor/mermaid/elk";
import * as editorRender from "@jot-md/editor/render";
import { RenderRuntime, type RenderRuntimeOptions } from "@jot-md/editor/render";
import "@jot-md/editor/math.css";
import { t } from "../i18n";
import type { ExportInput, ExportSnapshot, ExportLayout } from "../api/exports";
import { noteImages } from "./images";
import { documentSyntax } from "./document-syntax";
import { applyExportAppearance } from "./export-appearance";
import { diagramTheme } from "./diagram-theme";
import "./export-document.css";

type Projection = NonNullable<Awaited<ReturnType<EditorDocumentSession["projectRoot"]>>["renderPatch"]>;
type PrintNode = Projection["operations"][number]["inserted"][number];
type Attribute = PrintNode["attributes"][number]["value"];
const renderMath = createKaTeXRenderer();
type PrintPresentation = {
  renderMath?: typeof renderMath;
  mode?: "visual" | "semantic";
  resolveImageSrc?: RenderRuntimeOptions["resolveImageSrc"];
};
const mermaidPlugin = createMermaidPlugin({ ...adaptiveFlowcharts, theme: "base", themeVariables: diagramTheme });
const mermaid = mermaidPlugin.codeBlocks?.[0];
// The current published package predates static rendering. Keep its export path
// usable until the desktop dependency moves to the release with this capability.
const StaticDocumentRenderer = Reflect.get(editorRender, "StaticDocumentRenderer") as (new (options: {
  root: HTMLElement; source: string; plugins: readonly typeof mermaidPlugin[];
  renderMath: typeof renderMath; resolveImageSrc?: RenderRuntimeOptions["resolveImageSrc"];
}) => { mount(node: PrintNode): HTMLElement; layout(): void; prepare(signal: AbortSignal): Promise<void>;
  refreshDiagrams(signal: AbortSignal): Promise<void> }) | undefined;
const PROJECTION_BATCH_SIZE = 512;
const PROJECTION_DEPTH = 96;
const ASSET_WAIT_MS = 8_000;
const ANALYSIS_IDLE_TIMEOUT_MS = 120_000;
const COLUMN_GAP_MM = 8;
const LEGACY_MIN_COLUMN_WIDTH = 34;
const SHORT_COLUMN_DISPLAY_LIMIT = 14;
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

function sourceContent(node: PrintNode, source: string, quoteDepth: number) {
  const range = attribute(node, "contentRange");
  const { from, to } = range?.type === "range" ? range.value : node.sourceRange;
  const content = source.slice(Number(from), Number(to)).replace(/\n$/u, "");
  if (quoteDepth < 1) return content;
  // The first line already starts after the enclosing quote markers.
  const prefix = new RegExp(`^(?: {0,3}>[ \\t]?){${quoteDepth}}`, "u");
  return content.split("\n").map((line, index) => index ? line.replace(prefix, "") : line).join("\n");
}

function mountPrintNode(node: PrintNode, runtime: RenderRuntime, pending: ((signal: AbortSignal) => Promise<void>)[] | undefined,
  layouts: (() => void)[], quoteDepth = 0): Node {
  const { root, session } = runtime.options;
  const mount = (child: PrintNode) => mountPrintNode(child, runtime, pending, layouts,
    quoteDepth + Number(node.kind === "block-quote"));
  const children = node.content.type === "structured" ? node.content.children : [];
  if (node.kind === "table") {
    // Use a paginatable table with every row. The editor's grid mounts only visible rows.
    const table = document.createElement("table");
    const group = document.createElement("colgroup");
    table.append(group);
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
    const alignments = attribute(node, "alignments");
    const count = alignments?.type === "strings" ? alignments.value.length : table.rows[0]?.cells.length ?? 0;
    const controller = runtime.tableLayout(node, count);
    const columns = Array.from({ length: count }, () => group.appendChild(document.createElement("col")));
    const hints = (name: string) => {
      const value = attribute(node, name);
      return value?.type === "numbers" ? value.value : [];
    };
    const evidence = { maxDisplayColumns: hints("layoutMaxDisplayColumns"),
      maxUnbreakableColumns: hints("layoutMaxUnbreakableColumns"), demandWeights: hints("layoutDemandWeights") };
    table.style.tableLayout = "fixed";
    layouts.push(() => {
      const available = table.clientWidth;
      if (!available || count === 0) return;
      const style = getComputedStyle(table);
      const measure = table.ownerDocument.createElement("canvas").getContext("2d");
      if (!measure) return;
      measure.font = `${style.fontSize} ${style.fontFamily}`;
      const columnUnit = measure.measureText("0").width;
      const cell = table.rows[0]?.cells[0];
      const spacing = cell ? getComputedStyle(cell) : undefined;
      const padding = spacing ? parseFloat(spacing.paddingLeft) + parseFloat(spacing.paddingRight) : 0;
      const preferred = columns.map((_, index) => (evidence.maxDisplayColumns[index] ?? 1) * columnUnit + padding);
      const compact = preferred.map((width, index) => (evidence.maxDisplayColumns[index] ?? Infinity) <= SHORT_COLUMN_DISPLAY_LIMIT
        ? Math.max(width, LEGACY_MIN_COLUMN_WIDTH) : undefined);
      const room = compact.reduce<number>((total, width) => total + (width ?? LEGACY_MIN_COLUMN_WIDTH), 0) <= available;
      for (const [index, width] of compact.entries()) {
        if (room && width !== undefined) controller.setUserWidth(index, width);
        else controller.clearUserWidth(index);
      }
      controller.reconcile(preferred, available, evidence);
      const { widths, totalWidth } = controller.snapshot();
      table.toggleAttribute("data-jot-table-tight", totalWidth > available + 1);
      columns.forEach((column, index) => { column.style.width = `${100 * widths[index]! / totalWidth}%`; });
    });
    return table;
  }
  if (node.kind === "math-block" || node.kind === "fenced-code") {
    const source = sourceContent(node, session.adapter.text.text, quoteDepth);
    if (node.kind === "math-block") return runtime.options.renderMath!(source, true, document);
    const host = document.createElement("div");
    const pre = document.createElement("pre");
    const code = document.createElement("code");
    const language = attribute(node, "language");
    if (language?.type === "string") code.dataset.language = language.value;
    code.textContent = source;
    pre.append(code);
    host.append(pre);
    if (language?.type === "string" && language.value.toLowerCase() === "mermaid" &&
        mermaid && pending && source.length <= (mermaid.maxSourceLength ?? Infinity)) {
      pending.push(signal => Promise.resolve().then(() => mermaid.render({
        source, language: "mermaid", document, element: host, nodeId: node.id, cacheScope: root, signal,
      })).then(diagram => {
        if (!signal.aborted) host.replaceChildren(diagram);
      }).catch(() => {
        if (!signal.aborted) host.replaceChildren(pre);
      }));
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
  const diagrams: ((signal: AbortSignal) => Promise<void>)[] | undefined = presentation.mode === "semantic" ? undefined : [];
  const layouts: (() => void)[] = [];
  let renderer: InstanceType<NonNullable<typeof StaticDocumentRenderer>> | undefined;
  try {
    await session.open({ visibleRanges: [] });
    await whenAnalyzed(session, signal);
    const math = presentation.renderMath ?? renderMath;
    if (StaticDocumentRenderer) renderer = new StaticDocumentRenderer({ root,
      source: session.adapter.text.text, renderMath: math, resolveImageSrc, plugins: diagrams ? [mermaidPlugin] : [] });
    const runtime = renderer ? undefined : new RenderRuntime({ root, session, renderMath: math, resolveImageSrc,
      table: { mode: "adaptive", autoWidth: "live", minColumnWidth: LEGACY_MIN_COLUMN_WIDTH } });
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
        if (node.kind !== "blank-line") root.append(renderer ? renderer.mount(node) : mountPrintNode(node, runtime!, diagrams, layouts));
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
  const refreshDiagrams = (owner: AbortSignal) => renderer ? renderer.refreshDiagrams(owner) :
    Promise.all(diagrams?.map(prepare => prepare(owner)) ?? []).then(() => {});
  return { assets: () => renderer ? [renderer.prepare(signal)] : [refreshDiagrams(signal)], refreshDiagrams,
    layout: () => renderer ? renderer.layout() : layouts.forEach(layout => layout()) };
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

export async function prepareExportPage(page: HTMLElement, { source, noteId }: ExportSnapshot,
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
    const rendered = await projectPages(page, source, documentSyntax,
      presentation.resolveImageSrc ?? noteImages(noteId).resolveImageSrc, signal, activity, presentation);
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
