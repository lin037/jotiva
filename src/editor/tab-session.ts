import type { MarkdownEditor, MarkdownEditorOptions } from "@jot-md/editor";
import type { EditorCursor } from "../api";

export type ViewportSnapshot = ReturnType<MarkdownEditor["input"]["view"]["scrollSnapshot"]>;
export type TabViewport = Pick<EditorCursor, "mode"> & { version: number; snapshot: ViewportSnapshot };
export type TabSession = EditorCursor & TabViewport & { history: MarkdownEditorOptions["history"] };

export function captureTabViewport(editor: MarkdownEditor, version: number, restored?: TabViewport): TabViewport {
  const { mode } = editor;
  const snapshot = editor.input.view.scrollSnapshot();
  if (restored && restored.version === version && restored.mode === mode) {
    const previous = restored.snapshot.value;
    const current = snapshot.value;
    // WebKit rounds scrollTop when restoring the source, then again after live layout.
    // Reusing the original anchor bounds rounding error across repeated tab switches.
    const rounding = 2;
    if (previous.range.head === current.range.head && previous.xMargin === current.xMargin &&
        Math.abs(previous.yMargin - current.yMargin) <= rounding) return restored;
  }
  return { mode, version, snapshot };
}
