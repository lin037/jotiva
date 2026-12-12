import type { Channel } from "@tauri-apps/api/core";
import { invoke } from "@tauri-apps/api/core";
import type { WorkspaceLayout } from "./settings";

export type NoteId = number;

export const openLibraryFile = (path: string) => invoke<NoteId>("open_library_file", { path });

export type FileSearchScope = "all" | "notes" | "workspace";
interface SearchFile {
  path: string;
  unfiled: boolean;
}

export interface Card {
  id: NoteId;
  version: number;
  title: string;
  excerpt: string;
  source: string;
  attached: boolean;
  folder: number | null;
  archivePath?: string;
  file?: string;
}

export interface Note {
  id: NoteId;
  fileUnavailable?: boolean;
  filingTicket?: number;
  source: string;
  markdown: string;
  version: number;
  location?: { folder: number | null; path: string };
  file?: string;
}

export type ActiveNote = { note:Card; current:boolean; pinned:boolean };
export const activeNotes = (args: { query?: string } = {}) => invoke<ActiveNote[]>("active_notes", args);

export interface NotePage {
  items: Card[];
  more: boolean;
}

export interface RecoveryNote {
  id: NoteId;
  title: string;
  path: string;
  hasSnapshot: boolean;
  matchingInboxId?: NoteId;
}

export const recoveryNotes = {
  list: () => invoke<RecoveryNote[]>("list_recovery_notes"),
  locate: (id: NoteId) => invoke<boolean>("locate_recovery_note", { id }),
  restore: (id: NoteId) => invoke<NoteId>("restore_recovery_note", { id }),
  forget: (id: NoteId) => invoke<void>("forget_recovery_note", { id }),
};

export interface SearchPage<Item = Card> {
  current: Item[];
  attached: Item[];
  documents: Item[];
  more: boolean;
}

export interface EditorCursor {
  anchor: number;
  head: number;
  top: number;
  mode: import("@jot-md/editor").MarkdownEditor["mode"];
}

export type QuickView = { epoch: number } & (
  | { kind: "hidden" }
  | { kind: "dock" }
  | { kind: "summary"; note: Card; pinned: boolean }
  | { kind: "edit"; id: NoteId; cover?: { name: string; hidden: boolean }; pinned: boolean; standalone: boolean; source: string | null; cursor: EditorCursor | null }
  | { kind: "search"; host: number | null }
);

export type Scope =
  | { kind: "folder"; id: number | null }
  | { kind: "source"; key: string }
  | { kind: "host"; id: number };

export interface Folder {
  id: number;
  name: string;
  description: string;
  path: string;
  classify: boolean;
}

export interface SourceGroup {
  app: string;
  windows: { key: string; title: string; attached: boolean }[];
}

export interface SourceChoice {
  choice: number;
  app: string;
  title: string;
}

export const folders = {
  list: () => invoke<Folder[]>("list_folders"),
  inbox: () => invoke<string>("inbox_directory"),
  choose: () => invoke<string | null>("choose_folder"),
  save: (input: Omit<Folder, "id"> & { id: number | null }) => invoke<Folder>("save_folder", { input }),
  move: (id: NoteId, folder: number | null) => invoke<{ path: string | null; warning: string | null }>("move_note", { id, folder }),
};

export const sources = {
  list: () => invoke<SourceGroup[]>("list_sources"),
  choices: () => invoke<SourceChoice[] | null>("source_choices"),
  add: (choice: number) => invoke<string>("register_source", { choice }),
  clearChoices: () => invoke<void>("clear_source_choices"),
};

export const notes = {
  search: (query: string, host: number | null, page: number) => invoke<SearchPage>("search_notes", { query, host, page }),
  searchFiles: (query: string, scope: FileSearchScope, limit: number, after?: string) =>
    invoke<{ items: SearchFile[]; more: boolean }>("search_document_files", { query, scope, limit, after }),
  list: (query: string, offset: number, scope: Scope | null = null) => invoke<NotePage>("list_notes", { query, offset, scope }),
  read: (id: NoteId) => invoke<Note>("read_note", { id }),
  card: (id: NoteId) => invoke<Card>("read_card", { id }),
  rename: (id: NoteId, name: string) => noteAction({ id, action: { kind: "rename", name } }),
  create: () => invoke<NoteId>("new_note"),
  save: (id: NoteId, version: number, markdown: string) => invoke<number>("save_note", { id, version, markdown }),
  pickAttachment: (id: NoteId) => invoke<void>("show_attachment_picker", { id }),
  attach: (id: NoteId, choice: number) => attachNote({ id, choice }),
  release: (id: NoteId) => invoke<void>("release_note", { id }),
};

export type Reply = { kind: "setup" } | { kind: "message"; message: string } | { kind: "suggestion"; folder: string; ticket: number; reason: string | null };

export interface ArchiveEntry {
  path: string;
  id: NoteId | null;
  managed: boolean;
}

export interface FileEntry {
  name: string;
  path: string;
  directory: boolean;
}

