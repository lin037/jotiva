import { events, onDesktopEvent } from "../../api/events";
import {
  cancelDocumentExport, listDocumentExports, openDocumentExport, retryDocumentExport, revealDocumentExport,
  type ExportFailure, type ExportTask,
} from "../../api/exports";
import { localized, t } from "../../i18n";
import { iconButton } from "../../ui/chrome";
import { element } from "../../ui/dom";
import { hoverPopover } from "../../ui/help-tip";
import "../../ui/progress-sweep.css";
import "./export-tasks.css";

const failureText = {
  render: "无法生成导出文件",
  save: "无法保存到所选位置",
  imageTooLarge: "长图尺寸过大，可改用分页图片或 PDF",
  pandocDataMissing: "Pandoc 缺少导出模板，请安装官网提供的完整版本。",
  pandocMissing: "Word 和 LaTeX 导出需要安装 Pandoc。",
  interrupted: "导出已中断",
} as const satisfies Record<ExportFailure, string>;

function active(task: ExportTask) {
  return task.stage === "layout" || task.stage === "rendering" || task.stage === "saving" || task.stage === "cancelling";
}

let entry: HTMLButtonElement | undefined;

export function exportTasksButton(placement: "above" | "below" = "above") {
  if (entry) return entry;
  const label = localized("导出任务");
  const panel = element("div", "jot-help-popover jot-export-tasks");
  const list = element("ul", "jot-export-task-list");
  panel.append(list);
  const trigger = iconButton("download", label, label, event => {
    if (popup.pinned) popup.hide();
    else popup.show(true, event.detail === 0);
  });
  trigger.classList.add("jot-export-tasks-trigger", "jot-progress-sweep");
  trigger.hidden = true;
  entry = trigger;
  const popup = hoverPopover(trigger, panel, label, { placement, prepare: render });
  const rows = new Map<string, ReturnType<typeof taskRow>>();
  let tasks: ExportTask[] = [];
  let receivedUpdate = false;

  function render() {
    const ids = new Set(tasks.map(task => task.id));
    for (const [id, row] of rows) {
      if (!ids.has(id)) { row.element.remove(); rows.delete(id); }
    }
    for (const [index, task] of tasks.entries()) {
      const row = rows.get(task.id) ?? taskRow(task.id);
      rows.set(task.id, row);
      row.update(task);
      if (list.children[index] !== row.element) list.insertBefore(row.element, list.children[index] ?? null);
    }
  }
  function update(next: ExportTask[]) {
    tasks = next;
    if (!tasks.length) popup.hide(false);
    trigger.hidden = !tasks.length;
    trigger.toggleAttribute("data-progress", tasks.some(active));
    if (popup.open()) { render(); popup.place(); }
  }

  void onDesktopEvent(events.exportsChanged, ({ payload }) => {
    receivedUpdate = true;
    update(payload);
  }).then(async () => {
    const initial = await listDocumentExports();
    if (!receivedUpdate) update(initial);
  }).catch(error => console.warn("Export tasks unavailable", error));
  return trigger;
}

function taskRow(id: string) {
  const row = element("li", "jot-export-task jot-progress-sweep");
  const name = element("span", "jot-export-task-name");
  const format = element("span", "jot-export-task-format");
  const status = element("span", "jot-export-task-status");
  status.setAttribute("role", "status");
  const actions = element("span", "jot-export-task-actions");
  const details = element("span", "jot-export-task-details");
  details.append(name, format);
  row.append(details, status, actions);
  let actionSet: string | undefined;

  return {
    element: row,
    update(task: ExportTask) {
      name.textContent = task.title;
      name.title = task.title;
      format.textContent = { pdf: "PDF", pages: t("分页 PNG"), long: t("长图 PNG"), docx: "Word", latex: "LaTeX" }[task.format];
      let message = "";
      switch (task.stage) {
      case "layout": message = t("排版中"); break;
      case "rendering": message = task.pages ? t("{done}/{total} 页", { done: task.pages[0], total: task.pages[1] }) : t("生成中"); break;
      case "saving": message = t("保存中"); break;
      case "cancelling": message = t("取消中"); break;
      case "done": message = t("已导出"); break;
      case "failed": message = t("导出失败"); break;
      case "cancelled": message = t("已取消"); break;
      }
      if (status.textContent !== message) status.textContent = message;
      status.title = task.failure ? t(failureText[task.failure]) : "";
      status.classList.toggle("is-failed", task.stage === "failed");
      row.toggleAttribute("data-progress", active(task) && !task.pages);
      const kind = task.stage === "cancelling" ? "wait" : active(task) ? "cancel"
        : task.failure === "imageTooLarge" ? "pageRetry" : task.stage;
      if (kind === actionSet) return;
      actionSet = kind;
      if (kind === "cancel") actions.replaceChildren(iconButton("close", localized("取消导出"), localized("取消导出"), () => cancelDocumentExport({ id })));
      else if (kind === "failed" || kind === "pageRetry") {
        const retry = localized(kind === "pageRetry" ? "改为分页图片" : "重试导出");
        actions.replaceChildren(iconButton("retry", retry, retry, async event => {
          const control = event.currentTarget as HTMLButtonElement;
          control.disabled = true;
          try { await retryDocumentExport({ id, format: kind === "pageRetry" ? "pages" : null }); }
          finally { control.disabled = false; }
        }));
      }
      else if (kind === "done") actions.replaceChildren(
        iconButton("open", localized("打开导出结果"), localized("打开导出结果"), () => openDocumentExport({ id })),
        iconButton("folder", localized("显示所在位置"), localized("显示所在位置"), () => revealDocumentExport({ id })),
      );
      else actions.replaceChildren();
    },
  };
}
