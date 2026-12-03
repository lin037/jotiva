import * as api from "../../api";
import { t } from "../../i18n";
import { desktopPlatform, displayPath } from "../../desktop/platform";
import { deleteSelectionPressed } from "../../desktop/platform";
import { copyText, popupMenu } from "../../desktop/context-menu";
import { report } from "../../ui/dom";
import { fileName } from "../../features/document-bar/file-name";
import { fileDialog } from "../../ui/file-dialog";
import "./file-selection.css";

/** Selection follows visible file paths across row repaints; opening a file remains a separate action. */
export function fileSelection(panel: HTMLElement, rename: (row: HTMLElement) => void,
  relative: (path: string) => string, flush: (paths: string[]) => Promise<void>) {
  const selected = new Set<string>();
  let anchor: HTMLElement | undefined;
  let lastClick = -Infinity;
  const rows = () => Array.from(panel.querySelectorAll<HTMLElement>("button[data-file]"));
  const sync = (row: HTMLElement) => {
    const pressed = String(selected.has(row.dataset.file!));
    if (row.getAttribute("aria-pressed") !== pressed) row.setAttribute("aria-pressed", pressed);
  };
  const paint = () => {
    panel.classList.toggle("has-file-selection", selected.size > 0);
    if (selected.size > 1) {
      rows().forEach(sync);
      return;
    }
    const path = selected.values().next().value;
    const targets = 'button[data-file][aria-pressed="true"]' + (path ? `, button[data-file="${CSS.escape(path)}"]` : "");
    panel.querySelectorAll<HTMLElement>(targets).forEach(sync);
  };
  function clear() { selected.clear(); anchor = undefined; lastClick = -Infinity; paint(); }
  function paths(row: HTMLElement) {
    const path = row.dataset.file;
    if (!path || !selected.has(path)) return path ? [path] : [];
    return [...new Set(rows().map(item => item.dataset.file!).filter(file => selected.has(file)))];
  }
  panel.addEventListener("click", event => {
    const row = (event.target as Element).closest<HTMLElement>("button[data-file]");
    if (!row) { if (!(event.target instanceof HTMLInputElement)) clear(); return; }
    const path = row.dataset.file!;
    const toggle = event.metaKey || event.ctrlKey;
    const wasSingle = selected.size === 1 && selected.has(path);
    if (event.shiftKey) {
      const items = rows();
      const start = anchor?.isConnected ? items.indexOf(anchor) : items.findIndex(item => item.dataset.file === anchor?.dataset.file);
      const end = items.indexOf(row);
      if (!toggle) selected.clear();
      if (start >= 0) items.slice(Math.min(start, end), Math.max(start, end) + 1).forEach(item => selected.add(item.dataset.file!));
      else { selected.add(path); anchor = row; }
    } else if (toggle) {
      if (selected.has(path)) selected.delete(path); else selected.add(path);
      anchor = row;
    } else {
      selected.clear(); selected.add(path); anchor = row;
    }
    paint();
    const slowRepeat = event.detail === 1 && wasSingle && Number.isFinite(lastClick) && performance.now() - lastClick >= 500;
    if (toggle || event.shiftKey || slowRepeat) {
      event.preventDefault(); event.stopImmediatePropagation();
      row.focus({ preventScroll: true });
      if (slowRepeat && !toggle && !event.shiftKey) rename(row);
      lastClick = -Infinity;
    } else { lastClick = event.detail === 1 ? performance.now() : -Infinity; }
  }, true);
  // Returning to this file after using the editor is an open, even though its row is still selected.
  document.addEventListener("pointerdown", event => {
    if (!panel.contains(event.target as Node)) lastClick = -Infinity;
  }, true);
  document.addEventListener("keydown", event => {
    if (!panel.contains(event.target as Node)) lastClick = -Infinity;
  }, true);
  async function mutate(files: string[], directory?: string) {
    if (!directory) {
      const sample = files.slice(0, 3).map(fileName).join("、") + (files.length > 3 ? t(" 等") : "");
      if (await fileDialog(t("将选中的 {count} 个文件移到{trash}？", { count: files.length, trash: desktopPlatform.trash }), t("移到{trash}", { trash: desktopPlatform.trash }), { detail: sample }) === undefined) return;
    }
    await flush(files);
    await api.fileSelectionAction({ paths: files, action: directory ? { kind: "move", directory } : { kind: "trash" } });
    clear();
  }
  panel.addEventListener("contextmenu", event => {
    const row = (event.target as Element).closest<HTMLElement>("button[data-file]");
    if (!row) return;
    const files = paths(row);
    lastClick = -Infinity;
    if (files.length <= 1) {
      selected.clear(); selected.add(row.dataset.file!); anchor = row; paint();
      return;
    }
    event.stopImmediatePropagation();
    void popupMenu(event, [
      { label: t("复制绝对路径"), run: () => copyText(files.map(displayPath).join("\n")) },
      { label: t("复制相对路径"), run: () => copyText(files.map(relative).join("\n")) }, null,
      { label: t("移到{trash}…", { trash: desktopPlatform.trash }), run: () => mutate(files) },
    ]);
  }, true);
  panel.addEventListener("keydown", event => {
    if (event.isComposing || event.target instanceof HTMLInputElement) return;
    const row = (event.target as Element).closest<HTMLElement>("button[data-file]");
    if (!row) return;
    if ((event.metaKey || event.ctrlKey) && event.code === "KeyA") {
      event.preventDefault(); rows().forEach(item => selected.add(item.dataset.file!)); paint();
    } else if (event.key === "Escape") { clear(); }
    else if (event.key === "F2" && paths(row).length === 1) { event.preventDefault(); rename(row); }
    else if (deleteSelectionPressed(event)) {
      const files = paths(row);
      if (files.length > 1) { event.preventDefault(); void mutate(files).catch(report); }
    }
  });
  function follow(path?: string) {
    if (path && selected.size === 1 && selected.has(path)) return;
    clear();
    const row = path && panel.querySelector<HTMLElement>(`button[data-file="${CSS.escape(path)}"]`);
    if (row) {
      selected.add(row.dataset.file!);
      anchor = row;
      paint();
    }
  }
  return { sync, paths, move: mutate, clear, follow };
}
