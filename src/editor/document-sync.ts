import { t } from "../i18n";
import type { MarkdownEditor } from "@jot-md/editor";
import { range, singleTextEdit } from "@jot-md/editor/adapter";

/** Rebase an incoming edit onto a source which may have local, unsaved input. */
function incomingChange(base: string, local: string, incoming: string) {
  const [remote] = singleTextEdit(base, incoming);
  let from = Number(remote.range.from);
  let to = Number(remote.range.to);
  const [own] = singleTextEdit(base, local);
  if (own) {
    const start = Number(own.range.from);
    const end = Number(own.range.to);
    if (from === to && start === end && from === start) return null;
    if (end <= from) {
      const shift = own.insert.length - (end - start);
      from += shift;
      to += shift;
    } else if (start < to) {
      return null;
    }
  }
  return { range: range(from, to), insert: remote.insert };
}

export async function applyIncoming(editor: MarkdownEditor, base: string, incoming: string) {
  if (base === incoming) return true;
  const inputMoved = Symbol("queued input changed the source");
  const view = editor.input.view;
  for (;;) {
    await editor.input.settled();
    if (view.composing) return false;
    const before = view.state.doc;
    const current = editor.value;
    if (current === incoming) return true;
    const currentRevision = editor.revision;
    let expected = current;
    try {
      await editor.transact(({ source, revision }) => {
        if (revision !== currentRevision || view.state.doc !== before) throw inputMoved;
        if (source !== current) throw new Error(t("有内容尚未同步完成，请先另存副本再重新加载"));
        const patch = incomingChange(base, source, incoming);
        if (!patch) throw new Error(t("此文档同时在别处被修改，建议将本窗口内容另存为副本"));
        expected = source.slice(0, patch.range.from) + patch.insert + source.slice(patch.range.to);
        return {
          origin: "system",
          history: { type: "ignore" },
          edits: [patch],
          viewport: { visibleRanges: view.visibleRanges.map(({ from, to }) => range(from, to)) },
        };
      });
    } catch (error) {
      if (error === inputMoved) continue;
      throw error;
    }
    if (editor.value === expected) return true;
    // The source host keeps an optimistic keystroke that arrived during the worker request.
    // Wait for that input to commit and rebase the remote change against its confirmed source.
    if (view.state.doc === before) throw new Error(t("文档在外部被修改且无法自动合并，请另存副本并重新加载"));
  }
}
