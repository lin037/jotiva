const api = window.__TAURI_INTERNALS__;
const options = new URL(import.meta.url).searchParams;
const keepMain = options.get("main") === "open";
const label = api.metadata.currentWindow.label;
const run = (command, args = {}) => api.invoke(command, args);
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const editor = () => document.querySelector("[data-jot-editor-ready] .cm-content[contenteditable=true]");
async function wait(read, description, timeout = 25000) {
  const end = Date.now() + timeout;
  do {
    const result = await read();
    if (result) return result;
    await sleep(55);
  } while (Date.now() < end);
  throw Error("Timeout: " + description);
}
async function record(kind, data) {
  const id = await run("new_note");
  await run("save_note", { id, version: 0, markdown: "#probe:" + kind + "\n" + JSON.stringify(data) });
}
async function type(text, id) {
  const input = await wait(editor, "editable body");
  input.focus();
  if (!document.execCommand("insertText", false, text)) throw Error("Could not enter " + text);
  await wait(async () => (await run("read_note", {id})).markdown.includes(text), "saved " + text);
}
async function checkRestart() {
  if (label !== "main") return;
  async function frames(labels) {
    return Promise.all(labels.map(async label => ({
      origin: await run("plugin:window|outer_position", {label}),
      size: await run("plugin:window|outer_size", {label}),
    })));
  }
  const previous = (await run("list_notes", {query:"#probe:pair", offset:0})).items[0];
  if (previous) {
    const marker = await run("read_note", {id:previous.id});
    const { id, second, geometry } = JSON.parse(marker.markdown.split("\n")[1]);
    await wait(async () => (await Promise.all([id, second].map(id => run("read_card", {id}))))
      .every(card => card.attached), "both attachments recovered");
    await record("bindings-restored", {});
    const labels = ["quick", "quick-" + second];
    await wait(async () => {
      const open = await run("plugin:window|get_all_windows");
      if (!labels.every(label => open.includes(label))) return false;
      const actual = await frames(labels);
      return actual.every(({origin,size}, i) =>
        Math.abs(origin.x - geometry[i].origin.x) <= 2 && Math.abs(origin.y - geometry[i].origin.y) <= 2 &&
        size.height === geometry[i].size.height);
    }, "restored visible window positions and folded/expanded heights");
    await record("layout-restored", {});
    return;
  }
  if (!await run("accessibility_trusted")) throw Error("The native restart probe needs macOS Accessibility access");
  await record("main-ready", {});
  const host = await wait(async () => (await run("source_choices"))?.find(choice => choice.title === "Fixture A"),
    "selectable Fixture A");
  const source = await run("register_source", {choice:host.choice});
  const id = await run("create_from_text", {text:"original-note", source});
  const second = await run("create_from_text", {text:"second-note", source});
  await run("locate", {id});
  await wait(async () => (await run("quick_view")).id === id &&
    await run("plugin:window|is_visible", {label:"quick"}), "first note on the host");
  const [expanded] = await frames(["quick"]);
  await run("dismiss_quick");
  const scale = await run("plugin:window|scale_factor", {label:"quick"});
  await wait(async () => (await frames(["quick"]))[0].size.height / scale < 120, "folded first note");
  const [folded] = await frames(["quick"]);
  if (folded.size.width !== expanded.size.width || folded.origin.x !== expanded.origin.x ||
      folded.origin.y !== expanded.origin.y) throw Error("The folded note moved or changed width");
  await run("locate", {id:second});
  await wait(async () => (await run("plugin:window|get_all_windows")).includes("quick-" + second) &&
    await run("plugin:window|is_visible", {label:"quick-" + second}), "second note on the host");
  const [before] = await frames(["quick"]);
  await record("move-folded", {x:before.origin.x/scale + before.size.width/scale/2, y:before.origin.y/scale + 15});
  await wait(async () => Math.abs((await frames(["quick"]))[0].origin.x - before.origin.x) > 10, "user moved first folded note");
  const cards = await Promise.all([id, second].map(id => run("read_card", {id})));
  const geometry = await frames(["quick", "quick-" + second]);
  if (geometry[0].size.height >= geometry[1].size.height) throw Error("Fixture needs one folded and one expanded note");
  await record("pair", {id, second, geometry, paths:cards.map(card => card.archivePath), source:cards[0].source});
  await run("quit");
}

