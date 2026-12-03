import * as api from "../../api";
import { bindLabel, localized } from "../../i18n";
import { titlebar as configureTitlebar } from "../../desktop/titlebar";
import { iconButton } from "../../ui/chrome";
import { button, element, report } from "../../ui/dom";
import { fileName } from "../../features/document-bar/file-name";

export const restoreDock = () => api.shortcut({ action: "dock" });

export async function showDock(otherPane: HTMLElement, current: () => boolean) {
  let cards = await api.activeNotes();
  if (!current()) return;

  const drawer = element("section", "dock-drawer");
  const header = element("header", "quick-titlebar jot-titlebar dock-header");
  const createLabel = localized("新建全局便签");
  const restoreLabel = localized("展开全部便签");
  header.append(
    element("span", "quick-title", localized("便签抽屉")),
    iconButton("add", createLabel, createLabel, () => api.newGlobalNote()),
    iconButton("expand", restoreLabel, restoreLabel, restoreDock),
  );
  configureTitlebar(header, true);

  const search = element("div", "dock-search");
  const input = element("input");
  input.type = "search";
  bindLabel(input, "placeholder", localized("搜索便签…"));
  bindLabel(input, "aria-label", localized("搜索便签…"));
  search.append(input);

  const list = element("div", "note-rail");
  list.id = "dock-notes";
  list.setAttribute("role", "listbox");
  bindLabel(list, "aria-label", localized("便签抽屉"));
  input.setAttribute("aria-controls", list.id);
  const empty = element("p", "dock-empty muted");
  empty.setAttribute("role", "status");

  let rows: HTMLButtonElement[] = [];
  let selected = -1;
  function select(index: number, scroll = false) {
    selected = index;
    for (const [i, row] of rows.entries()) {
      row.classList.toggle("is-selected", i === selected);
      row.setAttribute("aria-selected", String(i === selected));
    }
    const row = rows[selected];
    if (row) {
      input.setAttribute("aria-activedescendant", row.id);
      if (scroll) row.scrollIntoView({ block: "nearest" });
    } else input.removeAttribute("aria-activedescendant");
  }

  function draw(keepSelection = false) {
    const previous = keepSelection ? rows[selected]?.id : undefined;
    const query = input.value.trim().toLocaleLowerCase();
    const groups = [
      { id: "current", label: localized("当前应用的便签"), cards: cards.filter(item => item.current) },
      { id: "global", label: localized("全局便签"), cards: cards.filter(item => !item.note.attached) },
    ];
    list.replaceChildren();
    rows = [];
    for (const group of groups) {
      const section = element("div", "dock-note-group");
      section.setAttribute("role", "group");
      const title = element("h3", undefined, group.label);
      title.id = "dock-group-" + group.id;
      section.setAttribute("aria-labelledby", title.id);
      section.append(title);
      for (const {note} of group.cards) {
        const name = fileName(note.file ?? note.archivePath ?? note.title);
        if (query && ![name, note.title, note.excerpt].some(value => value.toLocaleLowerCase().includes(query))) continue;
        const index = rows.length;
        const row = button("", () => {
          select(index);
          return api.locate({ id: note.id });
        }, "note-rail-row");
        row.id = `dock-${group.id}-${note.id}`;
        row.dataset.note = String(note.id);
        row.tabIndex = -1;
        row.setAttribute("role", "option");
        row.append(
          element("strong", "dock-row-title", name),
          element("small", "dock-row-excerpt muted", note.excerpt || localized("暂无正文")),
        );
        rows.push(row);
        section.append(row);
      }
      if (section.childElementCount > 1) list.append(section);
    }
    if (!rows.length) {
      bindLabel(empty, "text", localized(groups.some(group => group.cards.length) ? "没有匹配的便签" : "暂无正在使用的便签"));
      list.append(empty);
    }
    const index = rows.findIndex(row => row.id === previous);
    select(rows.length ? Math.max(0, index) : -1);
  }

  input.addEventListener("input", () => draw());
  drawer.addEventListener("keydown", event => {
    if (!current() || event.defaultPrevented || event.isComposing ||
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (!rows.length) return;
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      select((selected + step + rows.length) % rows.length, true);
    } else if (event.key === "Enter" && !header.contains(event.target as Node)) {
      event.preventDefault();
      if (!event.repeat) rows[selected]?.click();
    } else if (event.key === "Escape") {
      event.preventDefault();
      if (event.repeat) return;
      if (input.value) {
        input.value = "";
        draw();
      } else void restoreDock().catch(report);
    }
  });

  draw();
  drawer.append(header, search, list);
  otherPane.replaceChildren(drawer);
  input.focus({ preventScroll: true });

  let request = 0;
  return async () => {
    const ticket = ++request;
    const fresh = await api.activeNotes();
    if (current() && ticket === request) {
      cards = fresh;
      draw(true);
    }
  };
}
