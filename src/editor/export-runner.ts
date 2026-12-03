import { events, onDesktopEvent } from "../api/events";
import { finishDocumentExport, readDocumentExport, renderDocumentExportPdf, type ExportFailure } from "../api/exports";
import { mountExportDocument } from "./export-document";

export async function runExport(id: string) {
  const task = new AbortController();
  const { signal } = task;
  const unlisten = await onDesktopEvent(events.exportsChanged, ({ payload }) => {
    if (payload.find(entry => entry.id === id)?.stage === "cancelling") task.abort();
  });
  let failure: ExportFailure | null = null;
  try {
    const input = await readDocumentExport();
    await mountExportDocument(input, input.layout, signal);
    signal.throwIfAborted();
    await renderDocumentExportPdf();
    signal.throwIfAborted();
    if (input.format !== "pdf") {
      const { exportImages, ExportImageTooLarge } = await import("./export-images");
      try { await exportImages(input.format, input.layout.margin, signal); }
      catch (error) {
        if (!(error instanceof ExportImageTooLarge)) throw error;
        failure = "imageTooLarge";
      }
    }
  } catch (error) {
    failure = "render";
    if (!signal.aborted) console.warn("Document export failed", error);
  } finally {
    unlisten();
    await finishDocumentExport({ failure });
  }
}
