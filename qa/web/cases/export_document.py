from playwright.sync_api import expect


PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a61sAAAAASUVORK5CYII="


def export_sample():
    rows = "".join(f"| Entry {index:03d} | Value {index:03d} |\n" for index in range(150))
    flowchart = "\n".join(f"N{i}[Step {i:02d}] --> N{i+1}[Step {i+1:02d}]" for i in range(16))
    return (
        f"# Printable document\n\n![First image]({PNG})\n\n![Second image]({PNG})\n\n"
        "## Details\n\nInline $x^2$ and **bold**.\n\n$$\ny^2\n$$\n\n"
        "> ```text\n> > quoted content\n> second line\n> ```\n\n"
        f"```mermaid\nflowchart LR\n{flowchart}\n```\n\n"
        "| Row label | Row value |\n| --- | ---: |\n" + rows
        + "\n" + "".join(f"Paragraph {index:03d}.\n\n" for index in range(150))
        + "# End of printable document\n"
    )


EXPORT_IPC = """
const invokeExport = window.__TAURI_INTERNALS__.invoke;
const exportUpdates = new BroadcastChannel("jot-qa-exports");
exportUpdates.onmessage = event => notify("desktop:exports-changed", event.data);
function announceExports(tasks) {
  notify("desktop:exports-changed", tasks);
  exportUpdates.postMessage(tasks);
}
window.setExportStage = async (id, changes) => announceExports(await fixtureExport("stage", {id, changes}));
window.__TAURI_INTERNALS__.invoke = async (command, args) => {
  if (command === "list_document_exports") return fixtureExport("list", {});
  if (command === "start_document_export" && window.cancelExportSave) return null;
  if (["start_document_export", "retry_document_export", "cancel_document_export"].includes(command)) {
    const { id, tasks } = await fixtureExport(command, args);
    if (command === "start_document_export") window.exportInputs = [...(window.exportInputs ?? []), {
      id, ...args.input, source: args.input.source.length,
    }];
    announceExports(tasks);
    return id;
  }
  if (command === "open_document_export" || command === "reveal_document_export") {
    window.exportResult = { id: args.id, command };
    if (command === "open_document_export" && window.exportOpenError) throw window.exportOpenError;
    return;
  }
  return invokeExport(command, args);
};
"""


def export_fixture():
    tasks = []
    sequence = iter(range(1, 100))

    def fixture(command, args):
        if command == "list":
            return tasks
        if command == "stage":
            task = next(task for task in tasks if task["id"] == args["id"])
            task.update(args["changes"])
            return tasks
        if command == "cancel_document_export":
            task = next(task for task in tasks if task["id"] == args["id"])
            task["stage"] = "cancelled"
            return {"id": None, "tasks": tasks}
        if command == "retry_document_export":
            previous = next(task for task in tasks if task["id"] == args["id"])
            tasks.remove(previous)
            title = previous["title"]
            fmt = args["format"] or previous["format"]
        else:
            title = args["input"]["title"]
            fmt = args["input"]["format"]
        new_id = str(next(sequence))
        tasks.insert(0, {"id": new_id, "title": title, "format": fmt, "stage": "layout", "pages": None, "failure": None})
        return {"id": new_id, "tasks": tasks}

    return fixture


