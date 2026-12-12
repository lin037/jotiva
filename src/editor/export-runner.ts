import { events, onDesktopEvent } from "../api/events";
import { finishDocumentExport, readDocumentExport, renderDocumentExportPdf, type ExportFailure } from "../api/exports";
import { loadExportFont } from "../appearance/fonts";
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
    if (input.format === "docx" || input.format === "latex") {
      const { exportSemanticDocument } = await import("./export-semantic");
      await exportSemanticDocument(input, signal);
      return;
    }
    if (!input.preparedPdf) await loadExportFont(input.appearance?.fontFamily ?? "");
    const continuousPage = input.preparedPdf ? undefined : await mountExportDocument(input, signal);
    signal.throwIfAborted();
    if (input.format === "pdf" || input.preview) {
      if (!input.preparedPdf) await renderDocumentExportPdf();
    }
    else {
      const { exportImages, ExportImageTooLarge } = await import("./export-images");
      try {
        await exportImages(input.format, input.layout, continuousPage, signal, input.preparedPdf);
      } catch (error) {
        if (!(error instanceof ExportImageTooLarge)) throw error;
        failure = "imageTooLarge";
      }
    }
  } catch (error) {
    failure = error === "pandocMissing" || error === "pandocDataMissing" ? error : "render";
    if (!signal.aborted) console.warn("Document export failed", error);
  } finally {
    unlisten();
    await finishDocumentExport({ failure });
  }
}
