import { listen, type EventCallback } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Appearance } from "./settings";
import type { LocalBindings } from "./settings";
import type { QuickView } from "./notes";
import type { FilingModelStatus, SettingsTarget, Status } from "./settings";
import type { ExportTask } from "./exports";

export const events = {
  appearanceChanged: "desktop:appearance-changed",
  attachmentFinished: "desktop:attachment-finished",
  droppedTabs: "desktop:dropped-tabs",
  editorAction: "desktop:editor-action",
  exportsChanged: "desktop:exports-changed",
  filesChanged: "desktop:files-changed",
  filingModelStatus: "desktop:filing-model-status",
  foldersChanged: "desktop:folders-changed",
  imageSettingsChanged: "desktop:image-settings-changed",
  mainNote: "desktop:main-note",
  notesChanged: "desktop:notes-changed",
  notesRemoved: "desktop:notes-removed",
  dockShortcutChanged: "desktop:dock-shortcut-changed",
  quickView: "desktop:quick-view",
  settingsSection: "desktop:settings-section",
  shortcutRecorded: "desktop:shortcut-recorded",
  shortcutsChanged: "desktop:shortcuts-changed",
  sidebarToggle: "desktop:sidebar-toggle",
  sourceAttached: "desktop:source-attached",
  updateStatus: "desktop:update-status",
  workspaceAdded: "desktop:workspace-added",
  workspaceRequests: "desktop:workspace-requests",
} as const;

interface Payloads {
  [events.appearanceChanged]: Appearance;
  [events.attachmentFinished]: { Ok: string } | { Err: string };
  [events.droppedTabs]: null;
  [events.editorAction]: string;
  [events.exportsChanged]: ExportTask[];
  [events.filesChanged]: null;
  [events.filingModelStatus]: FilingModelStatus;
  [events.foldersChanged]: null;
  [events.imageSettingsChanged]: null;
  [events.mainNote]: number;
  [events.notesChanged]: number | null;
  [events.notesRemoved]: number[];
  [events.dockShortcutChanged]: string | null;
  [events.quickView]: QuickView;
  [events.settingsSection]: SettingsTarget;
  [events.shortcutRecorded]: { session: number; chord: string };
  [events.shortcutsChanged]: LocalBindings;
  [events.sidebarToggle]: null;
  [events.sourceAttached]: string;
  [events.updateStatus]: Status;
  [events.workspaceAdded]: null;
  [events.workspaceRequests]: null;
}

export function onDesktopEvent<K extends keyof Payloads>(name: K, handler: EventCallback<Payloads[K]>) {
  return listen<Payloads[K]>(name, handler);
}

export function onWindowEvent<K extends keyof Payloads>(name: K, handler: EventCallback<Payloads[K]>) {
  return getCurrentWindow().listen<Payloads[K]>(name, handler);
}
