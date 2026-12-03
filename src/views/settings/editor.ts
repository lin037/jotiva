import { field, select } from "./controls";
import { t, bindLabel, localized } from "../../i18n";
import type { EditingPreferences, HeadingScale, WritingFont } from "../../api/settings";
import { currentAppearance, defaultHeadingScale } from "../../appearance/preferences";
import { button, disclosureSummary, element, report } from "../../ui/dom";
import { helpTip, withHelp } from "../../ui/help-tip";

export type EditingPatch = Partial<EditingPreferences> | ((value: EditingPreferences) => Partial<EditingPreferences>);

export function mountEditorSettings(page: HTMLElement, change: (patch: EditingPatch) => Promise<unknown>) {
  const family = select<WritingFont>("writing-font", [["system", localized("系统字体")], ["serif", localized("衬线")], ["mono", localized("等宽")]], font => change({ font }));
  const editing = element("section", "settings-group");
  editing.append(element("h2", undefined, localized("正文")), field(localized("正文字体"), family, family.id));
  const behavior = element("section", "settings-group");
  behavior.append(element("h2", undefined, localized("编辑器偏好")));
  const toggles = [
    ["ruledPaper", localized("横线稿纸")],
    ["typewriter", localized("打字机模式")],
    ["wrapCode", localized("代码块内自动换行")],
    ["foldHeadings", localized("允许折叠文档标题")],
    ["previewTabs", localized("单击文件时先预览")],
    ["toolbar", localized("显示主编辑器工具栏")],
  ] as const;
  const checkboxes = new Map<typeof toggles[number][0], HTMLInputElement>();
  for (const [key, label] of toggles) {
    const check = element("input");
    check.type = "checkbox";
    check.id = key;
    check.addEventListener("change", () => { void change({ [key]: check.checked }).catch(report); });
    checkboxes.set(key, check);
    const help = key === "typewriter"
      ? helpTip(localized("查看打字机模式说明"), localized("输入时让光标留在窗口中部附近。文首照常显示，文尾留出滚动空间。"))
      : key === "previewTabs"
        ? helpTip(localized("查看预览标签说明"), localized("单击其他文件会替换当前预览标签。双击标签或编辑正文后会保留该标签。"))
        : undefined;
    (key === "ruledPaper" ? editing : behavior).append(field(label, check, check.id, help));
  }
  const headings = element("details", "settings-group");
  const headingBar = element("div", "settings-heading-bar");
  const resetHeadings = button(localized("恢复默认"), () => change({ headingScale: null }));
  resetHeadings.id = "reset-heading-scale";
  headingBar.append(withHelp(element("h2", undefined, localized("标题字号")),
    helpTip(localized("查看标题字号说明"), localized("以正文为 100%，可设为 80%–240%。"))), resetHeadings);
  headings.append(disclosureSummary(localized("自定义各级标题字号比例")), headingBar);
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