async function checkDock() {
  const snapshot = async label => ({
    size: await run("plugin:window|outer_size", {label}),
    at: await run("plugin:window|outer_position", {label}),
  });
  const windows = () => run("plugin:window|get_all_windows");
  const visible = async label => (await windows()).includes(label) && await run("plugin:window|is_visible", {label});
  if (label === "main") {
    await record("main-ready", {});
    const host = await wait(async () => (await run("source_choices"))?.find(row => row.title === "Fixture A"), "fixture");
    const source = await run("register_source", {choice:host.choice});
    const first = await run("create_from_text", {text:"dock-first", source});
    await run("locate", {id:first});
    const marker = await wait(async () => (await run("list_notes", {query:"#probe:restore-dock", offset:0})).items[0], "dock ready to restore");
    const detail = JSON.parse((await run("read_note", {id:marker.id})).markdown.split("\n")[1]);
    const firstWindow = "quick-" + first, secondWindow = "quick-" + detail.second;
    await wait(async () => await visible(firstWindow) && await visible(secondWindow) &&
      (await run("quick_view")).docked !== true, "restored group");
    if (JSON.stringify(await snapshot(firstWindow)) !== JSON.stringify(detail.folded)) throw Error("layout lost on restore");
    if ((await snapshot(secondWindow)).size.height !== detail.folded.size.height) throw Error("second note retained preview height");
    await record("dock-restored", detail);
    await wait(async () => (await run("read_card", {id:first})).source.endsWith("Fixture B"), "changed host in folded picker");
    await record("change-to-b", {});
    await wait(async () => await visible(firstWindow) && !await visible(secondWindow), "folded note followed B");
    if ((await snapshot(firstWindow)).size.height !== detail.folded.size.height) throw Error("new host expanded the note");
    await record("dock-verified", detail);
    return;
  }
  if (label.startsWith("attach-")) {
    const marker = async kind => (await run("list_notes", {query:"#probe:"+kind,offset:0})).items.length > 0;
    const changedHost = label.includes("-quick-");
    const attempt = await marker("picker-finished-1") ? 2 : 1;
    const option = await wait(() => [...document.querySelectorAll(".window-picker-option")].find(row =>
      row.firstElementChild.textContent === (changedHost ? "Fixture B" : "Fixture A")), "fixture in independent picker");
    if (changedHost) { option.click(); return; }
    await wait(() => marker("picker-measured-"+attempt), "owner measured picker");
    if (attempt === 1) {
      document.querySelector(".window-picker .sheet-actions button:last-child").click();
    } else option.click();
    return;
  }
  if (label.startsWith("quick-")) {
    const marker = await wait(async () => (await run("list_notes", {query:"#probe:dock-restored", offset:0})).items[0], "dock restored");
    const detail = JSON.parse((await run("read_note", {id:marker.id})).markdown.split("\n")[1]);
    if (label === "quick-" + detail.id) {
      const attach = await wait(() => document.querySelector('.quick-folded button[aria-label="拖动挂载或点选窗口"]'), "folded on first host");
      attach.click();
    }
    return;
  }
  if (label !== "quick") return;
  const control = name => document.querySelector('button[aria-label="' + name + '"]');
  await wait(() => editor() && !document.querySelector(".quick-edit-pane").hidden, "first note");
  const {id} = await run("quick_view");
  control("折叠便签").click();
  await wait(() => innerHeight < 120 && control("展开便签"), "fold");
  const beforeDrag = await snapshot(label);
  const scale = await run("plugin:window|scale_factor", {label});
  const title = document.querySelector(".quick-summary-title");
  const box = title.getBoundingClientRect();
  const x = box.x + box.width / 2, y = box.y + box.height / 2;
  if (document.elementFromPoint(x, y) !== title) throw Error("folded title obscured");
  const at = await run("plugin:window|inner_position", {label});
  await record("move-title", {x:at.x / scale + x, y:at.y / scale + y});
  await wait(async () => Math.abs((await snapshot(label)).at.x - beforeDrag.at.x) > 20, "physical drag on folded filename");
  let lastX = beforeDrag.at.x, lastChange = performance.now();
  await wait(async () => {
    const {at} = await snapshot(label);
    if (at.x !== lastX) { lastX = at.x; lastChange = performance.now(); }
    return !title.matches(":active") && performance.now() - lastChange > 180;
  }, "user released the title and the native window settled");
  const folded = await snapshot(label);
  if (document.querySelector(".quick-summary-excerpt").textContent !== "dock-first") throw Error("single line preview missing");
  for (const attempt of [1, 2]) {
    control("拖动挂载或点选窗口").click();
    const picker = "attach-" + id + "-quick";
    await wait(() => visible(picker), "picker opened " + attempt);
    const frame = await snapshot(picker);
    await record("picker-measured-"+attempt, frame);
    if (frame.size.height <= folded.size.height || frame.size.width <= folded.size.width) throw Error("picker inherited note dimensions");
    await wait(async () => !(await windows()).includes(picker), "picker closed " + attempt);
    await record("picker-finished-"+attempt, frame);
    const actual = await snapshot(label);
    if ((await run("quick_view")).kind !== "summary" || !await visible(label) ||
      JSON.stringify(actual) !== JSON.stringify(folded)) throw Error("picker changed folded window: "+JSON.stringify({actual,folded}));
  }
  const rail = () => document.querySelector(".note-rail");
  const restore = () => control("还原便签布局").click();
  await run("shortcut", {action:"dock"});
  await wait(() => rail()?.children.length === 1, "one-note rail");
  rail().firstChild.click();
  const firstWindow = "quick-" + id;
  await wait(() => visible(firstWindow), "single note opened");
  if (!rail() || !await visible(label)) throw Error("single selection removed rail");
  const firstFrame = await snapshot(firstWindow), railFrame = await snapshot(label);
  if (firstFrame.at.x < railFrame.at.x + railFrame.size.width && firstFrame.at.x + firstFrame.size.width > railFrame.at.x &&
      firstFrame.at.y < railFrame.at.y + railFrame.size.height && firstFrame.at.y + firstFrame.size.height > railFrame.at.y) throw Error("editor obscures rail");
  rail().firstChild.click();
  await wait(async () => !await visible(firstWindow), "second click retracts the single note", 4000);
  if (!await visible(label) || rail()?.children.length !== 1) throw Error("retracting the note removed its dock row");
  const otherHost = (await run("source_choices")).find(row => row.title === "Fixture A");
  const second = await run("create_from_text", {text:"dock-second", choice:otherHost.choice});
  await wait(() => rail()?.children.length === 2, "two-note rail");
  rail().querySelector('[data-note="' + id + '"]').click();
  await wait(() => visible(firstWindow), "first open from two");
  rail().querySelector('[data-note="' + second + '"]').click();
  const secondWindow = "quick-" + second;
  await wait(async () => await visible(secondWindow) && !await visible(firstWindow), "only second open");
  if (!await visible(label)) throw Error("second selection removed rail");
  rail().querySelector('[data-note="' + second + '"]').click();
  await wait(async () => !await visible(secondWindow) && !await visible(firstWindow), "second click retracts only the selected note", 4000);
  if (!await visible(label) || rail()?.children.length !== 2) throw Error("retracting the note restored the group");
  await record("restore-dock", {id, second, folded, rail:railFrame, selected:firstFrame});
  restore();
}

