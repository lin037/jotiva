import { bindLabel, localized, type Label } from "../i18n";
import { button, element } from "../ui/dom";
import { chooseExportReference, discardDocumentExportPreview, previewDocumentExport, type ExportFormat, type ExportInput,
  type ExportLayout, type ExportSnapshot } from "../api/exports";
import { applyExportAppearance } from "./export-appearance";
import "../styles/dialog.css";
import "./export-options.css";

const paperSizes = { A4: [210, 297], A3: [297, 420], A5: [148, 210], B4: [250, 353], B5: [176, 250], Letter: [215.9, 279.4], Legal: [215.9, 355.6] } as const;
const PREVIEW_SOURCE_LIMIT = 32_768;
const PREVIEW_LINE_END_LIMIT = PREVIEW_SOURCE_LIMIT * 4;
const CSS_PIXELS_PER_MM = 96 / 25.4;
const DEFAULT_LONG_WIDTH = 960;
const presets = {
  standard: { fontSize: 11, leading: 1.55, margin: 17, heading: 1 },
  compact: { fontSize: 10, leading: 1.35, margin: 12, heading: .95 },
  large: { fontSize: 14, leading: 1.65, margin: 19, heading: 1 },
  paper: { fontSize: 11, leading: 1.5, margin: 25, heading: .85, paperStyle: true },
} as const;

let last: {
  format: ExportFormat;
  paper: keyof typeof paperSizes;
  orientation: "portrait" | "landscape";
  preset: keyof typeof presets;
  columns: "1" | "2" | "3" | "4";
  theme: "editor" | "light" | "dark";
  margin: "preset" | "narrow" | "wide";
  longWidth: "editor" | "720" | "960" | "1200" | "1440";
  longScale: "1" | "2";
  latexStyle: "standard" | "paper";
  referenceDoc?: string;
} = { format: "pdf", paper: "A4", orientation: "portrait", preset: "standard", columns: "1", theme: "editor",
  margin: "preset", longWidth: "editor", longScale: "1", latexStyle: "standard" };

function pick<T extends string>(label: Label, choices: readonly (readonly [T, Label])[], value: T) {
  const row = element("label", "sheet-field");
  const select = element("select");
  for (const [key, text] of choices) {
    const option = element("option", undefined, text);
    option.value = key;
    select.append(option);
  }
  select.value = value;
  row.append(element("span", undefined, label), select);
  return { row, value: () => select.value as T };
}

function layoutFor(options: typeof last, editorWidth: number): ExportLayout {
  if (options.format === "docx" || options.format === "latex") {
    return { width: paperSizes.A4[0], height: paperSizes.A4[1], columns: 1,
      ...presets[options.format === "latex" ? options.latexStyle : "standard"] };
  }
  if (options.format === "long") {
    const widthPx = options.longWidth === "editor" ? editorWidth : Number(options.longWidth);
    return { width: widthPx / CSS_PIXELS_PER_MM, height: paperSizes.A4[1], columns: 1,
      ...presets[options.preset], longScale: options.longScale === "2" ? 2 : 1 };
  }
  const [width, height] = paperSizes[options.paper];
  const landscape = options.orientation === "landscape";
  return {
    width: landscape ? height : width,
    height: landscape ? width : height,
    ...presets[options.preset],
    margin: options.margin === "preset" ? presets[options.preset].margin : options.margin === "narrow" ? 10 : 25,
    columns: Number(options.columns),
  };
}

// A first-page preview should not wait for a large document's full analysis.
function previewSource(source: string) {
  const limit = PREVIEW_SOURCE_LIMIT;
  if (source.length <= limit) return source;
  const lineEnd = source.indexOf("\n", limit);
  if (lineEnd >= 0 && lineEnd < PREVIEW_LINE_END_LIMIT) return source.slice(0, lineEnd);
  const lineStart = source.lastIndexOf("\n", limit);
  if (lineStart > limit / 2) return source.slice(0, lineStart);
  // Keep a UTF-16 pair intact when the document starts with one very long line.
  const end = /[\uD800-\uDBFF]/u.test(source.charAt(limit - 1)) ? limit - 1 : limit;
  return source.slice(0, end);
}

