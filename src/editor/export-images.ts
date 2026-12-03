import { getDocument, GlobalWorkerOptions } from "pdfjs-dist/legacy/build/pdf.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { readDocumentExportPdf, writeDocumentExportImage, type ExportFormat } from "../api/exports";

const PDF_POINTS_PER_INCH = 72;
const MILLIMETERS_PER_INCH = 25.4;
const PNG_DPI = 144;
const scale = PNG_DPI / PDF_POINTS_PER_INCH;
// Cap canvas allocations so a long image can fit alongside the page being rasterized.
const pixelBudget = 16_000_000;
const heightLimit = 32_760;
GlobalWorkerOptions.workerSrc = worker;

export class ExportImageTooLarge extends Error {}

function canvasFor(width: number, height: number) {
  if (height > heightLimit || width * height > pixelBudget) throw new ExportImageTooLarge();
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return canvas;
}

async function save(canvas: HTMLCanvasElement, page: number, total: number, signal: AbortSignal) {
  const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error("Could not encode PNG");
  const bytes = await blob.arrayBuffer();
  signal.throwIfAborted();
  await writeDocumentExportImage(bytes, { headers: { "x-jot-export-page": String(page), "x-jot-export-total": String(total) } });
}

function contentRows(context: CanvasRenderingContext2D, width: number, height: number) {
  const pixels = context.getImageData(0, 0, width, height).data;
  const stride = width * 4;
  const hasContent = (row: number) => {
    for (let i = row * stride, end = i + stride; i < end; i += 4) {
      if (pixels[i] !== 255 || pixels[i + 1] !== 255 || pixels[i + 2] !== 255) return true;
    }
    return false;
  };
  let from = 0, to = height;
  while (from < to && !hasContent(from)) from++;
  while (from < to && !hasContent(to - 1)) to--;
  return { from, to };
}

export async function exportImages(format: Exclude<ExportFormat, "pdf">, margin: number, signal: AbortSignal) {
  const data = await readDocumentExportPdf();
  signal.throwIfAborted();
  const loading = getDocument({ data, useWasm: false, useSystemFonts: true, enableXfa: false });
  const cancel = () => { void loading.destroy().catch(() => {}); };
  signal.addEventListener("abort", cancel, { once: true });
  let long: HTMLCanvasElement | undefined;
  try {
    const pdf = await loading.promise;
    const total = pdf.numPages;
    const padding = Math.round(margin * PNG_DPI / MILLIMETERS_PER_INCH);
    if (format === "long") {
      const viewport = (await pdf.getPage(1)).getViewport({ scale });
      const width = Math.ceil(viewport.width);
      const height = Math.ceil(viewport.height) * total + 2 * padding;
      long = canvasFor(width, Math.min(heightLimit, Math.floor(pixelBudget / width), height));
    }
    const strip = long?.getContext("2d");
    if (long && !strip) throw new Error("Could not allocate the long image");
    if (strip && long) {
      strip.fillStyle = "white";
      strip.fillRect(0, 0, long.width, long.height);
    }
    let top = padding;
    for (let index = 1; index <= total; index++) {
      signal.throwIfAborted();
      const page = await pdf.getPage(index);
      const viewport = page.getViewport({ scale });
      const canvas = canvasFor(Math.ceil(viewport.width), Math.ceil(viewport.height));
      const context = strip ? canvas.getContext("2d", { willReadFrequently: true }) : null;
      if (strip && !context) throw new Error("Could not allocate the image page");
      const task = page.render({ canvas, viewport, intent: "print", background: "white" });
      const stop = () => task.cancel();
      signal.addEventListener("abort", stop, { once: true });
      try {
        await task.promise;
        signal.throwIfAborted();
        if (strip && long && context) {
          const { from, to } = contentRows(context, canvas.width, canvas.height);
          const height = to - from;
          if (top + height + padding > long.height || canvas.width > long.width) throw new ExportImageTooLarge();
          if (height) strip.drawImage(canvas, 0, from, canvas.width, height, 0, top, canvas.width, height);
          top += height;
        } else await save(canvas, index, total, signal);
      } finally {
        signal.removeEventListener("abort", stop);
        canvas.width = 0;
        canvas.height = 0;
        page.cleanup();
      }
    }
    if (long) {
      const image = canvasFor(long.width, top + padding);
      const context = image.getContext("2d");
      if (!context) throw new Error("Could not allocate the long image");
      context.drawImage(long, 0, 0);
      long.width = 0;
      await save(image, 1, 1, signal);
    }
  } finally {
    signal.removeEventListener("abort", cancel);
    if (long) { long.width = 0; long.height = 0; }
    await loading.destroy().catch(() => {});
  }
}
