import { onDesktopEvent, events } from "../api/events";
import * as api from "../api";
import type { Status } from "../api/settings";
import { version } from "../../package.json";
import { bindLabel, localized, t } from "../i18n";
import { button, element, report } from "../ui/dom";
import { helpTip, withHelp } from "../ui/help-tip";
import { environment } from "./environment";



export async function watchUpdates(receive: (status: Status) => void) {
  if (!environment.updatesEnabled) { receive({ kind: "manual" }); return; }
  let changed = false;
  await onDesktopEvent(events.updateStatus, ({ payload }) => { changed = true; receive(payload); });
  const status = await api.readUpdate();
  if (!changed) receive(status);
}

export function mountUpdateSettings(panel: HTMLElement) {
  const group = element("section", "settings-group settings-update");
  const current = element("p", undefined, () => t("当前版本 {version}", { version }));
  const status = element("p", "settings-detail");
  status.setAttribute("role", "status");
  const check = button(localized("检查更新"), () => api.checkUpdate());
  const install = button(localized("安装更新并重启"), () => api.installUpdate(), "primary");
  install.hidden = true;
  const actions = element("div", "settings-field-controls");
  actions.append(check, install);
  group.append(withHelp(current, helpTip(localized("查看软件更新说明"), environment.updatesEnabled
    ? localized("发现更新后，点击「安装更新并重启」。下载并验证完成后，Jotiva 会先尝试保存打开的文档。")
    : localized("通过发行页下载新版本，或使用安装 Jotiva 时用的包管理器更新。"))), status, actions);
  panel.append(group);
  const messages = {
    idle: localized("启动时自动检查更新"), manual: localized("请从原安装渠道更新。"),
    checking: localized("正在检查更新…"), current: localized("已是最新版本"),
    downloading: localized("正在下载并验证更新…"), ready: localized("正在保存并关闭窗口…"),
  };
  void watchUpdates(value => {
    check.hidden = value.kind === "manual";
    check.disabled = ["checking", "downloading", "ready"].includes(value.kind);
    install.hidden = value.kind !== "available";
    const label = value.kind === "available" ? () => t("发现新版本 {version}", { version: value.version })
      : value.kind === "failed" ? () => t("更新失败：{message}", { message: value.message }) : messages[value.kind];
    bindLabel(status, "text", label);
  }).catch(report);
}