async function checkReference() {
  if (label === "note-reference") {
    const rows = await wait(() => document.querySelectorAll("details").length === 2 && document.querySelectorAll("details"), "both attached notes");
    for (const row of rows) row.open = true;
    await wait(() => ["Fixture A", "Fixture B"].every(host => document.querySelector(".note-reference").innerText.includes("reference for " + host)), "attached bodies");
    await record("reference-visible", {});
    await wait(() => document.querySelectorAll("details").length === 3, "new note in open reference");
    await record("reference-added", {});
    await wait(() => document.querySelectorAll("details").length === 2, "detached note removed");
    if (![...rows].every(row => row.isConnected && row.open)) throw Error("Reference discarded expanded notes");
    await record("reference-updated", {});
    return;
  }
  if (label !== "main") return;
  await record("main-ready", {});
  const ids = [];
  for (const title of ["Fixture A", "Fixture B"]) {
    const host = await wait(async () => (await run("source_choices"))?.find(choice => choice.title === title), title);
    ids.push(await run("create_from_text", {text:"reference for " + title, choice:host.choice}));
  }
  const id = await run("new_note");
  await run("show_main", {id});
  const input = await wait(editor, "main editor");
  input.focus();
  await wait(() => document.hasFocus() && input.contains(document.activeElement), "main has focus");
  const frame = async () => JSON.stringify([await run("plugin:window|outer_size"), await run("plugin:window|outer_position")]);
  const before = await frame();
  await record("reference-open-key", {});
  await wait(async () => (await run("list_notes", {query:"#probe:reference-visible",offset:0})).items.length, "reference populated");
  if (!document.hasFocus() || !input.contains(document.activeElement)) throw Error("Reference stole editor focus");
  if (!document.execCommand("insertText", false, "still editing")) throw Error("Typing while reference is open failed");
  await wait(async () => (await run("read_note", {id})).markdown.includes("still editing"), "main edit persisted");
  const host = (await run("source_choices")).find(row => row.title === "Fixture A");
  const extra = await run("create_from_text", {text:"temporary third reference", choice:host.choice});
  await wait(async () => (await run("list_notes", {query:"#probe:reference-added",offset:0})).items.length, "reference observed new note");
  await run("detach_note", {id:extra});
  await wait(async () => (await run("list_notes", {query:"#probe:reference-updated",offset:0})).items.length, "reference observed detach");
  await record("reference-close-key", {});
  await wait(async () => !(await run("plugin:window|get_all_windows")).includes("note-reference"), "reference closed");
  if ((await frame()) !== before) throw Error("Main frame changed");
  const groups = await run("attached_note_groups");
  for (const [index, title] of ["Fixture A", "Fixture B"].entries()) {
    if (!groups.some(group => group.some(card => card.id === ids[index] && card.attached && card.source.includes(title)))) throw Error("Lost host " + title);
  }
  await record("reference-verified", {hosts:groups.length, mainFrame:before});
}