def check_export_and_gallery(page, base):
    first = page.get_by_alt_text("First image", exact=True)
    first.scroll_into_view_if_needed()
    assert first.evaluate("image => image.decode().then(() => image.naturalWidth === 1)")
    first.hover()
    page.locator(".jot-image-preview-trigger:visible").click()
    gallery = page.locator(".jot-image-preview[open]")
    expect(gallery.get_by_alt_text("First image")).to_be_visible()
    page.keyboard.press("ArrowRight")
    expect(gallery.get_by_alt_text("Second image")).to_be_visible()
    page.keyboard.press("Escape")
    expect(gallery).to_have_count(0)

    chart = page.locator(".jot-mermaid svg").first
    chart.scroll_into_view_if_needed(timeout=20_000)
    expect(chart.locator("g.node")).to_have_count(17)
    assert chart.evaluate("""svg => {
      const rows = Array.from(svg.querySelectorAll("g.node"), node =>
        Math.round(node.transform.baseVal.consolidate().matrix.f));
      return new Set(rows).size > 1;
    }"""), "A long flowchart should wrap to multiple rows in the editor"

    page.locator('.jot-heading-fold-button[aria-expanded="true"]').first.click()
    folded = page.locator('.jot-heading-fold-button[aria-expanded="false"]')
    expect(folded).to_have_count(1)
    dialog = page.get_by_role("dialog", name="导出文档")
    assert page.evaluate("!performance.getEntriesByType('resource').some(entry => entry.name.includes('/export-document-'))")
    assert page.evaluate("""async () => {
      const snapshot = new Promise(resolve => { window.releaseExportSnapshot = resolve; });
      window.beforeReadCard = () => { window.exportSnapshotRequested = true; return snapshot; };
      const workers = workerMetrics.created;
      notify('desktop:editor-action', 'export');
      await Promise.resolve();
      return Boolean(document.querySelector('.jot-export-options[open]')) && workerMetrics.created === workers;
    }"""), "The menu action must open the controls without awaiting the preview worker"
    page.wait_for_function("window.exportSnapshotRequested")
    dialog.get_by_role("button", name="导出…", exact=True).click()
    expect(dialog.get_by_role("button", name="正在准备导出…")).to_be_disabled()
    dialog.get_by_role("button", name="取消", exact=True).click()
    expect(dialog).to_have_count(0)
    page.evaluate("window.beforeReadCard = undefined; window.releaseExportSnapshot()")
    assert page.evaluate("!window.exportInputs?.length")

    page.evaluate("notify('desktop:editor-action', 'export')")
    preview = dialog.locator(".jot-export-preview-frame")
    fields = dialog.locator(".jot-export-fields")
    expect(preview.locator("h1").first).to_have_text("Printable document")
    expect(preview.locator("svg g.node")).to_have_count(17)
    expect(dialog.locator(".jot-export-preview-status")).to_be_hidden()
    assert preview.bounding_box()["x"] < fields.bounding_box()["x"]
    assert preview.bounding_box()["width"] < preview.bounding_box()["height"]
    workers = page.evaluate("workerMetrics.created")
    dialog.get_by_label("纸张大小").select_option("A5")
    dialog.get_by_label("纸张方向").select_option("landscape")
    dialog.get_by_label("排版预设").select_option("compact")
    dialog.get_by_label("分栏").select_option("2")
    box = preview.bounding_box()
    assert abs(box["width"] / box["height"] - 210 / 148) < .02
    expect(preview.locator("article")).to_have_css("column-count", "2")
    assert page.evaluate("workerMetrics.created") == workers
    page.set_viewport_size({"width": 460, "height": 560})
    assert fields.bounding_box()["y"] > preview.bounding_box()["y"]
    page.set_viewport_size({"width": 1280, "height": 720})
    trigger = page.get_by_role("button", name="导出任务")

    # Cancelling the save dialog doesn't create a task.
    page.evaluate("window.cancelExportSave = true")
    dialog.get_by_role("button", name="导出…", exact=True).click()
    expect(dialog).to_have_count(0)
    expect(trigger).to_have_count(0)
    page.evaluate("window.cancelExportSave = false; notify('desktop:editor-action', 'export')")
    dialog.get_by_role("button", name="导出…", exact=True).click()
    expect(trigger).to_be_visible()
    assert page.evaluate("exportInputs[0].layout") == {
        "width": 210, "height": 148, "fontSize": 10, "leading": 1.35, "margin": 12, "heading": .95, "columns": 2,
    }
    trigger.hover()
    tasks = page.get_by_role("dialog", name="导出任务")
    expect(tasks.get_by_text("排版中")).to_be_visible()
    trigger.click()
    page.mouse.move(10, 10)
    expect(tasks).to_be_visible()
    expect(page.locator(".jot-export-task[data-progress]")).to_have_count(1)

    # The same file can export a different format from a different window.
    peer = page.context.new_page()
    peer.goto(base + "?window=document-1")
    peer.wait_for_function("window.menu?.exists")
    peer.evaluate("notify('desktop:editor-action', 'export')")
    peer_dialog = peer.get_by_role("dialog", name="导出文档")
    peer_dialog.get_by_label("格式").select_option("pages")
    peer_dialog.get_by_role("button", name="导出…", exact=True).click()
    peer.wait_for_function("window.exportInputs?.length === 1")
    page.bring_to_front()
    if not tasks.is_visible():
        trigger.click()
    active_rows = tasks.locator(".jot-export-task")
    expect(active_rows).to_have_count(2)
    await_pdf = active_rows.filter(has_text="PDF")
    await_png = active_rows.filter(has_text="PNG")
    await_pdf.get_by_role("button", name="取消导出").click()
    expect(await_pdf.get_by_text("已取消")).to_be_visible()
    expect(await_png.get_by_text("排版中")).to_be_visible()
    page.evaluate("setExportStage('2', {stage:'rendering', pages:[1,3]})")
    expect(await_png.get_by_text("1/3 页")).to_be_visible()
    page.evaluate("setExportStage('2', {stage:'failed', pages:null, failure:'save'})")
    expect(await_png.get_by_text("导出失败")).to_have_attribute("title", "无法保存到所选位置")
    await_png.get_by_role("button", name="重试导出").click()
    expect(await_png.get_by_text("排版中")).to_be_visible()
    page.evaluate("setExportStage('3', {stage:'done'})")
    await_png.get_by_role("button", name="打开导出结果").click()
    page.wait_for_function("window.exportResult?.id === '3' && exportResult.command === 'open_document_export'")
    page.evaluate("window.exportOpenError = '此路径已不存在'")
    await_png.get_by_role("button", name="打开导出结果").click()
    expect(page.get_by_role("alert")).to_have_text("此路径已不存在")
    await_png.get_by_role("button", name="显示所在位置").click()
    page.wait_for_function("window.exportResult?.id === '3' && exportResult.command === 'reveal_document_export'")
    page.keyboard.press("Escape")
    expect(folded).to_have_count(1)
    peer.close()

    page.evaluate("window.previewIds = [2]; notify('desktop:files-changed')")
    page.locator('[data-directory="/work"]').click()
    page.evaluate("window.pickFileAction = '导出…'")
    page.locator('[data-file="/work/2.md"]').click(button="right")
    dialog.get_by_label("格式").select_option("long")
    expect(dialog.get_by_label("纸张大小")).to_be_hidden()
    expect(dialog.get_by_text("开头预览")).to_be_visible()
    expect(preview.locator("h1").first).to_have_text("Unopened file")
    expect(preview.get_by_text("End of large document", exact=True)).to_have_count(0)
    dialog.get_by_role("button", name="导出…", exact=True).click()
    page.wait_for_function("window.exportInputs?.length === 2")
    assert page.evaluate("exportInputs[1].noteId === 2 && exportInputs[1].source > 1000000")
    expect(page.locator('.document-tabs [aria-selected="true"]')).to_have_text("文档 1")
    page.get_by_role("button", name="关闭标签，文档 1", exact=True).click()
    expect(page.locator(".document-empty")).to_be_visible()
    expect(trigger).to_be_visible()
    print("PDF and PNG jobs independent, cancellation and retry verified, unopened documents can export.", flush=True)
