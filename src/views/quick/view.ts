import { t, type Label, bindLabel, localized } from "../../i18n";
import { titlebar as configureTitlebar } from "../../ui/titlebar";
import { desktopPlatform } from "../../desktop/platform";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { events, notes, type Card, type EditorCursor, type NoteId, type NotePage, type QuickView } from "../../desktop/ipc";
import { bindWindowShortcuts, shortcutHint } from "../../desktop/shortcuts";
import { saveBeforeClose } from "../../desktop/window-actions";
import { NoteEditor } from "../../editor/note-editor";
import { bindWindowMenu, dragOnMouseDown, icon, iconButton } from "../../ui/chrome";
import { button, clearError, element, report, root } from "../../ui/dom";
import { editFileName, fileName } from "../../ui/file-name";
import { documentStatus } from "../../ui/document-status";
import { noteList } from "../../ui/note-list";
import { documentPath } from "../workspace/document-file-menu";
import { popupMenu } from "../../ui/context-menu";
import "./quick.css";

const sourceLabel = (source: string) => source.replace(/ · (未命名窗口|未指定窗口)$/, "");

const documentName = (card: Card) => fileName(card.file ?? card.archivePath ?? card.title);

function displayPin(pin: HTMLButtonElement, pinned: boolean) {
  pin.setAttribute("aria-pressed", String(pinned));
  bindLabel(pin, "data-tip", () => pinned ? t("取消置顶") : t("跨窗置顶"));
}

function pinButton(id: NoteId, initial: boolean) {
  const pin = iconButton("pin", localized("置顶便签"), localized("跨窗置顶"), async () => {
    const pinned = pin.getAttribute("aria-pressed") !== "true";
    pin.disabled = true;
    try {
      await invoke("pin_quick", { id, pinned });
      displayPin(pin, pinned);
    } finally {
      pin.disabled = false;
    }
  });
  pin.dataset.pin = "";
  displayPin(pin, initial);
  return shortcutHint(pin, "pin");
}

const restoreDock = () => invoke("shortcut", { action: "dock" });

function restoreDockButton() {
  return iconButton("expand", localized("还原便签布局"), localized("还原便签布局"), restoreDock);
}

