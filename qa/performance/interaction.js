const api = window.__TAURI_INTERNALS__;
const nextFrame = () => new Promise(requestAnimationFrame);
const clock = () => performance.timeOrigin + performance.now();
// A file evicted from recent history can get a new note ID when reopened.
// Keep the fixture's file numbers separate from the live IDs used by IPC.
const noteIds = new Map();
const tab = number => document.querySelector(`[role=tab][data-note="${noteIds.get(number)}"]`);
const cases = new URL(import.meta.url).searchParams.get("cases").split(",");
async function visible(check, label) {
  const start = performance.now();
  do {
    await nextFrame();
    if (check()) return;
  } while (performance.now() - start < 15000);
  throw Error("Timed out waiting for " + label);
}

async function largeDocument(result) {
  const stress = document.querySelector('.workspace-files [data-file$="/stress.md"]');
  const scroller = () => document.querySelector(".cm-scroller");
  function onScreen(text) {
    const bounds = scroller()?.getBoundingClientRect();
    if (!bounds) return false;
    return [...scroller().querySelectorAll(".cm-line")].some(line => {
      if (!line.textContent.includes(text)) return false;
      const rect = line.getBoundingClientRect();
      return rect.height > 0 && rect.top < bounds.bottom && rect.bottom > bounds.top;
    });
  }
  const start = performance.now();
  stress.click();
  await visible(() => {
    if (result.firstText === undefined && onScreen("绘制起点")) result.firstText = performance.now() - start;
    if (result.firstText === undefined) return false;
    if (result.engineReady === undefined && scroller()?.closest("[data-jot-editor-ready]"))
      result.engineReady = performance.now() - start;
    return result.engineReady !== undefined && document.activeElement?.matches(".cm-content") &&
      document.querySelector(".workspace-location")?.dataset.fileMenuPath === stress.dataset.file;
  }, "long document text, ready editor and current file");
  result.longEditable = performance.now() - start;
  const jumps = [];
  let maxRows = 0;
  for (let i = 0; i < 8; i++) {
    const bottom = i % 2 === 0;
    const jump = performance.now();
    const key = bottom ? "ArrowDown" : "ArrowUp";
    document.activeElement.dispatchEvent(new KeyboardEvent("keydown", {
      key, code: key, metaKey: true, keyCode: bottom ? 40 : 38, bubbles: true, cancelable: true
    }));
    await visible(() => onScreen(bottom ? "绘制终点" : "绘制起点"), "visible text at scroll boundary " + i)
      .catch(error => { throw Error(error + " at " + scroller().scrollTop + " of " + scroller().scrollHeight); });
    jumps.push(performance.now() - jump);
    maxRows = Math.max(maxRows, scroller().querySelectorAll(".cm-line").length);
  }
  result.worstScroll = Math.max(...jumps);
  result.maxRenderedLines = maxRows;
  if (maxRows >= 2000) throw Error("Scroll materialized the entire document");
}

async function measure() {
  const result = {navigation: performance.timeOrigin};
  const shell = () => document.querySelector(".workspace-start-actions button");
  await visible(() => shell()?.checkVisibility() && shell().getBoundingClientRect().width > 0, "workspace actions");
  await nextFrame();
  result.workspace = clock();
  const workspace = document.querySelector(".library-tabs button");
  if (workspace.getAttribute("aria-pressed") !== "true") workspace.click();
  const root = () => document.querySelector(".workspace-files [data-root]");
  await visible(root, "workspace folder");
  if (root().getAttribute("aria-expanded") !== "true") root().click();
  const file = id => document.querySelector(`.workspace-files [data-file$="/${String(id).padStart(5, "0")}.md"]`);
  await visible(() => file(20), "workspace files");
  if (cases.length === 1 && cases[0] === "render") {
    await largeDocument(result);
    return result;
  }
  const focused = number => {
    const selected = document.querySelector('.document-tabs [role=tab][aria-selected=true]');
    const id = Number(selected?.dataset.note);
    if (!Number.isSafeInteger(id) || !document.activeElement?.matches(".cm-content") ||
        document.querySelector(".workspace-location")?.dataset.fileMenuPath !== file(number).dataset.file ||
        !document.activeElement.textContent.includes("Document " + number)) return false;
    if (noteIds.has(number)) return noteIds.get(number) === id;
    if ([...noteIds.values()].includes(id)) return false;
    noteIds.set(number, id);
    return true;
  };
  const start = performance.now();
  file(1).click();
  await visible(() => focused(1), "first editable document");
  await nextFrame();
  result.openToFrame = performance.now() - start;
  result.firstDocument = clock();
  if (cases.includes("burst")) await burst(result, file, focused);
  if (cases.includes("render")) await largeDocument(result);
  return result;
}

async function burst(result, file, focused) {
  for (let id = 2; id <= 20; ++id) {
    file(id).click();
    await visible(() => focused(id), "open tab " + id);
  }
  tab(1).click();
  await visible(() => focused(1), "return to first tab");

  const snapshots = new Set();
  const observe = () => {
    const active = document.querySelector(".document-tabs [aria-selected=true]");
    if (active) snapshots.add(active.dataset.note);
  };
  const observer = new MutationObserver(observe);
  observer.observe(document.querySelector(".document-tabs"), {subtree:true, attributes:true, attributeFilter:["aria-selected"]});
  const id = noteIds.get(1);
  const edited = await api.invoke("read_note", {id});
  if (!document.execCommand("insertText", false, "Ω")) throw Error("Could not edit first document");
  const began = performance.now();
  for (let i = 0; i < 32; ++i) {
    tab(2 + i % 17).click();
    await new Promise(resolve => setTimeout(resolve, 8));
  }
  const last = performance.now();
  tab(20).click();
  await visible(() => focused(20), "last requested tab");
  await nextFrame();
  result.burst = performance.now() - began;
  result.afterLast = performance.now() - last;
  observer.disconnect();
  result.presentedTabs = snapshots.size;
  const saved = await api.invoke("read_note", {id});
  if (saved.version !== edited.version + 1 || saved.markdown.replaceAll("Ω", "") !== edited.markdown.replaceAll("Ω", "") ||
      saved.markdown.length !== edited.markdown.length + 1 || document.querySelectorAll(".cm-content").length !== 1)
    throw Error("Burst lost an edit or left multiple editors");
}
if (api.metadata.currentWindow.label === "main") {
  let result;
  try { result = await measure(); } catch (error) { result = {error: String(error)}; }
  await api.invoke("qa_frame", {frame: JSON.stringify(result)});
}
