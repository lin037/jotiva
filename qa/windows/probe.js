// Runs inside the installed WebView2 runtime with an isolated profile shared by the test windows.
const editor = () => document.querySelector(".cm-content[contenteditable=true]");
const visible = el => el?.getBoundingClientRect().width > 0;
const flag = name => localStorage.getItem("qa-" + name);
const mark = (name, value = "1") => localStorage.setItem("qa-" + name, value);

async function input({run, report}, name, action) {
  await report("input " + JSON.stringify({name, title: await run("plugin:window|title"), ...action}));
}

function center(element) {
  const rect = element.getBoundingClientRect();
  if (!rect.width || !rect.height) throw Error("Drag target is hidden: " + element.className);
  return {x: Math.round((rect.left + rect.width / 2) * devicePixelRatio),
    y: Math.round((rect.top + rect.height / 2) * devicePixelRatio)};
}

function insert(value) {
  editor().focus();
  if (!document.execCommand("insertText", false, value)) throw Error("WebView edit failed");
}

export async function workspace(ctx) {
  const {id, run, waitFor, title} = ctx;
  if (document.documentElement.lang !== "en") throw Error("Expected the saved English interface");
  const maximized = await run("plugin:window|is_maximized");
  await input(ctx, "title bar system menu", {systemCommand: maximized ? 0xf120 : 0xf030});
  document.querySelector(".titlebar-logo").dispatchEvent(new MouseEvent("contextmenu", {bubbles:true, cancelable:true}));
  await waitFor(async () => await run("plugin:window|is_maximized") !== maximized, "native system menu window action");
  document.querySelector('[data-caption="maximize"]').click();
  await waitFor(async () => await run("plugin:window|is_maximized") === maximized, "restore window geometry");
  const folder = document.querySelector("[data-directory]").dataset.directory;
  for (const suffix of ["01", "02", "03"]) {
    await run("open_library_file", {path: folder + "\\QA-find-" + suffix + ".md"});
  }
  editor().focus();
  await input(ctx, "workspace search", {keys:["ControlKey","K"]});
  const search = await waitFor(() => document.activeElement?.matches(".spotlight input") && document.activeElement, "Ctrl+K opens workspace search");
  search.value = "QA-find-";
  search.dispatchEvent(new Event("input", {bubbles:true}));
  const results = search.closest(".spotlight").querySelector(".results");
  // Ctrl+K also loads the unfiltered list. Wait for the typed query's own first batch.
  await waitFor(() => {
    const titles = [...results.querySelectorAll("[role=option] strong")];
    return titles.length === 12 && titles.every(title => title.textContent.startsWith("QA-find-"));
  }, "first mixed search batch");
  for (const count of [24, 31]) {
    results.scrollTop = results.scrollHeight;
    await waitFor(() => results.querySelectorAll("[role=option]").length >= count, "search batch " + count);
  }
  await input(ctx, "Close search", {keys:["Escape"]});
  await waitFor(() => !document.querySelector(".spotlight-dialog[open]"), "search closed");
  const dir = document.querySelector("[data-directory]");
  dir.focus();
  dir.dispatchEvent(new KeyboardEvent("keydown", {ctrlKey:true, key:"n", code:"KeyN", bubbles:true, cancelable:true}));
  const name = await waitFor(() => document.querySelector('.tree-name-field input') === document.activeElement && document.activeElement, "inline name");
  if (name.tagName !== "INPUT" || document.querySelector("dialog[open]")) throw Error("Expected inline naming");
  name.value = "QA-find-01.md";
  dir.focus();
  await waitFor(() => document.querySelector('[data-file$="QA-find-01 (2).md"]'), "renamed workspace file");
  await run("show_main", {id});
  await waitFor(() => editor()?.textContent.includes("Desktop edit"), "original document restored");
  const settings = await run("read_settings");
  if (settings.shortcutError) throw Error(settings.shortcutError);
  const other = await run("new_note");
  await run("save_note", {id: other, version: 0, markdown: "Second tab"});
  await run("show_main", {id: other});
  await waitFor(() => document.querySelector('[role=tab][aria-selected=true]')?.dataset.note === String(other), "second tab");
  await waitFor(() => visible(editor()) && document.hasFocus(), "editor keyboard focus");
  editor().focus();
  const tabs = [...document.querySelectorAll('.document-tab-name')];
  if (tabs.length < 2 || tabs.at(-1).dataset.note !== String(other)) throw Error("New document should be the last tab");
  await input(ctx, "Ctrl+Tab", {keys: ["ControlKey", "Tab"]});
  await waitFor(() => tabs[0].getAttribute("aria-selected") === "true", "cycled from last to first tab");
  await input(ctx, "Ctrl+Shift+Tab", {keys: ["ControlKey", "ShiftKey", "Tab"]});
  await waitFor(() => tabs.at(-1).getAttribute("aria-selected") === "true", "cycled from first to last tab");
  await run("show_main", {id});
  const tab = await waitFor(() => document.querySelector('[role=tab][aria-selected=true][data-note="' + id + '"]'), "original document selected");
  await waitFor(async () => (await run("source_choices"))?.some(row => row.title.includes(title)), "real Edge host");
  await run("clear_source_choices");
  mark("mount-note", String(id));
  await input(ctx, "drag tab to Edge", {...center(tab), drop: true});
  await waitFor(async () => {
    const card = await run("read_card", {id});
    return card.attached && card.source.includes(title);
  }, "tab dropped onto Edge");
  await waitFor(async () => {
    const error = document.querySelector(".error:not([hidden])");
    if (error) throw Error(error.textContent);
    return (await run("quick_view")).kind === "edit";
  }, "mounted note presentation", 90);
  await waitFor(() => flag("quick-edited"), "mounted window editing", 800);
  await run("show_main", {id});
  await waitFor(() => editor()?.textContent.includes("quick-sync"), "mounted edit in workspace");
  insert("main-sync");
  await waitFor(async () => (await run("read_note", {id})).markdown.includes("main-sync"), "workspace save");
  await run("float_note", {id, standalone: false});
  mark("main-edited");
  await waitFor(() => flag("quick-received"), "workspace edit in mounted window");
}

