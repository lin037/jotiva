import * as api from "../../api";
import { t, bindLabel, localized, message } from "../../i18n";
import { desktopPlatform, primaryPressed } from "../../desktop/platform";
import { openLibraryFile, notes, type FileSearchScope, type NoteId, type Scope, type SearchPage } from "../../api";
import { popupMenu } from "../../desktop/context-menu";
import { button, element, report } from "../../ui/dom";
import { tabs } from "../../ui/tabs";
import { documentSearch, hitKey, isUnfiled, type SearchHit } from "../../desktop/document-search";
import { trashNote } from "../document-bar/menu";
import "./list.css";

export type SearchCommand = { label: string; run: () => unknown };
type Entry = SearchHit | SearchCommand;
const scopes = [
  ["all", localized("全部")], ["notes", localized("便签")], ["workspace", localized("工作区")],
] as const;
type OpenTarget = "main" | "float";
const entryKey = (entry: Entry) => "run" in entry ? entry : hitKey(entry);

export function noteList(onChoose: (id: NoteId, card: SearchHit) => unknown, {
  source, host = null, commands, placement, dismiss,
}: { source?: Extract<Scope, { kind: "source" }>; host?: number | null; commands?: readonly SearchCommand[];
  placement?: "inline" | "popover"; dismiss?: () => unknown } = {}) {
  const inline = placement === "inline";
  const prefix = inline ? "jot-search" : placement === "popover" ? "jot-palette" : "jot-spotlight";
  const panel = element("div", source ? "note-list library-notes" : "note-list spotlight");
  const input = element("input");
  input.type = "search";
  const searchLabel = localized(commands && !inline ? "搜索便签、文档，或输入 > 执行命令…" : "搜索便签和文档");
  bindLabel(input, "placeholder", commands ? searchLabel : localized("输入文件名或正文"));
  bindLabel(input, "aria-label", searchLabel);
  const list = element("div", "results");
  const browser = element("div", "note-browser");
  const results = !source && element("div", "note-search-panel");
  const isCommandQuery = () => !!commands && input.value.startsWith(">");
  browser.hidden = inline;
  browser.append(list);
  if (!source) {
    list.id = `${prefix}-results`;
    list.setAttribute("role", "listbox");
    bindLabel(list, "aria-label", localized("搜索结果"));
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-controls", list.id);
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-expanded", String(!inline));
    panel.append(input);
  }
  panel.append(browser);

  let filter: FileSearchScope = "all";
  const scopeTabs = results && tabs<FileSearchScope>(list.id + "-scope", localized("搜索范围"),
    scopes.map(([id, label]) => [id, label, results]), filter, scope => {
      filter = scope;
      invalidate();
      return load();
    }, "note-search-tabs");
  if (results && scopeTabs) {
    results.append(list);
    const footer = element("footer", "center-footer");
    const openMain = desktopPlatform.shortcutSymbols ? "⌘↩ 主窗口打开" : "Ctrl+↩ 主窗口打开";
    for (const label of ["↩ 打开", openMain, "⇧↩ 浮窗打开"] as const) {
      footer.append(element("span", undefined, localized(label)));
    }
    if (commands) footer.append(element("span", undefined, localized("> 命令模式")));
    browser.append(scopeTabs.list, results, footer);
  }
  let records: Entry[] = [];
  const loadedIds = new Set<ReturnType<typeof entryKey>>();
  const sections = new Map<keyof Omit<SearchPage, "more">, HTMLElement>();
  let rows: HTMLButtonElement[] = [];
  let search: ReturnType<typeof documentSearch> | undefined;
  let page = 0;
  let more = false;
  let selected = 0;
  let active: NoteId | undefined;
  let displayedQuery: string | undefined;
  let timer = 0;
  let serial = 0;
  let intent = 0;
  let disposed = false;
  let pending: { query: string; page: number; work: Promise<void> } | undefined;
  let keyboard = Promise.resolve();

  function clearResults() {
    list.replaceChildren();
    sections.clear();
    rows = [];
    records = [];
    loadedIds.clear();
  }

  function select(index: number, scroll = false) {
    rows[selected]?.classList.remove("selected");
    if (!source) rows[selected]?.setAttribute("aria-selected", "false");
    selected = index;
    const row = rows[index];
    if (!row) { input.removeAttribute("aria-activedescendant"); return; }
    row.classList.add("selected");
    if (!source) {
      row.setAttribute("aria-selected", "true");
      input.setAttribute("aria-activedescendant", row.id);
    }
    if (scroll) row.scrollIntoView({ block: "nearest" });
  }

  async function choose(entry: Entry, target?: OpenTarget) {
    close();
    if ("run" in entry || placement === "popover") await dismiss?.();
    if ("run" in entry) return entry.run();
    const id = entry.id ?? await openLibraryFile(entry.file!);
    if (target === "float") return api.floatNote({ id, standalone: true });
    if (target === "main") return api.showMain({ id });
    return onChoose(id, entry);
  }

  function appendRow(parent: HTMLElement, entry: Entry) {
    const index = rows.length;
    const row = button("", () => runWhenReady(() => {
      const match = records.find(record => entryKey(record) === entryKey(entry));
      if (match) return choose(match);
    }), "note-row");
    if ("run" in entry) {
      bindLabel(row, "text", () => message(entry.label));
    } else {
      if (entry.id === null) row.dataset.file = entry.file;
      else row.dataset.note = String(entry.id);
      if (entry.archivePath) row.dataset.archivePath = entry.archivePath;
      if (entry.id === active) row.setAttribute("aria-current", "true");
      row.draggable = !!source || inline;
      row.append(element("strong", undefined, entry.title));
      if (source) row.title = entry.title;
      else {
        const location = entry.attached ? entry.source
          : isUnfiled(entry) ? filter === "all" ? localized("未归档") : undefined
          : entry.file ?? entry.archivePath;
        if (location) row.append(element("small", "muted", location));
        if (entry.excerpt && (input.value || "pinned" in entry)) row.append(element("span", "muted", entry.excerpt));
        if ("pinned" in entry) row.addEventListener("contextmenu", event => {
          void popupMenu(event, [
            { label: t("全局置顶"), checked: entry.pinned, run: async () => {
              await api.pinActiveNote({ id: entry.id, pinned: !entry.pinned });
              await load();
            } },
            { label: t("AI 智能归档"), run: () => {
              close();
              return api.workspaceRequest({ action: "file", id: entry.id });
            } },
            { label: t("以全局浮窗打开"), run: () => api.floatNote({ id: entry.id, standalone: true }) },
            null,
            { label: t("移到{trash}…", { trash: desktopPlatform.trash }), run: async () => {
              await trashNote(entry.title, () => entry.id);
              await load();
            } },
          ]);
        });
      }
    }
    if (!source) {
      row.id = `${prefix}-option-` + ("run" in entry ? `command-${index}` : entry.id ?? `file-${index}`);
      row.tabIndex = -1;
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", "false");
    }
    parent.append(row);
    rows.push(row);
  }

  function appendPage(result: SearchPage<SearchHit> | { items: Entry[]; more: boolean }) {
    const append = (parent: HTMLElement, entry: Entry) => {
      const key = entryKey(entry);
      if (loadedIds.has(key)) return;
      loadedIds.add(key);
      records.push(entry);
      appendRow(parent, entry);
    };
    if ("items" in result) {
      for (const card of result.items) append(list, card);
      return;
    }
    const labels = filter === "notes"
      ? { current: localized("桌面全局便签"), attached: localized("已贴靠到应用"), documents: localized("未归档") }
      : { current: localized("当前窗口"), attached: () => host === null ? t("已贴靠的便签") : t("其他应用的便签"), documents: localized("文档") };
    for (const key of ["current", "attached", "documents"] as const) {
      const cards = result[key].filter(card => !loadedIds.has(hitKey(card)));
      if (!cards.length) continue;
      let items = sections.get(key);
      if (!items) {
        const group = element("div", "note-search-group");
        group.setAttribute("role", "group");
        bindLabel(group, "aria-label", labels[key]);
        items = element("div", "note-search-items");
        group.append(element("h3", "note-search-heading", labels[key]), items);
        sections.set(key, items);
        list.append(group);
      }
      for (const card of cards) append(items, card);
    }
  }

  function load(append = false): Promise<void> {
    if (disposed || browser.hidden) return Promise.resolve();
    const query = input.value;
    const palette = isCommandQuery() ? commands : undefined;
    const target = append ? page + 1 : 0;
    if (pending?.query === query) {
      if (pending.page === target) return pending.work;
      if (append) {
        const version = intent;
        return pending.work.then(() => { if (version === intent && page < target) return load(true); });
      }
    }
    if (append && (!more || displayedQuery !== query)) return Promise.resolve();
    const ticket = ++serial;
    if (!append) search = undefined;
    const commandQuery = query.slice(1).trim().toLocaleLowerCase();
    const fetch = palette ? async () => ({ items: palette.filter(command =>
      message(command.label).toLocaleLowerCase().includes(commandQuery)), more: false })
      : source
      ? (index: number) => notes.list(query, index * 40, source)
      : (search ??= documentSearch(query, host, filter));
    const work = (async () => {
      // A background refresh must not discard the loaded extent or move keyboard focus.
      const last = !append && displayedQuery === query ? page : target;
      const batches = [];
      let index = target;
      for (;; index++) {
        const result = await fetch(index);
        if (disposed || ticket !== serial) return;
        batches.push(result);
        if (!result.more || index >= last) break;
      }
      const retained = displayedQuery === query && records[selected] ? entryKey(records[selected]) : undefined;
      const focused = list.contains(document.activeElement);
      const scroll = displayedQuery === query ? list.scrollTop : 0;
      if (!append) clearResults();
      for (const batch of batches) appendPage(batch);
      if (!records.length && !palette) {
        const empty = element("p", "muted", localized(query ? "没有匹配的便签或文档" : filter === "notes" ? "暂无便签" : "暂无文档"));
        empty.setAttribute("role", "status");
        list.append(empty);
      }
      page = index;
      more = batches[batches.length - 1].more;
      displayedQuery = query;
      select(Math.max(0, records.findIndex(entry => entryKey(entry) === retained)));
      if (!append) {
        list.scrollTop = scroll;
        if (focused) rows[selected]?.focus({ preventScroll: true });
      }
      if (source && more) list.append(sentinel);
      else sentinel.remove();
      if (more && list.clientHeight && list.scrollHeight <= list.clientHeight) requestAnimationFrame(nearEnd);
    })().finally(() => { if (ticket === serial) pending = undefined; });
    pending = { page: target, query, work };
    return work;
  }

  function nearEnd() {
    if (!source && more && list.clientHeight && list.scrollTop + list.clientHeight >= list.scrollHeight - 24) {
      void load(true).catch(report);
    }
  }
  // Source lists scroll with their enclosing tree. Observe the end in that viewport.
  const sentinel = element("div");
  sentinel.setAttribute("aria-hidden", "true");
  const intersection = source && new IntersectionObserver(entries => {
    if (entries.some(entry => entry.isIntersecting)) void load(true).catch(report);
  });
  if (intersection) intersection.observe(sentinel);
  list.addEventListener("scroll", nearEnd, { passive: true });
  const size = new ResizeObserver(nearEnd);
  size.observe(list);

  // Keep a fast "type, ↓, Return" sequence in order, including before the debounced query returns.
  function runWhenReady(action: () => unknown) {
    const version = intent;
    keyboard = keyboard.then(async () => {
      if (disposed || browser.hidden || intent !== version) return;
      if (displayedQuery !== input.value) { clearTimeout(timer); await load(); }
      if (!disposed && !browser.hidden && intent === version && displayedQuery === input.value) await action();
    }).catch(report);
    return keyboard;
  }

  function invalidate() {
    ++intent;
    ++serial;
    pending = undefined;
    search = undefined;
    displayedQuery = undefined;
    input.removeAttribute("aria-activedescendant");
    clearTimeout(timer);
  }

  function close() {
    if (!inline || browser.hidden) return;
    invalidate();
    browser.hidden = true;
    delete panel.dataset.windowShortcuts;
    clearResults();
    input.value = "";
    input.setAttribute("aria-expanded", "false");
    syncMode();
  }

  function syncMode() {
    const commandMode = isCommandQuery();
    if (!results || commandMode === panel.classList.contains("command-mode")) return;
    panel.classList.toggle("command-mode", commandMode);
    (commandMode ? browser : results).prepend(list);
    bindLabel(list, "aria-label", localized(commandMode ? "命令面板" : "搜索结果"));
  }

  function reveal() {
    if (!inline || !browser.hidden) return;
    browser.hidden = false;
    panel.dataset.windowShortcuts = "search";
    input.setAttribute("aria-expanded", "true");
    void load().catch(report);
  }

  const listeners = new AbortController();
  if (inline) {
    input.addEventListener("focus", reveal);
    input.addEventListener("click", reveal);
    document.addEventListener("pointerdown", event => {
      if (!browser.hidden && !panel.contains(event.target as Node)) close();
    }, { signal: listeners.signal });
  }

  function queryChanged() {
    const wasCommandMode = panel.classList.contains("command-mode");
    syncMode();
    invalidate();
    if (browser.hidden) return;
    if (isCommandQuery() || wasCommandMode) void load().catch(report);
    else timer = window.setTimeout(() => { void load().catch(report); }, 100);
  }
  input.addEventListener("input", queryChanged);

  panel.addEventListener("keydown", event => {
    if (event.defaultPrevented || event.isComposing || browser.hidden) return;
    if (placement && event.key === "Escape") {
      event.preventDefault();
      close();
      if (inline) input.blur();
      void Promise.resolve(dismiss?.()).catch(report);
      return;
    }
    if (event.target !== input && !list.contains(event.target as Node)) return;
    const digit = filter === "notes" && !isCommandQuery() && primaryPressed(event) && !event.shiftKey
      ? /^Digit([1-9])$/.exec(event.code) : null;
    if (digit) {
      const position = Number(digit[1]);
      // Leave the plain primary chord to the heading menu for levels 1–6.
      const needsAlt = !desktopPlatform.shortcutSymbols || position <= 6;
      if (event.altKey !== needsAlt) return;
      event.preventDefault();
      void runWhenReady(() => {
        const entry = records.filter(entry => "pinned" in entry)[position - 1];
        if (entry) return choose(entry);
      });
      return;
    }
    const modified = event.ctrlKey || event.altKey || event.metaKey || event.shiftKey;
    const alternateOpen = !source && !isCommandQuery() && !event.altKey &&
      (primaryPressed(event) || event.shiftKey && !event.metaKey && !event.ctrlKey);
    if (event.key === "Enter" && (alternateOpen || !modified && event.target === input)) {
      event.preventDefault();
      void runWhenReady(() => {
        const entry = records[selected];
        if (entry) return choose(entry, alternateOpen ? event.shiftKey ? "float" : "main" : undefined);
      });
    } else if (!modified && ["PageDown", "PageUp", "ArrowDown", "ArrowUp"].includes(event.key)) {
      event.preventDefault();
      const key = event.key;
      const version = intent;
      void runWhenReady(async () => {
        if (!rows.length) return;
        const forward = key === "ArrowDown" || key === "PageDown";
        const step = () => key.startsWith("Page")
          ? Math.max(0, Math.min(rows.length - 1, selected + (forward ? 1 : -1) *
            Math.max(1, Math.floor(list.clientHeight / (rows[selected].offsetHeight || 1)))))
          : (selected + (forward ? 1 : -1) + rows.length) % rows.length;
        if (more && forward && (key === "PageDown" ? step() === rows.length - 1 : step() <= selected)) await load(true);
        if (version !== intent || disposed || !rows.length) return;
        select(step(), true);
        if (event.target !== input) rows[selected].focus({ preventScroll: true });
      });
    }
  });
  panel.addEventListener("focusout", event => {
    if (!panel.contains(event.relatedTarget as Node | null)) {
      if (inline && event.relatedTarget) close();
    }
  });
  void load().catch(report);
  return {
    panel, input,
    focus({ commandMode = false } = {}) {
      if (commandMode !== isCommandQuery()) {
        input.value = commandMode ? ">" : "";
        queryChanged();
      }
      input.focus();
      reveal();
    },
    refresh: () => load(),
    setActive(id: NoteId) {
      active = id;
      for (const row of rows) {
        if (row.dataset.note === String(id)) row.setAttribute("aria-current", "true");
        else row.removeAttribute("aria-current");
      }
    },
    dispose: () => { disposed = true; listeners.abort(); size.disconnect(); intersection?.disconnect(); invalidate(); },
  };
}
