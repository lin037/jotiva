// QA only. The three WebViews have separate time origins. Compare timestamps in the parent.
const api = window.__TAURI_INTERNALS__;
const label = api.metadata.currentWindow.label;
const clock = () => performance.timeOrigin + performance.now();
const frame = () => new Promise(requestAnimationFrame);
async function ready(selector, focused = false) {
  const start = performance.now();
  do {
    await frame();
    const element = document.querySelector(selector);
    if (element?.getClientRects().length && !element.disabled &&
        (!focused || element === document.activeElement)) return clock();
  } while (performance.now() - start < 12000);
  throw Error("No interactive frame for " + selector);
}

async function run() {
  if (label === "main") {
    const workspace = await ready(".workspace-start-actions button");
    const settingsRequest = clock();
    await api.invoke("show_settings", {section: "editor"});
    return {workspace, settingsRequest};
  }
  if (label === "settings") {
    const settingsReady = await ready("#writing-font");
    const start = clock();
    await api.invoke("show_settings", {section: "filing"});
    const settingsReuse = await ready("#filing-enabled") - start;
    // Exercise the app's unsaved-changes dialog. Leave the draft untouched on disk.
    document.querySelector("#filing-enabled").click();
    const tab = document.querySelector(".settings-tab");
    async function confirm() {
      const requested = clock();
      tab.click();
      const shown = await ready("dialog[open] .sheet-actions button", true);
      document.querySelector("dialog[open] .sheet-actions button").click();
      await frame();
      if (document.querySelector("dialog[open]")) throw Error("Dialog did not close");
      return shown - requested;
    }
    const dialogFirst = await confirm();
    const dialogRepeat = await confirm();
    const noteRequest = clock();
    await api.invoke("new_global_note");
    return {settingsNavigation: performance.timeOrigin, settingsReady, settingsReuse, dialogFirst, dialogRepeat, noteRequest};
  }
  if (label.startsWith("quick-")) {
    const editor = '[data-mode="edit"] [data-jot-editor-ready] .cm-content';
    const noteReady = await ready(editor, true);
    await api.invoke("dismiss_quick");
    await ready(".quick-summary-preview");
    const start = clock();
    document.querySelector(".quick-summary-preview").click();
    const noteExpand = await ready(editor, true) - start;
    return {noteNavigation: performance.timeOrigin, noteReady, noteExpand};
  }
}
try {
  const result = await run();
  if (result) await api.invoke("qa_frame", {frame: JSON.stringify(result)});
} catch (error) {
  await api.invoke("qa_frame", {frame: JSON.stringify({error: label + " " + error})});
}
