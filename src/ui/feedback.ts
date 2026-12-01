import { bindLabel, type Label } from "../i18n";
import { fileDialog } from "./file-dialog";

export function toast(status: HTMLElement, message: Label) {
  bindLabel(status, "text", message);
}

export async function confirmDialog(title: string, action: string, options: { detail?: string; cancelLabel?: string } = {}) {
  return await fileDialog(title, action, options) !== undefined;
}
