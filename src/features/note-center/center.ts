import * as api from "../../api";
import { commands } from "../../desktop/shortcuts";
import { noteList, type SearchCommand } from "../note-list/list";

interface CenterActions {
  command: (id: string) => unknown;
  file: () => unknown;
  terminal: () => unknown;
}
export function noteCenter(
  host: number | null,
  actions: CenterActions,
  dismiss: () => unknown,
  { onChoose = id => api.locate({ id }), placement }:
    { onChoose?: Parameters<typeof noteList>[0]; placement?: "inline" | "popover" } = {},
) {
  const rows: SearchCommand[] = [
    { label: "新建全局便签", run: () => api.newGlobalNote() },
    { label: "靠边收起", run: () => api.shortcut({ action: "dock" }) },
    { label: "切换浅色外观", run: () => api.paletteTheme({ dark: false }) },
    { label: "切换深色外观", run: () => api.paletteTheme({ dark: true }) },
    { label: "打开设置", run: () => api.showSettings() },
    { label: "AI 智能归档", run: actions.file },
    { label: "打开当前位置的终端", run: actions.terminal },
    ...commands
      .filter((row) => row.editor && row.id !== "command.palette")
      .map((row) => ({
        label: row.label,
        run: () => actions.command(row.id),
      })),
  ];
  return noteList(onChoose, { host, commands: rows, placement, dismiss });
}

export function openCommandPalette(actions: CenterActions) {
  if (document.querySelector(".quick-input-popup:popover-open, dialog[open]")) return;
  const { panel: popup, input, dispose, focus } = noteCenter(null, actions,
    () => popup.hidePopover(), { placement: "popover" });
  popup.classList.add("quick-input-popup");
  popup.popover = "auto";
  popup.dataset.windowShortcuts = "search";
  input.autofocus = true;
  popup.addEventListener("toggle", () => {
    if (popup.matches(":popover-open")) return;
    dispose();
    popup.remove();
  });
  document.body.append(popup);
  popup.showPopover();
  focus({ commandMode: true });
}
