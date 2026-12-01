import { invoke } from "@tauri-apps/api/core";
import type { QuickView, EditorCursor } from "./notes";
import type { GlobalAction } from "./settings";

export type TerminalLocation = { kind: "document"; id: number | null } | { kind: "workspace"; path: string } | { kind: "archive"; folder: number | null };

export const applicationMenu = (args: { x: number; y: number }) =>
  invoke<void>("application_menu", args);

export const cancelQuit = () =>
  invoke<void>("cancel_quit");

export const closeEditorWindow = () =>
  invoke<void>("close_editor_window");

export const closeQuick = (args: { epoch: number }) =>
  invoke<void>("close_quick", args);

export const closeTerminal = (args: { id: number }) =>
  invoke<void>("close_terminal", args);

export const contextMenu = (args: { labels: (string | null)[]; checkedIndex?: number | null; x: number; y: number }) =>
  invoke<number | null>("context_menu", args);

export const copyText = (args: { text: string }) =>
  invoke<void>("copy_text", args);

export const dismissQuick = () =>
  invoke<void>("dismiss_quick");

export const dockDrawer = (args: { expanded: boolean; epoch: number }) =>
  invoke<void>("dock_drawer", args);

export const documentMenu = (args: { storage: "draft" | "archive" | "file"; mode: string; exists: boolean; editable: boolean; attached: boolean }) =>
  invoke<void>("document_menu", args);

export const dragWindow = () =>
  invoke<void>("drag_window");

export const liveTerminals = () =>
  invoke<number>("live_terminals");

export const locate = (args: { id: number }) =>
  invoke<void>("locate", args);

export const newQuick = (args: { epoch: number }) =>
  invoke<void>("new_quick", args);

export const openDocumentWindow = (args: { id?: number | null } = {}) =>
  invoke<void>("open_document_window", args);

export const openTerminal = (args: { location: TerminalLocation; cols: number; rows: number }) =>
  invoke<{ id: number; shell: string; directory: string; fileName: string | null }>("open_terminal", args);

export const pinQuick = (args: { id: number; pinned: boolean }) =>
  invoke<void>("pin_quick", args);

export const quickInactive = (args: { epoch: number; bookmark?: { id: number; state: EditorCursor } | null }) =>
  invoke<void>("quick_inactive", args);

export const quickPresented = (args: { epoch: number }) =>
  invoke<void>("quick_presented", args);

export const quickView = () =>
  invoke<QuickView>("quick_view");

export const quit = () =>
  invoke<void>("quit");

export const readTerminal = (args: { id: number }) =>
  invoke<ArrayBuffer>("read_terminal", args);

export const resizeTerminal = (args: { id: number; cols: number; rows: number }) =>
  invoke<void>("resize_terminal", args);

export const returnToHost = (args: { id?: number | null } = {}) =>
  invoke<void>("return_to_host", args);

export const shortcut = (args: { action: GlobalAction }) =>
  invoke<void>("shortcut", args);

export const showFind = (args: { tiled: boolean }) =>
  invoke<void>("show_find", args);

export const showMain = (args: { id?: number | null } = {}) =>
  invoke<void>("show_main", args);

export const systemWindowMenu = () =>
  invoke<void>("system_window_menu");

export const takeWorkspaceRequests = () =>
  invoke<({ action: string; id: number | null })[]>("take_workspace_requests");

export const tileDocument = (args: { id: number }) =>
  invoke<void>("tile_document", args);

export const workspaceRequest = (args: { action: string; id?: number | null }) =>
  invoke<void>("workspace_request", args);

export const workspaceTabMenu = (args: { multiple: boolean }) =>
  invoke<void>("workspace_tab_menu", args);

export const writeTerminal = (args: { id: number; data: string }) =>
  invoke<void>("write_terminal", args);
