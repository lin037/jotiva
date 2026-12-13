import { createNoteChrome } from "./chrome";
import { showDock } from "./dock";
import { createTaskQueue } from "../../lib/async";
import { onWindowEvent, onDesktopEvent } from "../../api/events";
import * as api from "../../api";
import { events, type EditorCursor, type NoteId, type QuickView } from "../../api";
import { bindWindowShortcuts } from "../../desktop/shortcuts";
import { titlebar } from "../../desktop/titlebar";
import { localized } from "../../i18n";
import { saveBeforeClose } from "../../desktop/window-actions";
import { NoteEditor } from "../../editor/note-editor";
import { clearError, element, report, root } from "../../ui/dom";
import { documentStatus } from "../../ui/document-status";
import { exportTasksButton } from "../../features/document-bar/export-tasks";
import { openCommandPalette } from "../../features/note-center/center";
import { noteList } from "../../features/note-list/list";
import { documentPath } from "../../features/document-bar/menu";
import "./quick.css";

export async function mount() {
  root.className = "quick-view jot-quick";
  const noteSlot = element("div", "quick-note-slot");
  const editPane = element("div", "quick-edit-pane");
  const otherPane = element("div", "quick-other-pane");
  editPane.id = "quick-content";
  noteSlot.hidden = editPane.hidden = true;
  root.append(noteSlot, editPane, otherPane);
  let refreshDrawer: (() => Promise<void>) | undefined;
  let latest = -1;
  let presented = -1;
  const queue = createTaskQueue();
  let editor: NoteEditor | undefined;
  let cursor: { id: NoteId; state: EditorCursor } | undefined;
  let search: ReturnType<typeof noteList> | undefined;
  let switchingEpoch: number | undefined;
  let parked = false;
  let attached = false;
  const noteChrome = createNoteChrome({ editor: () => editor, attached: () => attached, editPane, afterSave, create, find: () => find(), collapse: () => collapse() });
  let chrome: ReturnType<typeof noteChrome> | undefined;
  let editChrome: ReturnType<typeof noteChrome> | undefined;

  async function releaseEditor() {
    if (!editor) return;
    cursor = { id: editor.id, state: editor.cursor() };
    await editor.close();
    editor = undefined;
    editChrome = undefined;
    editPane.replaceChildren();
  }

  async function afterSave(action: () => unknown, save = true) {
    const epoch = presented;
    if (epoch !== latest || switchingEpoch === epoch) return;
    switchingEpoch = epoch;
    try {
      if (save) await editor?.save();
      if (epoch === latest) await action();
    } finally {
      if (switchingEpoch === epoch) switchingEpoch = undefined;
    }
  }

  function leaveView(action: () => unknown) {
    return afterSave(action, root.dataset.mode !== "search");
  }

  const collapse = () => leaveView(() => api.dismissQuick());
  async function create() {
    const epoch = presented;
    if (epoch !== latest) return;
    await editor?.save();
    if (epoch === latest) await api.newQuick({ epoch });
  }
  const find = () => leaveView(() => {
    if (!editPane.hidden) editor?.rememberViewport();
    return api.showFind();
  });

  function showNote(next: NonNullable<typeof chrome>) {
    if (chrome !== next) {
      chrome = next;
      noteSlot.replaceChildren(next.card);
    }
    noteSlot.hidden = false;
    if (otherPane.hasChildNodes()) otherPane.replaceChildren();
  }

  function showEditPane(next: NonNullable<typeof chrome>, view: Extract<QuickView, { kind: "edit" }>) {
    next.show("edit", view.pinned, view.source ?? undefined, view);
    showNote(next);
    root.dataset.mode = "edit";
    editPane.removeAttribute("data-preparing");
    editPane.hidden = false;
  }

  async function render(view: QuickView) {
    refreshDrawer = undefined;
    clearError();
    attached = view.kind === "edit" ? !!view.source : view.kind === "summary" && view.note.attached;
    if (view.kind === "summary" && root.dataset.mode === "summary" && !noteSlot.hidden &&
        chrome?.id === view.note.id) {
      presented = view.epoch;
      chrome.update(view.note);
      chrome.show("summary", view.pinned, view.note.attached ? view.note.source : undefined);
      return;
    }
    if (view.kind === "hidden") {
      // AppKit hides the native window. Keep its last painted frame intact for a hot return.
      presented = view.epoch;
      parked = true;
      root.dataset.mode = "hidden";
      if (editor) { editor.rememberViewport(); editor.setMenuContext(false); await editor.save(); }
      if (latest === view.epoch) {
        const bookmark = editor ? { id: editor.id, state: editor.cursor() } : cursor;
        await api.quickInactive({ epoch:view.epoch, bookmark:bookmark ?? null });
      }
      return;
    }
    const continuing = view.kind === "edit" && editor?.id === view.id;
    const returning = continuing && (editPane.hidden || parked);
    parked = false;
    const foldedHere = view.kind === "summary" && editor?.id === view.note.id;
    if (editor && !continuing) {
      if (view.kind === "search" || foldedHere) {
        if (!editPane.hidden) {
          editor.rememberViewport();
          editor.setMenuContext(false);
        }
        await editor.save();
      } else await releaseEditor();
    }
    if (view.epoch !== latest) return;
    if (view.kind !== "search") {
      search?.dispose();
      search = undefined;
    }
    presented = view.epoch;
    // Retain the published titlebar (or search results) while a cold editor opens.
    const preparing = view.kind === "edit" && !continuing && (!noteSlot.hidden || otherPane.hasChildNodes());
    editPane.toggleAttribute("data-preparing", preparing);
    if (view.kind !== "edit") {
      root.dataset.mode = view.kind;
      editPane.hidden = true;
    }
    if (continuing && view.kind === "edit") {
      showEditPane(editChrome!, view);
      // Reconcile a file edited elsewhere without delaying the first local keystroke.
      if (returning) void editor?.synchronize("disk").catch(report);
      editor?.focus();
      editor?.setMenuContext(true, !!view.source);
      return;
    }
    if (view.kind === "dock") {
      noteSlot.hidden = true;
      refreshDrawer = await showDock(otherPane, () => view.epoch === latest);
      return;
    }
    if (view.kind === "summary") {
      const next = chrome?.id === view.note.id ? chrome : noteChrome(view.note.id);
      next.update(view.note);
      next.menuToggle.disabled = false;
      next.show("summary", view.pinned, view.note.attached ? view.note.source : undefined);
      showNote(next);
      next.title.focus({preventScroll:true});
      return;
    }
    if (view.kind === "search") {
      search?.dispose();
      search = noteList(id => api.locate({ id }), { host: view.host });
      const header = element("header", "quick-titlebar jot-titlebar quick-results-titlebar");
      header.append(element("h1", "quick-title", localized("查找便签和文档")));
      titlebar(header, true);
      noteSlot.hidden = true;
      otherPane.replaceChildren(header, search.panel);
      search.focus();
      return;
    }
    const next = chrome?.id === view.id ? chrome : noteChrome(view.id);
    editChrome = next;
    const { footer, metadata, counter, status } = documentStatus(exportTasksButton());
    status.classList.add("quick-status");
    const path = documentPath();
    metadata.append(path.control);
    next.menuToggle.disabled = true;
    editPane.hidden = false;
    if (!preparing) showEditPane(next, view);
    const paper = element("main", "quick-editor");
    const editorRoot = element("div", "editor-root");
    paper.append(editorRoot);
    editPane.replaceChildren(paper, footer);
    const position = cursor?.id === view.id ? cursor.state : view.cursor ?? undefined;
    editor = await NoteEditor.open(editorRoot, view.id, status, {
      compact: true, counter, onCard: card => {
        path.update(card);
        next.update(card);
      }, mode: position?.mode,
    });
    next.menuToggle.disabled = false;
    if (view.epoch === latest) {
      showEditPane(next, view);
      editor.focus(position);
      editor.setMenuContext(true, !!view.source);
    }
  }

  function receive(view: QuickView) {
    if (view.epoch <= latest) return;
    latest = view.epoch;
    const task = queue.run(async () => {
      if (view.epoch !== latest) return;
      try {
        await render(view);
      } catch (error) {
        if (view.epoch !== latest) return;
        if (view.kind === "edit" && editChrome?.id === view.id) showEditPane(editChrome, view);
        report(error);
      }
      if (view.kind !== "hidden" && view.epoch === latest) {
        await api.quickPresented({ epoch: view.epoch });
      }
    });
    void task.catch(report);
  }

  const centerActions = {
    command:(id:string) => editor ? editor.command(id) : api.workspaceRequest({action:id}),
    file:() => editor ? editor.file() : api.workspaceRequest({action:"file"}),
    terminal:() => api.workspaceRequest({action:"terminal"}),
  };
  const palette = () => openCommandPalette(centerActions);
  const currentNote = () => editor?.id ?? (noteSlot.hidden ? undefined : chrome?.id);
  const main = () => afterSave(() => api.showMain({ id: currentNote() }));
  const pin = () => { if (!noteSlot.hidden) return chrome?.togglePin(); };
  const returnHost = () => afterSave(() => api.returnToHost({ id: currentNote() }));
  bindWindowShortcuts({
    get editor() { return root.dataset.mode === "edit" && editor ? () => editor?.focus() : undefined; },
    get newDocument() { return noteSlot.hidden ? undefined : create; },
    get quickStatus() { return noteSlot.hidden ? undefined : chrome?.openStatus; },
    get fileNote() { return editPane.hidden ? undefined : () => editor?.file(); },
    toggleReferences: () => api.workspaceRequest({ action: "references" }),
    "command.palette":palette, main, pin, get returnHost() {
      return attached ? returnHost : undefined;
    },
    save: () => editor?.save(),
    search: find,
    settings: () => api.showSettings(),
    quit: () => api.quit(),
  }, collapse);
  await Promise.all([
    saveBeforeClose(async () => {
      await queue.idle();
      const epoch = presented >= 0 ? presented : (await api.quickView()).epoch;
      await editor?.saveForClose();
      // Closing search restores a view inside this same window. It must be
      // focusable when the native close response delivers that view.
      if (root.dataset.mode === "search" || root.dataset.mode === "dock") root.inert = false;
      await api.closeQuick({ epoch });
    }),
    onDesktopEvent(events.notesRemoved, ({ payload }) => {
      if (!editor || !payload.includes(editor.id)) return;
      const removed = editor;
      const task = queue.run(() => removed.removed());
      void task.catch(report);
    }),
    onWindowEvent(events.quickView, event => receive(event.payload)),
    onDesktopEvent(events.notesChanged, () => { void search?.refresh().catch(report); void refreshDrawer?.().catch(report); }),
    onWindowEvent(events.editorAction, ({ payload }) => {
      const actions: Record<string, () => unknown> = {
        "command.palette":palette, main, pin, "return-host": returnHost, "new-quick": create, new: () => !noteSlot.hidden && create(), save: () => editor?.save(), file: () => editor?.file(), find,
      };
      void Promise.resolve().then(() => {
        const action = actions[payload];
        if (action) return action();
        if (root.dataset.mode === "edit") editor?.command(payload);
      }).catch(report);
    }),
  ]);
  receive(await api.quickView());
}