export async function mount() {
  root.className = "quick-view jot-quick";
  const noteSlot = element("div", "quick-note-slot");
  const editPane = element("div", "quick-edit-pane");
  const otherPane = element("div", "quick-other-pane");
  editPane.id = "quick-content";
  noteSlot.hidden = editPane.hidden = true;
  root.append(noteSlot, editPane, otherPane);
  let latest = -1;
  let presented = -1;
  let tail = Promise.resolve();
  let editor: NoteEditor | undefined;
  let cursor: { id: NoteId; state: EditorCursor } | undefined;
  let search: ReturnType<typeof noteList> | undefined;
  let switchingEpoch: number | undefined;
  let parked = false;
  let attached = false;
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

  const collapse = () => leaveView(() => invoke("dismiss_quick"));
  async function create() {
    const epoch = presented;
    if (epoch !== latest) return;
    await editor?.save();
    if (epoch === latest) await invoke("new_quick", { epoch });
  }
  const find = (tiled = false) => leaveView(() => {
    if (!editPane.hidden) editor?.rememberViewport();
    return invoke("show_find", { tiled });
  });

  function titleBar() {
    const header = element("header", "quick-titlebar jot-titlebar");
    configureTitlebar(header, true);
    return header;
  }

  function moreActions(id: NoteId) {
    const menu = element("div", "quick-menu jot-window-menu");
    menu.id = "quick-actions";
    menu.popover = "auto";
    menu.dataset.noDrag = "";
    menu.setAttribute("role", "group");
    bindLabel(menu, "aria-label", localized("便签操作"));
    const toggle = element("button", "icon-button quick-action-toggle");
    toggle.type = "button";
    bindLabel(toggle, "data-tip", localized("更多"));
    bindLabel(toggle, "aria-label", localized("便签操作"));
    toggle.append(icon("more"));
    bindWindowMenu(toggle, menu, () => editor?.focus());
    function entry(glyph: "add" | "format" | "search" | "open" | "source", label: Label, action: () => unknown, key?: string) {
      const row = button("", () => {
        menu.hidePopover();
        return action();
      }, "quick-menu-item jot-window-menu-item");
      bindLabel(row, "aria-label", label);
      row.append(icon(glyph), element("span", undefined, label));
      if (key) {
        shortcutHint(row, key);
        row.append(shortcutHint(element("kbd"), key));
      }
      return row;
    }
    const format = entry("format", localized("编辑工具栏"), async () => {
      const visible = format.getAttribute("aria-pressed") !== "true";
      await editor?.setToolbarVisible(visible);
      format.setAttribute("aria-pressed", String(visible));
    });
    format.setAttribute("aria-pressed", "false");
    const recall = entry("source", localized("解除挂载并收回"), () => afterSave(() => invoke("recall_note", { id })));
    recall.dataset.recall = "";
    const add = entry("add", localized("新建便签"), create, "quick");
    add.dataset.newNote = "";
    menu.append(add, entry("search", localized("查找便签"), () => find(), "search"), element("hr"), format,
      entry("open", localized("在主窗口编辑"), () => afterSave(() => invoke("show_main", { id }))), recall);
    toggle.addEventListener("click", event => {
      if (!editPane.hidden) return;
      const rows = Array.from(menu.children).filter((row): row is HTMLElement =>
        row instanceof HTMLElement && !row.hidden && row !== format);
      void popupMenu(event, rows.map(row => row instanceof HTMLButtonElement
        ? { label: row.getAttribute("aria-label")!, run: () => row.click() } : null));
    });
    toggle.addEventListener("keydown", event => {
      if (!editPane.hidden || !["ArrowDown", "ArrowUp"].includes(event.key)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      toggle.click();
    }, true);
    return { toggle, menu };
  }

  function attachmentButton(id: NoteId) {
    const choose = () => afterSave(() => notes.pickAttachment(id));
    const handle = iconButton("window", localized("拖动挂载或点选窗口"), localized("挂载到窗口"), choose);
    handle.hidden = !desktopPlatform.hostWindows;
    handle.draggable = desktopPlatform.hostWindows;
    handle.addEventListener("dragstart", event => {
      if (!event.dataTransfer) return;
      event.dataTransfer.setData("application/x-jot-note", String(id));
      event.dataTransfer.effectAllowed = "copy";
      void invoke("observe_document_drag", { started: true }).catch(report);
    });
    handle.addEventListener("dragend", () => {
      void (async () => {
        try {
          const target = await invoke<{ choice: number | null }>("source_at_drop");
          if (target.choice !== null) {
            const choice = target.choice;
            await afterSave(() => notes.attach(id, choice));
          }
        } finally {
          await invoke("observe_document_drag", { started: false });
        }
      })().catch(report);
    });
    return handle;
  }

  function noteChrome(id: NoteId) {
    const card = element("div", "quick-note");
    card.dataset.movable = "";
    const header = element("header", "quick-titlebar jot-titlebar");
    const expand = () => afterSave(() => invoke("locate", { id }), false);
    const title = button("", event => {
      if (event.detail === 0) return mode === "edit" ? editor?.focus() : expand();
      title.focus({ preventScroll: true });
    }, "quick-title");
    const preview = element("div", "quick-summary-preview");
    const excerpt = element("p", "quick-summary-excerpt muted");
    const pin = pinButton(id, false);
    const attachment = attachmentButton(id);
    const actions = moreActions(id);
    let mode: "edit" | "summary" | undefined;
    const toggleLabel = () => mode === "edit" ? t("折叠便签") : t("展开便签");
    const toggleHint = () => mode === "edit" ? t("折叠") : t("展开");
    const toggle = iconButton("collapse", toggleLabel, toggleHint, () => mode === "edit" ? collapse() : expand());
    toggle.setAttribute("aria-controls", editPane.id);
    const rename = () => editFileName(title, title.textContent, name => notes.rename(id, name));
    bindLabel(title, "data-tip", localized("双击改名"));
    title.addEventListener("dblclick", rename);
    title.addEventListener("keydown", event => {
      if (event.key !== "F2") return;
      event.preventDefault();
      rename();
    });

    // A click focuses the title without turning an attempted window drag into a rename.
    let origin: { x: number; y: number } | undefined;
    let moved = false;
    title.addEventListener("pointerdown", event => {
      moved = false;
      if (event.button !== 0) return;
      origin = { x: event.clientX, y: event.clientY };
      title.setPointerCapture(event.pointerId);
    });
    title.addEventListener("pointermove", event => {
      if (!origin || !(event.buttons & 1) || Math.hypot(event.clientX - origin.x, event.clientY - origin.y) < 4) return;
      origin = undefined;
      moved = true;
      void invoke("drag_window").catch(report);
    });
    title.addEventListener("lostpointercapture", () => { origin = undefined; });
    title.addEventListener("click", event => {
      if (moved && event.detail !== 0) event.stopImmediatePropagation();
    }, true);

    header.append(title, toggle, attachment, pin, actions.toggle, actions.menu);
    configureTitlebar(header, true);
    dragOnMouseDown(preview);
    preview.append(excerpt);
    card.append(header, preview);

    function update(note: Card) {
      const name = documentName(note);
      if (title.textContent !== name) title.textContent = title.title = name;
      const text = note.excerpt.trim() || t("暂无正文");
      if (excerpt.textContent !== text) excerpt.textContent = text;
    }
    function show(next: NonNullable<typeof mode>, pinned: boolean, source?: string) {
      displayPin(pin, pinned);
      if (mode !== next) {
        mode = next;
        const editing = next === "edit";
        card.classList.toggle("quick-folded", !editing);
        header.classList.toggle("quick-folded-bar", !editing);
        title.classList.toggle("quick-summary-title", !editing);
        toggle.replaceChildren(icon(editing ? "collapse" : "expand"));
        toggle.setAttribute("aria-expanded", String(editing));
        if (editing) toggle.setAttribute("aria-keyshortcuts", "Escape");
        else toggle.removeAttribute("aria-keyshortcuts");
        bindLabel(toggle, "aria-label", toggleLabel);
        bindLabel(toggle, "data-tip", toggleHint);
        preview.hidden = next !== "summary";
        bindLabel(title, "aria-description", localized(editing ? "双击或按 F2 改名" : "回车展开，双击或按 F2 改名"));
      }
      attachment.setAttribute("aria-description", source ? sourceLabel(source) : t("独立便签"));
      actions.menu.querySelector<HTMLElement>("[data-recall]")!.hidden = !attached;
    }
    return { id, card, pin, update, show, menuToggle: actions.toggle };
  }

  function showNote(next: NonNullable<typeof chrome>) {
    if (chrome !== next) {
      chrome = next;
      noteSlot.replaceChildren(next.card);
    }
    noteSlot.hidden = false;
    if (otherPane.hasChildNodes()) otherPane.replaceChildren();
  }

  function showEditPane(next: NonNullable<typeof chrome>, view: Extract<QuickView, { kind: "edit" }>) {
    next.show("edit", view.pinned, view.source ?? undefined);
    showNote(next);
    root.dataset.mode = "edit";
    editPane.removeAttribute("data-preparing");
    editPane.hidden = false;
  }

  async function render(view: QuickView) {
    clearError();
    attached = view.kind === "edit" ? !!view.source : view.kind === "summary" && view.note.attached;
    if (view.kind === "summary" && root.dataset.mode === "summary" && !noteSlot.hidden &&
        !view.rail && chrome?.id === view.note.id) {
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
        await invoke("quick_inactive", { epoch:view.epoch, bookmark:bookmark ?? null });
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
    root.toggleAttribute("data-rail", view.kind === "summary" && !!view.rail);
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
    if (view.kind === "summary") {
      if (view.rail) {
        const rail = element("div", "note-rail");
        const pager = element("div", "note-pagination rail-pagination");
        let offset = 0;
        let count = view.rail.items.length;
        const previous = button(localized("上一页"), () => load(Math.max(0, offset - 40)));
        const next = button(localized("下一页"), () => load(offset + count));
        pager.append(previous, next);
        function draw(page: NotePage) {
          count = page.items.length;
          previous.disabled = offset === 0;
          next.disabled = !page.more;
          pager.hidden = previous.disabled && next.disabled;
          rail.replaceChildren(...page.items.map(card => {
            const name = documentName(card);
            const row = button(name, () => invoke("locate", { id: card.id }), "note-rail-row");
            row.title = name;
            row.dataset.note = String(card.id);
            return row;
          }));
          rail.scrollTop = 0;
        }
        const host = view.rail.host;
        async function load(start: number) {
          const page = await notes.list("", start, { kind: "host", id: host });
          offset = start;
          draw(page);
        }
        draw(view.rail);
        const header = titleBar();
        header.append(element("h1", "quick-title", localized("当前窗口的便签")), restoreDockButton(),
          shortcutHint(iconButton("grid", localized("平铺便签"), localized("平铺"), () => find(true)), "overview"));
        noteSlot.hidden = true;
        otherPane.replaceChildren(header, rail, pager);
        return;
      }
      const next = chrome?.id === view.note.id ? chrome : noteChrome(view.note.id);
      next.update(view.note);
      next.show("summary", view.pinned, view.note.attached ? view.note.source : undefined);
      showNote(next);
      return;
    }
    if (view.kind === "search") {
      const host = view.host;
      if (!search) {
        search = noteList(id => afterSave(() => invoke("locate", { id })), { host });
      } else search.setHost(host);
      search.setTiled(view.tiled);
      const switchLayout = iconButton(view.tiled ? "list" : "grid", () => view.tiled ? t("列表显示") : t("平铺显示"), () => view.tiled ? t("列表") : t("平铺"), () => find(!view.tiled));
      search.panel.querySelector("header")?.remove();
      const header = titleBar();
      const field = element("label", "quick-query");
      field.dataset.noDrag = "";
      field.append(icon("search"), search.input);
      header.append(field);
      header.append(switchLayout);
      search.panel.prepend(header);
      noteSlot.hidden = true;
      otherPane.replaceChildren(search.panel);
      search.focus();
      return;
    }
    const next = chrome?.id === view.id ? chrome : noteChrome(view.id);
    editChrome = next;
    const { footer, metadata, counter, status } = documentStatus();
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
    tail = tail.catch(() => {}).then(async () => {
      if (view.epoch !== latest) return;
      try {
        await render(view);
      } catch (error) {
        if (view.epoch !== latest) return;
        if (view.kind === "edit" && editChrome?.id === view.id) showEditPane(editChrome, view);
        report(error);
      }
      if (view.kind !== "hidden" && view.epoch === latest) {
        await invoke("quick_presented", { epoch: view.epoch });
      }
    });
    void tail.catch(report);
  }

  const currentNote = () => editor?.id ?? (noteSlot.hidden ? undefined : chrome?.id);
  const main = () => afterSave(() => invoke("show_main", { id: currentNote() }));
  const pin = () => { if (!noteSlot.hidden) chrome?.pin.click(); };
  const returnHost = () => afterSave(() => invoke("return_to_host", { id: currentNote() }));
  bindWindowShortcuts({
    gatherNotes: () => invoke("toggle_gathered_notes"),
    main, pin, get returnHost() {
      return attached ? (event: KeyboardEvent) => editor?.openFocusedLink(event) || returnHost() : undefined;
    },
    save: () => editor?.save(),
    search: () => find(),
    overview: () => find(true),
    settings: () => invoke("show_settings"),
    quit: () => invoke("quit"),
  }, collapse);
  await Promise.all([
    saveBeforeClose(async () => {
      await tail.catch(() => {});
      const epoch = presented >= 0 ? presented : (await invoke<QuickView>("quick_view")).epoch;
      await editor?.save();
      // Closing search restores a view inside this same window. It must be
      // focusable when the native close response delivers that view.
      if (root.dataset.mode === "search") root.inert = false;
      await invoke("close_quick", { epoch });
    }),
    listen<NoteId[]>("desktop:notes-removed", ({ payload }) => {
      if (!editor || !payload.includes(editor.id)) return;
      const removed = editor;
      tail = tail.catch(() => {}).then(() => removed.removed());
      void tail.catch(report);
    }),
    getCurrentWindow().listen<QuickView>(events.quickView, event => receive(event.payload)),
    listen(events.notesChanged, () => { void search?.refresh().catch(report); }),
    getCurrentWindow().listen<string>(events.editorAction, ({ payload }) => {
      const actions: Record<string, () => unknown> = {
        main, pin, "return-host": returnHost, "new-quick": create, save: () => editor?.save(), file: () => editor?.file(), find: () => find(), overview: () => find(true),
      };
      void Promise.resolve().then(() => {
        const action = actions[payload];
        if (action) return action();
        if (root.dataset.mode === "edit") editor?.command(payload);
      }).catch(report);
    }),
  ]);
  receive(await invoke<QuickView>("quick_view"));
}
