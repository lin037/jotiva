import * as api from "../../api";
import type { NotePreferences, Section } from "../../api/settings";
import { field, select } from "./controls";
import { t, bindLabel, localized, message } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import { commands, fixedShortcuts, globalActions } from "../../desktop/shortcuts";
import { accessibilityHelp, watchAccessibility } from "../../desktop/window-access";
import { button, disclosureSummary, element } from "../../ui/dom";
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
  const noteDefaults: NotePreferences = {dockEdge:"right", close:"dismiss"};
  const notePrefs = () => bindings.preferences().notes ?? noteDefaults;
  const noteFields = element("section", "settings-group");
  async function saveNote(patch: Partial<NotePreferences>) {
    try { await bindings.persist({...bindings.preferences(), notes:{...notePrefs(), ...patch}}); }
    finally { refreshNotes(); }
  }
  const edge = select("dock-edge", [["right",localized("屏幕右侧")],["left",localized("屏幕左侧")]] as const, dockEdge => saveNote({dockEdge}));
  const closing = select("note-close", [["dismiss",localized("收起便签窗口（默认）")],["collapse",localized("折叠为小卡片留在桌面")]] as const, close => saveNote({close}));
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
      helpTip(localized("查看关闭便签窗口说明"), localized("收起后可通过查找重新打开便签。折叠后，便签会以小卡片留在桌面，可以点开继续编辑。"))),
  );

  const globalGroup = element("section", "settings-group");
  globalGroup.append(element("h2", undefined, localized("全局快捷键")));
  for (const [id, label] of globalActions) if (id !== "openWorkspace") globalGroup.append(bindings.createKeyField("global:" + id, label, true));
  const localGroup = element("section", "settings-group");
  localGroup.append(element("h2", undefined, localized("应用内快捷键")));
  for (const {id, label} of commands.filter(row => row.noteWindow)) localGroup.append(bindings.createKeyField(id, label, true));
  const fixed = element("details", "settings-group");
  fixed.append(disclosureSummary(localized("内置快捷键（只读）")));
  for (const row of fixedShortcuts.filter(row => "noteWindow" in row && row.noteWindow)) {
    fixed.append(field(() => message(row.label), element("kbd", "settings-key", row.key)));
  }
  page.append(noteFields, globalGroup, localGroup, fixed);

  return (id: Section) => {
    stopCheckingPermission?.();
    stopCheckingPermission = undefined;
    if (id !== "windows") return;
    bindings.showShortcutFeedback(globalGroup);
    if (desktopPlatform.usesAccessibilityPermission) {
      stopCheckingPermission = watchAccessibility(showPermission, error => { permission.textContent = String(error); });
    }
  };
}
