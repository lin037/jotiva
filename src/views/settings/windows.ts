import * as api from "../../api";
import type { Section } from "../../api/settings";
import { field, select } from "./controls";
import { t, bindLabel, localized } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import type { NotePreferences } from "../../api/settings";
import { accessibilityHelp, watchAccessibility } from "../../desktop/window-access";
import { button, element, report } from "../../ui/dom";

import type { mountShortcuts } from "./shortcuts";
export function mountWindows(page: HTMLElement, trusted: boolean, bindings: Awaited<ReturnType<typeof mountShortcuts>>) {
  const permission = element("p", "settings-detail muted");
  permission.setAttribute("role", "status");
  const authorization = element("section", "settings-group");
  const help = accessibilityHelp();
  const requestAccess = button(localized("授权辅助功能…"), () => api.requestAccessibility());
  authorization.append(
    element("h2", undefined, localized("macOS 辅助功能")),
    element("p", "settings-detail", localized("授权后，你可以把便签贴靠在任意软件旁，切回该软件时便签会自动出现。")),
    permission, requestAccess, help,
  );
  if (desktopPlatform.usesAccessibilityPermission) page.append(authorization);
  else page.append(element("p","settings-detail",() => desktopPlatform.hostWindows ? t("可以在窗口列表中选择要关联的应用窗口。") : t("当前桌面支持全局便签。")));

  let stopCheckingPermission: (() => void) | undefined;
  function showPermission(trusted: boolean) {
    bindLabel(permission, "text", () => trusted ? t("✓ 已开启辅助功能权限（支持将便签贴靠到其他软件）") : t("当前运行的 Jotiva 尚未获得授权"));
    for (const item of authorization.children) if (item instanceof HTMLElement && item !== permission) item.hidden = trusted;
    permission.classList.toggle("permission-enabled", trusted);
  }
  showPermission(trusted);
  const notePage = page;
  const noteDefaults: NotePreferences = {capture:"global", dockEdge:"right", dockHoverExpand:true, close:"dismiss"};
  const notePrefs = () => bindings.preferences().notes ?? noteDefaults;
  const noteFields = element("section", "settings-group");
  async function saveNote(patch: Partial<NotePreferences>) {
    noteFields.inert = true;
    try { await bindings.persist({...bindings.preferences(), notes:{...notePrefs(), ...patch}}); }
    finally { noteFields.inert = false; refreshNotes(); }
  }
  const capture = select("note-capture", [["global", localized("创建全局便签（推荐，切换软件不消失）")], ["attach_current", localized("自动贴靠到当前正在使用的软件")]] as const, capture => saveNote({capture}));
  const edge = select("dock-edge", [["right",localized("屏幕右侧")],["left",localized("屏幕左侧")]] as const, dockEdge => saveNote({dockEdge}));
  const hover = element("input");
  hover.type = "checkbox"; hover.id = "dock-hover";
  hover.addEventListener("change", () => { void saveNote({dockHoverExpand:hover.checked}).catch(report); });
  const closing = select("note-close", [["dismiss",localized("收起到收件箱（默认）")],["collapse",localized("折叠为小卡片留在桌面")]] as const, close => saveNote({close}));
  function refreshNotes() {
    const prefs = notePrefs();
    capture.value = prefs.capture; edge.value = prefs.dockEdge; hover.checked = prefs.dockHoverExpand; closing.value = prefs.close;
  }
  refreshNotes();
  noteFields.append(field(localized("按快捷键新建便签时"),capture,capture.id), field(localized("靠边收起的位置"),edge,edge.id),
    field(localized("鼠标移到屏幕边缘时自动展开便签抽屉"),hover,hover.id), field(localized("关闭便签窗口时"),closing,closing.id));
  notePage.append(noteFields);

  return (id: Section) => {
    stopCheckingPermission?.();
    stopCheckingPermission = undefined;
    if (id === "windows" && desktopPlatform.usesAccessibilityPermission) {
      stopCheckingPermission = watchAccessibility(showPermission, error => { permission.textContent = String(error); });
    }
  };
}
