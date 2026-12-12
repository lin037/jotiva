import { notes, type NoteId } from "../api";
import { discardDocumentExportPreview, startDocumentExport, type ExportSnapshot } from "../api/exports";
import { clearError } from "../ui/dom";
import { exportOptions } from "./export-options";
import { captureExportAppearance } from "./export-appearance";

let choosingDestination = false;

export async function savedExportSnapshot(id: NoteId): Promise<ExportSnapshot> {
  const [note, card] = await Promise.all([notes.read(id), notes.card(id)]);
  return { noteId: id, source: note.markdown, title: card.title };
}

export async function requestDocumentExport(snapshot: () => Promise<ExportSnapshot>) {
  if (choosingDestination || document.querySelector("dialog[open]")) return;
  choosingDestination = true;
  clearError();
  try {
    const appearance = captureExportAppearance();
    const request = await exportOptions(async () => ({ ...await snapshot(), appearance }));
    if (!request) return;
    try {
      await startDocumentExport(request);
    } finally {
      if (request.previewToken) await discardDocumentExportPreview({ token: request.previewToken }).catch(console.warn);
    }
  } finally {
    choosingDestination = false;
  }
}
