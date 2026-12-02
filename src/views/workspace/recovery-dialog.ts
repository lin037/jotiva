import { recoveryNotes, type NoteId, type RecoveryNote } from "../../api";
import { displayPath } from "../../desktop/platform";
import { localized, message, t } from "../../i18n";
import { button, element, report } from "../../ui/dom";
import { confirmDialog } from "../../ui/feedback";
import "../../styles/dialog.css";

export function showRecoveryNotes(open: (id: NoteId) => unknown) {
  const heading = element("h2", undefined, localized("待恢复"));
  heading.id = "recovery-notes-title";
  const dialog = element("dialog", "sheet jot-dialog sheet-with-scroll-body recovery-notes");
  dialog.setAttribute("aria-labelledby", heading.id);
  const form = element("form");
  form.addEventListener("submit", event => event.preventDefault());
  const body = element("div", "sheet-scroll-body recovery-notes-body");
  const status = element("p");
  status.setAttribute("role", "alert");
  status.hidden = true;
  const close = button(localized("关闭"), () => dialog.close());
  const actions = element("div", "sheet-actions");
  actions.append(close);
  form.append(heading, body, status, actions);
  dialog.append(form);
  let busy = false;
  dialog.addEventListener("cancel", event => { if (busy) event.preventDefault(); });
  dialog.addEventListener("close", () => dialog.remove(), { once: true });

  async function run(action: () => Promise<void>) {
    if (busy) return;
    busy = body.inert = close.disabled = true;
    status.hidden = true;
    try {
      await action();
    } catch (error) {
      if (dialog.open) {
        status.textContent = message(String(error));
        status.hidden = false;
      } else {
        report(error);
      }
    } finally {
      busy = body.inert = close.disabled = false;
    }
  }

  function row(note: RecoveryNote) {
    const item = element("li", "recovery-note");
    const path = displayPath(note.path);
    const controls = element("div", "sheet-actions");
    const existing = note.matchingInboxId;
    if (existing !== undefined) {
      controls.append(button(localized("打开收件箱文档"), () => run(async () => {
        dialog.close();
        await open(existing);
      })));
    }
    controls.append(button(localized("重新定位…"), () => run(async () => {
      if (note.hasSnapshot && !await confirmDialog(t("重新定位原文档"), t("选择文件…"), {
        detail: t("所选文件会成为这条记录的正文。要保留现有正文，请先恢复副本。"),
      })) return;
      if (await recoveryNotes.locate(note.id)) {
        dialog.close();
        await open(note.id);
      }
    })));
    if (note.hasSnapshot) {
      controls.append(button(localized("恢复副本"), () => run(async () => {
        const id = await recoveryNotes.restore(note.id);
      dialog.close();
        await open(id);
      })));
    }
    controls.append(button(localized("忘记记录…"), () => run(async () => {
      if (!await confirmDialog(t("忘记「{name}」的记录？", { name: note.title }), t("忘记记录"), {
        detail: note.hasSnapshot ? t("此操作会移除保存的正文副本。") : path,
      })) return;
      await recoveryNotes.forget(note.id);
      await reload();
      close.focus();
    })));
    item.append(element("strong", undefined, note.title), element("p", "folder-location", path),
      ...(existing === undefined ? [] : [element("p", "muted", localized("收件箱有同名、同正文的文档"))]),
      ...(note.hasSnapshot ? [] : [element("p", "muted", localized("没有可恢复的正文副本"))]), controls);
    return item;
  }

  async function reload() {
    const notes = await recoveryNotes.list();
    if (notes.length === 0) {
      body.replaceChildren(element("p", "muted", localized("没有待恢复的文档")));
      return;
    }
    const list = element("ul", "recovery-notes-list");
    list.setAttribute("role", "list");
    list.append(...notes.map(row));
    body.replaceChildren(list);
  }

  body.append(element("p", "muted", localized("正在读取…")));
  document.body.append(dialog);
  dialog.showModal();
  void run(reload).then(() => { if (dialog.open) close.focus(); });
}
