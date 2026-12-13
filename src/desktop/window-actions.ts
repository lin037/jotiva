import * as api from "../api";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { finishDocumentNames } from "../features/document-bar/file-name";
import { report, root } from "../ui/dom";

export function saveBeforeClose(confirm: () => Promise<void>) {
  let closing = false;
  return getCurrentWindow().onCloseRequested(async event => {
    event.preventDefault();
    if (closing) return;
    closing = true;
    root.inert = true;
    try {
      await finishDocumentNames();
      await confirm();
    } catch (error) {
      report(error);
      void api.cancelQuit().catch(report);
    } finally {
      root.inert = false;
      closing = false;
    }
  });
}
