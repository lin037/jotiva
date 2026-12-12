// This probe runs in the real WKWebViews of a temporary installation.
const api = window.__TAURI_INTERNALS__;
const run = (cmd, args) => api.invoke(cmd, args);
const key = action => run("qa_frame", { action });
async function record(name, data = {}) {
  const id = await run("new_note");
  await run("save_note", { id, version: 0, markdown: "#probe:" + name + "\n" + JSON.stringify(data) });
}
async function wait(check, description) {
  for (let i = 0; i < 140; i++) {
    if (await check()) return;
    await new Promise(resolve => setTimeout(resolve, 40));
  }
  throw Error(description);
}

async function clickMainControl(button) {
  // Wait for WKWebView to commit layout before sending window coordinates to AppKit.
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const { x, y, width, height } = button.getBoundingClientRect();
  const name = button.getAttribute("aria-label") ?? button.textContent;
  const hit = document.elementFromPoint(x + width / 2, y + height / 2);
  if (!button.contains(hit)) throw Error(name + " is obscured by " + hit?.outerHTML.slice(0, 150));
  let pressed, released;
  document.addEventListener("pointerdown", event => { pressed = event.target; }, {once:true, capture:true});
  document.addEventListener("pointerup", event => { released = event.target; }, {once:true, capture:true});
  let clicked = false;
  button.addEventListener("click", event => { clicked = event.isTrusted; }, { once: true });
  const point = `${x + width / 2} ${y + height / 2}`;
  await key("down " + point);
  try { await wait(() => pressed, "WKWebView did not receive pointerdown for " + name); }
  finally { await key("up " + point); }
  await wait(() => clicked, "AppKit click did not reach " + name).catch(error => {
    throw Error(error + " at " + [x,y,width,height] + "; down on " + pressed?.outerHTML.slice(0,140) + "; up on " + released?.outerHTML.slice(0,140));
  });
}

async function openSettingsFromMain() {
  await wait(() => document.querySelector(".workspace-leading button"), "workspace did not mount");
  const toggle = document.querySelector(".workspace-leading button");
  const library = document.querySelector("#workspace-library");
  const hidden = library.hidden;
  await clickMainControl(toggle);
  await wait(() => library.hidden !== hidden, "sidebar did not toggle");
  if (library.hidden) await clickMainControl(toggle);
  const inspector = document.getElementById("workspace-inspector");
  const showInspector = document.querySelector('button[aria-controls="workspace-inspector"]');
  await clickMainControl(showInspector);
  await wait(() => !inspector.hidden, "native inspector button did not open");
  await clickMainControl(inspector.querySelector('button[aria-controls="reference-notes"]'));
  await wait(() => document.activeElement === inspector.querySelector('input[type=search]'), "reference search did not receive focus");
  await clickMainControl(showInspector);
  await wait(() => inspector.hidden, "native inspector button did not close");
  const archive = document.querySelector(".library-tabs button:nth-child(2)");
  await clickMainControl(archive);
  await wait(() => archive.getAttribute("aria-pressed") === "true", "archive tab did not select");
  await clickMainControl(document.querySelector(".workspace-trailing button[aria-label='设置']"));
}

async function expectIndependentNote() {
  await wait(async () => {
    const floating = (await run("plugin:window|get_all_windows")).find(label => label.startsWith("quick-"));
    if (!floating) return false;
    const id = Number(floating.slice(6));
    const card = await run("read_card", {id});
    return !card.attached && await run("plugin:window|is_visible", {label:floating})
      && !await run("plugin:window|is_always_on_top", {label:floating});
  }, "global shortcut did not open a free note without a host");
}

async function verify() {
  await wait(() => document.querySelector(".settings-nav"), "settings did not mount");
  const { preferences, shortcutError } = await run("read_settings");
  if (new URL(import.meta.url).searchParams.has("standalone")) {
    if (shortcutError) throw Error(shortcutError);
    if (preferences.quick !== "Control+Shift+Space") throw Error("Missing default independent shortcut");
    await key("independent-note");
    await expectIndependentNote();
    await record("independent");
    return;
  }
  if (preferences.local.settings === "Super+KeyJ") {
    if (await key("menu-,") || !await key("menu-j")) throw Error("Restored menu does not match saved preferences");
    await run("save_settings", {preferences: {...preferences, local:{settings:null}}});
    if (await key("menu-j") || await key("menu-,")) throw Error("A cleared menu shortcut still runs");
    await run("new_global_note");
    await expectIndependentNote();
    await record("restored");
    return;
  }
  if (!await key("menu-,") || await key("menu-j")) throw Error("Unexpected default settings menu shortcuts");
  const tab = [...document.querySelectorAll(".settings-nav button")].find(e => e.textContent === "快捷键");
  tab.click();
  // The shortcut controls are mounted only when their tab opens.
  await wait(() => document.querySelector("#key-local-settings"), "settings recorder did not mount");
  const recorder = document.querySelector("#key-local-settings");
  const received = [];
  await run("plugin:event|listen", {event:"desktop:shortcut-recorded", target:{kind:"Any"},
    handler:api.transformCallback(event => received.push(event.payload))});
  for (const letter of ["w","j"]) {
    recorder.click();
    await wait(() => recorder.getAttribute("aria-pressed") === "true", "recorder did not start");
    await key("post-" + letter);
    await wait(() => received.at(-1)?.chord === "Super+Key" + letter.toUpperCase() &&
      recorder.getAttribute("aria-pressed") === "false", "AppKit did not record Cmd+" + letter);
  }
  await wait(async () => (await run("read_settings")).preferences.local.settings === "Super+KeyJ", "Save did not persist");
  if (await key("menu-,") || !await key("menu-j")) throw Error("Live AppKit key equivalent did not update");
  // Ask the native registrar to reserve a chord for this process before trying
  // to bind the same key from Jotiva. The rejected save must restore the menu.
  await key("reserve");
  let error;
  try {
    await run("save_settings", {preferences:{...preferences, search:"Control+Shift+F19", local:{settings:null}}});
  } catch (failure) { error = String(failure); }
  finally { await key("release"); }
  if (!error?.includes("独占登记") || !await key("menu-j")) throw Error("Carbon conflict or menu rollback failed: " + error);
  await record("remapped");
}
try {
  if (api.metadata.currentWindow.label === "main") await openSettingsFromMain();
  if (api.metadata.currentWindow.label === "settings") await verify();
} catch (error) { await record("error", String(error)); }
