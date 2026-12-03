import { invoke } from "@tauri-apps/api/core";
import type { NoteId } from "./notes";

export type ExportFormat = "pdf" | "pages" | "long";
export type ExportStage = "layout" | "rendering" | "saving" | "cancelling" | "done" | "failed" | "cancelled";
export type ExportFailure = "render" | "save" | "imageTooLarge" | "interrupted";

export interface ExportLayout {
  width: number;
  height: number;
  margin: number;
  leading: number;
  heading: number;
  fontSize: number;
  columns: number;
}

export interface ExportSnapshot {
  noteId: NoteId;
  source: string;
  title: string;
}

export interface ExportInput extends ExportSnapshot {
  layout: ExportLayout;
  format: ExportFormat;
}

export interface ExportTask {
  id: string;
  title: string;
  format: ExportFormat;
  stage: ExportStage;
  pages: [number, number] | null;
  failure: ExportFailure | null;
}

export const startDocumentExport = (args: { input: ExportInput }) =>
  invoke<string | null>("start_document_export", args);
export const listDocumentExports = () => invoke<ExportTask[]>("list_document_exports");
export const cancelDocumentExport = (args: { id: string }) => invoke<void>("cancel_document_export", args);
export const retryDocumentExport = (args: { id: string; format?: ExportFormat | null }) => invoke<string | null>("retry_document_export", args);
export const openDocumentExport = (args: { id: string }) => invoke<void>("open_document_export", args);
export const revealDocumentExport = (args: { id: string }) => invoke<void>("reveal_document_export", args);
export const readDocumentExport = () => invoke<ExportInput>("read_document_export");
export const renderDocumentExportPdf = () => invoke<void>("render_document_export_pdf");
export const readDocumentExportPdf = () => invoke<ArrayBuffer>("read_document_export_pdf");
export const writeDocumentExportImage = (bytes: ArrayBuffer, options: { headers: Record<string, string> }) =>
  invoke<void>("write_document_export_image", bytes, options);
export const finishDocumentExport = (args: { failure: ExportFailure | null }) =>
  invoke<void>("finish_document_export", args);