async function check() {
  if (options.has("reference")) return checkReference();
  if (options.has("dock")) return checkDock();
  if (options.has("restart")) return checkRestart();
  if (label === "main") {
    await wait(() => document.querySelector(".jot-workspace"), "main ready");
    await record("main-ready", {});
    if (!keepMain) {
      await run("close_editor_window");
      return;
    }
    await wait(() => document.hasFocus() && editor()?.innerText.includes("second-note"), "second document in main");
    const original = (await run("search_notes", {query:"original-note", host:null, page:0})).attached[0];
    const row = await wait(() => document.querySelector(`[data-source-state=live] [data-note="${original.id}"]`), "original in attached tree");
    row.click();
    return;
  }
  if (label === "quick") {
    // The prewarmed window can be idle until the driver activates its host.
    await wait(() => editor() && document.hasFocus(), "host capture");
    const { id } = await run("quick_view");
    await type("original-note", id);
    const original = editor();
    if (new URL(import.meta.url).searchParams.has("repeat")) {
      await record("repeat", {});
    } else {
      document.querySelector('button[aria-label="便签操作"]').click();
      const add = await wait(() => document.querySelector('#quick-actions:popover-open button[data-new-note]'), "new note menu");
      add.click();
    }
    await wait(async () => (await run("plugin:window|get_all_windows")).some(w => w.startsWith("quick-")), "second native window");
    const sibling = (await run("plugin:window|get_all_windows")).find(w => w.startsWith("quick-"));
    const second = Number(sibling.slice(6));
    await wait(async () => (await run("read_note", {id:second})).markdown.includes("second-note"), "separate editor saved");
    if (editor() !== original || (await run("quick_view")).id !== id) throw Error("Original editor was replaced");
    for (const win of [label, sibling]) {
      if (!await run("plugin:window|is_visible", {label:win})) throw Error(win + " was hidden");
    }
    const [a,b] = await Promise.all([label,sibling].map(label => run("plugin:window|outer_position", {label})));
    if (a.x === b.x && a.y === b.y) throw Error("New note covered the original at the same position");
    if ((await run("read_settings")).windows.main !== keepMain) throw Error("New note changed the main window lifetime");
    const cards = await Promise.all([id,second].map(id => run("read_card", {id})));
    if (!cards.every(c => c.attached) || cards[0].source !== cards[1].source || cards[0].archivePath === cards[1].archivePath) throw Error("Incorrect attachment or file " + JSON.stringify(cards));
    await record("pair", { id, second, paths:cards.map(c=>c.archivePath), positions:[a,b], source:cards[0].source });
    if (keepMain) {
      await wait(() => original === editor() && document.hasFocus(), "tree click refocused the original editor");
      await wait(() => run("plugin:window|is_visible", {label:sibling}), "other note also returned with its host");
      await type("+selected-while-both-open", id);
      await run("locate", {id:second});
    }
    await wait(async () => !(await run("plugin:window|get_all_windows")).includes(sibling), "close only the new note");
    if (!await run("plugin:window|is_visible", {label}) || editor() !== original || !(await run("read_card", {id})).attached || (await run("read_card", {id:second})).attached) throw Error("Closing one affected the other");
    await run("locate", {id});
    await wait(() => document.hasFocus(), "original refocused");
    await type("+still-editable", id);
    await record("success", {});
  } else if (label.startsWith("quick-")) {
    await wait(() => editor() && document.hasFocus(), "new native window focus");
    const { id } = await run("quick_view");
    if (id !== Number(label.slice(6))) throw Error("Wrong document in new window");
    const note = await run("read_note", {id});
    if (note.markdown !== "") throw Error("New document must start empty");
    await type("second-note", id);
    if (keepMain) {
      await wait(() => document.querySelector(".quick-query input"), "driver opened note search");
      await run("dismiss_quick");
      await wait(() => editor() && document.querySelector("#app").dataset.mode === "edit", "returned to second note");
      document.querySelector('button[aria-label="便签操作"]').click();
      document.querySelector('#quick-actions button[aria-label="在主窗口编辑"]').click();
      await wait(async () => {
        const matches = await run("search_notes", {query:"+selected-while-both-open", host:null, page:0});
        return matches.attached.length && document.hasFocus();
      }, "both documents selectable without closing either");
      await record("reselected", {});
    }
  }
}
check().catch(error => record("error", {label, error:String(error), body:document.body.innerText.slice(0,180)}));
