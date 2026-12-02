import * as api from "../../api";
import type { NotePreferences, Section } from "../../api/settings";
import { field, select } from "./controls";
import { t, bindLabel, localized } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import { accessibilityHelp, watchAccessibility } from "../../desktop/window-access";
import { button, element } from "../../ui/dom";
import { helpTip, withHelp } from "../../ui/help-tip";

import type { mountShortcuts } from "./shortcuts";
export function mountWindows(page: HTMLElement, trusted: boolean, bindings: Awaited<ReturnType<typeof mountShortcuts>>) {
  const permission = element("p", "settings-detail muted");
  permission.setAttribute("role", "status");
  const authorization = element("section", "settings-group");
  const help = accessibilityHelp();
  const requestAccess = button(localized("授权辅助功能…"), () => api.requestAccessibility());
  authorization.append(
    withHelp(element("h2", undefined, localized("macOS 辅助功能")),
      helpTip(localized("查看辅助功能权限说明"), localized("授权后，你可以把便签贴靠在任意软件旁，切回该软件时便签会自动出现。"))),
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
  const shortcutGroup = element("section", "settings-group");
  shortcutGroup.append(
    element("h2", undefined, localized("便签快捷键")),
    bindings.createKeyField("global:quick", "新建全局便签"),
    bindings.createKeyField("global:standalone", "为当前应用新建贴靠便签"),
    bindings.createKeyField("global:dock", "靠边收起 / 展开"),
    bindings.createKeyField("global:focusNote", "切到当前应用的便签"),
  );
  const showShortcutFeedback = bindings.mountFeedback(shortcutGroup);
  page.append(shortcutGroup);

  const noteDefaults: NotePreferences = {dockEdge:"right", close:"dismiss"};
  const notePrefs = () => bindings.preferences().notes ?? noteDefaults;
  const noteFields = element("section", "settings-group");
  async function saveNote(patch: Partial<NotePreferences>) {
    try { await bindings.persist({...bindings.preferences(), notes:{...notePrefs(), ...patch}}); }
    finally { refreshNotes(); }
  }
  const edge = select("dock-edge", [["right",localized("屏幕右侧")],["left",localized("屏幕左侧")]] as const, dockEdge => saveNote({dockEdge}));
  const closing = select("note-close", [["dismiss",localized("收起到收件箱（默认）")],["collapse",localized("折叠为小卡片留在桌面")]] as const, close => saveNote({close}));
  function refreshNotes() {
    const prefs = notePrefs();
    edge.value = prefs.dockEdge;
    closing.value = prefs.close;
  }
  refreshNotes();
  noteFields.append(
    element("h2", undefined, localized("窗口与抽屉")),
    field(localized("靠边抽屉的位置"), edge, edge.id),
    field(localized("关闭便签窗口时"), closing, closing.id,
      helpTip(localized("查看关闭便签窗口说明"), localized("选择收起时，可以从收件箱找回便签。选择折叠时，小卡片会留在桌面，可以点开继续编辑。"))),
  );
  page.append(noteFields);

  return (id: Section) => {
    stopCheckingPermission?.();
    stopCheckingPermission = undefined;
    if (id !== "windows") return;
    showShortcutFeedback();
    if (desktopPlatform.usesAccessibilityPermission) {
      stopCheckingPermission = watchAccessibility(showPermission, error => { permission.textContent = String(error); });
    }
  };
}