export type ImportDestination = { kind: "workspace"; path: string } | { kind: "archive"; folder: number | null };
export type NoteAction = { kind: "duplicate" | "trash" } | { kind: "rename"; name: string };
export type SelectionAction = { kind: "trash" } | { kind: "move"; directory: string };
export type FileAction = NoteAction | SelectionAction | { kind: "createFile"; name?: string } | { kind: "createDirectory"; name: string };

export const addWorkspaceFolder = () =>
  invoke<boolean>("add_workspace_folder");

export const archiveEntries = (args: { folder?: number | null } = {}) =>
  invoke<ArchiveEntry[]>("archive_entries", args);

export const attachNote = (args: { id: number; choice?: number | null; source?: string | null }) =>
  invoke<string>("attach_note", args);

export const attachOnActivation = (args: { id: number }) =>
  invoke<void>("attach_on_activation", args);

export const cancelAttachment = () =>
  invoke<void>("cancel_attachment");

export const chooseMarkdownFile = () =>
  invoke<number | null>("choose_markdown_file");

export const closeSource = (args: { key: string }) =>
  invoke<void>("close_source", args);

export const createArchiveNote = (args: { folder?: number | null; name: string }) =>
  invoke<number>("create_archive_note", args);

export const createFromText = (args: { text: string; choice?: number | null; source?: string | null }) =>
  invoke<number>("create_from_text", args);

export const detachNote = (args: { id: number }) =>
  invoke<void>("detach_note", args);

export const fileNote = (args: { id: number; version: number; started: Channel<number> }) =>
  invoke<Reply | null>("file_note", args);

export const fileSelectionAction = (args: { paths: string[]; action: SelectionAction }) =>
  invoke<void>("file_selection_action", args);

export const finishDocumentDrop = (args: { paths: string[]; destination?: ImportDestination | null; addFolders?: boolean }) =>
  invoke<void>("finish_document_drop", args);

export const floatNote = (args: { id: number; standalone: boolean }) =>
  invoke<void>("float_note", args);

export const imageOptions = (args: { id: number }) =>
  invoke<{ compress: boolean; revision: number; mode: string }>("image_options", args);

export const initialNote = () =>
  invoke<number | null>("initial_note");

export const locateSource = (args: { key: string }) =>
  invoke<void>("locate_source", args);

export const nameCreatedDocument = (args: { id: number; name: string }) =>
  invoke<string | null>("name_created_document", args);

export const newGlobalNote = () =>
  invoke<void>("new_global_note");

export const noteAction = (args: { id: number; action: NoteAction }) =>
  invoke<number>("note_action", args);

export const observeDocumentDrag = (args: { started: boolean }) =>
  invoke<void>("observe_document_drag", args);

export const openDroppedMarkdown = (args: { names: string[]; destination?: ImportDestination | null; addFolders?: boolean }) =>
  invoke<void>("open_dropped_markdown", args);

export const openEditorNote = (args: { id: number }) =>
  invoke<Note>("open_editor_note", args);

export const openNoteLink = (args: { id: number; destination: string }) =>
  invoke<void>("open_note_link", args);

export const pinActiveNote = (args: { id: number; pinned: boolean }) =>
  invoke<void>("pin_active_note", args);

export const pasteDocuments = (args: { destination: ImportDestination }) =>
  invoke<void>("paste_documents", args);

export const readTabTitles = (args: { ids: number[] }) =>
  invoke<(Pick<Card, "id" | "title">)[]>("read_tab_titles", args);

export const recallNote = (args: { id: number }) =>
  invoke<void>("recall_note", args);

export const recentAttachment = (args: { id: number }) =>
  invoke<SourceChoice | null>("recent_attachment", args);

export const refreshEditorNote = (args: { id: number; version: number; cached?: boolean }) =>
  invoke<Note | null>("refresh_editor_note", args);

export const removeReference = (args: { id: number }) =>
  invoke<void>("remove_reference", args);

export const removeWorkspaceFolder = (args: { path: string }) =>
  invoke<void>("remove_workspace_folder", args);

export const revealFile = (args: { path: string }) =>
  invoke<void>("reveal_file", args);

export const saveWorkspace = (args: { layout: WorkspaceLayout }) =>
  invoke<void>("save_workspace", args);

export const sourceAtDrop = () =>
  invoke<{ outside: boolean; choice: number | null }>("source_at_drop");

export const storeNoteImage = (bytes: ArrayBuffer, options: { headers: Record<string, string> }) =>
  invoke<string>("store_note_image", bytes, options);

export const takeDroppedTabs = () =>
  invoke<(Pick<Card, "id" | "title">)[]>("take_dropped_tabs");

export const workspaceAction = (args: { path: string; action: FileAction }) =>
  invoke<{ path: string | null; removed: NoteId[] }>("workspace_action", args);

export const workspaceChildren = (args: { path: string }) =>
  invoke<FileEntry[]>("workspace_children", args);

export const workspaceRoots = () =>
  invoke<string[]>("workspace_roots");
