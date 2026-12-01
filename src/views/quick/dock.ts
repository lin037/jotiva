import * as api from "../../api";
import { bindLabel, localized } from "../../i18n";
import { activeNotes, type Card, type QuickView } from "../../api";
import { iconButton } from "../../ui/chrome";
import { button, element, report } from "../../ui/dom";
import { fileName } from "../../features/document-bar/file-name";

const documentName = (card: Card) => fileName(card.file ?? card.archivePath ?? card.title);

export const restoreDock = () => api.shortcut({ action: "dock" });

function restoreDockButton() {
  return iconButton("expand", localized("展开全部便签"), localized("展开全部便签"), restoreDock);
}

export function createDock(otherPane: HTMLElement) {
  let dockTimer: number | undefined;
  return {
    clear: () => clearTimeout(dockTimer),
    async show(view: Extract<QuickView, {kind: "dock"}>, current: () => boolean) {
      const setDrawer = (expanded:boolean) => api.dockDrawer({expanded, epoch:view.epoch});
      if (!view.expanded) {
        const handle = button("", () => setDrawer(true), "dock-handle");
        bindLabel(handle, "aria-label", localized("展开"));
        if (view.hover) handle.onpointerenter = () => { dockTimer = window.setTimeout(() => void setDrawer(true).catch(report), 120); };
        handle.onpointerleave = () => clearTimeout(dockTimer);
        otherPane.replaceChildren(handle);
        return;
      }
      let cards = await activeNotes();
      if (!current()) return;
      const drawer = element("section", "dock-drawer");
      drawer.onpointerleave = () => { dockTimer = window.setTimeout(() => void setDrawer(false).catch(report), 300); };
      drawer.onpointerenter = () => clearTimeout(dockTimer);
      const input = element("input");
      input.type = "search";
      bindLabel(input, "placeholder", localized("搜索便签…"));
      const bar = element("header", "dock-tools");
      bar.append(input, iconButton("add", localized("新建全局便签"), localized("新建全局便签"), () => api.newGlobalNote()), restoreDockButton());
      const list = element("div", "note-rail");
      function draw() {
        list.replaceChildren();
        for (const current of [true,false]) {
          const filtered = cards.filter(({note,current:here}) => (current ? here : !note.attached) && (note.title + note.excerpt).toLocaleLowerCase().includes(input.value.toLocaleLowerCase()));
          if (!filtered.length) continue;
          list.append(element("h3", undefined, localized(current ? "当前应用的便签" : "全局便签")));
          for (const {note} of filtered) {
            const row = button("", () => api.locate({ id:note.id }), "note-rail-row");
            row.dataset.note = String(note.id);
            row.append(element("strong", undefined, documentName(note)), element("small", "muted", note.excerpt));
            list.append(row);
          }
        }
      }
      let request = 0;
      const refresh = async () => {
        const ticket = ++request;
        const fresh = await activeNotes();
        if (current() && ticket === request) { cards = fresh; draw(); }
      };
      input.oninput = draw;
      draw();
      drawer.append(bar, list); otherPane.replaceChildren(drawer);
      return refresh;
    },
  };
}
