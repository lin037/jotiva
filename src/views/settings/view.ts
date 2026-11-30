import { fileDialog } from "../../ui/file-dialog";
import { field, select } from "./controls";
import { mountImageSettings } from "./images";
import { mountGlobalCss, mountThemeSettings } from "./themes";
import { t, message, bindLabel, localized } from "../../i18n";
import { secondaryTitlebar } from "../../ui/titlebar";
import { desktopPlatform } from "../../desktop/platform";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { accentPreset, accentPresets } from "../../appearance/accent";
import { currentAppearance, defaultHeadingScale, onAppearanceChange, saveAppearance, type AppearancePreferences, type EditingPreferences, type HeadingScale, type ThemeMode, type WritingFont } from "../../appearance/preferences";
import { commands, effectiveShortcut, normalized, fixedShortcuts, globalActions, recordedShortcut, shortcutLabel, type GlobalBindings, type GlobalAction, type NotePreferences } from "../../desktop/shortcuts";
import { events } from "../../desktop/ipc";
import { mountUpdateSettings } from "../../desktop/updates";
import { accessibilityHelp, watchAccessibility } from "../../desktop/window-access";
import { icon } from "../../ui/chrome";
import { button, element, report, root } from "../../ui/dom";
import "./settings.css";

type Section = "appearance" | "editor" | "images" | "filing" | "shortcuts" | "windows" | "updates";

interface SettingsView {
  preferences: GlobalBindings;
  defaults: GlobalBindings;
  trusted: boolean;
  shortcutError: string | null;
}

const sections = [
  ["appearance", localized("界面外观"), "appearance"],
  ["editor", localized("编辑选项"), "format"],
  ["windows", localized("便签与窗口"), "window"],
  ["images", localized("图片管理"), "image"],
  ["filing", localized("AI 智能归档"), "folder"],
  ["shortcuts", localized("快捷键"), "keys"],
  ["updates", localized("软件更新"), "settings"],
] as const;

type EditingPatch = Partial<EditingPreferences> | ((value: EditingPreferences) => Partial<EditingPreferences>);

function mountEditorSettings(page: HTMLElement, change: (patch: EditingPatch) => Promise<unknown>) {
  const family = select<WritingFont>("writing-font", [["system", localized("系统字体")], ["serif", localized("衬线")], ["mono", localized("等宽")]], font => change({ font }));
  const editing = element("section", "settings-group");
  editing.append(element("h2", undefined, localized("正文")), field(localized("正文字体"), family, family.id));
  const behavior = element("section", "settings-group");
  behavior.append(element("h2", undefined, localized("编辑器偏好")));
  const toggles = [
    ["ruledPaper", localized("横线稿纸")],
    ["wrapCode", localized("代码块内自动换行")],
    ["foldHeadings", localized("允许折叠文档标题")],
    ["previewTabs", localized("单击文件时先预览（双击固定标签）")],
    ["toolbar", localized("显示主编辑器工具栏")],
  ] as const;
  const checkboxes = new Map<typeof toggles[number][0], HTMLInputElement>();
  for (const [key, label] of toggles) {
    const check = element("input");
    check.type = "checkbox";
    check.id = key;
    check.addEventListener("change", () => { void change({ [key]: check.checked }).catch(report); });
    checkboxes.set(key, check);
    (key === "ruledPaper" ? editing : behavior).append(field(label, check, check.id));
  }
  const headings = element("details", "settings-group");
  const headingBar = element("div", "settings-heading-bar");
  const resetHeadings = button(localized("恢复默认"), () => change({ headingScale: null }));
  resetHeadings.id = "reset-heading-scale";
  headingBar.append(element("h2", undefined, localized("标题字号")), resetHeadings);
  headings.append(element("summary", undefined, localized("自定义各级标题字号比例")), headingBar, element("p", "settings-detail muted", localized("以正文为 100%，可设为 80%–240%。")));
  const samples = element("div", "settings-heading-samples");
  let hadScale = false;
  const levels = defaultHeadingScale.map((_, index) => {
    const input = element("input");
    input.id = "heading-scale-" + (index + 1);
    input.type = "number";
    input.min = "80";
    input.max = "240";
    input.step = "1";
    input.required = true;
    input.addEventListener("change", () => {
      if (!input.reportValidity()) {
        const saved = currentAppearance().editing.headingScale ?? defaultHeadingScale;
        input.value = String(Math.round(saved[index] * 100));
        return;
      }
      const ratio = input.valueAsNumber / 100;
      void change(current => {
        const headingScale: HeadingScale = [...(current.headingScale ?? defaultHeadingScale)];
        headingScale[index] = ratio;
        return { headingScale };
      }).catch(report);
    });
    const row = field("H" + (index + 1), [input, element("span", "muted", "%")], input.id);
    const label = row.querySelector("label")!;
    bindLabel(input, "aria-label", () => t("{level} 级标题字号", { level: index + 1 }));
    label.style.setProperty("--sample-heading-size", "var(--jot-editor-heading-ratio-" + (index + 1) + ")");
    samples.append(row);
    return input;
  });
  headings.append(samples);
  page.append(editing, headings, behavior);

  return (value: EditingPreferences) => {
    family.value = value.font;
    for (const [key, input] of checkboxes) input.checked = key === "previewTabs" ? value[key] !== false : value[key];
    const scale = value.headingScale ?? defaultHeadingScale;
    levels.forEach((input, i) => {
      if (document.activeElement !== input) input.value = String(Math.round(scale[i] * 100));
    });
    if (value.headingScale && !hadScale) headings.open = true;
    hadScale = !!value.headingScale;
    resetHeadings.disabled = value.headingScale === null;
  };
}

