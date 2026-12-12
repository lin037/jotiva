import * as api from "../../api";
import { t, type Label, bindLabel, localized } from "../../i18n";
import { titlebar as configureTitlebar } from "../../desktop/titlebar";
import { desktopPlatform } from "../../desktop/platform";
import { notes, type Card, type NoteId } from "../../api";
import { effectiveShortcut, shortcutLabel, shortcutHint } from "../../desktop/shortcuts";
import { NoteEditor } from "../../editor/note-editor";
import { bindWindowMenu, icon, iconButton } from "../../ui/chrome";
import { button, element, report } from "../../ui/dom";
import { editFileName, fileName } from "../../features/document-bar/file-name";
import { popupMenu, type MenuAction } from "../../desktop/context-menu";

const sourceLabel = (source: string) => source.replace(/ · (未命名窗口|未指定窗口)$/, "");

const documentName = (card: Card) => fileName(card.file ?? card.archivePath ?? card.title);

import { restoreDock } from "./dock";

export function createNoteChrome({ editor, attached, editPane, afterSave, create, find, collapse }: {
  editor: () => NoteEditor | undefined; attached: () => boolean; editPane: HTMLElement;
  afterSave: (action: () => unknown, save?: boolean) => Promise<void>;
  create: () => Promise<void>; find: () => Promise<void>; collapse: () => Promise<void>;
}) {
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
    bindWindowMenu(toggle, menu, () => editor()?.focus());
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
      await editor()?.setToolbarVisible(visible);
      format.setAttribute("aria-pressed", String(visible));
    });
    format.setAttribute("aria-pressed", "false");
    const recall = entry("source", localized("取消贴靠并收起"), () => afterSave(() => api.recallNote({ id })));
    recall.dataset.recall = "";
    const filing = entry("open", localized("AI 智能归档"), () => editor()?.file(), "fileNote");
    menu.addEventListener("beforetoggle", () => { filing.hidden = editPane.hidden || !editor()?.canFile; });
    const add = entry("add", localized("新建便签"), create, "newDocument");
    add.dataset.newNote = "";
    menu.append(add, entry("open", localized("靠边收起"), restoreDock, "dock"), entry("search", localized("查找便签"), () => find(), "search"), element("hr"), format, filing,
      entry("open", localized("在主窗口编辑"), () => afterSave(() => api.showMain({ id })), "main"), recall);
    toggle.addEventListener("click", event => {
      if (!editPane.hidden) return;
      const rows = Array.from(menu.children).filter((row): row is HTMLElement =>
        row instanceof HTMLElement && !row.hidden && row !== format && row !== filing);
      void popupMenu(event, rows.map(row => row instanceof HTMLButtonElement
        ? { label: [row.getAttribute("aria-label"), row.querySelector("kbd")?.textContent].filter(Boolean).join("    "), run: () => row.click() } : null));
    });
    toggle.addEventListener("keydown", event => {
      if (!editPane.hidden || !["ArrowDown", "ArrowUp"].includes(event.key)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      toggle.click();
    }, true);
    return { toggle, menu };
  }

  function statusPill(id: NoteId) {
    let pinned = false;
    let source: string | undefined;
    const togglePin = async () => {
      const next = !pinned;
      await api.pinQuick({ id, pinned: next });
      show(next, source);
    };
    const handle = button("", async event => {
      const recent = desktopPlatform.hostWindows
        ? await api.recentAttachment({ id }) : null;
      const hint = (label: string, action: string) => {
        const key = effectiveShortcut(action);
        return key ? label + "    " + shortcutLabel(key) : label;
      };
      const items: MenuAction[] = [{label: hint(t(source ? "切换应用时保持显示" : "全局置顶"), "pin"), checked: pinned, run: togglePin}];
      if (recent) items.push({label:t("贴靠到「{app}」", {app:recent.app}), run:() => afterSave(() => notes.attach(id, recent.choice))});
      if (desktopPlatform.hostWindows) items.push({label:t("选择其他软件窗口…"), run:() => afterSave(() => notes.pickAttachment(id))});
      await popupMenu(event, source ? [...items, null, {label:t("取消贴靠（转为全局便签）"), run:() => afterSave(() => api.detachNote({id}))}] : items, handle);
    }, "quick-status-pill");
    shortcutHint(handle, "quickStatus");
    handle.setAttribute("aria-haspopup", "menu");
    function show(next: boolean, linked?: string) {
      pinned = next;
      handle.dataset.pinned = String(pinned);
      source = linked;
      const hint = () => linked ? t("已贴靠到「{window}」（点击切换或取消贴靠）", {window:linked})
        : t(pinned ? "已全局置顶，始终浮在最前（点击切换）" : "自由便签（点击切换置顶或贴靠，或直接拖到其他软件）");
      bindLabel(handle, "data-tip", hint);
      bindLabel(handle, "aria-label", hint);
      handle.classList.toggle("active", !!linked || pinned);
      handle.replaceChildren(icon(linked ? "window" : "pin"), element("span", undefined,
        linked ? sourceLabel(linked).split(" · ")[0] : localized(pinned ? "置顶" : "自由")));
      if (linked && pinned) handle.append("•");
    }
    handle.draggable = desktopPlatform.hostWindows;
    handle.addEventListener("dragstart", event => {
      if (!event.dataTransfer) return;
      event.dataTransfer.setData("application/x-jot-note", String(id));
      event.dataTransfer.effectAllowed = "copy";
      void api.observeDocumentDrag({ started: true }).catch(report);
    });
    handle.addEventListener("dragend", () => {
      void (async () => {
        try {
          const target = await api.sourceAtDrop();
          if (target.choice !== null) {
            const choice = target.choice;
            await afterSave(() => notes.attach(id, choice));
          }
        } finally {
          await api.observeDocumentDrag({ started: false });
        }
      })().catch(report);
    });
    return { handle, togglePin, show };
  }

  function noteChrome(id: NoteId) {
    const card = element("div", "quick-note");
    card.dataset.movable = "";
    const header = element("header", "quick-titlebar jot-titlebar");
    const expand = () => afterSave(() => api.locate({ id }), false);
    const title = button("", event => {
      if (event.detail === 0) return mode === "edit" ? editor()?.focus() : expand();
      title.focus({ preventScroll: true });
    }, "quick-title");
    const preview = element("div", "quick-summary-preview");
    const excerpt = element("p", "quick-summary-excerpt muted");
    const pill = statusPill(id);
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
      void api.dragWindow().catch(report);
    });
    title.addEventListener("lostpointercapture", () => { origin = undefined; });
    title.addEventListener("click", event => {
      if (moved && event.detail !== 0) event.stopImmediatePropagation();
    }, true);

    header.append(title, pill.handle, toggle, actions.toggle, actions.menu);
    configureTitlebar(header, true);
    preview.addEventListener("click", () => { void expand().catch(report); });
    header.addEventListener("dblclick", event => { if (event.target === header) toggle.click(); });
    preview.append(excerpt);
    card.append(header, preview);

    function update(note: Card) {
      const name = documentName(note);
      if (title.textContent !== name) title.textContent = title.title = name;
      const text = note.excerpt.trim() || t("暂无正文");
      if (excerpt.textContent !== text) excerpt.textContent = text;
    }
    function show(next: NonNullable<typeof mode>, pinned: boolean, source?: string,
      view?: Extract<api.QuickView, { kind: "edit" }>) {
      header.querySelector(".quick-cover")?.remove();
      if (view?.cover) {
        const { name: app } = view.cover;
        let hidden = view.cover.hidden;
        const hint = () => t(hidden ? "重新显示「{app}」的窗口" : "文档被「{app}」遮挡。隐藏该应用的全部窗口", { app });
        const action = button("", async () => {
          action.disabled = true;
          try {
            await api.setCoverHidden({ epoch: view.epoch, hidden: !hidden });
            hidden = !hidden;
            updateAction();
          } finally {
            action.disabled = false;
            if (action.isConnected) editor()?.focus();
          }
        }, "quick-cover");
        function updateAction() {
          bindLabel(action, "text", () => t(hidden ? "恢复 {app}" : "隐藏 {app}", { app }));
          bindLabel(action, "data-tip", hint);
          bindLabel(action, "aria-label", hint);
        }
        updateAction();
        pill.handle.before(action);
      }
      pill.show(pinned, source);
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
      actions.menu.querySelector<HTMLElement>("[data-recall]")!.hidden = !attached();
    }
    return { id, card, title, openStatus: () => pill.handle.click(), togglePin: pill.togglePin, update, show, menuToggle: actions.toggle };
  }

  return noteChrome;
}
