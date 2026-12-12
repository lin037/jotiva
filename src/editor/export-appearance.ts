import type { ExportAppearance } from "../api/exports";
import { accentColors } from "../appearance/accent";

const roles = ["bg", "text", "muted", "accent", "line", "line-strong", "quote", "surface", "accent-fill",
  "on-accent", "error", "active", ...Array.from({ length: 12 }, (_, index) => `series-${index + 1}`)];

export function captureExportAppearance(): ExportAppearance {
  const root = document.documentElement;
  const editor = document.querySelector<HTMLElement>(".jot-editor");
  const fontFamily = editor ? getComputedStyle(editor).fontFamily : getComputedStyle(root).getPropertyValue("--jot-editor-font-family").trim();
  const sample = document.createElement("span");
  sample.hidden = true;
  (editor ?? document.body).append(sample);
  const colors: Record<string, string> = {};
  try {
    const style = getComputedStyle(sample);
    for (const role of roles) {
      sample.style.color = `var(--jot-color-${role})`;
      colors[role] = style.color;
    }
  } finally {
    sample.remove();
  }
  return { scheme: root.dataset.jotScheme === "dark" ? "dark" : "light", fontFamily, colors };
}

export function applyExportAppearance(root: HTMLElement, appearance: ExportAppearance | undefined) {
  root.dataset.jotExportPalette = "";
  root.dataset.jotScheme = appearance?.scheme ?? "light";
  if (appearance?.fontFamily) root.style.setProperty("--jot-export-font", appearance.fontFamily);
  else root.style.removeProperty("--jot-export-font");
  const accent = accentColors(null, root.dataset.jotScheme === "dark");
  const defaults: Record<string, string> = { accent: accent.ink, "accent-fill": accent.fill, "on-accent": accent.onFill };
  for (const role of roles) {
    const property = `--jot-color-${role}`;
    const value = appearance?.colors[role] ?? defaults[role];
    if (value && CSS.supports("color", value)) root.style.setProperty(property, value);
    else root.style.removeProperty(property);
  }
}
