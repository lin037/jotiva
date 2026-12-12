import { getDocument, GlobalWorkerOptions, type RenderTask } from "pdfjs-dist/legacy/build/pdf.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { button, element } from "../ui/dom";
import { localized, t } from "../i18n";

GlobalWorkerOptions.workerSrc = worker;

export async function mountPdfPreview(host: HTMLElement, data: ArrayBuffer, signal: AbortSignal, background?: string) {
  signal.throwIfAborted();
  const job = getDocument({ data, useWasm: false, useSystemFonts: true, enableXfa: false });
  const canvas = element("canvas");
  const count = element("output");
  let rendering: RenderTask | undefined;
  let turn = 0;
  let index = 1;
  const dispose = () => {
    rendering?.cancel();
    void job.destroy().catch(() => {});
  };
  signal.addEventListener("abort", dispose, { once: true });
  try {
    const pdf = await job.promise;
    signal.throwIfAborted();
    const update = async (target: number) => {
      index = target;
      previous.disabled = index === 1;
      next.disabled = index === pdf.numPages;
      count.value = t("{done}/{total} 页", { done: index, total: pdf.numPages });
      const current = ++turn;
      const page = await pdf.getPage(target);
      if (current !== turn || signal.aborted) return;
      rendering?.cancel();
      try { await rendering?.promise; } catch { /* A newer page replaces it. */ }
      if (current !== turn || signal.aborted) return;
      const original = page.getViewport({ scale: 1 });
      const ratio = Math.max(1, Math.min(devicePixelRatio, 2));
      const scale = Math.max(1, host.clientWidth) * ratio / original.width;
      const viewport = page.getViewport({ scale });
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      rendering = page.render({ canvas, viewport, intent: "print", background });
      try {
        await rendering.promise;
      } catch (error) {
        if (current === turn && !signal.aborted) throw error;
      } finally {
        page.cleanup();
      }
    };
    const change = (index: number) => { void update(index).catch(error => {
      if (!signal.aborted) {
        console.warn("Export PDF page preview failed", error);
        count.value = t("无法生成预览。");
      }
    }); };
    const previous = button(localized("上一页"), () => change(index - 1));
    const next = button(localized("下一页"), () => change(index + 1));
    const navigation = element("div", "jot-export-preview-pages");
    navigation.append(previous, count, next);
    host.replaceChildren(navigation, canvas);
    await update(1);
  } catch (error) {
    signal.removeEventListener("abort", dispose);
    dispose();
    throw error;
  }
}
