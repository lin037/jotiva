from playwright.sync_api import expect


PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII="


def export_sample():
    rows = "".join(f"| Entry {index:03d} | Value {index:03d} |\n" for index in range(150))
    flowchart = "\n".join(f"N{i}[Step {i:02d}] --> N{i+1}[Step {i+1:02d}]" for i in range(16))
    return (
        f"# Printable document\n\n![First image]({PNG})\n\n![Second image]({PNG})\n\n"
        "## Details\n\nInline $x^2$ and **bold**.\n\n$$\ny^2\n$$\n\n"
        "> ```text\n> > quoted content\n> second line\n> ```\n\n"
        "> $$\n> x^2 +\n> y^2\n> $$\n\n"
        "3. First item\n   - Nested item\n4. Next item\n\n"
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
  if (command === "preview_document_export") {
    window.previewToken = args.token;
    return Uint8Array.from(await fixtureExport("pdf", {})).buffer;
  }
  if (command === "discard_document_export_preview") {
    window.discardedPreviewToken = args.token;
    return;
  }
  if (command === "choose_export_reference") return "/tmp/Academic styles.docx";
  if (command === "read_document_export") return fixtureExport("read", {
    format: new URL(location.href).searchParams.get("format"),
  });
  if (command === "write_semantic_export") {
    if (new URL(location.href).searchParams.has("missingData")) throw "pandocDataMissing";
    window.semanticPayload = args.payload;
    return;
  }
  if (command === "finish_document_export") {
    window.exportCompletion = args;
    return;
  }
  if (command === "start_document_export" && window.cancelExportSave) return null;
  if (["start_document_export", "retry_document_export", "cancel_document_export"].includes(command)) {
    const { id, tasks } = await fixtureExport(command, args);
    if (command === "start_document_export") window.exportInputs = [...(window.exportInputs ?? []), {
      id, ...args.input, previewToken: args.previewToken, source: args.input.source.length,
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


def preview_pdf():
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 200] /Resources << >> >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Resources << >> >>",
    ]
    pdf = "%PDF-1.4\n"
    offsets = []
    for index, contents in enumerate(objects, 1):
        offsets.append(len(pdf))
        pdf += f"{index} 0 obj\n{contents}\nendobj\n"
    xref = len(pdf)
    pdf += "xref\n0 5\n0000000000 65535 f \n"
    pdf += "".join(f"{offset:010d} 00000 n \n" for offset in offsets)
    return list((pdf + f"trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").encode("ascii"))


def export_fixture():
    tasks = []
    sequence = iter(range(1, 100))

    def fixture(command, args):
        if command == "pdf":
            return preview_pdf()
        if command == "read":
            return {"noteId": 1, "title": "Printable document", "source": export_sample(), "format": args["format"],
                    "layout": {"width": 210, "height": 297, "margin": 25, "fontSize": 11, "leading": 1.5, "heading": 1, "columns": 1}}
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
    # The preview button covers this 1px image as soon as the pointer enters.
    box = first.bounding_box()
    assert box and box["width"] > 0 and box["height"] > 0
    page.mouse.move(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
    page.locator(".jot-image-preview-trigger:visible").click()
    gallery = page.locator(".jot-image-preview[open]")
    expect(gallery.get_by_alt_text("First image")).to_be_visible()
    # The thumbnail can render before the Worker returns the gallery list.
    expect(gallery.get_by_role("button", name="下一张")).to_be_enabled()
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
    expect(preview.locator("blockquote .katex annotation")).to_have_text("x^2 +\ny^2")
    paper = preview.locator(".jot-export-preview-sheet")
    dialog.get_by_label("导出主题").select_option("dark")
    expect(paper).to_have_css("background-color", "rgb(34, 36, 40)")
    dialog.get_by_label("导出主题").select_option("light")
    expect(paper).to_have_css("background-color", "rgb(255, 255, 255)")
    dialog.get_by_label("导出主题").select_option("editor")
    expect(dialog.locator(".jot-export-preview-status")).to_be_hidden()
    assert preview.bounding_box()["x"] < fields.bounding_box()["x"]
    assert preview.bounding_box()["width"] < preview.bounding_box()["height"]
    workers = page.evaluate("workerMetrics.created")
    dialog.get_by_label("纸张大小").select_option("A3")
    for count in ("3", "4"):
        dialog.get_by_label("分栏").select_option(count)
        expect(preview.locator("article")).to_have_css("column-count", count)
    assert abs(preview.bounding_box()["width"] / preview.bounding_box()["height"] - 297 / 420) < .02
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
    tools = page.locator(".document-tools")
    trigger = tools.get_by_role("button", name="导出任务")

    # Cancelling the save dialog doesn't create a task.
    page.evaluate("window.cancelExportSave = true")
    dialog.get_by_role("button", name="导出…", exact=True).click()
    expect(dialog).to_have_count(0)
    expect(trigger).to_have_count(0)
    page.evaluate("window.cancelExportSave = false; notify('desktop:editor-action', 'export')")
    dialog.get_by_role("button", name="预览实际分页").click()
    expect(dialog.locator("figcaption")).to_have_text("实际分页")
    dialog.get_by_label("纸张大小").select_option("Letter")
    page.wait_for_function("discardedPreviewToken === previewToken")
    expect(dialog.locator(".jot-export-pdf-preview")).to_be_hidden()
    dialog.get_by_label("纸张大小").select_option("A5")
    dialog.get_by_role("button", name="预览实际分页").click()
    pages = dialog.locator(".jot-export-preview-pages")
    expect(dialog.locator("figcaption")).to_have_text("实际分页")
    expect(pages.locator("output")).to_have_text("1/2 页")
    expect(pages.get_by_role("button", name="上一页")).to_be_disabled()
    pages.get_by_role("button", name="下一页").click()
    expect(pages.locator("output")).to_have_text("2/2 页")
    dialog.get_by_role("button", name="导出…", exact=True).click()
    expect(trigger).to_be_visible()
    expect(page.locator(".workspace-footer").get_by_role("button", name="导出任务")).to_have_count(0)
    assert trigger.bounding_box()["x"] < tools.get_by_role("button", name="文档窗口操作").bounding_box()["x"]
    assert page.evaluate("exportInputs[0].layout") == {
        "width": 210, "height": 148, "fontSize": 10, "leading": 1.35, "margin": 12, "heading": .95, "columns": 2,
    }
    assert page.evaluate("exportInputs[0].previewToken === previewToken")
    trigger.hover()
    tasks = page.get_by_role("dialog", name="导出任务")
    expect(tasks.get_by_text("排版中")).to_be_visible()
    anchor = trigger.bounding_box()
    assert tasks.bounding_box()["y"] >= anchor["y"] + anchor["height"]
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
    dialog.get_by_label("长图宽度").select_option("720")
    dialog.get_by_label("输出倍率").select_option("2")
    expect(dialog.locator(".jot-export-width")).to_have_text("1440 px")
    expect(dialog.get_by_text("开头预览")).to_be_visible()
    expect(preview.locator("h1").first).to_have_text("Unopened file")
    expect(preview.get_by_text("End of large document", exact=True)).to_have_count(0)
    dialog.get_by_role("button", name="导出…", exact=True).click()
    page.wait_for_function("window.exportInputs?.length === 2")
    assert page.evaluate("exportInputs[1].noteId === 2 && exportInputs[1].source > 1000000")
    assert page.evaluate("exportInputs[1].layout.longScale === 2 && Math.abs(exportInputs[1].layout.width * 96 / 25.4 - 720) < .01")
    expect(page.locator('.document-tabs [aria-selected="true"]')).to_have_text("文档 1")
    page.get_by_role("button", name="关闭标签，文档 1", exact=True).click()
    expect(page.locator(".document-empty")).to_be_visible()
    expect(page.locator(".workspace-footer")).to_be_hidden()
    expect(trigger).to_be_visible()
    trigger.press("Enter")
    expect(tasks.get_by_text("排版中")).to_be_visible()
    print("PDF and PNG jobs independent, cancellation and retry verified, unopened documents can export.", flush=True)

    page.keyboard.press("Escape")
    page.evaluate("window.previewIds = [2]; notify('desktop:files-changed')")
    page.evaluate("window.pickFileAction = '导出…'")
    page.locator('[data-file="/work/2.md"]').click(button="right")
    dialog.get_by_label("格式").select_option("docx")
    expect(dialog.get_by_label("导出主题")).to_be_hidden()
    dialog.get_by_role("button", name="选择 Word 样式文档…").click()
    expect(dialog.get_by_text("Academic styles.docx")).to_be_visible()
    dialog.get_by_role("button", name="导出…", exact=True).click()
    page.wait_for_function("window.exportInputs?.length === 3")
    assert page.evaluate("exportInputs[2].referenceDoc === '/tmp/Academic styles.docx'")

    for fmt in ("docx", "latex"):
        renderer = page.context.new_page()
        renderer.goto(f"{base}?window=export-fixture&format={fmt}")
        renderer.wait_for_function("window.exportCompletion")
        result = renderer.evaluate("""() => {
          const doc = new DOMParser().parseFromString(semanticPayload.html, 'text/html');
          return {
            math: doc.querySelector("blockquote .jot-math-block")?.textContent ?? doc.querySelectorAll("blockquote div")[1].textContent,
            code: doc.querySelector('pre > code.mermaid').textContent,
            rows: doc.querySelector('thead + tbody, tbody').rows.length,
            start: doc.querySelector('ol').start,
            nested: doc.querySelector('ol > li > ul > li').textContent.trim(),
            tail: doc.querySelector('h1:last-child').textContent,
            sources: [...doc.images].map(img => img.getAttribute('src')),
            media: semanticPayload.media.length,
            failure: exportCompletion.failure,
          };
        }""")
        assert result["failure"] is None, result
        assert result["math"].strip() == "\\[x^2 +\ny^2\\]", result
        assert "flowchart LR" in result["code"] and result["rows"] == 150, result
        assert result["start"] == 3 and result["nested"] == "Nested item", result
        assert result["tail"] == "End of printable document"
        assert result["media"] == (1 if fmt == "latex" else 0)
        assert result["sources"] == [("media/1.png" if fmt == "latex" else PNG)] * 2
        renderer.close()
    renderer = page.context.new_page()
    renderer.goto(f"{base}?window=export-fixture&format=docx&missingData=1")
    renderer.wait_for_function("window.exportCompletion")
    assert renderer.evaluate("exportCompletion.failure") == "pandocDataMissing"
    renderer.close()
    print("Actual PDF navigation and reuse token, Word styles, and semantic export payloads verified.", flush=True)
