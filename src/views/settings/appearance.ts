import type { Section } from "../../api/settings";
import { field, select } from "./controls";
import { mountGlobalCss, mountThemeSettings } from "./themes";
import { t, message, bindLabel, localized } from "../../i18n";
import { accentPreset, accentPresets } from "../../appearance/accent";
import type { AppearancePreferences, ThemeMode } from "../../api/settings";
import { currentAppearance, onAppearanceChange, saveAppearance } from "../../appearance/preferences";
import { button, element, report } from "../../ui/dom";
import { helpTip } from "../../ui/help-tip";

import { createTaskQueue } from "../../lib/async";
import { mountEditorSettings, type EditingPatch } from "./editor";
export function mountAppearance(panels: Map<Section, HTMLElement>, autoSaved: () => void) {
  const saves = createTaskQueue();
  function apply(patch: Partial<AppearancePreferences>, editor?: EditingPatch) {
    const request = saves.run(() => {
      const { baseSize, mode, themePreset, themeFile, accent, language, editing } = currentAppearance();
      const changes = typeof editor === "function" ? editor(editing) : editor;
      return saveAppearance({ baseSize, mode, themePreset, themeFile, accent, language, editing: { ...editing, ...changes }, ...patch });
    });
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
    field(localized("界面主题"), themes.preset, themes.preset.id,
      helpTip(localized("查看界面主题说明"), localized("主题决定界面配色和样式，浅色或深色由下方的界面模式决定。可在「我的主题」导入 CSS。"))),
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

  return themes;
}
