const api = window.__TAURI_INTERNALS__;
if (api.metadata.currentWindow.label === "main") {
  const report = frame => api.invoke("qa_frame", { frame: JSON.stringify(frame) });
  const stamp = () => performance.timeOrigin + performance.now();
  const frame = { navigation: performance.timeOrigin };
  try {
    const deadline = performance.now() + 30000;
    while (!frame.editable && performance.now() < deadline) {
      await new Promise(requestAnimationFrame);
      const start = document.querySelector(".workspace-start-actions button");
      if (!frame.workspace && start?.checkVisibility() && start.getBoundingClientRect().width) {
        frame.workspace = stamp();
        await report(frame);
      }
      const editor = document.querySelector(".cm-content");
      if (!editor) continue;
      const row = editor.querySelector(".cm-line");
      const viewport = editor.closest(".cm-scroller")?.getBoundingClientRect();
      const bounds = row?.getBoundingClientRect();
      if (!frame.heading && row?.textContent.includes("Launch benchmark heading") && viewport &&
          bounds.height && bounds.bottom > viewport.top && bounds.top < viewport.bottom) frame.heading = stamp();
      if (frame.heading && !frame.focused && editor === document.activeElement && editor.isContentEditable)
        frame.focused = stamp();
      if (frame.heading && editor === document.activeElement && editor.closest("[data-jot-editor-ready]") &&
          document.querySelector(".workspace-location")?.dataset.fileMenuPath?.endsWith("/launch.md")) {
        frame.editable = stamp();
        await report(frame);
      }
    }
    if (!frame.editable) throw Error("Target heading, editor focus or file path missing");
  } catch (error) { await report({error:String(error)}); }
}
