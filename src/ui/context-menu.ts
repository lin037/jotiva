import { desktopPlatform } from "../desktop/platform";
import { Menu } from "@tauri-apps/api/menu";
import { LogicalPosition } from "@tauri-apps/api/dpi";
import { invoke } from "@tauri-apps/api/core";
import { clearError, report } from "./dom";

export type MenuAction = { label: string; checked?: boolean; run: () => unknown };

export async function popupMenu(event: MouseEvent, items: (MenuAction | null)[], trigger = event.currentTarget) {
  event.preventDefault();
  event.stopPropagation();
  clearError();
  try {
    const anchor = event.detail === 0 && event.clientX === 0 && event.clientY === 0 && trigger instanceof Element
      ? trigger.getBoundingClientRect() : undefined;
    if (!desktopPlatform.nativePopup) {
      const menu = await Menu.new({items: items.map(item => item ? {
        text: item.label, ...(item.checked === undefined ? {} : { checked: item.checked }), action: () => { void Promise.resolve().then(item.run).catch(report); },
      } : {item: "Separator"})});
      try { await menu.popup(new LogicalPosition(anchor?.left ?? event.clientX, anchor?.bottom ?? event.clientY)); }
      finally { await menu.close(); }
      return;
    }
    const selected = await invoke<number | null>("context_menu", {
      checkedIndex: items.findIndex(item => item?.checked),
      labels: items.map(item => item?.label ?? null),
      x: anchor?.left ?? event.clientX,
      y: anchor?.bottom ?? event.clientY,
    });
    if (selected !== null) await items[selected]?.run();
  } catch (error) {
    report(error);
  }
}

export function copyText(text: string) {
  return desktopPlatform.nativePasteboard ? invoke<void>("copy_text", { text }) : navigator.clipboard.writeText(text);
}
