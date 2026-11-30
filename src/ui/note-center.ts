import { invoke } from "@tauri-apps/api/core";
import { commands } from "../desktop/shortcuts";
import { type ActiveNote } from "../desktop/ipc";
import { desktopPlatform, primaryPressed } from "../desktop/platform";
import { localized, message, t } from "../i18n";
import { button, element, report } from "./dom";
import { iconButton } from "./chrome";
import { noteList } from "./note-list";
import { fileDialog } from "./file-dialog";

export interface CenterActions {
  command: (id: string) => unknown;
  file: () => unknown;
  terminal: () => unknown;
}
export function noteCenter(
  host: number | null,
  actions: CenterActions,
  close: () => unknown,
  commandMode = false,
) {
  const search = noteList((id) => invoke("locate", { id }), { host, spotlight: true });
  const { panel, input } = search;
  panel.classList.add("spotlight");
  const commandList = element("div", "command-results");
  commandList.setAttribute("role", "listbox");
  const rows = [
    { label: "新建全局便签", run: () => invoke("new_global_note") },
    { label: "靠边收起", run: () => invoke("shortcut", { action: "dock" }) },
    { label: "便签总览", run: () => invoke("show_find", { tiled: true }) },
    { label: "切换浅色外观", run: () => invoke("palette_theme", { dark: false }) },
    { label: "切换深色外观", run: () => invoke("palette_theme", { dark: true }) },
    { label: "打开设置", run: () => invoke("show_settings") },
    { label: "AI 智能归档", run: actions.file },
    { label: "打开当前位置的终端", run: actions.terminal },
    ...commands
      .filter((row) => row.editor && row.id !== "command.palette")
      .map((row) => ({
        label: row.label,
        run: () => actions.command(row.id),
      })),
  ];
  let selected = 0;
  let matches = rows;
  const run = async (index: number) => {
    const match = matches[index];
    if (match) {
      await close();
      await match.run();
    }
  };
  const draw = () => {
    const enabled = input.value.startsWith(">");
    panel.classList.toggle("command-mode", enabled);
    commandList.hidden = !enabled;
    if (!enabled) return;
    const query = input.value.slice(1).trim().toLocaleLowerCase();
    matches = rows.filter((row) => message(row.label).toLocaleLowerCase().includes(query));
    selected = 0;
    commandList.replaceChildren(
      ...matches.map((row, index) => {
        const item = button(
          () => message(row.label),
          () => run(index),
          "note-row",
        );
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", String(index === selected));
        return item;
      }),
    );
  };
  input.addEventListener("input", draw);
  input.addEventListener("keydown", (event) => {
    if (event.isComposing || !input.value.startsWith(">") || !matches.length) return;
    if (!["ArrowDown", "ArrowUp", "Enter"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") {
      void run(selected).catch(report);
      return;
    }
    commandList.children[selected]?.setAttribute("aria-selected", "false");
    selected = (selected + (event.key === "ArrowDown" ? 1 : -1) + matches.length) % matches.length;
    commandList.children[selected].setAttribute("aria-selected", "true");
    commandList.children[selected].scrollIntoView({ block: "nearest" });
  });
  panel.insertBefore(commandList, panel.lastElementChild);
  if (commandMode) input.value = ">";
  draw();
  return { panel, focus: search.focus, dispose: search.dispose, refresh: search.refresh };
}

export function openCenter(actions: CenterActions, commandMode = false) {
  const dialog = element("dialog", "sheet jot-dialog spotlight-dialog");
  const center = noteCenter(null, actions, () => dialog.close(), commandMode);
  dialog.append(center.panel);
  dialog.addEventListener(
    "close",
    () => {
      center.dispose();
      dialog.remove();
    },
    { once: true },
  );
  document.body.append(dialog);
  dialog.showModal();
  center.focus();
}

export function overview() {
  const panel = element("section", "overview-panel");
  const groups = element("div", "results");
  panel.append(
    element("h1", undefined, localized("便签总览")),
    groups,
    element("footer", "center-footer", localized("按住 ⌘ + 数字 1–9 快速打开前 9 张便签")),
  );
  let ordered: number[] = [];
  let revision = 0;
  async function refresh() {
    const ticket = ++revision;
    const items = await invoke<ActiveNote[]>("overview_notes");
    if (ticket !== revision) return;
    ordered = [];
    groups.replaceChildren();
    for (const attached of [false, true]) {
      const cards = items.filter(({ note }) => note.attached === attached);
      if (!cards.length) continue;
      const grid = element("div", "note-grid");
      groups.append(
        element("h2", "note-search-heading", localized(attached ? "已贴靠到应用" : "全局便签")),
        grid,
      );
      for (const { note, pinned } of cards) {
        ordered.push(note.id);
        const card = element("article", "overview-card");
        const open = button("", () => invoke("locate", { id: note.id }), "note-row");
        open.append(element("strong", undefined, note.title), element("span", "muted", note.excerpt));
        const tools = element("div", "card-tools");
        const pin = iconButton("pin", localized("全局置顶"), localized("全局置顶"), async () => {
          await invoke("overview_pin", { id: note.id, pinned: !pinned });
          await refresh();
        });
        pin.setAttribute("aria-pressed", String(pinned));
        tools.append(
          pin,
          iconButton("folder", localized("AI 智能归档"), localized("AI 智能归档"), () =>
            invoke("workspace_request", { action: "file", id: note.id }),
          ),
          iconButton("open", localized("以全局浮窗打开"), localized("以全局浮窗打开"), () =>
            invoke("float_note", { id: note.id, standalone: true }),
          ),
          iconButton("trash", localized("移到废纸篓"), localized("移到废纸篓"), async () => {
            const trash = desktopPlatform.trash;
            if (
              (await fileDialog(
                t("将“{name}”移到{trash}？", { name: note.title, trash }),
                t("移到{trash}", { trash }),
              )) === undefined
            )
              return;
            await invoke("note_action", { id: note.id, action: { kind: "trash" } });
            await refresh();
          }),
        );
        card.append(open, tools);
        grid.append(card);
      }
    }
  }
  panel.tabIndex = -1;
  panel.onkeydown = (event) => {
    const digit = /^Digit([1-9])$/.exec(event.code);
    if (primaryPressed(event) && digit && !event.altKey && !event.shiftKey) {
      event.preventDefault();
      const id = ordered[Number(digit[1]) - 1];
      if (id !== undefined) void invoke("locate", { id }).catch(report);
    } else if (["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight"].includes(event.key)) {
      const rows = [...groups.querySelectorAll<HTMLButtonElement>(".note-row")];
      if (!rows.length) return;
      event.preventDefault();
      const current = rows.indexOf(document.activeElement as HTMLButtonElement);
      const columns = rows[current]?.closest(".note-grid")?.getBoundingClientRect().width ?? 0;
      const step =
        event.key === "ArrowUp" || event.key === "ArrowDown"
          ? Math.max(1, Math.round(columns / (rows[current]?.offsetWidth || 1)))
          : 1;
      const forward = event.key === "ArrowRight" || event.key === "ArrowDown";
      const distance = step % rows.length;
      rows[
        current < 0 ? 0 : (current + (forward ? distance : -distance) + rows.length) % rows.length
      ]?.focus();
    }
  };
  void refresh().catch(report);
  return {
    panel,
    focus: () => panel.focus(),
    refresh,
    dispose: () => {
      ++revision;
    },
  };
}
