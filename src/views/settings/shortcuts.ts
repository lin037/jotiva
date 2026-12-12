import { onWindowEvent } from "../../api/events";
import * as api from "../../api";
import { field, select } from "./controls";
import { t, message, bindLabel, localized } from "../../i18n";
import { desktopPlatform } from "../../desktop/platform";
import type { GlobalBindings, GlobalAction } from "../../api/settings";
import { commands, effectiveShortcut, normalized, fixedShortcuts, globalActions, recordedShortcut, shortcutLabel } from "../../desktop/shortcuts";
import { events } from "../../api";
import { button, disclosureSummary, element, report } from "../../ui/dom";
import { helpTip, withHelp } from "../../ui/help-tip";
import { iconButton } from "../../ui/chrome";

import type { SettingsView } from "../../api/settings";
type Control = {label: string; button: HTMLButtonElement; clear: HTMLButtonElement};

export async function mountShortcuts(page: HTMLElement, current: SettingsView, navigation: HTMLElement, content: HTMLElement, autoSaved: () => void) {
  let preferences: GlobalBindings = { ...current.preferences, local: { ...current.preferences.local } };
  let capture: { session: number; owner: HTMLButtonElement; command?: string; ready: boolean } | undefined;
  let nextSession = 0;
  let nativeCapture = Promise.resolve();
  const shortcuts = element("form");
  const controls = new Map<string, Control[]>();
  const status = element("p", "settings-detail muted shortcut-status", () => current.shortcutError ?? "");
  status.setAttribute("role", "status");
  const conflictActions = element("div", "settings-field-controls shortcut-conflict-actions");

  function valueOf(id: string) {
    return id.startsWith("global:") ? preferences[id.slice(7) as GlobalAction]
      : effectiveShortcut(id, preferences.local ?? {});
  }
  function renderControl(id: string, {button, label, clear}: Control) {
    const value = valueOf(id);
    const recording = capture?.ready === true && capture.command === id;
    bindLabel(button, "text", () => recording ? t("正在录入…") : shortcutLabel(value));
    bindLabel(button, "aria-label", () => message(label) + " " + button.textContent);
    button.setAttribute("aria-pressed", String(recording));
    bindLabel(button, "data-tip", () => recording ? t("取消") : t("录入"));
    clear.hidden = value == null;
  }

  function renderBindings() {
    for (const [id, fields] of controls) {
      for (const control of fields) renderControl(id, control);
    }
  }

  function renderCapture() {
    renderBindings();
    const searching = capture?.ready === true && capture.owner === pressToSearch;
    pressToSearch.setAttribute("aria-pressed", String(searching));
    searchHint.hidden = !searching;
  }

  async function record(owner?: HTMLButtonElement, command?: string) {
    if (owner && capture?.owner !== owner) owner.focus({ preventScroll: true });
    const next = owner && capture?.owner !== owner ? {session: ++nextSession, owner, command, ready:false} : undefined;
    if (!next && !capture) return nativeCapture;
    capture?.owner.removeAttribute("data-shortcut-capture");
    capture = next;
    capture?.owner.setAttribute("data-shortcut-capture", "");
    renderCapture();
    // Keep arm/disarm requests ordered across focus, navigation, and rapid clicks.
    const pending = nativeCapture.then(() => api.recordShortcut({session: next?.session ?? null}));
    nativeCapture = pending.then(() => {}, () => {});
    try {
      const armed = await pending;
      if (next && capture === next) {
        if (armed) next.ready = true;
        else {
          next.owner.removeAttribute("data-shortcut-capture");
          capture = undefined;
        }
        renderCapture();
      }
    } catch (error) {
      if (capture === next) {
        capture?.owner.removeAttribute("data-shortcut-capture");
        capture = undefined;
        renderCapture();
      }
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
      bindLabel(status, "text", "");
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
  function createKeyField(id: string, label: string, inlineFeedback = false): HTMLElement {
    const fields = controls.get(id) ?? [];
    const showFeedback = () => {
      if (inlineFeedback) showShortcutFeedback(row);
    };
    const control = button("", () => {
      showFeedback();
      return record(control, id);
    }, "recording-key");
    control.id = id.startsWith("global:") ? "key-" + id.slice(7) : "key-local-" + id;
    if (inlineFeedback) control.id += "-2";
    const clear = button(localized("清除"), () => {
      showFeedback();
      return setKey(id, null);
    });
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
    await persist({...current.defaults, notes:preferences.notes, hideDockWhenClosed:preferences.hideDockWhenClosed, local:{}});
  }, "shortcut-reset");
  const shortcutActions = element("div", "settings-group shortcut-actions");
  const searchKeys = element("input");
  searchKeys.type = "search";
  bindLabel(searchKeys, "placeholder", localized("搜索操作或快捷键"));
  bindLabel(searchKeys, "aria-label", () => searchKeys.placeholder);
  const search = element("div", "shortcut-search");
  const pressToSearch = iconButton("keys", localized("按组合键搜索"), localized("按组合键搜索"),
    () => record(pressToSearch));
  pressToSearch.setAttribute("aria-pressed", "false");
  const searchHint = element("p", "settings-detail muted", localized("按下要搜索的快捷键，按 Esc 取消。"));
  searchHint.id = "shortcut-search-hint";
  pressToSearch.setAttribute("aria-describedby", searchHint.id);
  searchHint.setAttribute("role", "status");
  searchHint.hidden = true;
  const filter = select("shortcut-filter", [
    ["all", localized("全部快捷键")], ["global", localized("全局")],
    ["local", localized("应用与编辑器")], ["custom", localized("已自定义")],
  ], () => filterShortcuts());
  bindLabel(filter, "aria-label", localized("筛选快捷键"));
  const empty = element("p", "settings-detail muted", localized("没有匹配的快捷键"));
  empty.setAttribute("role", "status");
  empty.hidden = true;
  search.append(searchKeys, pressToSearch);
  shortcutActions.append(search, filter, reset, searchHint);
  const showShortcutFeedback = (container: HTMLElement = shortcutActions) => container.append(status, conflictActions);
  showShortcutFeedback();
  shortcuts.append(shortcutActions);
  const globalGroup = element("section", "settings-group");
  globalGroup.append(withHelp(element("h2", undefined, localized("全局快捷键")),
    helpTip(localized("查看快捷键录入说明"), [
      [localized("全局快捷键"), localized("即使正在使用其他应用，也可以触发这些操作。")],
      [localized("录入"), localized("点击当前键位，然后按下新组合键。若键位与其他操作冲突，可选择是否替换。")],
    ])));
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
  const fixed = element("details", "settings-group");
  fixed.append(disclosureSummary(localized("内置导航与系统快捷键（只读）")));
  function showShortcuts() {
    showShortcutFeedback();
    if (fixed.parentElement) return;
    for (const [id, label] of globalActions) globalGroup.append(createKeyField("global:" + id, label));
    for (const row of commands) group(row.group).append(createKeyField(row.id, row.label));
    for (const row of fixedShortcuts) fixed.append(field(() => message(row.label), element("kbd", "settings-key", row.key)));
    shortcuts.append(fixed, empty);
    filterShortcuts();
  }
  let composing = false;
  let query = "";
  let searchChord: string | undefined;
  let fixedOpenBeforeSearch: boolean | undefined;
  function filterShortcuts() {
    let found = false;
    if (!fixed.parentElement) return;
    for (const section of [globalGroup, ...groups.values(), fixed]) {
      const heading = section.querySelector("h2")?.textContent ?? "";
      const rows = Array.from(section.querySelectorAll<HTMLElement>(".settings-field"));
      for (const row of rows) {
        const label = row.querySelector("label,span")?.textContent ?? "";
        const id = row.dataset.command;
        const binding = id ? valueOf(id) : null;
        const key = id ? shortcutLabel(binding) : row.querySelector("kbd")?.textContent ?? "";
        const global = id?.startsWith("global:") ?? false;
        const custom = id && (global ? valueOf(id) !== current.defaults[id.slice(7) as GlobalAction] : Object.prototype.hasOwnProperty.call(preferences.local ?? {}, id));
        const excluded = filter.value === "global" && !global || filter.value === "local" && global
          || filter.value === "custom" && !custom;
        const matches = searchChord
          ? (id ? !!binding && normalized(binding) === searchChord : key.split(" / ").includes(shortcutLabel(searchChord)))
          : !query || (heading + " " + label + " " + key).toLocaleLowerCase().includes(query);
        row.hidden = excluded || !matches;
      }
      section.hidden = rows.every(row => row.hidden);
      found ||= !section.hidden;
    }
    if (query || searchChord) {
      fixedOpenBeforeSearch ??= fixed.open;
      if (!fixed.hidden) fixed.open = true;
    } else if (fixedOpenBeforeSearch !== undefined) {
      fixed.open = fixedOpenBeforeSearch;
      fixedOpenBeforeSearch = undefined;
    }
    empty.hidden = found;
  }
  function searchText() {
    const next = searchKeys.value.trim().toLocaleLowerCase();
    if (!searchChord && next === query) return;
    query = next;
    searchChord = undefined;
    filterShortcuts();
  }
  searchKeys.addEventListener("compositionstart", () => { composing = true; });
  searchKeys.addEventListener("compositionend", () => {
    composing = false;
    searchText();
  });
  searchKeys.addEventListener("input", event => {
    if (!composing && !(event instanceof InputEvent && event.isComposing)) searchText();
  });
  window.addEventListener("jot:language", () => {
    renderCapture();
    if (searchChord) searchKeys.value = shortcutLabel(searchChord);
    filterShortcuts();
  });
  shortcuts.addEventListener("submit", event => event.preventDefault());
  function acceptChord(value: string) {
    if (!capture) return;
    const chord = normalized(value);
    if (capture.command) {
      if (capture.command.startsWith("global:") && !/(?:^|\+)(Control|Alt|Super)\+/.test(chord)) {
        status.textContent = desktopPlatform.recordingHint;
        return;
      }
      void setKey(capture.command, chord).catch(report);
    } else {
      searchChord = chord;
      searchKeys.value = shortcutLabel(searchChord);
      filterShortcuts();
      stopRecording();
    }
  }
  let capturedKey: string | undefined;
  window.addEventListener("keyup", event => {
    if (event.code === capturedKey) capturedKey = undefined;
  }, true);
  window.addEventListener("keydown", event => {
    if (event.code === capturedKey) {
      if (event.repeat) {
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      capturedKey = undefined;
    }
    if (!capture || event.isComposing || event.keyCode === 229) return;
    if (event.key === "Escape" || event.key === "Tab" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
      stopRecording();
      return;
    }
    if (["Shift", "Alt", "Control", "Meta"].includes(event.key)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    if (event.repeat) return;
    const value = recordedShortcut(event, capture.command?.startsWith("global:"));
    if (value) {
      capturedKey = event.code;
      acceptChord(value);
    }
    else if (capture.command) status.textContent = desktopPlatform.recordingHint;
  }, true);
  function stopRecording() {
    if (capture) void record().catch(report);
  }
  window.addEventListener("blur", stopRecording);
  window.addEventListener("focusout", event => {
    if (event.target === capture?.owner) stopRecording();
  });
  window.addEventListener("pointerdown", event => {
    if (capture && event.target instanceof Node && !capture.owner.contains(event.target)) stopRecording();
  }, true);
  await onWindowEvent(events.shortcutRecorded, ({payload}) => {
    if (capture?.session === payload.session) acceptChord(payload.chord);
  });
  page.append(shortcuts);

  return {
    preferences: () => preferences, persist, createKeyField, showShortcutFeedback, showShortcuts,
    stopRecording,
  };
}
