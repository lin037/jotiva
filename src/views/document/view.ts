import { onWindowEvent, onDesktopEvent } from "../../api/events";
import * as api from "../../api";
import { t, bindLabel, localized } from "../../i18n";
import { environment } from "../../desktop/environment";
import { createInline, nameCreatedDocument } from "../../features/document-bar/file-name";
import { openCommandPalette } from "../../features/note-center/center";
import { secondaryTitlebar } from "../../desktop/titlebar";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { events, notes, type NoteId } from "../../api";
import { bindWindowShortcuts } from "../../desktop/shortcuts";
import { saveBeforeClose } from "../../desktop/window-actions";
import { NoteEditor } from "../../editor/note-editor";
import { iconButton } from "../../ui/chrome";
import { element, report, root } from "../../ui/dom";
import { documentStatus } from "../../ui/document-status";
import { exportTasksButton } from "../../features/document-bar/export-tasks";
import { documentPath } from "../../features/document-bar/menu";
import { folderEditor, moveDocument } from "../../features/folder-dialog/dialog";
import "../../styles/workspace.css";

export async function mount(id: NoteId) {
  secondaryTitlebar(document.title);
  root.className = "document-pane jot-document-window";
  const paper = element("main", "editor-root");
  const { footer, metadata, counter, status } = documentStatus(exportTasksButton());
  let move: ReturnType<typeof moveDocument> | undefined;
  const filePath = documentPath({
    current: () => editor,
    openCopy: copy => api.openDocumentWindow({ id: copy }),
    move: async (note, folder) => {
      move ??= moveDocument(result => {
        bindLabel(status, "text", () => result.warning ?? t("已移动"));
        void refresh().catch(report);
      }, async note => { if (editor?.id === note) await editor.save(); }, () => {
        editFolder ??= folderEditor(newFolder => {
          void notes.card(id).then(card => move!(id, card.folder, newFolder.id)).catch(report);
        });
        editFolder();
      });
      await move(note, folder);
    },
  });
  let editFolder: ReturnType<typeof folderEditor> | undefined;
  const pin = iconButton("pin", localized("置顶文档窗口"), localized("置顶"), async () => {
    const pinned = pin.getAttribute("aria-pressed") !== "true";
    pin.disabled = true;
    try {
      await getCurrentWindow().setAlwaysOnTop(pinned);
      pin.setAttribute("aria-pressed", String(pinned));
      bindLabel(pin, "data-tip", () => pinned ? t("取消置顶") : t("置顶"));
    } finally { pin.disabled = false; }
  });
  pin.setAttribute("aria-pressed", "false");
  metadata.append(pin, filePath.control);
  root.append(paper, footer);
  let editor: NoteEditor | undefined;
  let gone = false;
  let closing = false;
  async function refresh() {
    if (!editor || gone || closing) return;
    const card = await notes.card(id);
    if (gone || closing) return;
    editor.setMenuContext(true, card.attached, card.file ? "file" : card.folder === null ? "draft" : "archive");
    filePath.update(card);
    if (document.title !== card.title) {
      await getCurrentWindow().setTitle(card.title);
      document.title = card.title;
    }
    if (card.version > editor.savedVersion) await editor.synchronize(card.version);
  }
  const create = () => createInline(() => api.openDocumentWindow({ id: null }));
  const start = NoteEditor.open(paper, id, status, {
    counter, initialFocus: { allowed: () => !gone && !closing && !document.querySelector("dialog[open]") },
  }).then(opened => {
    editor = opened;
    if (!gone && !closing) editor.setMenuContext(true);
  });
  await saveBeforeClose(async () => {
    closing = true;
    try {
      await start.catch(() => {});
      if (gone) await editor?.removed();
      await editor?.close();
      editor = undefined;
      await api.closeEditorWindow();
    } finally { closing = false; }
  });
  await onDesktopEvent(events.notesRemoved, ({ payload }) => {
    if (payload.includes(id)) {
      gone = true;
      void getCurrentWindow().close().catch(report);
    }
  });
  await onDesktopEvent(events.notesChanged, ({ payload }) => {
    if (payload == null || payload === id) void refresh().catch(report);
  });
  window.addEventListener("focus", () => {
    if (!gone && !closing) void editor?.synchronize("disk").catch(report);
  });
  const palette = () => openCommandPalette({ command: id => editor?.command(id), file: () => editor?.file(),
    terminal: () => api.workspaceRequest({ action: "terminal" }) });
  bindWindowShortcuts({
    editor: () => editor?.focus(),
    "command.palette":palette,
    main: () => api.showMain(), pin: () => pin.click(), tile: () => editor?.command("tile"),
    fileNote: () => editor?.file(), newDocument: create, save: () => editor?.save(), search: api.showFind,
    settings: () => api.showSettings(), quit: () => api.quit(),
  });
  await onWindowEvent(events.editorAction, ({ payload }) => {
    const actions: Record<string, () => unknown> = {
      pin: () => pin.click(), new: create, save: () => editor?.save(), file: () => editor?.file(),
      "command.palette":palette, find: api.showFind,
    };
    void Promise.resolve().then(() => actions[payload] ? actions[payload]() : editor?.command(payload)).catch(report);
  });
  await start;
  await refresh();
  if (environment.nameOnOpen && filePath.control.dataset.fileMenuPath) {
    nameCreatedDocument(filePath.control, id, filePath.control.dataset.fileMenuPath);
  }
}
