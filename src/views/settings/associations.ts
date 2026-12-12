import { fileAssociations } from "../../api/settings";
import { environment } from "../../desktop/environment";
import { bindLabel, localized, t } from "../../i18n";
import { button, element } from "../../ui/dom";
import { confirmDialog } from "../../ui/feedback";
import { field } from "./controls";

export function mountAssociations(page: HTMLElement) {
  const section = element("section", "settings-group");
  const description = element("p", "settings-detail muted", localized("TXT 默认按原文编辑，可手动切换到 Markdown 预览。"));
  section.append(element("h2", undefined, localized("默认打开方式")), description);
  page.append(section);

  if (environment.os === "windows") {
    section.append(field(".md / .markdown / .txt", button(localized("打开系统默认应用…"), () => fileAssociations("system"))),
      element("p", "settings-detail muted", localized("在默认应用中搜索文件扩展名，逐项选择 Jotiva。")));
    return () => {};
  }

  const rows = element("div");
  const hint = element("p", "settings-detail muted", localized("请先安装 Jotiva 并从已安装的应用打开。"));
  const error = element("p", "settings-detail");
  error.setAttribute("role", "alert");
  const retry = button(localized("重新检查"), () => refresh());
  error.hidden = retry.hidden = hint.hidden = true;
  section.append(rows, hint, error, retry);
  const fields = new Map<string, { name: HTMLElement; action: HTMLButtonElement }>();
  let busy = false;

  async function changeDefault(key: string, types: string) {
    if (busy || !await confirmDialog(t("用 Jotiva 打开所有 {types} 文件？", { types }), t("设为默认"), {
      detail: t("这会更改系统的默认打开方式。其他文件类型保持不变。"),
    })) return;
    await refresh(key);
  }

  async function refresh(change?: string) {
    if (busy) return;
    busy = true;
    error.hidden = retry.hidden = true;
    try {
      const groups = await fileAssociations(change);
      hint.hidden = groups.every(group => group.available);
      for (const group of groups) {
        const key = group.extensions[0];
        let row = fields.get(key);
        if (!row) {
          const types = group.extensions.map(ext => "." + ext).join(" / ");
          const name = element("span", "muted");
          const action = button(localized("设为默认"), () => changeDefault(key, types));
          bindLabel(action, "aria-label", () => t("将 Jotiva 设为 {types} 的默认应用", { types }));
          rows.append(field(types, [name, action]));
          row = { name, action };
          fields.set(key, row);
        }
        bindLabel(row.name, "text", group.current || localized("未设置默认应用"));
        row.action.hidden = group.isDefault || !group.available;
        if (change === key && !group.isDefault) {
          bindLabel(error, "text", localized("系统未更改默认应用，请检查系统设置。"));
          error.hidden = retry.hidden = false;
        }
      }
    } catch (reason) {
      bindLabel(error, "text", String(reason));
      error.hidden = retry.hidden = false;
    } finally {
      busy = false;
    }
  }
  const check = () => { void refresh(); };
  return (active: boolean) => {
    if (active) {
      check();
      window.addEventListener("focus", check);
    } else {
      window.removeEventListener("focus", check);
    }
  };
}