function mountFilingSettings(page: HTMLElement) {
  type FilingState = { enabled: boolean; endpoint: string; addressKind: "base" | "endpoint"; model: string };
  const filing = element("form", "settings-group");
  const allowFiling = element("input");
  allowFiling.id = "filing-enabled";
  allowFiling.type = "checkbox";
  const endpoint = element("input");
  endpoint.id = "filing-endpoint";
  endpoint.type = "url";
  endpoint.spellcheck = false;
  const kind = select("filing-address-kind", [["base", localized("通用接口地址（如 /v1）")], ["endpoint", localized("完整请求地址")]] as const, addressChanged);
  const model = element("input");
  model.id = "filing-model";
  model.placeholder = "gpt-4o-mini";
  model.maxLength = 128;
  model.spellcheck = false;
  const saveStatus = element("p", "settings-detail muted");
  saveStatus.setAttribute("role", "status");
  const save = element("button", "primary", localized("保存设置"));
  save.type = "submit";
  const actions = element("div", "settings-field-controls");
  actions.classList.add("settings-save-actions");
  let saved: FilingState | undefined;
  const draft = () => ({ enabled:allowFiling.checked, endpoint:endpoint.value.trim(), addressKind:kind.value, model:model.value.trim() });
  const isDirty = () => !!saved && Object.entries(draft()).some(([key,value]) => value !== saved![key as keyof FilingState]);
  const discard = () => { if (saved) displaySettings(saved); };
  const test = button(localized("测试连接"), async () => {
    busy = true;
    syncControls();
    try {
      await invoke("test_filing_connection", draft());
      bindLabel(saveStatus, "text", localized("连接成功，服务可用"));
    } catch (error) { saveStatus.textContent = message(String(error)); }
    finally { busy = false; syncControls(); }
  });
  const revert = button(localized("放弃更改"), discard);
  actions.append(saveStatus, revert, test, save);
  filing.append(
    element("h2", undefined, localized("AI 智能归档")),
    element("p", "settings-detail", localized("点击「AI 智能归档」时，Jotiva 会将当前便签的前 6000 字以及下方勾选目录的名称和说明发送给 AI 服务，由你确认建议后才会移动文件。")),
    field(localized("启用 AI 智能归档"), allowFiling, allowFiling.id),
    field(localized("接口格式"), kind, kind.id),
    field(localized("接口地址"), endpoint, endpoint.id),
    field(localized("模型名称"), model, model.id),
    actions,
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
    for (const control of [allowFiling, kind, endpoint, model, save, test, revert]) control.disabled = busy || !loaded;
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
    return invoke<boolean>("filing_key", { action, endpoint: endpoint.value.trim(), addressKind: kind.value });
  }
  function addressChanged() {
    const current = ++revision;
    clearTimeout(timer);
    hasKey = null;
    keyNotice.textContent = "";
    endpoint.placeholder = kind.value === "base" ? "https://api.openai.com/v1" : "https://api.openai.com/v1/chat/completions";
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
    kind.value = state.addressKind;
    model.value = state.model;
    addressChanged();
  }
  filing.addEventListener("submit", async event => {
    event.preventDefault();
    if (busy) return;
    busy = true;
    syncControls();
    try {
      displaySettings(await invoke<FilingState>("save_filing", {
        enabled: allowFiling.checked, endpoint: endpoint.value.trim(), addressKind: kind.value, model: model.value.trim(),
      }));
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
      displaySettings(await invoke<FilingState>("read_filing"));
      loaded = true;
    } catch (error) {
      saveStatus.textContent = String(error);
    } finally {
      busy = false;
      syncControls();
    }
  }};
}

