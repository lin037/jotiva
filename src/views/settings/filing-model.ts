import * as api from "../../api";
import type { FilingModelStatus } from "../../api/settings";
import { bindLabel, localized, message, t } from "../../i18n";
import { button, element } from "../../ui/dom";
import { field } from "./controls";

export function filingModelSettings() {
  const content = element("div", "settings-filing-provider");
  content.hidden = true;
  const version = element("p", "settings-detail");
  version.setAttribute("role", "status");
  const progress = element("p", "settings-detail");
  progress.setAttribute("role", "status");
  const error = element("p", "settings-detail settings-filing-error");
  error.setAttribute("role", "alert");
  const check = button(localized("检查更新"), () => run(() => api.checkFilingModel(false)));
  const download = button(localized("下载模型"), () => run(() => api.checkFilingModel(true)), "primary");
  const cancel = button(localized("取消下载"), async () => {
    cancel.disabled = true;
    try { await api.cancelFilingModel(); }
    catch { bindLabel(error, "text", localized("暂时无法管理本地模型。")); error.hidden = false; }
  });
  const remove = button(localized("移除模型"), () => run(api.removeFilingModel));
  content.append(field(localized("模型状态"), [version, check, download, cancel, remove]), progress, error);

  let status: FilingModelStatus | undefined;
  let pending = false;
  let initialCheck = false;
  let revision = 0;
  let subscription: ReturnType<typeof api.onWindowEvent> | undefined;

  function render() {
    const installed = status?.installed;
    const hasSource = status?.releaseConfigured === true;
    const activity = status?.activity;
    const downloading = activity?.kind === "downloading";
    const checking = activity?.kind === "checking";
    const available = status?.available;
    const busy = checking || downloading || pending;
    check.hidden = !hasSource || downloading || (!installed && available != null);
    check.disabled = busy;
    bindLabel(check, "text", localized(installed ? "检查更新" : "查找模型"));
    cancel.hidden = !downloading;
    if (!downloading) cancel.disabled = false;
    download.hidden = !available || downloading;
    download.disabled = busy;
    bindLabel(download, "text", installed ? localized("更新模型") : localized("下载模型"));
    remove.hidden = !installed || downloading;
    remove.disabled = busy;
    bindLabel(version, "text", installed
      ? () => t("已安装 {version} · {size} MiB", { version: installed.version, size: mib(installed.bytes) })
      : localized(status ? "未安装" : "正在读取设置…"));
    progress.hidden = !downloading && !checking && !available && (hasSource || !status || installed != null);
    bindLabel(progress, "text", downloading
      ? () => t("正在下载模型 · {percent}%", { percent: activity.percent })
      : checking ? localized("正在检查更新…")
      : available ? () => t("模型 {version} · 下载 {size} MiB", { version: available.version, size: mib(available.bytes) })
      : localized("模型下载源尚未配置。"));
  }

  async function load() {
    error.hidden = true;
    try {
      subscription ??= api.onWindowEvent(api.events.filingModelStatus, ({ payload }) => {
        revision++;
        status = payload;
        render();
      });
      await subscription.catch(() => { subscription = undefined; });
      const snapshot = revision;
      const value = await api.readFilingModel();
      if (snapshot === revision) status = value;
      render();
    } catch {
      bindLabel(version, "text", localized("状态未知"));
      bindLabel(error, "text", localized("暂时无法管理本地模型。"));
      error.hidden = false;
    }
  }

  async function run(operation: () => Promise<void>) {
    pending = true;
    error.hidden = true;
    render();
    try {
      await operation();
      await load();
    } catch (cause) {
      const text = cause instanceof Error ? cause.message : String(cause);
      bindLabel(error, "text", () => message(text));
      error.hidden = false;
    } finally {
      pending = false;
      render();
    }
  }

  error.hidden = true;
  render();
  return { content, open: async () => {
    await load();
    if (!initialCheck && status?.releaseConfigured && !status.installed && !status.available) {
      initialCheck = true;
      await run(() => api.checkFilingModel(false));
    }
  }};
}

function mib(bytes: number) {
  const mib = bytes / (1024 * 1024);
  return new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 }).format(mib);
}
