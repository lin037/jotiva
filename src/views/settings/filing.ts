import * as api from "../../api";
import type { FilingConnection, FilingMode, FilingProtocol, FilingState } from "../../api/settings";
import { field, select } from "./controls";
import { filingModelSettings } from "./filing-model";
import { t, bindLabel, localized } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import { button, element } from "../../ui/dom";
import { helpTip } from "../../ui/help-tip";

export function mountFilingSettings(page: HTMLElement) {
  const title = page.querySelector("h1")!;
  const heading = element("div", "jot-title-with-help");
  title.replaceWith(heading);
  heading.append(title, helpTip(localized("查看 AI 归档说明"), [
    [localized("在线服务"), localized("手动点击「AI 智能归档」时，会向所选服务发送文档前 6000 字、勾选目录的名称和说明，以及归档偏好。")],
    [localized("本地模型"), localized("使用文档前 6000 字、勾选目录的用途和各目录内最多 3 篇参考摘录，在本机推荐归档目录。")],
    [localized("移动文件"), localized("AI 会建议一个归档目录。你确认后，Jotiva 才会移动文件。")],
  ]));
  const filing = element("form", "settings-group settings-filing");
  const allowFiling = element("input");
  allowFiling.id = "filing-enabled";
  allowFiling.type = "checkbox";
  allowFiling.setAttribute("aria-describedby", "filing-disclosure");
  const activation = element("span", "settings-detail muted");
  activation.id = "filing-activation-status";
  activation.setAttribute("role", "status");
  const disclosure = element("p", "settings-detail muted settings-filing-disclosure", localized("手动归档时会向 AI 服务发送文档片段。"));
  disclosure.id = "filing-disclosure";
  const modelSettings = filingModelSettings();
  const onlineSettings = element("div", "settings-filing-provider");
  const modeTabs = element("div", "settings-mode-tabs");
  modeTabs.id = "filing-mode";
  modeTabs.setAttribute("role", "tablist");
  bindLabel(modeTabs, "aria-label", localized("归档方式"));
  let displayedMode: FilingMode = "online";
  const modes = [
    ["online", localized("在线服务"), onlineSettings],
    ["local", localized("本地模型"), modelSettings.content],
  ] as const;
  const modeButtons = modes.map(([mode, label, panel]) => {
    const tab = button(label, () => {
      if (displayedMode === mode) return;
      displayedMode = mode;
      clearFeedback();
      showMode();
    });
    tab.id = `filing-mode-${mode}`;
    tab.setAttribute("role", "tab");
    panel.id = `filing-panel-${mode}`;
    panel.setAttribute("role", "tabpanel");
    panel.setAttribute("aria-labelledby", tab.id);
    tab.setAttribute("aria-controls", panel.id);
    return tab;
  });
  modeTabs.append(...modeButtons);
  modeTabs.addEventListener("keydown", event => {
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
    const index = modeButtons.indexOf(event.target as HTMLButtonElement);
    if (index < 0 || !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const next = event.key === "Home" ? 0 : event.key === "End" ? modeButtons.length - 1
      : (index + (event.key === "ArrowRight" ? 1 : -1) + modeButtons.length) % modeButtons.length;
    modeButtons[next].focus();
    modeButtons[next].click();
  });
  const endpoint = element("input");
  endpoint.id = "filing-endpoint";
  endpoint.type = "url";
  endpoint.spellcheck = false;
  const kind = select<FilingProtocol>("filing-protocol", [
    ["jevSystemOne", localized("Jev SystemOne")], ["openAiChat", localized("OpenAI Chat")],
  ], protocol => {
    profiles[displayedProtocol] = connection();
    showConnection(protocol);
    void refreshKey();
    clearFeedback();
  });
  const model = element("input");
  model.id = "filing-model";
  model.maxLength = 128;
  model.spellcheck = false;
  const preferences = element("textarea");
  preferences.rows = 3;
  preferences.id = "filing-preferences";
  bindLabel(preferences, "placeholder", localized("例如：多个目录都合适时，优先归入项目目录。"));
  const preferenceField = field(localized("归档偏好（可选）"), preferences, preferences.id,
    helpTip(localized("查看归档偏好说明"), localized("用于在多个合适的目录之间取舍。")));
  preferenceField.classList.add("settings-filing-preferences");
  const saveStatus = element("p", "settings-detail muted");
  saveStatus.id = "filing-save-status";
  saveStatus.setAttribute("role", "status");
  const actionError = element("p", "settings-detail settings-filing-error");
  actionError.setAttribute("role", "alert");
  actionError.hidden = true;
  const save = element("button", "primary", localized("保存设置"));
  save.type = "submit";
  const actions = element("div", "settings-field-controls settings-save-actions settings-filing-actions");
  let saved: FilingState | undefined;
  let profiles: FilingState["profiles"];
  let displayedProtocol: FilingProtocol = "jevSystemOne";
  const connection = (): FilingConnection => ({endpoint:endpoint.value.trim(), model:model.value.trim(), customInstructions:preferences.value.trim()});
  const draft = (): FilingState => ({enabled:allowFiling.checked, mode:displayedMode, protocol:displayedProtocol,
    profiles:{...profiles, [displayedProtocol]:connection()}});
  const isDirty = () => !!saved && JSON.stringify(draft()) !== JSON.stringify(saved);
  const discard = () => { if (saved) displaySettings(saved); };
  const test = button(localized("测试连接"), async () => {
    busy = true;
    clearFeedback();
    syncControls();
    try {
      await api.testFilingConnection({endpoint:endpoint.value.trim(), protocol:kind.value, model:model.value.trim()});
      bindLabel(saveStatus, "text", localized("连接成功，服务可用"));
    } catch (error) {
      const rejected = "AI 未接受此 API 密钥，请检查归档设置";
      const reason = error instanceof Error ? error.message : String(error);
      bindLabel(actionError, "text", reason === rejected || reason === t(rejected)
        ? localized("API 密钥未通过验证，请检查后重试。")
        : localized("连接失败。请检查接口地址、模型和 API 密钥。"));
      actionError.hidden = false;
    }
    finally { busy = false; syncControls(); }
  });
  const revert = button(localized("放弃更改"), () => { discard(); clearFeedback(); });
  actions.append(test, saveStatus, revert, save);
  const loadNotice = element("p", "settings-detail settings-filing-warning");
  loadNotice.setAttribute("role", "alert");
  loadNotice.hidden = true;
  const keyError = element("p", "settings-detail settings-filing-error");
  keyError.setAttribute("role", "alert");
  keyError.hidden = true;
  const configure = button(localized("配置密钥…"), () => changeKey("set"));
  configure.id = "filing-key";
  const remove = button(localized("移除密钥"), () => changeKey("remove"));
  const keyActions = element("div", "settings-field-controls");
  keyActions.append(configure, remove);
  const keyControl = element("div", "settings-filing-key");
  keyControl.append(keyActions, keyError);
  onlineSettings.append(
    field(localized("接口格式"), kind, kind.id,
      helpTip(localized("查看接口格式说明"), [
        [localized("Jev SystemOne"), localized("填写服务的基础地址，Jotiva 会补齐 /v1/systemone。")],
        [localized("OpenAI Chat"), localized("填写服务的基础地址，Jotiva 会补齐 /v1/chat/completions。")],
      ])),
    field(localized("基础地址"), endpoint, endpoint.id),
    field(localized("API 密钥"), keyControl, undefined,
      helpTip(localized("查看 API 密钥说明"), () => t("密钥按接口格式保存在{store}中。", { store: desktopPlatform.keyStore }))),
    field(localized("模型名称"), model, model.id),
    preferenceField,
  );
  filing.append(
    field(localized("启用 AI 智能归档"), [activation, allowFiling], allowFiling.id),
    disclosure,
    loadNotice,
    field(localized("归档方式"), modeTabs),
    onlineSettings, modelSettings.content, actionError, actions,
  );
  page.append(filing);

  let hasKey: boolean | null = null;
  let busy = false;
  let loaded = false;
  let configurationUnreadable = false;
  let revision = 0;
  function syncControls() {
    const online = displayedMode === "online";
    for (const control of [allowFiling, ...modeButtons, save, revert]) control.disabled = busy || !loaded;
    for (const control of [kind, endpoint, model, preferences, test]) control.disabled = busy || !loaded || !online;
    endpoint.required = online && allowFiling.checked;
    model.required = endpoint.required && kind.value === "openAiChat";
    test.disabled ||= !endpoint.value.trim() || !endpoint.validity.valid || (kind.value === "openAiChat" && !model.value.trim());
    configure.disabled = busy || !loaded || !online;
    bindLabel(configure, "text", () => hasKey ? t("更换密钥…") : t("配置密钥…"));
    remove.hidden = hasKey !== true;
    remove.disabled = busy || !online;
  }
  function displayKey(present: boolean) {
    hasKey = present;
    configure.removeAttribute("aria-busy");
    configure.removeAttribute("aria-description");
    configure.removeAttribute("data-tip");
    syncControls();
  }
  function keyRequest(action: "check" | "set" | "remove") {
    return api.filingKey({ action, protocol: kind.value });
  }
  async function refreshKey() {
    const current = ++revision;
    hasKey = null;
    keyError.hidden = true;
    configure.removeAttribute("aria-description");
    configure.removeAttribute("data-tip");
    configure.setAttribute("aria-busy", "true");
    syncControls();
    try {
      const present = await keyRequest("check");
      if (current === revision) displayKey(present);
    } catch {
      if (current === revision) {
        configure.removeAttribute("aria-busy");
        const unavailable = localized("无法确认密钥状态。");
        bindLabel(configure, "aria-description", unavailable);
        bindLabel(configure, "data-tip", unavailable);
      }
    }
  }
  endpoint.addEventListener("input", syncControls);
  model.addEventListener("input", syncControls);
  allowFiling.addEventListener("change", syncControls);
  function clearFeedback() {
    saveStatus.textContent = "";
    actionError.hidden = true;
  }
  filing.addEventListener("input", clearFeedback);

  async function changeKey(action: "set" | "remove") {
    if (busy) return;
    busy = true;
    ++revision;
    keyError.hidden = true;
    syncControls();
    try {
      displayKey(await keyRequest(action));
    } catch (error) {
      if (hasKey === null) void refreshKey();
      const reason = error instanceof Error ? error.message : String(error);
      if (reason !== "已取消配置密钥" && reason !== t("已取消配置密钥")) {
        bindLabel(keyError, "text", localized("未能更新 API 密钥，请重试。"));
        keyError.hidden = false;
      }
    } finally {
      busy = false;
      syncControls();
    }
  }
  function displaySettings(state: FilingState) {
    const copyConnection = ({endpoint, model, customInstructions}: FilingConnection) => ({endpoint, model, customInstructions});
    profiles = {
      jevSystemOne:copyConnection(state.profiles.jevSystemOne),
      openAiChat:copyConnection(state.profiles.openAiChat),
    };
    saved = {enabled:state.enabled, mode:state.mode, protocol:state.protocol, profiles:{...profiles}};
    allowFiling.checked = state.enabled;
    displayedMode = state.mode;
    bindLabel(activation, "text", localized(configurationUnreadable ? "已停用" : state.enabled ? "当前已启用" : "当前未启用"));
    showConnection(state.protocol);
    showMode();
  }
  function showConnection(protocol: FilingProtocol) {
    kind.value = displayedProtocol = protocol;
    const profile = profiles[protocol];
    endpoint.value = profile.endpoint;
    model.value = profile.model;
    preferences.value = profile.customInstructions;
    endpoint.placeholder = protocol === "jevSystemOne" ? "https://api.typesafe.ai/v1" : "https://api.openai.com/v1";
    model.placeholder = protocol === "jevSystemOne" ? "jev-latest" : "gpt-4o-mini";
  }
  function showMode() {
    const local = displayedMode === "local";
    modes.forEach(([mode, , panel], index) => {
      const selected = mode === displayedMode;
      modeButtons[index].setAttribute("aria-selected", String(selected));
      modeButtons[index].tabIndex = selected ? 0 : -1;
      panel.hidden = !selected;
    });
    test.hidden = local;
    bindLabel(disclosure, "text", localized(local
      ? "文档和目录参考摘录只在本机处理。"
      : "手动归档时会向 AI 服务发送文档片段。"));
    syncControls();
    if (!loaded) return;
    if (local) { ++revision; void modelSettings.open(); }
    else void refreshKey();
  }
  filing.addEventListener("submit", async event => {
    event.preventDefault();
    if (busy) return;
    busy = true;
    clearFeedback();
    syncControls();
    try {
      const state = await api.saveFiling(draft());
      configurationUnreadable = false;
      displaySettings(state);
      loadNotice.hidden = true;
      bindLabel(saveStatus, "text", localized("设置已保存。"));
    } catch {
      bindLabel(actionError, "text", localized("未能保存。请检查设置后重试。"));
      actionError.hidden = false;
    } finally {
      busy = false;
      syncControls();
    }
  });

  showMode();
  return {isDirty, discard, load:async () => {
    if (busy) return;
    if (loaded) { showMode(); return; }
    busy = true;
    bindLabel(activation, "text", localized("正在读取设置…"));
    try {
      const { configurationUnreadable: unreadable, ...state } = await api.readFiling();
      configurationUnreadable = unreadable;
      loaded = true;
      displaySettings(state);
      if (configurationUnreadable) {
        bindLabel(loadNotice, "text", localized("无法读取原设置。请检查下方配置，重新保存后会替换原设置。"));
        loadNotice.hidden = false;
      } else loadNotice.hidden = true;
    } catch {
      bindLabel(activation, "text", localized("状态未知"));
      bindLabel(loadNotice, "text", localized("暂时无法读取设置。请切换到其他设置页，再回来重试。"));
      loadNotice.hidden = false;
    } finally {
      busy = false;
      syncControls();
    }
  }};
}
