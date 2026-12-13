import type { MarkdownEditor } from "@jot-md/editor";
import { waitForInput } from "./document-sync";

function headingSlug(label: string): string {
  return label.trim().toLowerCase()
    .replace(/[^\p{L}\p{N}\p{M}_\s-]/gu, "")
    .replace(/\s/gu, "-");
}

function waitForOutline(editor: MarkdownEditor, signal: AbortSignal): Promise<boolean> {
  return new Promise(resolve => {
    if (signal.aborted) { resolve(false); return; }
    function finish(complete: boolean) {
      unsubscribe();
      signal.removeEventListener("abort", cancel);
      resolve(complete);
    }
    const cancel = () => finish(false);
    const unsubscribe = editor.subscribe(() => {
      const state = editor.session.adapter.analysis?.state;
      if (state === "complete" || state === "failed") finish(state === "complete");
    });
    signal.addEventListener("abort", cancel, { once: true });
    const state = editor.session.adapter.analysis?.state;
    if (state === "complete" || state === "failed") finish(state === "complete");
  });
}

export async function revealDocumentAnchor(editor: MarkdownEditor, fragment: string, signal: AbortSignal) {
  let target: string;
  try { target = decodeURIComponent(fragment.slice(1)); }
  catch { return false; }
  await waitForInput(editor);
  if (signal.aborted) return true;
  if (target && !await waitForOutline(editor, signal)) return signal.aborted;

  const revision = editor.revision;
  const source = editor.confirmedValue;
  const mode = editor.mode;
  const current = () => !signal.aborted && editor.revision === revision &&
    editor.confirmedValue === source && editor.value === source && editor.mode === mode;
  const reveal = async (offset: number, blockIndex: number | undefined) => {
    const revealed = editor.headingFolds.reveal(offset);
    if (!editor.inputPane.hidden) {
      const view = editor.input.view;
      view.dispatch({ selection: { anchor: offset }, scrollIntoView: true });
      view.focus();
    }
    if (!editor.surfacePane.hidden && blockIndex !== undefined) {
      if (revealed) await editor.surface.settled();
      if (current()) editor.surface.applyScrollAnchor({ sourceOffset: offset, blockIndex, progress: 0 });
    }
    return true;
  };
  if (!target) return reveal(0, 0);

  const used = new Map<string, number>();
  const pageSize = 128;
  for (let from = 0; ; from += pageSize) {
    const effect = await editor.session.project([{
      parentId: "0", axis: "heading-outline", maxDepth: 0,
      window: { type: "index", from, toExclusive: from + pageSize },
    }]);
    if (!current()) return true;
    const outline = effect.renderPatch?.operations.find(op => op.axis === "heading-outline");
    if (!outline) return false;
    for (const heading of outline.inserted) {
      const ranges = heading.attributes.find(item => item.name === "labelRanges")?.value;
      if (ranges?.type !== "numbers") continue;
      let label = "";
      for (let i = 0; i < ranges.value.length; i += 2) {
        label += source.slice(ranges.value[i], ranges.value[i + 1]);
      }
      const slug = headingSlug(label);
      let unique = slug;
      if (used.has(slug)) {
        let suffix = used.get(slug)!;
        do { unique = `${slug}-${++suffix}`; } while (used.has(unique));
        used.set(slug, suffix);
      }
      used.set(unique, 0);
      if (unique !== target) continue;
      const block = heading.attributes.find(item => item.name === "blockIndex")?.value;
      return reveal(Number(heading.sourceRange.from), block?.type === "number" ? block.value : undefined);
    }
    if (from + pageSize >= outline.totalChildren) return false;
  }
}
