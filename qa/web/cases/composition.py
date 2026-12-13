"""Exercise the real editor and Worker without touching the system clipboard."""
from playwright.sync_api import expect


def check_composition(context, base, records, saved):
    def opened(role="main"):
        page = context.new_page()
        page.goto(f"{base}?window={role}")
        page.wait_for_function("window.menu?.exists && document.querySelector('[data-jot-editor-ready]')")
        page.locator(".cm-content").focus()
        return page

    def start(page):
        page.locator(".cm-content").dispatch_event("compositionstart")

    def close(page):
        page.evaluate("notify('tauri://close-requested')")
        page.wait_for_function("window.wasClosed && !document.querySelector('#app').inert", timeout=4000)
        page.close()

    page = opened()
    start(page)
    page.keyboard.insert_text("候选")
    page.wait_for_timeout(850)
    assert records[1]["markdown"] == "base text", "Autosave committed a live candidate"
    page.locator(".cm-content").dispatch_event("compositionend")
    saved(page, "候选base text")
    close(page)

    # Even an editor that never reports completion must not lock the window
    # or allow closing with a stale revision. Suppress completion in this test.
    for role, note in (("main", 1), ("document-1", 1), ("quick", 2)):
        page = opened(role)
        before = records[note]["markdown"]
        page.evaluate("""window.blockEnd = e => e.stopImmediatePropagation();
          window.addEventListener("compositionend", blockEnd, true)""")
        start(page)
        page.keyboard.insert_text("关闭")
        page.evaluate("notify('tauri://close-requested')")
        page.wait_for_function("window.quitCancelled && !document.querySelector('#app').inert", timeout=4000)
        assert not page.evaluate("!!window.wasClosed"), role
        assert records[note]["markdown"] == before, role
        expect(page.locator(".cm-content")).to_have_text("关闭" + before)
        page.evaluate("window.removeEventListener('compositionend', blockEnd, true)")
        page.locator(".cm-content").dispatch_event("compositionend")
        close(page)
        assert records[note]["markdown"] == "关闭" + before, role

    records[1]["markdown"] = "same"
    page = opened()
    version = records[1]["version"]
    page.keyboard.insert_text("x")
    page.keyboard.press("Backspace")
    expect(page.locator(".workspace-stats [role=status]")).to_have_text("已保存")
    assert records[1]["version"] == version, "No-op edit wrote a new revision"

    # A late Worker reply must never complete the original, cancelled close.
    page.evaluate("window.holdEdit = true")
    page.keyboard.insert_text("未保存")
    page.wait_for_function("!!window.releaseEdit")
    page.evaluate("notify('tauri://close-requested')")
    page.wait_for_function("window.quitCancelled && !document.querySelector('#app').inert", timeout=15000)
    expect(page.locator(".cm-content")).to_have_text("未保存same")
    expect(page.get_by_role("button", name="另存副本并重新加载")).to_be_enabled()
    assert records[1]["markdown"] == "same"
    page.evaluate("releaseEdit()")
    page.keyboard.insert_text("继续")
    saved(page, "未保存继续same")
    assert not page.evaluate("!!window.wasClosed")
    close(page)
