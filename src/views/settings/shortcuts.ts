import { onWindowEvent } from "../../api/events";
import * as api from "../../api";
import { field } from "./controls";
import { t, message, bindLabel, localized } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import type { GlobalBindings, GlobalAction } from "../../api/settings";
import { commands, effectiveShortcut, normalized, fixedShortcuts, globalActions, recordedShortcut, shortcutLabel } from "../../desktop/shortcuts";
import { events } from "../../api";
import { button, element, report } from "../../ui/dom";

import type { SettingsView } from "../../api/settings";
type Control = {label: string; button: HTMLButtonElement; clear: HTMLButtonElement};

export async function mountShortcuts(page: HTMLElement, current: SettingsView, navigation: HTMLElement, content: HTMLElement, autoSaved: () => void) {
  let preferences: GlobalBindings = { ...current.preferences, local: { ...current.preferences.local } };
  let recording: string | undefined;
  const shortcuts = element("form");
  const controls = new Map<string, Control[]>();
  const status = element("p", "settings-detail muted", () => current.shortcutError ?? "");
  status.setAttribute("role", "status");
  const conflictActions = element("div", "settings-field-controls");

  function mountFeedback(container: HTMLElement) {
    return () => container.append(status, conflictActions);
  }

  function valueOf(id: string) {
    return id.startsWith("global:") ? preferences[id.slice(7) as GlobalAction]
      : effectiveShortcut(id, preferences.local ?? {});
  }
  function renderControl(id: string, {button, label, clear}: Control) {
    const value = valueOf(id);
    bindLabel(button, "text", () => recording === id ? t("正在录入…") : shortcutLabel(value));
    bindLabel(button, "aria-label", () => message(label) + " " + button.textContent);
    button.setAttribute("aria-pressed", String(recording === id));
    bindLabel(button, "data-tip", () => recording === id ? t("取消") : t("录入"));
    clear.hidden = value == null;
  }

  function renderBindings() {
    for (const [id, fields] of controls) {
      for (const control of fields) renderControl(id, control);
    }
  }

  async function record(id?: string) {
    recording = id;
    renderBindings();
    try {
      await api.recordShortcut({ active: id !== undefined });
    } catch (error) {
      recording = undefined;
      renderBindings();
      throw error;
    }
  }
  let committed = preferences;
  async function persist(next: GlobalBindings) {
    navigation.inert = true;
    content.inert = true;
    conflictActions.replaceChildren();
    status.classList.remove("image-error");
    try {
      await api.saveSettings({ preferences:next });
      committed = preferences = next;
      bindLabel(status, "text", localized("已自动保存"));
      autoSaved();
    } catch (error) {
      preferences = committed;
      bindLabel(status, "text", message(String(error)));
      throw error;
    } finally { navigation.inert = false; content.inert = false; renderBindings(); filterShortcuts(); }
  }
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
      const [{label}] = controls.get(other)!;
      bindLabel(status, "text", () => t("该快捷键已被「{action}」使用", {action:message(label)}));
      status.classList.add("image-error");
      const replace = button(localized("替换原快捷键"), () => persist(putKey(putKey(preferences, other, null), id, value)));
      conflictActions.append(replace, button(localized("取消"), () => {
        conflictActions.replaceChildren();
        bindLabel(status, "text", "");
        status.classList.remove("image-error");
      }));
      return;
    }
    await persist(putKey(preferences, id, value));
  }
  function createKeyField(id: string, label: string): HTMLElement {
    const fields = controls.get(id) ?? [];
    const control = button("", () => record(recording === id ? undefined : id), "recording-key");
    control.id = id.startsWith("global:") ? "key-" + id.slice(7) : "key-local-" + id;
    if (fields.length) control.id += "-" + (fields.length + 1);
    const clear = button(localized("清除"), () => setKey(id, null));
    bindLabel(clear, "aria-label", () => t("清除“{action}”的快捷键", { action: message(label) }));
    const instance = {label, button:control, clear};
    fields.push(instance);
    controls.set(id, fields);
    renderControl(id, instance);
    const row = field(() => message(label), [control, clear], control.id);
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
  shortcutActions.append(searchKeys, filters, buttons);
  const showShortcutFeedback = mountFeedback(shortcutActions);
  showShortcutFeedback();
  shortcuts.append(shortcutActions);
  const globalGroup = element("section", "settings-group");
  globalGroup.append(element("h2", undefined, localized("全局快捷键")));
  for (const [id, label] of globalActions) globalGroup.append(createKeyField("global:" + id, label));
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
  for (const row of commands) group(row.group).append(createKeyField(row.id, row.label));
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
  await onWindowEvent(events.shortcutRecorded, event => acceptNative(event.payload));
  page.append(shortcuts);

  return {
    preferences: () => preferences, persist, createKeyField, mountFeedback, showShortcutFeedback,
    stopRecording() { if (recording) void record().catch(report); },
  };
}
