import { loginStart, systemTray, type TrayStatus } from "../../api/settings";
import { bindLabel, localized, t } from "../../i18n";
import { button, element, report } from "../../ui/dom";
import { desktopPlatform } from "../../desktop/platform";
import { confirmDialog } from "../../ui/feedback";
import { helpTip } from "../../ui/help-tip";
import { field } from "./controls";
import type { mountShortcuts } from "./shortcuts";

export function mountStartup(page: HTMLElement, bindings: Awaited<ReturnType<typeof mountShortcuts>>) {
  const group = element("section", "settings-group");
  const login = element("input");
  login.type = "checkbox";
  login.id = "login-start";
  const status = element("span", "muted");
  status.setAttribute("role", "status");
  let tray: TrayStatus | undefined;
  const restore = button("", () => refreshTray(tray === "missing" || !desktopPlatform.menuBarTray));
  const hint = element("p", "settings-detail muted");
  hint.hidden = true;
  const error = element("p", "settings-detail");
  error.setAttribute("role", "alert");
  const retry = button(localized("重试登录项"), () => refreshLogin());
  group.append(
    field(localized("登录系统后自动启动"), login, login.id,
      helpTip(localized("查看启动说明"), localized("登录后在后台运行，打开工作区时再创建窗口。"))),
    error, retry,
  );
  const hideDock = element("input");
  hideDock.type = "checkbox";
  hideDock.id = "hide-dock-when-closed";
  function updateDockControl() {
    hideDock.checked = !!bindings.preferences().hideDockWhenClosed;
    hideDock.disabled = tray !== "available" && !hideDock.checked;
  }
  updateDockControl();
  if (desktopPlatform.menuBarTray) {
    const icon = element("span", "settings-tray-icon");
    icon.setAttribute("aria-hidden", "true");
    group.append(
      field(localized("菜单栏图标"), [icon, status, restore], undefined,
        helpTip(localized("查看菜单栏操作"), localized("点按图标打开工作区，右键显示菜单。按住 ⌘ 拖移可调整位置。"))),
      hint,
      field(localized("关闭最后一个窗口后隐藏程序坞图标"), hideDock, hideDock.id),
    );
    hideDock.addEventListener("change", () => { void changeDockMode(hideDock.checked).catch(report); });
  } else {
    group.append(field(localized("系统托盘"), [status, restore]));
  }

  async function changeDockMode(enabled: boolean) {
    updateDockControl();
    if (enabled && !await confirmDialog(t("能看到顶部菜单栏中的 Jotiva 图标吗？"), t("已看到，开启"), {
      detail: t("确认能从菜单栏重新打开工作区后再开启。"),
      cancelLabel: t("保留程序坞图标"),
    })) return;
    if (enabled && tray !== "available") return;
    await bindings.persist({...bindings.preferences(), hideDockWhenClosed:enabled});
    updateDockControl();
  }

  const keys = element("section", "settings-group");
  keys.append(element("h2", undefined, localized("全局快捷键")),
    bindings.createKeyField("global:openWorkspace", "打开工作区", true));
  page.append(group, keys);

  let pending = false;
  async function refreshLogin(enabled: boolean | null = null) {
    if (pending) return;
    pending = login.disabled = true;
    error.hidden = retry.hidden = true;
    try {
      login.checked = await loginStart(enabled);
      login.indeterminate = false;
      if (enabled !== null && enabled !== login.checked) {
        error.textContent = t("登录项未生效，请检查系统设置。");
        error.hidden = false;
      }
    } catch (reason) {
      login.indeterminate = true;
      error.textContent = String(reason);
      error.hidden = retry.hidden = false;
    } finally {
      pending = false;
      login.disabled = login.indeterminate;
    }
  }

  async function refreshTray(rebuild = false) {
    if (restore.disabled) return;
    restore.disabled = true;
    try {
      tray = await systemTray(rebuild);
      const labels = {
        available: localized("已注册"), missing: localized("未注册"),
        hidden: localized("暂不可用"), crowded: localized("空间不足"),
      };
      bindLabel(status, "text", labels[tray]);
      hint.hidden = tray !== "crowded" && tray !== "hidden";
      if (!hint.hidden) {
        bindLabel(hint, "text", tray === "crowded"
          ? localized("已保留程序坞图标。请在「系统设置 → 菜单栏」减少其他图标。")
          : localized("请在「系统设置 → 菜单栏」允许显示 Jotiva。"));
      }
    } catch (reason) {
      tray = undefined;
      hint.hidden = true;
      bindLabel(status, "text", String(reason));
    } finally {
      bindLabel(restore, "text", tray === "missing" || !desktopPlatform.menuBarTray
        ? localized("重建图标") : localized("重新检查"));
      updateDockControl();
      restore.disabled = false;
    }
  }

  function refresh() {
    void refreshLogin();
    void refreshTray();
  }
  login.addEventListener("change", () => { void refreshLogin(login.checked); });
  return (active: boolean) => {
    if (active) {
      bindings.showShortcutFeedback(keys);
      refresh();
      window.addEventListener("focus", refresh);
    } else {
      window.removeEventListener("focus", refresh);
    }
  };
}
