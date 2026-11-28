import { t, bindLabel, localized } from "../../i18n";
import { invoke } from "@tauri-apps/api/core";
import type { OpenTerminal } from "./terminal";
import { desktopPlatform } from "../../desktop/platform";
import { notes, type NoteId } from "../../desktop/ipc";
import type { TabSession } from "../../editor/note-editor";
import { copyText, popupMenu } from "../../ui/context-menu";
import { noteActions } from "./document-file-menu";
import { button, element, report } from "../../ui/dom";

export type OpenMode = "keep" | "preview" | "select";

interface Tab {
  row: HTMLElement;
  title: HTMLButtonElement;
  close: HTMLButtonElement;
  session?: TabSession;
}

// The order on screen is independent of the order in which documents were last visited.
export function documentTabs(open: (id: NoteId, mode?: OpenMode) => Promise<void>, close: (ids: NoteId[]) => Promise<void>, save: (id: NoteId) => Promise<void>, newTerminal: OpenTerminal) {
  const bar = element("nav", "document-tabs");
  bar.setAttribute("role", "tablist");
  bindLabel(bar, "aria-label", localized("已打开的文档"));
  bar.hidden = true;
  const tabs = new Map<NoteId, Tab>();
  const recent = new Set<NoteId>();
  let active: NoteId | undefined;
  let preview: NoteId | undefined;

  function adjacent(id: NoteId | undefined, step: number) {
    const ids = [...tabs.keys()];
    const index = id === undefined ? -1 : ids.indexOf(id);
    return ids.length ? ids[(index + step % ids.length + ids.length) % ids.length] : undefined;
  }

  function pin(id = preview) {
    if (id === undefined || id !== preview) return;
    const tab = tabs.get(id);
    if (tab) {
      delete tab.row.dataset.preview;
      tab.title.removeAttribute("aria-description");
    }
    preview = undefined;
  }

  let multi = false;
  function syncMenu() {
    const multiple = tabs.size > 1;
    if (multiple === multi) return;
    multi = multiple;
    void invoke("workspace_tab_menu", { multiple }).catch(report);
  }
  function add(id: NoteId) {
    const existing = tabs.get(id);
    if (existing) return existing;
    const row = element("div", "document-tab");
    const title = button("", () => open(id, "select"), "document-tab-name", localized("切换文档"));
    title.addEventListener("dblclick", () => pin(id));
    title.draggable = true;
    title.dataset.note = String(id);
    title.setAttribute("role", "tab");
    title.setAttribute("aria-controls", "workspace-editor-panel");
    const dismiss = button("×", () => close([id]), "document-tab-close", localized("关闭标签"));
    dismiss.tabIndex = -1;
    row.append(title, dismiss);
    bar.append(row);
    const tab = { row, title, close: dismiss };
    title.tabIndex = -1;
    title.setAttribute("aria-selected", "false");
    tabs.set(id, tab);
    syncMenu();
    row.addEventListener("contextmenu", event => {
      const ids = [...tabs.keys()];
      const index = ids.indexOf(id);
      const left = ids.slice(0, index), right = ids.slice(index + 1);
      const { duplicate } = noteActions(() => id, title.textContent, open, save);
      void popupMenu(event, [
        ...(preview === id ? [{ label: t("保留标签"), run: () => pin(id) }] : []),
        { label: t("复制文档内容"), run: async () => {
          await save(id);
          await copyText((await notes.read(id)).markdown);
        } },
        duplicate,
        { label: t("在此处新建终端"), run: () => newTerminal({ kind: "document", id }) },
        { label: t("在新窗口打开"), run: async () => { await save(id); await invoke("open_document_window", { id }); } },
        null, { label: t("关闭标签"), run: () => close([id]) },
        ...(left.length ? [{ label: t("关闭左侧标签"), run: () => close(left) }] : []),
        ...(right.length ? [{ label: t("关闭右侧标签"), run: () => close(right) }] : []),
        ...(ids.length > 1 ? [{ label: t("关闭其他标签"), run: () => close([...left, ...right]) }] : []),
      ]);
    });
    title.addEventListener("keydown", event => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      const ids = [...tabs.keys()];
      const target = event.key === "ArrowLeft" ? adjacent(id, -1)
        : event.key === "ArrowRight" ? adjacent(id, 1)
        : event.key === "Home" ? ids[0] : event.key === "End" ? ids[ids.length - 1] : undefined;
      if (target !== undefined) {
        event.preventDefault();
        void open(target, "select").then(() => { if (active === target) tabs.get(target)?.title.focus(); }).catch(report);
      } else if (event.key === "Delete" || event.key === "Backspace") {
        event.preventDefault();
        void close([id]).then(() => active !== undefined && !bar.hidden && tabs.get(active)?.title.focus()).catch(report);
      }
    });
    bar.hidden = !desktopPlatform.customCaption && tabs.size < 2;
    return tab;
  }

  function deactivate() {
    const previous = active === undefined ? undefined : tabs.get(active);
    if (previous) {
      previous.title.setAttribute("aria-selected", "false");
      previous.title.tabIndex = -1;
    }
    active = undefined;
  }

  function select(id: NoteId, mode: OpenMode) {
    const replace = mode === "preview" && !tabs.has(id);
    if (replace && preview !== undefined) remove(preview);
    if (mode === "keep") pin(id);
    deactivate();
    const tab = add(id);
    if (replace) {
      preview = id;
      tab.row.dataset.preview = "";
      bindLabel(tab.title, "aria-description", localized("预览标签，双击保留"));
    }
    active = id;
    recent.delete(id);
    recent.add(id);
    bar.hidden = !desktopPlatform.customCaption && tabs.size < 2 && preview === undefined;
    tab.title.tabIndex = 0;
    tab.title.setAttribute("aria-selected", "true");
    if (!bar.hidden) tab.row.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  function remove(id: NoteId) {
    if (preview === id) preview = undefined;
    tabs.get(id)?.row.remove();
    tabs.delete(id);
    syncMenu();
    recent.delete(id);
    if (active === id) active = undefined;
    bar.hidden = tabs.size === 0 || (!desktopPlatform.customCaption && tabs.size === 1 && active !== undefined && preview === undefined);
  }

  return {
    bar, select, add, remove, deactivate, pin,
    get multiple() { return multi; },
    ids: () => [...tabs.keys()],
    rename(id: NoteId, name: string) {
      const tab = tabs.get(id);
      if (!tab || tab.title.textContent === name) return;
      tab.title.textContent = tab.title.title = name;
      bindLabel(tab.close, "aria-label", () => t("关闭标签，") + name);
    },
    remember(id: NoteId, session: TabSession) {
      const tab = tabs.get(id);
      if (tab) tab.session = session;
    },
    takeSession(id: NoteId) {
      const tab = tabs.get(id);
      const session = tab?.session;
      if (tab) tab.session = undefined;
      return session;
    },
    destination(id: NoteId | undefined, offset: number) {
      const start = id ?? active;
      if (start === undefined || !tabs.has(start) || (id === undefined && !multi)) return undefined;
      return offset ? adjacent(start, offset) : start;
    },
    previous: (keep: (id: NoteId) => boolean = () => true) =>
      [...recent].reverse().find(id => id !== active && keep(id)) ?? [...tabs.keys()].find(id => id !== active && keep(id)),
  };
}
