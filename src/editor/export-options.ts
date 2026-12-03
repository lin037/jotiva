import { bindLabel, localized, type Label } from "../i18n";
import { button, element } from "../ui/dom";
import type { ExportFormat, ExportInput, ExportLayout, ExportSnapshot } from "../api/exports";
import "../styles/dialog.css";
import "./export-options.css";

const paperSizes = { A4: [210, 297], Letter: [215.9, 279.4], A5: [148, 210] } as const;
const PREVIEW_SOURCE_LIMIT = 32_768;
const PREVIEW_LINE_END_LIMIT = PREVIEW_SOURCE_LIMIT * 4;
const presets = {
  standard: { fontSize: 11, leading: 1.55, margin: 17, heading: 1 },
  compact: { fontSize: 10, leading: 1.35, margin: 12, heading: .95 },
  large: { fontSize: 14, leading: 1.65, margin: 19, heading: 1 },
} as const;

let last: {
  format: ExportFormat;
  paper: keyof typeof paperSizes;
  orientation: "portrait" | "landscape";
  preset: keyof typeof presets;
  columns: "1" | "2";
} = { format: "pdf", paper: "A4", orientation: "portrait", preset: "standard", columns: "1" };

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

function layoutFor(options: typeof last): ExportLayout {
  if (options.format === "long") {
    const [width, height] = paperSizes.A4;
    return { width, height, columns: 1, ...presets[options.preset] };
  }
  const [width, height] = paperSizes[options.paper];
  const landscape = options.orientation === "landscape";
  return {
    width: landscape ? height : width,
    height: landscape ? width : height,
    ...presets[options.preset],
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

export function exportOptions(snapshot: () => Promise<ExportSnapshot>): Promise<ExportInput | undefined> {
  const dialog = element("dialog", "sheet sheet-with-scroll-body jot-dialog jot-export-options");
  const heading = element("h2", undefined, localized("导出文档"));
  bindLabel(dialog, "aria-label", localized("导出文档"));
  const form = element("form");
  const body = element("div", "sheet-scroll-body jot-export-options-body");
  const fields = element("div", "jot-export-fields");
  const format = pick<ExportFormat>(localized("格式"), [["pdf", "PDF"], ["pages", localized("分页图片（PNG）")], ["long", localized("长图（PNG）")]], last.format);
  const paper = pick(localized("纸张大小"), [["A4", "A4"], ["Letter", "Letter"], ["A5", "A5"]], last.paper);
  const orientation = pick(localized("纸张方向"), [["portrait", localized("纵向")], ["landscape", localized("横向")]], last.orientation);
  const preset = pick(localized("排版预设"), [["standard", localized("标准")], ["compact", localized("紧凑")], ["large", localized("易读")]], last.preset);
  const columns = pick(localized("分栏"), [["1", localized("单栏")], ["2", localized("双栏")]], last.columns);
  fields.append(format.row, paper.row, orientation.row, preset.row, columns.row);
  const readOptions = () => ({
    format: format.value(), paper: paper.value(), orientation: orientation.value(), preset: preset.value(), columns: columns.value(),
  });

  const preview = element("figure", "jot-export-preview");
  const caption = element("figcaption", undefined, localized("首页预览"));
  const stage = element("div", "jot-export-preview-stage");
  const frame = element("div", "jot-export-preview-frame");
  const sheet = element("div", "jot-export-preview-sheet");
  const status = element("span", "jot-export-preview-status", localized("正在生成预览…"));
  status.setAttribute("role", "status");
  sheet.inert = true;
  frame.append(sheet);
  stage.append(frame, status);
  preview.append(caption, stage);
  body.append(preview, fields);

  const actions = element("div", "sheet-actions");
  const confirm = element("button", "primary", localized("导出…"));
  confirm.type = "submit";
  actions.append(button(localized("取消"), () => dialog.close()), confirm);
  form.append(heading, body, actions);
  dialog.append(form);
  document.body.append(dialog);

  const cancelPreview = new AbortController();
  let source: Promise<ExportSnapshot> | undefined;
  const readSnapshot = () => source ??= Promise.resolve().then(snapshot);
  let updateContentLayout: ((layout: ExportLayout) => void) | undefined;
  function resize() {
    const layout = layoutFor(readOptions());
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
    const continuous = format.value() === "long";
    paper.row.hidden = orientation.row.hidden = columns.row.hidden = continuous;
    bindLabel(caption, "text", localized(continuous ? "开头预览" : "首页预览"));
    updateContentLayout?.(layoutFor(readOptions()));
    resize();
  }
  fields.addEventListener("change", updateLayout);
  const sizes = new ResizeObserver(resize);
  sizes.observe(stage);

  async function renderPreview() {
    try {
      const [note, renderer] = await Promise.all([readSnapshot(), import("./export-document")]);
      cancelPreview.signal.throwIfAborted();
      const page = element("article", "jot-export-content");
      const source = previewSource(note.source);
      updateContentLayout = layout => renderer.applyExportLayout(page, layout);
      updateLayout();
      await renderer.prepareExportPage(page, { ...note, source }, cancelPreview.signal, () => {
        sheet.append(page);
        status.hidden = true;
      });
    } catch (error) {
      if (cancelPreview.signal.aborted) return;
      console.warn("Export preview failed", error);
      sheet.replaceChildren();
      status.hidden = false;
      bindLabel(status, "text", localized("无法生成预览。"));
    }
  }

  return new Promise((resolve, reject) => {
    let input: ExportInput | undefined;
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
        input = { ...note, layout: layoutFor(last), format: last.format };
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
      previewTimer = window.setTimeout(() => { void renderPreview(); }, 0);
    });
    dialog.addEventListener("close", () => {
      cancelAnimationFrame(firstFrame);
      clearTimeout(previewTimer);
      cancelPreview.abort();
      sizes.disconnect();
      dialog.remove();
      resolve(input);
    }, { once: true });
    dialog.showModal();
    updateLayout();
  });
}
