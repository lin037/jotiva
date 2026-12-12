import * as api from "../api";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { desktopPlatform, primaryPressed } from "./platform";
import { report } from "../ui/dom";
import { containingFolderRow } from "../features/file-tree/rows";
import { environment } from "./environment";

import type { ImportDestination } from "../api/notes";

function destinationOf(row: Element | null | undefined): ImportDestination | null {
  if (!(row instanceof HTMLElement)) return null;
  if (row.dataset.directory) return { kind: "workspace", path: row.dataset.directory };
  if (row.dataset.archiveFolder !== undefined) {
    return { kind: "archive", folder: row.dataset.archiveFolder ? Number(row.dataset.archiveFolder) : null };
  }
  return null;
}

function dropTarget(target: Element | null) {
  return {
    destination: destinationOf(containingFolderRow(target)),
    addFolders: target?.closest("[data-workspace-drop]") != null,
  };
}

export function bindFileDrop() {
  const modal = () => !!document.querySelector("dialog[open]");
  document.addEventListener("keydown", event => {
    if (event.isComposing || event.repeat || event.altKey || event.shiftKey || !primaryPressed(event) ||
      event.code !== "KeyV" || modal()) return;
    const destination = destinationOf(document.activeElement);
    if (!destination) return;
    event.preventDefault();
    void api.pasteDocuments({ destination }).catch(report);
  });
  document.addEventListener("paste", event => {
    const destination = destinationOf(document.activeElement);
    if (!destination || modal()) return;
    event.preventDefault();
    void api.pasteDocuments({ destination }).catch(report);
  });
  if (!desktopPlatform.nativePasteboard) {
    const webview = getCurrentWebview();
    if (webview.label === "main") void webview.onDragDropEvent(({ payload }) => {
      if (payload.type !== "drop" || modal()) return;
      const { x, y } = payload.position;
      // Wry passes GTK widget coordinates on Linux and physical client pixels on Windows.
      const scale = environment.os === "linux" ? 1 : devicePixelRatio;
      const target = document.elementFromPoint(x / scale, y / scale);
      void api.finishDocumentDrop({ paths: payload.paths, ...dropTarget(target) }).catch(report);
    }).catch(report);
    return;
  }
  document.addEventListener("dragover", event => {
    if (event.dataTransfer?.types.includes("Files") && !modal()) event.preventDefault();
  }, true);
  document.addEventListener("drop", event => {
    if (modal()) return;
    const target = dropTarget(event.target instanceof Element ? event.target : null);
    const files = Array.from(event.dataTransfer?.files ?? []);
    const names = files.map(file => file.name)
      .filter(name => target.addFolders || /\.(md|markdown|txt)$/iu.test(name));
    if (!names.length) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    void api.openDroppedMarkdown({ names, ...target }).catch(report);
  }, true);
}
