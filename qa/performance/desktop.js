const api = window.__TAURI_INTERNALS__;
const invoke = (name, args) => api.invoke(name, args);
const cases = new URL(import.meta.url).searchParams.get("cases").split(",");
const frame = () => new Promise(requestAnimationFrame);

async function until(check, label) {
  const deadline = performance.now() + 12000;
  while (performance.now() < deadline) {
    if (check()) return;
    await frame();
  }
  throw Error("Timeout waiting for " + label + " (" + document.body.innerText.slice(0, 400) + ")");
}
async function sample(operation) {
  const times = [];
  for (let i = 0; i < 24; ++i) {
    const start = performance.now();
    await operation(i);
    if (i >= 4) times.push(performance.now() - start);
  }
  return times;
}
async function measure() {
  const result = {};
  const file = id => document.querySelector(`[data-file$="/${String(id).padStart(5, "0")}.md"]`);
  const current = id => document.activeElement?.matches(".cm-content") &&
    document.querySelector(".workspace-location")?.dataset.fileMenuPath === file(id)?.dataset.file;
  if (cases.includes("input") || cases.includes("switch")) {
    await until(() => document.querySelector(".library-tabs button[aria-pressed]"), "library ready");
    const workspace = document.querySelector(".library-tabs button");
    if (workspace.getAttribute("aria-pressed") === "false") workspace.click();
    await until(() => document.querySelector(".workspace-files [data-root]"), "workspace root");
    document.querySelector(".workspace-files [data-root]").click();
    await until(() => file(1), "first file");
    file(1).click();
    await until(() => current(1), "editable document");
  }
  if (cases.includes("input")) {
    const counter = document.querySelector(".workspace-count");
    const count = () => Number(counter.textContent.replace(/\D/g, ""));
    const source = (await invoke("read_note", {id:1})).markdown;
    const initial = [...source].filter(c => /\S/u.test(c)).length;
    await until(() => count() === initial, "initial character count");
    result.input = await sample(async i => {
      if (!document.execCommand("insertText", false, "Ω")) throw Error("Input rejected");
      await until(() => count() === initial + i + 1, "editor confirmed input");
    });
    // Let the actual autosave finish before measuring the next operation.
    await until(() => document.querySelector(".workspace-footer")?.textContent.includes("已保存"), "autosave");
  }
  if (cases.includes("switch")) {
    while (document.querySelectorAll(".workspace-files [data-file]").length < 1600) {
      const more = [...document.querySelectorAll(".workspace-files button")].find(b => b.textContent === "显示更多");
      if (!more) throw Error("Missing file page");
      more.click();
    }
    let writes = 0;
    const mutations = new MutationObserver(records => { writes += records.length; });
    mutations.observe(document.querySelector(".workspace-files"), {subtree:true, attributes:true, attributeFilter:["aria-current", "aria-pressed"]});
    result.switch = await sample(async i => {
      const id = i % 2 ? 1 : 2;
      file(id).click();
      await until(() => current(id) && file(id).getAttribute("aria-current") === "true", "switched document");
      if (file(id).getAttribute("aria-pressed") !== "true") throw Error("Incorrect selected file");
    });
    result.selectionWrites = (writes + mutations.takeRecords().length) / 24;
    mutations.disconnect();
  }
  if (cases.includes("source")) {
    result.source = await sample(async i => {
      const offset = i % 2 ? 40 : 0;
      const page = await invoke("list_notes", {query:" FiXtUrE ", offset, scope:{kind:"source",key:"window/201"}});
      if (page.more !== (offset === 0) || page.items.length !== (offset ? 20 : 40) ||
        page.items.some((card, n) => card.id !== 260 - offset - n)) throw Error("Incorrect source page");
    });
  }
  if (cases.includes("save")) {
    const note = await invoke("read_note", {id:10000});
    result.save = await sample(async i => {
      const version = await invoke("save_note", {id:10000, version:1+i, markdown:note.markdown+"\n"+i});
      if (version !== i+2) throw Error("Save lost a revision");
    });
  }
  return result;
}
if (api.metadata.currentWindow.label === "main") {
  let output;
  try { output = await measure(); }
  catch (error) { output = {error:String(error)}; }
  await invoke("save_note", {id:10001, version:1, markdown:JSON.stringify(output)});
}
