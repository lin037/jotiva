import { getDocument, GlobalWorkerOptions } from "pdfjs-dist/legacy/build/pdf.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { readDocumentExportPdf, renderDocumentExportPdf, writeDocumentExportImage, type ExportFormat, type ExportLayout } from "../api/exports";

const PDF_POINTS_PER_INCH = 72;
const CSS_PIXELS_PER_INCH = 96;
const MILLIMETERS_PER_INCH = 25.4;
const PAGE_PNG_DPI = 144;
const PIXEL_BUDGET = 16_000_000;
const HEIGHT_LIMIT = 32_760;
const MAX_CONTINUOUS_HEIGHT_MM = 4_000;
const MAX_CONTINUOUS_PRINTS = 3;
const CONTINUOUS_PRINT_HEADROOM = 1 / 12;
GlobalWorkerOptions.workerSrc = worker;

export class ExportImageTooLarge extends Error {}

function checkSize(width: number, height: number) {
  if (height > HEIGHT_LIMIT || width * height > PIXEL_BUDGET) throw new ExportImageTooLarge();
}

async function save(canvas: HTMLCanvasElement, page: number, total: number, signal: AbortSignal) {
  const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error("Could not encode PNG");
  const bytes = await blob.arrayBuffer();
  signal.throwIfAborted();
  await writeDocumentExportImage(bytes, { headers: { "x-jot-export-page": String(page), "x-jot-export-total": String(total) } });
}

export async function exportImages(format: Exclude<ExportFormat, "pdf">, layout: ExportLayout,
  continuousPage: { height: number; setHeight(height: number): void } | undefined, signal: AbortSignal, prepared = false) {
  const continuous = format === "long";
  const dpi = continuous ? CSS_PIXELS_PER_INCH * (layout.longScale ?? 1) : PAGE_PNG_DPI;
  const background = getComputedStyle(document.documentElement).getPropertyValue("--jot-color-bg").trim();
  let height = continuousPage?.height;
  for (let attempt = 1; attempt <= MAX_CONTINUOUS_PRINTS; attempt++) {
    signal.throwIfAborted();
    if (continuous) {
      if (height === undefined || height > MAX_CONTINUOUS_HEIGHT_MM) throw new ExportImageTooLarge();
      checkSize(Math.ceil(layout.width * dpi / MILLIMETERS_PER_INCH), Math.ceil(height * dpi / MILLIMETERS_PER_INCH));
      continuousPage?.setHeight(height);
    }
    if (!prepared) await renderDocumentExportPdf(height);
    signal.throwIfAborted();
    const data = await readDocumentExportPdf();
    signal.throwIfAborted();
    const loading = getDocument({ data, useWasm: false, useSystemFonts: true, enableXfa: false });
    const cancel = () => { void loading.destroy().catch(() => {}); };
    signal.addEventListener("abort", cancel, { once: true });
    try {
      const pdf = await loading.promise;
      const total = pdf.numPages;
      if (height !== undefined && total !== 1) {
        // A native print layout can wrap more than the measured screen layout.
        // Grow the same continuous canvas and discard this intermediate PDF.
        height *= 1 + CONTINUOUS_PRINT_HEADROOM;
        continue;
      }
      for (let index = 1; index <= total; index++) {
        signal.throwIfAborted();
        const page = await pdf.getPage(index);
        const viewport = page.getViewport({ scale: dpi / PDF_POINTS_PER_INCH });
        const width = Math.round(viewport.width), renderedHeight = Math.ceil(viewport.height);
        checkSize(width, renderedHeight);
        const canvas = document.createElement("canvas");
        canvas.width = width;
        canvas.height = renderedHeight;
        const task = page.render({ canvas, viewport, intent: "print", background });
        const stop = () => task.cancel();
        signal.addEventListener("abort", stop, { once: true });
        try {
          await task.promise;
          await save(canvas, index, total, signal);
        } finally {
          signal.removeEventListener("abort", stop);
          canvas.width = 0;
          canvas.height = 0;
          page.cleanup();
        }
      }
      return;
    } finally {
      signal.removeEventListener("abort", cancel);
      await loading.destroy().catch(() => {});
    }
  }
  throw new ExportImageTooLarge();
}
