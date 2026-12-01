import * as api from "../../api";
import { activeNotes, notes, type ActiveNote, type NoteId } from "../../api";
import { primaryPressed } from "../../desktop/platform";
import type { NoteEditor } from "../../editor/note-editor";
import { bindLabel, localized } from "../../i18n";
import { button, element, report } from "../../ui/dom";
import { iconButton } from "../../ui/chrome";

export function referencePanel(editor: () => NoteEditor | undefined, returnFocus: () => void) {
  const pane = element("section", "reference-panel");
  pane.hidden = true;
  pane.id = "reference-notes";
  pane.setAttribute("role", "region");
  bindLabel(pane, "aria-label", localized("素材便签"));
  const search = element("input");
  search.type = "search";
  bindLabel(search, "placeholder", localized("搜索素材…"));
  bindLabel(search, "aria-label", localized("搜索素材…"));
  const filter = element("select");
  bindLabel(filter, "aria-label", localized("来源"));
  const list = element("div", "reference-cards");
  list.id = "reference-options";
  list.tabIndex = 0;
  list.setAttribute("role", "listbox");
  bindLabel(list, "aria-label", localized("素材便签"));
  const empty = element("p", "muted", localized("没有匹配的素材"));
  const actions = element("div", "reference-actions");
  const appName = ({note}: ActiveNote) => note.source.split(" · ")[0];
  let items: ActiveNote[] = [], visible: ActiveNote[] = [];
  let selected: NoteId | undefined;
  let epoch = 0;

  async function insert(keepFocus = false) {
    const current = editor(), id = selected;
    if (!current?.canInsertReference || id === undefined) return;
    const content = await notes.read(id);
    if (editor() !== current || pane.hidden || !current.canInsertReference) return;
    current.insertReference(content.markdown);
    if (keepFocus) search.focus();
  }

  const paste = button(localized("插入正文"), () => insert(), "reference-insert", localized("↑↓ 选择 · ↵ 插入 · Esc 返回"));
  const float = iconButton("open", localized("浮窗打开"), localized("浮窗打开"), () => selected !== undefined && api.floatNote({id:selected, standalone:false}));
  const remove = iconButton("collapse", localized("收起浮窗"), localized("收起浮窗"), async () => {
    if (selected === undefined) return;
    await api.removeReference({id:selected});
    await refresh();
    list.focus();
  });
  actions.append(paste, float, remove);
  const filters = element("div", "reference-filters");
  filters.append(search, filter);
  pane.append(filters, list, empty, actions);

  function select(id?: NoteId) {
    selected = id;
    for (const row of list.children) row.setAttribute("aria-selected", String(row.id === "reference-" + id));
    if (id === undefined) list.removeAttribute("aria-activedescendant");
    else list.setAttribute("aria-activedescendant", "reference-" + id);
    paste.disabled = id === undefined || !editor()?.canInsertReference;
    float.disabled = remove.disabled = id === undefined;
    const attached = visible.find(item => item.note.id === id)?.note.attached;
    const label = localized(attached ? "解除贴靠并收起" : "收起浮窗");
    bindLabel(remove, "aria-label", label);
    bindLabel(remove, "data-tip", label);
    actions.hidden = id === undefined;
  }

  function draw() {
    const query = search.value.trim().toLocaleLowerCase();
    const previousIndex = visible.findIndex(item => item.note.id === selected);
    visible = items.filter(item => {
      const {note} = item;
      const group = note.attached ? "app:" + appName(item) : "global";
      return (filter.value === "all" || filter.value === group)
        && [note.title, note.excerpt, note.source].some(text => text.toLocaleLowerCase().includes(query));
    });
    list.replaceChildren(...visible.map(item => {
      const {note} = item;
      const row = element("div", "reference-card");
      row.id = "reference-" + note.id;
      row.dataset.note = String(note.id);
      row.setAttribute("role", "option");
      row.draggable = true;
      row.ondragstart = event => {
        if (!event.dataTransfer) return;
        event.dataTransfer.setData("application/x-jot-reference", String(note.id));
        event.dataTransfer.effectAllowed = "copy";
      };
      row.onclick = () => { select(note.id); list.focus(); };
      row.append(element("strong", undefined, note.title), element("small", "muted",
        note.attached ? appName(item) : localized("全局便签")), element("p", "muted", note.excerpt));
      return row;
    }));
    empty.hidden = !!visible.length;
    select(visible.some(item => item.note.id === selected) ? selected
      : visible[Math.max(0, Math.min(previousIndex, visible.length - 1))]?.note.id);
  }

  pane.addEventListener("keydown", event => {
    if (event.isComposing || event.defaultPrevented || event.altKey || event.shiftKey) return;
    const primary = primaryPressed(event);
    if (event.key === "Escape" && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      event.stopPropagation();
      if (search.value) { search.value = ""; draw(); search.focus(); }
      else returnFocus();
      return;
    }
    if (event.target !== list && event.target !== search) return;
    if (event.key === "Enter" && (primary || (!event.ctrlKey && !event.metaKey))) {
      event.preventDefault();
      if (!event.repeat) void insert(primary).catch(report);
    } else if (!event.ctrlKey && !event.metaKey && visible.length && ["ArrowUp", "ArrowDown"].includes(event.key)) {
      event.preventDefault();
      const index = visible.findIndex(item => item.note.id === selected);
      select(visible[(index + (event.key === "ArrowUp" ? -1 : 1) + visible.length) % visible.length].note.id);
      list.focus();
      document.getElementById("reference-" + selected)?.scrollIntoView({block:"nearest"});
    }
  });
  filter.onchange = search.oninput = draw;
  async function refresh() {
    const turn = ++epoch;
    if (pane.hidden) return;
    const next = await activeNotes();
    if (turn !== epoch || pane.hidden) return;
    items = next;
    const value = filter.value;
    const all = element("option", undefined, localized("全部"));
    all.value = "all";
    const global = element("option", undefined, localized("全局便签"));
    global.value = "global";
    filter.replaceChildren(all, global);
    for (const app of new Set(items.filter(item => item.note.attached).map(appName))) {
      const option = element("option", undefined, app);
      option.value = "app:" + app;
      filter.append(option);
    }
    filter.value = [...filter.options].some(option => option.value === value) ? value : "all";
    draw();
  }

  return { pane, refresh, focus: () => search.focus(), updateActions: () => select(selected) };
}