export async function mounted(ctx) {
  const {run, waitFor} = ctx;
  const id = Number(await waitFor(() => flag("mount-note"), "workspace drag"));
  await waitFor(async () => {
    const view = await run("quick_view");
    return view.kind === "edit" && view.id === id && visible(editor()) &&
      document.querySelector(".quick-view[data-mode=edit]:not([inert])") && await run("plugin:window|is_focused");
  }, "presented mounted editor");
  const header = document.querySelector(".quick-note .quick-titlebar");
  const close = header.querySelector('[data-caption="close"]');
  const title = header.querySelector(".quick-title");
  const controls = [...header.querySelectorAll(":scope > button, .caption-button")].filter(visible);
  const bounds = header.getBoundingClientRect();
  if (!visible(close) || !visible(title) || controls.some(button => {
    const rect = button.getBoundingClientRect();
    return rect.left < bounds.left || rect.right > bounds.right + 1 || document.elementFromPoint(
      rect.left + rect.width / 2, rect.top + rect.height / 2)?.closest("button") !== button;
  })) throw Error("Mounted caption controls overlap or extend outside the header");
  const status = header.querySelector(".quick-status-pill");
  if (status.dataset.pinned !== "true") {
    status.click();
    await input(ctx, "Select pin menu item", {keys:["Down", "Enter"]});
  }
  await waitFor(async () => (await run("quick_view")).pinned && status.dataset.pinned === "true", "mounted pin");
  const origin = await run("plugin:window|outer_position");
  await input(ctx, "drag mounted caption", center(title));
  await waitFor(async () => {
    const pos = await run("plugin:window|outer_position");
    return Math.abs(pos.x - origin.x) + Math.abs(pos.y - origin.y) > 15;
  }, "mounted caption moved");
  editor().focus();
  await input(ctx, "Ctrl+End", {keys: ["ControlKey", "End"]});
  await waitFor(() => editor().textContent.includes("LAST-PAGE") && document.querySelector(".cm-scroller").scrollTop > 0, "last page");
  await input(ctx, "Ctrl+Home", {keys: ["ControlKey", "Home"]});
  await waitFor(() => editor().textContent.includes("Desktop edit") && document.querySelector(".cm-scroller").scrollTop < 5, "first page");
  insert("quick-sync");
  await waitFor(async () => (await run("read_note", {id})).markdown.includes("quick-sync"), "mounted input on disk");
  await input(ctx, "Ctrl+Z", {keys: ["ControlKey", "Z"]});
  await waitFor(() => !editor().textContent.includes("quick-sync"), "undo");
  await input(ctx, "Ctrl+Y", {keys: ["ControlKey", "Y"]});
  await waitFor(() => editor().textContent.includes("quick-sync"), "Windows redo");
  let savePressed = false;
  const onKey = event => { if (event.ctrlKey && event.code === "KeyS") savePressed = true; };
  window.addEventListener("keydown", onKey, true);
  await input(ctx, "Ctrl+S", {keys: ["ControlKey", "S"]});
  await waitFor(() => savePressed, "Ctrl+S delivered to mounted window");
  window.removeEventListener("keydown", onKey, true);
  await waitFor(async () => (await run("read_note", {id})).markdown.includes("quick-sync"), "saved text");
  mark("quick-edited");
  await waitFor(() => flag("main-edited") && editor()?.textContent.includes("main-sync"), "pinned editor receives workspace edit");
  const collapse = await waitFor(() => document.querySelector('.quick-note button[aria-label="Collapse note"]'), "fold action");
  collapse.click();
  await waitFor(() => visible(document.querySelector(".quick-folded-bar [data-caption=close]")), "folded window controls");
  await input(ctx, "global quick capture from Edge", {external: true, keys: ["ControlKey", "ShiftKey", "F9"]});
  const sibling = await waitFor(async () => (await run("plugin:window|get_all_windows"))
    .find(label => /^quick-[1-9]\d*$/.test(label)), "fresh note beside the mounted note");
  const fresh = await run("read_note", {id: Number(sibling.slice(6))});
  if (fresh.id === id || fresh.markdown || !(await run("read_note", {id})).markdown.includes("main-sync")) {
    throw Error("The global shortcut must create a blank note and preserve the previous document");
  }
  mark("quick-received");
}
