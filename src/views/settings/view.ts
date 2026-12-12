import { mountAssociations } from "./associations";
import { mountFilingSettings } from "./filing";
import { mountAppearance } from "./appearance";
import { mountShortcuts } from "./shortcuts";
import { mountStartup } from "./startup";
import { mountWindows } from "./windows";
import { onWindowEvent } from "../../api/events";
import type { Section, SettingsTarget, SettingsView } from "../../api/settings";
import { confirmDialog, toast } from "../../ui/feedback";
import { mountImageSettings } from "./images";
import { t, bindLabel, localized } from "../../i18n";
import { secondaryTitlebar } from "../../desktop/titlebar";
import { events } from "../../api";
import { mountUpdateSettings } from "../../desktop/updates";
import { icon } from "../../ui/chrome";
import { button, element, report, root } from "../../ui/dom";
import "./settings.css";

const sections = [
  ["appearance", localized("界面外观"), "appearance"],
  ["editor", localized("编辑选项"), "format"],
  ["windows", localized("便签窗口"), "window"],
  ["images", localized("图片管理"), "image"],
  ["filing", localized("AI 智能归档"), "folder"],
  ["shortcuts", localized("快捷键"), "keys"],
  ["startup", localized("启动与托盘"), "settings"],
  ["updates", localized("软件更新"), "download"],
] as const;

export async function mount(current: SettingsView) {
  secondaryTitlebar(localized("Jotiva 设置"));
  root.className = "settings-view jot-settings";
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
    const heading = element("header", "settings-page-heading");
    heading.append(element("h1", undefined, title));
    page.append(heading);
    content.append(page);
    panels.set(id, page);
  }
  root.append(navigation, content);
  mountUpdateSettings(panels.get("updates")!);

  let activeSection: Section | undefined;
  const autoSaveSections = new Set<Section>(["appearance", "editor", "windows", "shortcuts", "startup"]);
  const feedback = element("p", "settings-autosave muted");
  feedback.setAttribute("role", "status");
  const autoSaved = () => {
    if (activeSection && autoSaveSections.has(activeSection)) toast(feedback, localized("已自动保存"));
  };
  const themes = mountAppearance(panels, autoSaved);
  const bindings = await mountShortcuts(panels.get("shortcuts")!, current, navigation, content, autoSaved);
  let watchAssociations: ReturnType<typeof mountAssociations> | undefined;
  let watchStartup: ReturnType<typeof mountStartup> | undefined;
  let watchWindows: ReturnType<typeof mountWindows> | undefined;
  const loadFiling = mountFilingSettings(panels.get("filing")!);
  const loadImages = mountImageSettings(panels.get("images")!);
  let confirming = false;
  async function show(id: Section) {
    if (confirming || activeSection === id) return;
    const previous = activeSection === "images" ? loadImages : activeSection === "filing" ? loadFiling : undefined;
    if (previous?.isDirty()) {
      confirming = true;
      try {
        if (!await confirmDialog(t("有未保存的更改"), t("放弃更改并切换"), {
          detail:t("切换页面会丢失当前未保存的设置，是否放弃更改？"), cancelLabel:t("留在当前页"),
        })) return;
        previous.discard();
      } finally { confirming = false; }
    }
    activeSection = id;
    bindLabel(feedback, "text", autoSaveSections.has(id) ? localized("更改自动保存")
      : id === "images" ? localized("全局设置需手动保存")
      : id === "filing" ? localized("更改后请保存设置") : "");
    if (!panels.has(id)) return;
    panels.get(id)!.querySelector(".settings-page-heading")!.append(feedback);
    bindings.stopRecording();
    for (const [key, pane] of panels) {
      const tab = nav.get(key)!;
      pane.hidden = key !== id;
      if (key === id) tab.setAttribute("aria-current", "page");
      else tab.removeAttribute("aria-current");
    }
    content.scrollTop = 0;
    if (id === "appearance") void themes.load().catch(report);
    if (id === "startup") watchStartup ??= mountStartup(panels.get(id)!, bindings);
    watchStartup?.(id === "startup");
    if (id === "windows") watchWindows ??= mountWindows(panels.get(id)!, current.trusted, bindings);
    watchWindows?.(id);
    if (id === "editor") watchAssociations ??= mountAssociations(panels.get(id)!);
    watchAssociations?.(id === "editor");
    if (id === "shortcuts") bindings.showShortcuts();
    if (id === "filing") void loadFiling.load();
    if (id === "images") await loadImages.load().catch(report);
  }
  async function openTarget(target: SettingsTarget) {
    if (target !== "imageUpload") return show(target);
    await show("images");
    if (activeSection === "images") await loadImages.newUpload();
  }
  await Promise.all([
    onWindowEvent(events.settingsSection, ({ payload }) => { void openTarget(payload).catch(report); }),
    onWindowEvent(events.imageSettingsChanged, () => { void loadImages.load().catch(report); }),
  ]);
  const initial = (window as Window & { __jotSettingsSection?: SettingsTarget }).__jotSettingsSection;
  void openTarget(initial ?? "appearance").catch(report);
}