export async function mount() {
  secondaryTitlebar(localized("Jotiva 设置"));
  root.className = "settings-view jot-settings";
  const current = await invoke<SettingsView>("read_settings");
  const content = element("main", "settings-content");
  bindLabel(content, "aria-label", localized("设置内容"));
  const navigation = element("nav", "settings-nav");
  bindLabel(navigation, "aria-label", localized("设置分类"));
  const panels = new Map<Section, HTMLElement>();
  const nav = new Map<Section, HTMLButtonElement>();
  for (const [id, title, glyph] of sections) {
    const tab = button("", () => show(id), "settings-tab");
    tab.append(icon(glyph), element("span", undefined, title));
    navigation.append(tab);
    nav.set(id, tab);
    const page = element("section", "settings-page");
    page.hidden = true;
    page.append(element("h1", undefined, title));
    content.append(page);
    panels.set(id, page);
  }
  root.append(navigation, content);
  mountUpdateSettings(panels.get("updates")!);

  const feedback = element("p", "settings-autosave muted");
  feedback.setAttribute("role", "status");
  content.prepend(feedback);
  const autoSaved = () => bindLabel(feedback, "text", localized("已自动保存"));
  let savingAppearance = Promise.resolve<unknown>(undefined);
  function apply(patch: Partial<AppearancePreferences>, editor?: EditingPatch) {
    const request = savingAppearance.catch(() => {}).then(() => {
      const { baseSize, mode, themePreset, themeFile, accent, language, editing } = currentAppearance();
      const changes = typeof editor === "function" ? editor(editing) : editor;
      return saveAppearance({ baseSize, mode, themePreset, themeFile, accent, language, editing: { ...editing, ...changes }, ...patch });
    });
    savingAppearance = request;
    return request.then(autoSaved);
  }

  const appearance = element("form", "appearance-form settings-group");
  const font = element("input");
  font.id = "base-size";
  font.type = "number";
  font.min = "11";
  font.max = "18";
  font.step = "0.5";
  font.required = true;
  const saveSize = () => font.reportValidity() && apply({ baseSize: font.valueAsNumber });
  font.addEventListener("change", () => { void Promise.resolve(saveSize()).catch(report); });
  const minus = button("-", () => { font.stepDown(); return saveSize(); });
  const plus = button("+", () => { font.stepUp(); return saveSize(); });
  const systemSize = button(localized("恢复系统默认"), () => apply({ baseSize: null }), undefined, localized("恢复系统默认"));
  const language = select<AppearancePreferences["language"]>("interface-language", [["zh-CN", "简体中文"], ["en", "English"]],
    language => apply({ language }));
  const scheme = select<ThemeMode>("theme-mode", [["system", localized("跟随系统")], ["light", localized("浅色")], ["dark", localized("深色")]], mode => apply({ mode }));
  const themes = mountThemeSettings(apply);
  const accent = element("input");
  accent.id = "accent";
  accent.type = "color";
  bindLabel(accent, "aria-label", localized("自定义强调色"));
  accent.addEventListener("change", () => { void apply({ accent: accent.value }).catch(report); });
  const palette = element("div", "settings-palette");
  palette.setAttribute("role", "group");
  bindLabel(palette, "aria-label", localized("强调色"));
  const swatches = accentPresets.map((preset, index) => {
    const swatch = button("", () => apply({ accent: index ? preset.light : null }), "settings-swatch");
    bindLabel(swatch, "aria-label", () => message(preset.name));
    bindLabel(swatch, "title", () => message(preset.name) + (index ? "" : t("（默认）")));
    swatch.style.setProperty("--swatch-light", preset.light);
    swatch.style.setProperty("--swatch-dark", preset.dark);
    palette.append(swatch);
    return swatch;
  });
  const custom = element("label", "settings-custom-accent");
  custom.append(accent, element("span", undefined, localized("自定…")));
  palette.append(custom);
  appearance.append(
    field(localized("界面语言"), language, language.id),
    field(localized("界面主题"), themes.preset, themes.preset.id),
    field(localized("界面模式"), scheme, scheme.id),
    field(localized("基础字号"), [minus, font, plus, element("span", "muted", "pt"), systemSize], font.id),
    field(localized("强调色"), palette),
  );
  appearance.addEventListener("submit", event => {
    event.preventDefault();
    void apply({ baseSize: font.valueAsNumber }).catch(report);
  });

  const css = mountGlobalCss(autoSaved);
  panels.get("appearance")!.append(appearance, themes.panel, css.panel);

  const refreshEditor = mountEditorSettings(panels.get("editor")!, change => apply({}, change));

  function refreshAppearance(value = currentAppearance()) {
    font.value = String(value.baseSize ?? value.systemSize);
    systemSize.disabled = value.baseSize === null;
    scheme.value = value.mode;
    themes.refresh(value);
    language.value = value.language ?? "zh-CN";
    const selected = accentPreset(value.accent);
    swatches.forEach((swatch, index) => swatch.setAttribute("aria-pressed", String(accentPresets[index] === selected)));
    const dark = document.documentElement.dataset.jotScheme === "dark";
    accent.value = selected ? selected[dark ? "dark" : "light"] : value.accent!;
    custom.classList.toggle("is-selected", !selected);
    css.refresh(value.stylesheet);
    refreshEditor(value.editing);
  }
  onAppearanceChange(refreshAppearance);
  refreshAppearance();

  let preferences: GlobalBindings = { ...current.preferences, local: { ...current.preferences.local } };
  let recording: string | undefined;
  const shortcuts = element("form");
  const controls = new Map<string, {label: string; button: HTMLButtonElement; clear?: HTMLButtonElement}>();
  const status = element("p", "settings-detail muted", () => current.shortcutError ?? "");
  status.setAttribute("role", "status");

  function valueOf(id: string) {
    return id.startsWith("global:") ? preferences[id.slice(7) as GlobalAction]
      : effectiveShortcut(id, preferences.local ?? {});
  }
  function renderBindings() {
    for (const [id, {button, label, clear}] of controls) {
      const value = valueOf(id);
      bindLabel(button, "text", () => recording === id ? t("正在录入…") : shortcutLabel(value));
      bindLabel(button, "aria-label", () => message(label) + " " + button.textContent);
      button.setAttribute("aria-pressed", String(recording === id));
      bindLabel(button, "data-tip", () => recording === id ? t("取消") : t("录入"));
      if (clear) clear.hidden = value == null;
    }
  }

  async function record(id?: string) {
    recording = id;
    renderBindings();
    try {
      await invoke("record_shortcut", { active: id !== undefined });
    } catch (error) {
      recording = undefined;
      renderBindings();
      throw error;
    }
  }
  let committed = preferences;
  async function persist(next: GlobalBindings) {
    navigation.inert = true;
    shortcuts.inert = true;
    try {
      await invoke("save_settings", { preferences:next });
      committed = preferences = next;
      bindLabel(status, "text", localized("已自动保存"));
      autoSaved();
    } catch (error) {
      preferences = committed;
      bindLabel(status, "text", message(String(error)));
      throw error;
    } finally { navigation.inert = false; shortcuts.inert = false; renderBindings(); filterShortcuts(); }
  }
  const conflictActions = element("div", "settings-field-controls");
  function putKey(next: GlobalBindings, id: string, value: string | null) {
    if (id.startsWith("global:")) return {...next, [id.slice(7)]:value};
    const local = {...next.local};
    if (value === effectiveShortcut(id, {})) delete local[id]; else local[id] = value;
    return {...next, local};
  }
  async function setKey(id: string, value: string | null) {
    await record();
    conflictActions.replaceChildren();
    const other = value && [...controls.keys()].find(key => key !== id && normalized(valueOf(key) ?? "") === normalized(value));
    if (other) {
      bindLabel(status, "text", () => t("该快捷键已被「{action}」使用", {action:message(controls.get(other)!.label)}));
      status.classList.add("image-error");
      const clear = () => { conflictActions.replaceChildren(); status.textContent = ""; status.classList.remove("image-error"); };
      const replace = button(localized("替换原快捷键"), async () => {
        clear();
        await persist(putKey(putKey(preferences, other, null), id, value));
      });
      conflictActions.append(replace, button(localized("取消"), clear));
      return;
    }
    status.classList.remove("image-error");
    await persist(putKey(preferences, id, value));
  }
  function keyField(id: string, label: string) {
    const control = button("", () => record(recording === id ? undefined : id), "recording-key");
    control.id = id.startsWith("global:") ? "key-" + id.slice(7) : "key-local-" + id;
    const clear = button(localized("清除"), () => setKey(id, null));
    if (clear) bindLabel(clear, "aria-label", () => t("清除“{action}”的快捷键", { action: message(label) }));
    controls.set(id, {label, button:control, clear});
    const row = field(() => message(label), clear ? [control, clear] : control, control.id);
    row.dataset.command = id;
    return row;
  }
  const reset = button(localized("恢复默认"), async () => {
    await record();
    await persist({...current.defaults, notes:preferences.notes, local:{}});
  });
  const shortcutActions = element("div", "settings-group shortcut-actions");
  const buttons = element("div", "settings-field-controls");
  buttons.append(reset);
  const searchKeys = element("input");
  searchKeys.type = "search";
  bindLabel(searchKeys, "placeholder", localized("搜索操作或快捷键"));
  bindLabel(searchKeys, "aria-label", () => searchKeys.placeholder);
  const filters = element("div", "settings-filters");
  let filter = "全部";
  for (const label of ["全部","全局","应用与编辑器","已自定义"] as const) {
    const chip = button(localized(label), () => {
      filter = label;
      for (const item of filters.children) item.setAttribute("aria-pressed", String(item === chip));
      filterShortcuts();
    });
    chip.setAttribute("aria-pressed", String(label === filter));
    filters.append(chip);
  }
  shortcutActions.append(searchKeys, filters, buttons, status, conflictActions);
  shortcuts.append(shortcutActions);
  const globalGroup = element("section", "settings-group");
  globalGroup.append(element("h2", undefined, localized("全局快捷键")));
  for (const [id, label] of globalActions) globalGroup.append(keyField("global:" + id, label));
  shortcuts.append(globalGroup);
  const groups = new Map<string, HTMLElement>();
  function group(title: string) {
    let section = groups.get(title);
    if (!section) {
      section = element("section", "settings-group");
      section.append(element("h2", undefined, () => message(title)));
      groups.set(title, section);
      shortcuts.append(section);
    }
    return section;
  }
  for (const row of commands) group(row.group).append(keyField(row.id, row.label));
  const fixed = element("details", "settings-group");
  shortcuts.append(fixed);
  fixed.append(element("summary", undefined, localized("内置导航与系统快捷键（只读）")));
  for (const row of fixedShortcuts) fixed.append(field(() => message(row.label), element("kbd", "settings-key", row.key)));
  function filterShortcuts() {
    const query = searchKeys.value.trim().toLocaleLowerCase();
    for (const section of [globalGroup, ...groups.values(), fixed]) {
      const heading = section.querySelector("h2")?.textContent ?? "";
      const rows = Array.from(section.querySelectorAll<HTMLElement>(".settings-field"));
      for (const row of rows) {
        const label = row.querySelector("label,span")?.textContent ?? "";
        const key = row.querySelector(".recording-key,kbd")?.textContent ?? "";
        const id = row.dataset.command;
        const global = id?.startsWith("global:") ?? false;
        const custom = id && (global ? valueOf(id) !== current.defaults[id.slice(7) as GlobalAction] : Object.prototype.hasOwnProperty.call(preferences.local ?? {}, id));
        row.hidden = (filter === "全局" && !global || filter === "应用与编辑器" && global || filter === "已自定义" && !custom) || !!query && !(heading + " " + label + " " + key).toLocaleLowerCase().includes(query);
      }
      section.hidden = rows.every(row => row.hidden);
    }
  }
  searchKeys.addEventListener("input", filterShortcuts);
  window.addEventListener("jot:language", () => { renderBindings(); filterShortcuts(); });
  renderBindings();
  shortcuts.addEventListener("submit", event => event.preventDefault());
  function acceptNative(chord: string) {
    const id = recording;
    if (!id) return;
    void setKey(id, chord).catch(report);
  }
  window.addEventListener("keydown", event => {
    if (!recording || event.isComposing || event.repeat) return;
    if (event.key === "Escape" || event.key === "Tab" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      if (event.key === "Escape") event.preventDefault();
      void record().catch(report);
      return;
    }
    if (["Shift", "Alt", "Control", "Meta"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    const value = recordedShortcut(event, recording.startsWith("global:"));
    if (value) acceptNative(value);
    else status.textContent = desktopPlatform.recordingHint;
  }, true);
  window.addEventListener("blur", () => { if (recording) void record().catch(report); });
  await getCurrentWindow().listen<string>(events.shortcutRecorded, event => acceptNative(event.payload));
  panels.get("shortcuts")!.append(shortcuts);

  const loadFiling = mountFilingSettings(panels.get("filing")!);
  const permission = element("p", "settings-detail muted");
  permission.setAttribute("role", "status");
  const authorization = element("section", "settings-group");
  const help = accessibilityHelp();
  const requestAccess = button(localized("授权辅助功能…"), () => invoke("request_accessibility"));
  authorization.append(
    element("h2", undefined, localized("macOS 辅助功能")),
    element("p", "settings-detail", localized("授权后，你可以把便签贴靠在任意软件旁，切回该软件时便签会自动出现。")),
    permission, requestAccess, help,
  );
  if (desktopPlatform.usesAccessibilityPermission) panels.get("windows")!.append(authorization);
  else panels.get("windows")!.append(element("p","settings-detail",() => desktopPlatform.hostWindows ? t("可以在窗口列表中选择要关联的应用窗口。") : t("当前桌面支持全局便签。")));

  let stopCheckingPermission: (() => void) | undefined;
  function showPermission(trusted: boolean) {
    bindLabel(permission, "text", () => trusted ? t("✓ 已开启辅助功能权限（支持将便签贴靠到其他软件）") : t("当前运行的 Jotiva 尚未获得授权"));
    for (const item of authorization.children) if (item instanceof HTMLElement && item !== permission) item.hidden = trusted;
    permission.classList.toggle("permission-enabled", trusted);
  }
  showPermission(current.trusted);
  const notePage = panels.get("windows")!;
  const noteDefaults: NotePreferences = {capture:"global", dockEdge:"right", dockHoverExpand:true, close:"dismiss"};
  const notePrefs = () => preferences.notes ?? noteDefaults;
  const noteFields = element("section", "settings-group");
  async function saveNote(patch: Partial<NotePreferences>) {
    noteFields.inert = true;
    try { await persist({...preferences, notes:{...notePrefs(), ...patch}}); }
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

  const loadImages = mountImageSettings(panels.get("images")!);
  let activeSection: Section | undefined;
  let confirming = false;
  async function show(id: Section) {
    if (confirming || activeSection === id) return;
    const previous = activeSection === "images" ? loadImages : activeSection === "filing" ? loadFiling : undefined;
    if (previous?.isDirty()) {
      confirming = true;
      try {
        if (await fileDialog(t("有未保存的更改"), t("放弃更改并切换"), {
          detail:t("切换页面会丢失当前未保存的设置，是否放弃更改？"), cancelLabel:t("留在当前页"),
        }) === undefined) return;
        previous.discard();
      } finally { confirming = false; }
    }
    activeSection = id;
    feedback.textContent = "";
    if (!panels.has(id)) return;
    if (recording) void record().catch(report);
    for (const [key, pane] of panels) {
      const tab = nav.get(key)!;
      pane.hidden = key !== id;
      if (key === id) tab.setAttribute("aria-current", "page");
      else tab.removeAttribute("aria-current");
    }
    content.scrollTop = 0;
    if (id === "appearance") void themes.load().catch(report);
    if (id === "images") void loadImages.load().catch(report);
    if (id === "filing") void loadFiling.load();
    stopCheckingPermission?.();
    stopCheckingPermission = undefined;
    if (id === "windows" && desktopPlatform.usesAccessibilityPermission) {
      stopCheckingPermission = watchAccessibility(showPermission, error => { permission.textContent = String(error); });
    }
  }
  await Promise.all([
    getCurrentWindow().listen<Section>(events.settingsSection, ({ payload }) => show(payload)),
    getCurrentWindow().listen(events.imageSettingsChanged, () => { void loadImages.load().catch(report); }),
  ]);
  const initial = (window as Window & { __jotSettingsSection?: Section }).__jotSettingsSection;
  show(initial ?? "appearance");
}
