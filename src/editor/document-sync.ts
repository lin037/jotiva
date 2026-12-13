import { t } from "../i18n";
import type { MarkdownEditor } from "@jot-md/editor";
import { range, singleTextEdit } from "@jot-md/editor/adapter";

const COMPOSITION_END_MS = 1_500;
const INPUT_SYNC_MS = 10_000;

// Only bound passive waits. A late reply may finish syncing, but must never
// resume a cancelled save or close. A disk write must run to completion.
async function waitForEditor(ready: Promise<void>, ms: number, message: () => string) {
  let timer = 0;
  try {
    await Promise.race([
      ready,
      new Promise<never>((_, reject) => {
        timer = window.setTimeout(() => reject(new Error(message())), ms);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

export async function waitForInput(editor: MarkdownEditor, purpose: "sync" | "close" = "sync") {
  const view = editor.input.view;
  if (purpose === "close" && view.compositionStarted) {
    const listener = new AbortController();
    try {
      const ended = new Promise<void>(resolve => {
        view.contentDOM.addEventListener("compositionend", () => resolve(), { once: true, signal: listener.signal });
        view.contentDOM.blur();
      });
      await waitForEditor(ended, COMPOSITION_END_MS, () => t("输入法尚未结束，已取消关闭，请确认输入后重试"));
    } finally {
      listener.abort();
    }
  }
  await waitForEditor(editor.input.settled(), INPUT_SYNC_MS, () => t("编辑器同步超时，请重试或另存副本"));
}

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
    await waitForInput(editor);
    if (view.compositionStarted) return false;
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