export function exportOptions(snapshot: () => Promise<ExportSnapshot>): Promise<{ input: ExportInput; previewToken?: string } | undefined> {
  const dialog = element("dialog", "sheet sheet-with-scroll-body jot-dialog jot-export-options");
  const heading = element("h2", undefined, localized("导出文档"));
  bindLabel(dialog, "aria-label", localized("导出文档"));
  const form = element("form");
  const body = element("div", "sheet-scroll-body jot-export-options-body");
  const fields = element("div", "jot-export-fields");
  const format = pick<ExportFormat>(localized("格式"), [["pdf", "PDF"], ["pages", localized("分页图片（PNG）")],
    ["long", localized("长图（PNG）")], ["docx", "Word (.docx)"], ["latex", localized("LaTeX 工程（ZIP）")]], last.format);
  const paper = pick(localized("纸张大小"), (Object.keys(paperSizes) as (keyof typeof paperSizes)[]).map(key => [key, key] as const), last.paper);
  const orientation = pick(localized("纸张方向"), [["portrait", localized("纵向")], ["landscape", localized("横向")]], last.orientation);
  const preset = pick(localized("排版预设"), [["standard", localized("标准")], ["compact", localized("紧凑")],
    ["large", localized("易读")], ["paper", localized("学术论文")]], last.preset);
  const latexStyle = pick(localized("LaTeX 排版"), [["standard", localized("标准")], ["paper", localized("学术论文")]], last.latexStyle);
  const columns = pick(localized("分栏"), [["1", localized("单栏")], ["2", localized("双栏")], ["3", localized("三栏")], ["4", localized("四栏")]], last.columns);
  const theme = pick(localized("导出主题"), [["editor", localized("跟随编辑器")], ["light", localized("浅色")], ["dark", localized("深色")]], last.theme);
  const margin = pick(localized("页边距"), [["preset", localized("跟随预设")], ["narrow", "10 mm"], ["wide", "25 mm"]], last.margin);
  const longWidth = pick(localized("长图宽度"), [["editor", localized("跟随编辑区宽度")], ["720", "720 px"], ["960", "960 px"], ["1200", "1200 px"], ["1440", "1440 px"]], last.longWidth);
  const longScale = pick(localized("输出倍率"), [["1", "1×"], ["2", "2×"]], last.longScale);
  const widthLabel = element("output", "jot-export-width");
  const reference = element("div", "sheet-field jot-export-reference");
  const referenceActions = element("div", "jot-export-reference-actions");
  let referenceDoc = last.referenceDoc;
  const chooseReference = button(localized("选择 Word 样式文档…"), async () => {
    chooseReference.disabled = true;
    confirm.disabled = true;
    referenceStatus.textContent = "";
    try {
      const path = await chooseExportReference();
      if (dialog.open && path) {
        referenceDoc = path;
        updateReference();
      }
    } catch (error) {
      referenceStatus.textContent = typeof error === "string" ? error : "";
    } finally {
      confirm.disabled = false;
      chooseReference.disabled = false;
    }
  });
  const resetReference = button(localized("清除"), () => {
    referenceDoc = undefined;
    updateReference();
  });
  const referenceStatus = element("output", "jot-export-reference-status");
  referenceActions.append(chooseReference, resetReference);
  reference.append(element("span", undefined, localized("Word 样式")), referenceActions, referenceStatus);
  function updateReference() {
    if (referenceDoc) {
      referenceStatus.textContent = referenceDoc.split(/[/\\]/u).pop() ?? referenceDoc;
      referenceStatus.title = referenceDoc;
    } else {
      bindLabel(referenceStatus, "text", localized("使用默认样式"));
      referenceStatus.removeAttribute("title");
    }
    resetReference.hidden = referenceDoc === undefined;
  }
  updateReference();
  const semanticHint = element("p", "jot-export-semantic-note", localized("使用本机 Pandoc 转换文档。Mermaid 以代码保留，网络图片以链接保留。"));
  const latexHint = element("p", "jot-export-semantic-note", localized("解压后用 XeLaTeX 编译 main.tex，或把 body.tex 和图片纳入自己的模板。"));
  bindLabel(widthLabel, "aria-label", localized("导出宽度"));
  fields.append(format.row, theme.row, paper.row, orientation.row, margin.row, preset.row, columns.row,
    longWidth.row, longScale.row, widthLabel, latexStyle.row, reference, semanticHint, latexHint);
  const editorWidth = Math.max(480, Math.min(1440, Math.round(
    document.querySelector<HTMLElement>(".jot-live-preview-content, .jot-markdown-editor__surface")?.clientWidth || DEFAULT_LONG_WIDTH)));
  const readOptions = () => ({
    format: format.value(), paper: paper.value(), orientation: orientation.value(), preset: preset.value(), columns: columns.value(),
    theme: theme.value(), margin: margin.value(), longWidth: longWidth.value(), longScale: longScale.value(),
    latexStyle: latexStyle.value(), ...(referenceDoc ? { referenceDoc } : {}),
  });
  const readLayout = () => layoutFor(readOptions(), editorWidth);
  const appearanceFor = (note: ExportSnapshot, selection = theme.value()) => selection === "editor" ? note.appearance :
    { scheme: selection === "dark" ? "dark" as const : "light" as const, fontFamily: note.appearance?.fontFamily ?? "", colors: {} };

  const preview = element("figure", "jot-export-preview");
  const caption = element("figcaption", undefined, localized("排版预览"));
  const stage = element("div", "jot-export-preview-stage");
  const frame = element("div", "jot-export-preview-frame");
  const sheet = element("div", "jot-export-preview-sheet");
  const status = element("span", "jot-export-preview-status", localized("正在生成预览…"));
  const pdfPreview = element("div", "jot-export-pdf-preview");
  pdfPreview.hidden = true;
  status.setAttribute("role", "status");
  sheet.inert = true;
  frame.append(sheet);
  stage.append(frame, status, pdfPreview);
  preview.append(caption, stage);
  body.append(preview, fields);

  const actions = element("div", "sheet-actions");
  const confirm = element("button", "primary", localized("导出…"));
  confirm.type = "submit";
  const actual = button(localized("预览实际分页"), () => { void showActualPreview(); });
  actions.append(actual, button(localized("取消"), () => dialog.close()), confirm);
  form.append(heading, body, actions);
  dialog.append(form);
  document.body.append(dialog);

  const cancelPreview = new AbortController();
  let diagramRefresh: AbortController | undefined;
  let actualPreview: { token: string; owner: AbortController; ready: boolean } | undefined;
  let source: Promise<ExportSnapshot> | undefined;
  const readSnapshot = () => source ??= Promise.resolve().then(snapshot);
  const makeInput = (note: ExportSnapshot, options: typeof last): ExportInput => {
    const appearance = appearanceFor(note, options.theme);
    return { ...note, ...(appearance ? { appearance } : {}), layout: layoutFor(options, editorWidth), format: options.format,
      ...(options.format === "docx" && options.referenceDoc ? { referenceDoc: options.referenceDoc } : {}) };
  };

  function clearActualPreview(keep?: string) {
    const preview = actualPreview;
    if (!preview) return;
    actualPreview = undefined;
    preview.owner.abort();
    pdfPreview.hidden = true;
    pdfPreview.replaceChildren();
    actual.disabled = false;
    if (keep !== preview.token) void discardDocumentExportPreview({ token: preview.token }).catch(console.warn);
    bindLabel(caption, "text", localized(format.value() === "long" ? "开头预览" : "排版预览"));
  }

  async function showActualPreview() {
    if (actualPreview || (format.value() !== "pdf" && format.value() !== "pages")) return;
    const token = Array.from(crypto.getRandomValues(new Uint8Array(16)), byte => byte.toString(16).padStart(2, "0")).join("");
    const preview = { token, owner: new AbortController(), ready: false };
    actualPreview = preview;
    const { signal } = preview.owner;
    actual.disabled = true;
    pdfPreview.hidden = false;
    pdfPreview.append(element("span", undefined, localized("正在生成实际分页…")));
    try {
      const note = await readSnapshot();
      signal.throwIfAborted();
      const input = makeInput(note, readOptions());
      const [data, renderer] = await Promise.all([previewDocumentExport({ input, token: preview.token }), import("./export-pdf-preview")]);
      signal.throwIfAborted();
      await renderer.mountPdfPreview(pdfPreview, data, signal, input.format === "pages" ? getComputedStyle(sheet).backgroundColor : undefined);
      signal.throwIfAborted();
      preview.ready = true;
      bindLabel(caption, "text", localized("实际分页"));
    } catch (error) {
      if (signal.aborted) return;
      console.warn("Actual export preview failed", error);
      clearActualPreview();
      pdfPreview.hidden = false;
      pdfPreview.append(element("span", undefined, localized("无法生成预览。")));
    }
  }
  let updateContentLayout: ((layout: ExportLayout) => void) | undefined;
  function resize() {
    const layout = readLayout();
    sheet.style.width = `${layout.width}mm`;
    sheet.style.height = `${layout.height}mm`;
    sheet.style.padding = `${layout.margin}mm`;
    const width = sheet.offsetWidth, height = sheet.offsetHeight;
    if (!width || !height) return;
    const scale = Math.min(1, stage.clientWidth / width, stage.clientHeight / height);
    frame.style.width = `${width * scale}px`;
    frame.style.height = `${height * scale}px`;
    sheet.style.transform = `scale(${scale})`;
  }
  function updateLayout() {
    const type = format.value();
    const continuous = type === "long";
    const semantic = type === "docx" || type === "latex";
    actual.hidden = type !== "pdf" && type !== "pages";
    paper.row.hidden = orientation.row.hidden = columns.row.hidden = margin.row.hidden = continuous || semantic;
    theme.row.hidden = preset.row.hidden = widthLabel.hidden = preview.hidden = semantic;
    semanticHint.hidden = !semantic;
    reference.hidden = type !== "docx";
    latexStyle.row.hidden = latexHint.hidden = type !== "latex";
    body.toggleAttribute("data-semantic", semantic);
    longWidth.row.hidden = longScale.row.hidden = !continuous;
    if (semantic) return;
    const layout = readLayout();
    widthLabel.value = continuous ? `${Math.round(layout.width * CSS_PIXELS_PER_MM * (layout.longScale ?? 1))} px` :
      `${Number((layout.width - 2 * layout.margin).toFixed(1))} mm`;
    bindLabel(caption, "text", localized(continuous ? "开头预览" : "排版预览"));
    resize();
    updateContentLayout?.(layout);
  }
  fields.addEventListener("change", () => {
    clearActualPreview();
    pdfPreview.hidden = true;
    pdfPreview.replaceChildren();
    updateLayout();
    if (!preview.hidden) startLayoutPreview();
  });
  const sizes = new ResizeObserver(resize);
  sizes.observe(stage);

  let layoutPreviewStarted = false;
  function startLayoutPreview() {
    if (layoutPreviewStarted || preview.hidden) return;
    layoutPreviewStarted = true;
    void renderPreview();
  }

  async function renderPreview() {
    try {
      const [note, renderer] = await Promise.all([readSnapshot(), import("./export-document")]);
      cancelPreview.signal.throwIfAborted();
      const page = element("article", "jot-export-content");
      const source = previewSource(note.source);
      let rendered: Awaited<ReturnType<typeof renderer.prepareExportPage>> | undefined;
      let diagramTheme = theme.value();
      updateContentLayout = layout => {
        const appearance = appearanceFor(note);
        applyExportAppearance(sheet, appearance);
        applyExportAppearance(page, appearance);
        renderer.applyExportLayout(page, layout);
        rendered?.layout();
        if (rendered && diagramTheme !== theme.value()) {
          diagramTheme = theme.value();
          diagramRefresh?.abort();
          diagramRefresh = new AbortController();
          void rendered.refreshDiagrams(AbortSignal.any([cancelPreview.signal, diagramRefresh.signal]));
        }
      };
      updateLayout();
      rendered = await renderer.prepareExportPage(page, { ...note, source }, cancelPreview.signal, () => {
        sheet.append(page);
        status.hidden = true;
      });
      updateContentLayout(readLayout());
    } catch (error) {
      if (cancelPreview.signal.aborted) return;
      console.warn("Export preview failed", error);
      sheet.replaceChildren();
      status.hidden = false;
      bindLabel(status, "text", localized("无法生成预览。"));
    }
  }

  return new Promise((resolve, reject) => {
    let request: { input: ExportInput; previewToken?: string } | undefined;
    form.addEventListener("submit", async event => {
      event.preventDefault();
      if (confirm.disabled) return;
      const options = readOptions();
      confirm.disabled = true;
      bindLabel(confirm, "text", localized("正在准备导出…"));
      try {
        const note = await readSnapshot();
        if (!dialog.open) return;
        last = options;
        request = { input: makeInput(note, last), ...(actualPreview?.ready ? { previewToken: actualPreview.token } : {}) };
        dialog.close();
      } catch (error) {
        if (!dialog.open) return;
        reject(error);
        dialog.close();
      }
    });
    let previewTimer = 0;
    // Let the dialog paint before reading the document and loading the renderer.
    const firstFrame = requestAnimationFrame(() => {
      previewTimer = window.setTimeout(startLayoutPreview, 0);
    });
    dialog.addEventListener("close", () => {
      cancelAnimationFrame(firstFrame);
      clearTimeout(previewTimer);
      cancelPreview.abort();
      clearActualPreview(request?.previewToken);
      sizes.disconnect();
      dialog.remove();
      resolve(request);
    }, { once: true });
    dialog.showModal();
    updateLayout();
  });
}
