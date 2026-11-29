import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { notes, events, type Card } from "../../desktop/ipc";
import { bindWindowShortcuts } from "../../desktop/shortcuts";
import { localized, t } from "../../i18n";
import { element, report, root } from "../../ui/dom";
import { secondaryTitlebar } from "../../ui/titlebar";
import "./note-reference.css";

function referenceRow(initial: Card) {
  let card = initial;
  const row = element("article");
  const source = element("h2");
  const details = element("details");
  const summary = element("summary");
  const title = element("strong");
  const excerpt = element("span");
  const body = element("div", "reference-body");
  summary.append(title, excerpt);
  details.append(summary, body);
  row.append(source, details);
  let requested: number | undefined;
  async function read() {
    if (!details.open || requested === card.version) return;
    const version = requested = card.version;
    try {
      const note = await notes.read(card.id);
      if (requested === version) body.textContent = note.markdown;
    } catch (error) {
      if (requested === version) {
        requested = undefined;
        report(error);
      }
    }
  }
  details.ontoggle = () => { void read(); };
  return { row, update(next: Card, first: boolean) {
    card = next;
    source.hidden = !first;
    if (source.textContent !== card.source) source.textContent = card.source;
    if (title.textContent !== card.title) title.textContent = card.title;
    if (excerpt.textContent !== card.excerpt) excerpt.textContent = card.excerpt;
    void read();
  } };
}

export async function mount() {
  document.title = t("挂载便签参照");
  secondaryTitlebar(localized("挂载便签参照"));
  root.className = "note-reference";
  const list = element("main");
  const empty = element("p", "muted", localized("当前没有已挂载的便签"));
  empty.hidden = true;
  root.append(list, empty);
  const toggle = () => invoke("toggle_note_reference");
  bindWindowShortcuts({ noteReference: toggle }, toggle);

  const rows = new Map<number, ReturnType<typeof referenceRow>>();
  let revision = 0;
  async function refresh() {
    const request = ++revision;
    const groups = await invoke<Card[][]>("attached_note_groups");
    if (request !== revision) return;
    const present = new Set<number>();
    let previous: Element | null = null;
    for (const group of groups) {
      for (const [index, card] of group.entries()) {
        present.add(card.id);
        const item = rows.get(card.id) ?? referenceRow(card);
        rows.set(card.id, item);
        item.update(card, index === 0);
        const next: Element | null = previous ? previous.nextElementSibling : list.firstElementChild;
        if (item.row !== next) list.insertBefore(item.row, next);
        previous = item.row;
      }
    }
    for (const [id, item] of rows) {
      if (!present.has(id)) { item.row.remove(); rows.delete(id); }
    }
    empty.hidden = present.size > 0;
  }
  // Host changes target the workspace. Saves broadcast the same event to all targets.
  await listen(events.notesChanged, () => { void refresh().catch(report); }, { target: "main" });
  await refresh();
}
