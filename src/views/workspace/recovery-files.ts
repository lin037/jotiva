import { recoveryNotes, type NoteId, type RecoveryNote } from "../../api";
import { popupMenu } from "../../desktop/context-menu";
import { displayPath } from "../../desktop/platform";
import { localized, t } from "../../i18n";
import { iconButton } from "../../ui/chrome";
import { button, element, report } from "../../ui/dom";
import { confirmDialog } from "../../ui/feedback";
import { treeRow } from "./source-tree";

export function recoveryFiles(open: (id: NoteId) => unknown) {
  const branch = element("section");
  const line = element("div", "library-line");
  const list = element("div", "library-notes");
  list.id = "archive-recovery-items";
  list.hidden = true;
  const rows = element("div", "results");
  const toggle = treeRow(localized("待恢复"), false, () => {
    list.hidden = !list.hidden;
    toggle.setAttribute("aria-expanded", String(!list.hidden));
    if (!list.hidden) void refresh();
  });
  toggle.setAttribute("aria-controls", list.id);
  line.append(toggle);
  list.append(rows);
  branch.append(line, list);
  let request = 0;
  let busy = false;

  async function run(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await action();
    } finally {
      busy = false;
    }
  }

  function row(note: RecoveryNote) {
    const item = element("div", "archive-recovery-item");
    const path = displayPath(note.path);
    const existing = note.matchingInboxId;
    const title = element("strong", "node-title", note.title);
    const detail = element("span", "archive-recovery-detail archive-recovery-path muted", path);
    detail.title = path;
    const text = element("div", "archive-recovery-copy");
    if (existing !== undefined) {
      const linked = button("", () => open(existing), "note-row", localized("打开未归档文档"));
      linked.append(title);
      text.append(linked);
    } else text.append(title);
    text.append(detail);
    if (existing !== undefined || !note.hasSnapshot) {
      text.append(element("span", "archive-recovery-detail muted", localized(existing !== undefined
        ? "未归档有同名、同正文的文档"
        : "没有可恢复的正文副本")));
    }

    const locate = () => run(async () => {
      if (note.hasSnapshot && !await confirmDialog(t("重新定位原文档"), t("选择文件…"), {
        detail: t("所选文件会成为这条记录的正文。要保留现有正文，请先恢复副本。"),
      })) return;
      if (await recoveryNotes.locate(note.id)) {
        await refresh();
        await open(note.id);
      }
    });
    const restore = () => run(async () => {
      const id = await recoveryNotes.restore(note.id);
      await open(id);
    });
    const action = note.hasSnapshot
      ? iconButton("restore", localized("恢复选项"), localized("恢复选项"), event => popupMenu(event, [
        { label: t("恢复副本"), run: restore },
        { label: t("重新定位…"), run: locate },
      ]))
      : iconButton("search", localized("重新定位…"), localized("重新定位…"), locate);
    if (note.hasSnapshot) action.setAttribute("aria-haspopup", "menu");
    const forget = iconButton("trash", localized("忘记记录…"), localized("忘记记录…"), () => run(async () => {
      if (!await confirmDialog(t("忘记「{name}」的记录？", { name: note.title }), t("忘记记录"), {
        detail: note.hasSnapshot ? t("此操作会移除保存的正文副本。") : path,
      })) return;
      await recoveryNotes.forget(note.id);
      await refresh();
      toggle.focus({ preventScroll: true });
    }));
    const actions = element("div", "archive-recovery-actions");
    actions.append(action, forget);
    item.append(text, actions);
    return item;
  }

  async function refresh() {
    if (list.hidden || !branch.isConnected) return;
    const turn = ++request;
    if (!rows.childElementCount) rows.append(element("p", "muted", localized("正在读取…")));
    try {
      const notes = await recoveryNotes.list();
      if (turn !== request) return;
      rows.replaceChildren(...(notes.length ? notes.map(row) : [
        element("p", "muted", localized("没有待恢复的文档")),
      ]));
    } catch (error) {
      if (turn !== request) return;
      rows.replaceChildren(element("p", "muted", localized("无法读取待恢复记录")));
      report(error);
    }
  }
  return { branch, refresh };
}
