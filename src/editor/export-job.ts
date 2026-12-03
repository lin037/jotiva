import { notes, type NoteId } from "../api";
import { startDocumentExport, type ExportSnapshot } from "../api/exports";
import { clearError } from "../ui/dom";
import { exportOptions } from "./export-options";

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
    const input = await exportOptions(snapshot);
    if (input) await startDocumentExport({ input });
  } finally {
    choosingDestination = false;
  }
}
