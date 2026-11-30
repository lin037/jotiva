import { invoke } from "@tauri-apps/api/core";
import { activeNotes, notes, type ActiveNote } from "../../desktop/ipc";
import type { NoteEditor } from "../../editor/note-editor";
import { bindLabel, localized } from "../../i18n";
import { button, element } from "../../ui/dom";

export function referencePanel(editor: () => NoteEditor | undefined) {
  const pane = element("aside", "reference-panel");
  pane.hidden = true;
  pane.id = "reference-notes";
  const filter = element("select");
  bindLabel(filter, "aria-label", localized("素材便签"));
  const list = element("div", "reference-cards");
  pane.append(element("h2", "outline-heading", localized("素材便签")), filter, list);

  const appName = ({ note }: ActiveNote) => note.source.split(" · ")[0];
  let items: ActiveNote[] = [];
  let epoch = 0;

  function draw() {
    list.replaceChildren();
    for (const item of items) {
      const { note } = item;
      const group = note.attached ? "app:" + appName(item) : "global";
      if (filter.value !== "all" && filter.value !== group) continue;

      const card = element("article", "reference-card");
      card.dataset.note = String(note.id);
      card.draggable = true;
      card.ondragstart = (event) => {
        if (!event.dataTransfer) return;
        event.dataTransfer.setData("application/x-jot-reference", String(note.id));
        event.dataTransfer.effectAllowed = "copy";
      };
      const actions = element("div", "card-tools");
      const insert = button(localized("插入正文"), async () => {
        const current = editor();
        if (!current) return;
        const content = await notes.read(note.id);
        if (editor() === current) current.insertReference(content.markdown);
      });
      insert.disabled = !editor();
      const float = button(localized("浮窗打开"), () =>
        invoke("float_note", { id: note.id, standalone: false }),
      );
      const archive = button(localized("归档"), async () => {
        await invoke("remove_reference", { id: note.id });
        await refresh();
      });
      actions.append(insert, float, archive);
      card.append(element("strong", undefined, note.title), element("p", "muted", note.excerpt), actions);
      list.append(card);
    }
  }

  filter.onchange = draw;
  async function refresh() {
    if (pane.hidden) return;
    const turn = ++epoch;
    const next = await activeNotes();
    if (turn !== epoch || pane.hidden) return;
    items = next;
    const selected = filter.value;
    const all = element("option", undefined, localized("全部"));
    all.value = "all";
    const global = element("option", undefined, localized("全局便签"));
    global.value = "global";
    filter.replaceChildren(all, global);
    for (const app of new Set(items.filter((item) => item.note.attached).map(appName))) {
      const option = element("option", undefined, app);
      option.value = "app:" + app;
      filter.append(option);
    }
    filter.value = [...filter.options].some((option) => option.value === selected) ? selected : "all";
    draw();
  }

  return {
    pane,
    refresh,
    toggle: async () => {
      pane.hidden = !pane.hidden;
      await refresh();
    },
  };
}
