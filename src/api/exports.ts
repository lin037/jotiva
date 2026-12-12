import { invoke } from "@tauri-apps/api/core";
import type { NoteId } from "./notes";

export type ExportFormat = "pdf" | "pages" | "long" | "docx" | "latex";
export type ExportStage = "layout" | "rendering" | "saving" | "cancelling" | "done" | "failed" | "cancelled";
export type ExportFailure = "render" | "save" | "imageTooLarge" | "interrupted" | "pandocMissing" | "pandocDataMissing";

export interface ExportAppearance {
  scheme: "light" | "dark";
  fontFamily: string;
  colors: Record<string, string>;
}

export interface ExportLayout {
  width: number;
  height: number;
  margin: number;
  leading: number;
  heading: number;
  fontSize: number;
  columns: number;
  longScale?: 1 | 2;
  paperStyle?: boolean;
}

export interface ExportSnapshot {
  noteId: NoteId;
  source: string;
  title: string;
  appearance?: ExportAppearance;
}

export interface ExportInput extends ExportSnapshot {
  layout: ExportLayout;
  format: ExportFormat;
  referenceDoc?: string;
}

export interface ExportTask {
  id: string;
  title: string;
  format: ExportFormat;
  stage: ExportStage;
  pages: [number, number] | null;
  failure: ExportFailure | null;
}

export const startDocumentExport = (args: { input: ExportInput; previewToken?: string }) =>
  invoke<string | null>("start_document_export", args);
export const previewDocumentExport = (args: { input: ExportInput; token: string }) =>
  invoke<ArrayBuffer>("preview_document_export", args);
export const discardDocumentExportPreview = (args: { token: string }) =>
  invoke<void>("discard_document_export_preview", args);
export const chooseExportReference = () => invoke<string | null>("choose_export_reference");
export const readExportAsset = (args: { destination: string }) => invoke<string | null>("read_export_asset", args);
export const writeSemanticExport = (args: { payload: { html: string; media: string[] } }) =>
  invoke<void>("write_semantic_export", args);
export const listDocumentExports = () => invoke<ExportTask[]>("list_document_exports");
export const cancelDocumentExport = (args: { id: string }) => invoke<void>("cancel_document_export", args);
export const retryDocumentExport = (args: { id: string; format?: ExportFormat | null }) => invoke<string | null>("retry_document_export", args);
export const openDocumentExport = (args: { id: string }) => invoke<void>("open_document_export", args);
export const revealDocumentExport = (args: { id: string }) => invoke<void>("reveal_document_export", args);
export const readDocumentExport = () => invoke<ExportInput & { preview?: boolean; preparedPdf?: boolean }>("read_document_export");
export const renderDocumentExportPdf = (continuousHeight?: number) =>
  invoke<void>("render_document_export_pdf", { continuousHeight });
export const readDocumentExportPdf = () => invoke<ArrayBuffer>("read_document_export_pdf");
export const writeDocumentExportImage = (bytes: ArrayBuffer, options: { headers: Record<string, string> }) =>
  invoke<void>("write_document_export_image", bytes, options);
export const finishDocumentExport = (args: { failure: ExportFailure | null }) =>
  invoke<void>("finish_document_export", args);
