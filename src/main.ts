import { getCurrentWindow } from "@tauri-apps/api/window";
import { environment } from "./desktop/environment";
import { loadEditorModules } from "./editor/modules";
import { bindAppearance } from "./appearance/preferences";
import { bindFileDrop } from "./desktop/file-drop";
import { loadLocalShortcuts } from "./desktop/shortcuts";
import { bindFocusRegions } from "./desktop/focus-regions";
import { report } from "./ui/dom";
import { bindTooltips } from "./ui/tooltip";
import "./styles/index.css";

const views = {
  main: () => import("./views/workspace/view"),
  quick: () => import("./views/quick/view"),
} as const;

const label = getCurrentWindow().label;
const quick = label === "quick" || /^quick-[1-9]\d*$/.test(label);
const id = /^document-([1-9]\d*)$/.exec(label)?.[1];
const exporting = label.startsWith("export-");
if (id || (quick && environment.editOnOpen)) void loadEditorModules().catch(() => {});
if (!exporting) {
  bindTooltips();
  bindFocusRegions();
}
if (label === "main" || quick || id) bindFileDrop();
const attachment = /^attach-([1-9]\d*)-(?:main|quick(?:-[1-9]\d*)?|document-[1-9]\d*)$/.exec(label);
if (exporting) {
  void import("./editor/export-runner").then(view => view.runExport(label.slice("export-".length)))
    .catch(async error => {
      console.error(error);
      await (await import("./api/exports")).finishDocumentExport({ failure: "interrupted" });
    });
} else if (attachment) {
  void Promise.all([import("./views/workspace/source-dialog"), bindAppearance()])
    .then(([view]) => view.mountAttachmentPicker(Number(attachment[1]))).catch(report);
} else if (id) {
  void Promise.all([import("./views/document/view"), bindAppearance(), loadLocalShortcuts()])
    .then(([view]) => view.mount(Number(id))).catch(report);
} else if (label === "settings") {
  void Promise.all([import("./views/settings/view"), bindAppearance(), loadLocalShortcuts()])
    .then(([view, , settings]) => view.mount(settings)).catch(report);
} else if (quick || label in views) {
  void Promise.all([views[quick ? "quick" : label as keyof typeof views](), bindAppearance(), loadLocalShortcuts()])
    .then(([view]) => view.mount()).catch(report);
}
