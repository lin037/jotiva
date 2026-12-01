import * as api from "../../api";
import type { FilingState } from "../../api/settings";
import { field, select } from "./controls";
import { t, message, bindLabel, localized } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import { button, element } from "../../ui/dom";

export function mountFilingSettings(page: HTMLElement) {

  const filing = element("form", "settings-group");
  const allowFiling = element("input");
  allowFiling.id = "filing-enabled";
  allowFiling.type = "checkbox";
  const endpoint = element("input");
  endpoint.id = "filing-endpoint";
  endpoint.type = "url";
  endpoint.spellcheck = false;
  const kind = select("filing-protocol", [["jevSystemOne", localized("Jev SystemOne")], ["openAiChat", localized("OpenAI Chat")], ["customEndpoint", localized("完整请求地址")]] as const, protocol => {
    if (protocol !== "jevSystemOne" && model.value === "jev-latest") model.value = "";
    if (protocol === "jevSystemOne" && !model.value.trim()) model.value = "jev-latest";
    addressChanged();
  });
  const model = element("input");
  model.id = "filing-model";
  model.maxLength = 128;
  model.spellcheck = false;
  const preferences = element("textarea");
  preferences.rows = 2;
  preferences.id = "filing-preferences";
  const preferenceField = field(localized("Chat 归档偏好（最多 500 字）"), preferences, preferences.id);
  preferences.oninput = () => {
    preferences.setCustomValidity([...preferences.value].length > 500 ? t("归档偏好最多 500 字") : "");
  };
  const saveStatus = element("p", "settings-detail muted");
  saveStatus.setAttribute("role", "status");
  const save = element("button", "primary", localized("保存设置"));
  save.type = "submit";
  const actions = element("div", "settings-field-controls");
  actions.classList.add("settings-save-actions");
  let saved: FilingState | undefined;
  const draft = () => ({ enabled:allowFiling.checked, endpoint:endpoint.value.trim(), protocol:kind.value, model:model.value.trim(), customInstructions:preferences.value.trim() });
  const isDirty = () => !!saved && Object.entries(draft()).some(([key,value]) => value !== saved![key as keyof FilingState]);
  const discard = () => { if (saved) displaySettings(saved); };
  const test = button(localized("测试连接"), async () => {
    busy = true;
    syncControls();
    try {
      await api.testFilingConnection({endpoint:endpoint.value.trim(), protocol:kind.value, model:model.value.trim()});
      bindLabel(saveStatus, "text", localized("连接成功，服务可用"));
    } catch (error) { saveStatus.textContent = message(String(error)); }
    finally { busy = false; syncControls(); }
  });
  const revert = button(localized("放弃更改"), discard);
  actions.append(saveStatus, revert, test, save);
  const loadNotice = element("p", "settings-detail");
  loadNotice.setAttribute("role", "alert");
  loadNotice.hidden = true;
  filing.append(
    element("h2", undefined, localized("AI 智能归档")),
    element("p", "settings-detail", localized("点击「AI 智能归档」时，Jotiva 会将当前便签的前 6000 字以及下方勾选目录的名称和说明发送给 AI 服务，由你确认建议后才会移动文件。")),
    loadNotice,
    field(localized("启用 AI 智能归档"), allowFiling, allowFiling.id),
    field(localized("接口格式"), kind, kind.id),
    field(localized("接口地址"), endpoint, endpoint.id),
    field(localized("模型名称"), model, model.id),
    preferenceField, actions,
  );

  const keys = element("section", "settings-group");
  const keyStatus = element("p", "settings-detail muted");
  keyStatus.id = "filing-key-status";
  keyStatus.setAttribute("role", "status");
  const keyNotice = element("p", "settings-detail muted");
  keyNotice.setAttribute("role", "status");
  const configure = button(localized("配置密钥…"), () => changeKey("set"));
  const remove = button(localized("移除密钥"), () => changeKey("remove"));
  const keyActions = element("div", "settings-field-controls");
  keyActions.append(configure, remove);
  const keyText = element("div", "settings-action-copy");
  keyText.append(element("h2", undefined, localized("API 密钥")),
    element("p", "settings-detail", () => t("密钥保存在{store}中，仅用于上方填写的接口地址。", { store: desktopPlatform.keyStore })),
    keyStatus, keyNotice);
  keys.classList.add("settings-action-card");
  keys.append(keyText, keyActions);
  page.append(filing, keys);

  let hasKey: boolean | null = null;
  let busy = false;
  let loaded = false;
  let revision = 0;
  let timer: number | undefined;
  function syncControls() {
    for (const control of [allowFiling, kind, endpoint, model, preferences, save, test, revert]) control.disabled = busy || !loaded;
    preferences.disabled = busy || !loaded || kind.value === "jevSystemOne";
    configure.disabled = busy || !loaded || !endpoint.value.trim() || !endpoint.validity.valid;
    bindLabel(configure, "text", () => hasKey ? t("更换密钥…") : t("配置密钥…"));
    remove.hidden = hasKey !== true;
    remove.disabled = busy;
  }
  function displayKey(present: boolean) {
    hasKey = present;
    bindLabel(keyStatus, "text", () => present ? t("此服务已配置密钥。") : t("此服务尚未配置密钥。"));
    syncControls();
  }
  function keyRequest(action: "check" | "set" | "remove") {
    return api.filingKey({ action, endpoint: endpoint.value.trim(), protocol: kind.value });
  }
  function addressChanged() {
    const current = ++revision;
    clearTimeout(timer);
    hasKey = null;
    keyNotice.textContent = "";
    preferenceField.hidden = kind.value === "jevSystemOne";
    model.required = kind.value !== "jevSystemOne";
    model.placeholder = kind.value === "jevSystemOne" ? "jev-latest" : "gpt-4o-mini";
    endpoint.placeholder = { jevSystemOne: "https://api.typesafe.ai/v1", openAiChat: "https://api.openai.com/v1", customEndpoint: "https://example.com/chat" }[kind.value];
    syncControls();
    if (!endpoint.value.trim() || !endpoint.validity.valid) {
      bindLabel(keyStatus, "text", () => endpoint.value.trim() ? t("请填写完整的接口地址。") : t("填写接口地址后，即可配置密钥。"));
      return;
    }
    bindLabel(keyStatus, "text", localized("正在检查此服务的密钥…"));
    timer = window.setTimeout(async () => {
      try {
        const present = await keyRequest("check");
        if (current === revision) displayKey(present);
      } catch (error) {
        if (current === revision) bindLabel(keyStatus, "text", () => t("无法确认此服务的密钥状态。") + String(error));
      }
    }, 200);
  }
  endpoint.addEventListener("input", addressChanged);
  filing.addEventListener("input", () => { saveStatus.textContent = ""; });

  async function changeKey(action: "set" | "remove") {
    if (busy) return;
    busy = true;
    ++revision;
    clearTimeout(timer);
    keyNotice.textContent = "";
    syncControls();
    try {
      displayKey(await keyRequest(action));
    } catch (error) {
      if (hasKey === null) addressChanged();
      keyNotice.textContent = String(error);
    } finally {
      busy = false;
      syncControls();
    }
  }
  function displaySettings(state: FilingState) {
    saved = state;
    allowFiling.checked = state.enabled;
    endpoint.value = state.endpoint;
    kind.value = state.protocol;
    model.value = state.model;
    preferences.value = state.customInstructions;
    preferences.setCustomValidity("");
    addressChanged();
  }
  filing.addEventListener("submit", async event => {
    event.preventDefault();
    if (busy) return;
    busy = true;
    syncControls();
    try {
      displaySettings(await api.saveFiling(draft()));
      loadNotice.hidden = true;
      bindLabel(saveStatus, "text", localized("设置已保存。"));
    } catch (error) {
      saveStatus.textContent = String(error);
    } finally {
      busy = false;
      syncControls();
    }
  });

  syncControls();
  return {isDirty, discard, load:async () => {
    if (busy) return;
    if (loaded) { addressChanged(); return; }
    busy = true;
    try {
      const { loadError, ...state } = await api.readFiling();
      displaySettings(state);
      if (loadError) {
        bindLabel(loadNotice, "text", () => t("归档配置无法读取，AI 归档已停用。保存设置后会替换原配置。") + " " + loadError);
        loadNotice.hidden = false;
      }
      loaded = true;
    } catch (error) {
      saveStatus.textContent = String(error);
    } finally {
      busy = false;
      syncControls();
    }
  }};
}
