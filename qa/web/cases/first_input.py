"""Use actual WebKit key events at the first visible heading and after editor readiness."""
import json
from playwright.sync_api import expect


def check_first_input(page, url, source):
    page.add_init_script("""window.holdFirstOpen = true; window.firstKeys = []; window.inputFrames = {};
      function sample() {
        const editor = document.querySelector('.cm-content');
        const line = editor?.querySelector('.cm-line');
        const viewport = editor?.closest('.cm-scroller').getBoundingClientRect();
        const box = line?.getBoundingClientRect();
        if (line?.textContent.includes('Launch benchmark heading') &&
            line.checkVisibility() && box.height && box.top < viewport.bottom && box.bottom > viewport.top) {
          const time = performance.now();
          inputFrames.heading ??= time;
          if (editor.closest('[data-jot-editor-ready]')) inputFrames.ready ??= time;
          if (document.activeElement === editor) inputFrames.focus ??= time;
        }
        if (inputFrames.focus === undefined || inputFrames.ready === undefined) requestAnimationFrame(sample);
      }
      requestAnimationFrame(sample);
      addEventListener('keydown', e => {
        if (!['x', 'y'].includes(e.key)) return;
        firstKeys.push({key: e.key, at: performance.now(), trusted: e.isTrusted,
          focused: e.target.matches('.cm-content'),
          ready: !!document.querySelector('[data-jot-editor-ready]')});
      }, true);""")
    page.goto(url, wait_until="commit")
    page.wait_for_function("window.inputFrames?.heading !== undefined && !!window.releaseFirstOpen")
    page.keyboard.press("x")
    page.evaluate("releaseFirstOpen()")
    page.wait_for_function("window.inputFrames.focus !== undefined && window.inputFrames.ready !== undefined")
    page.keyboard.press("y")
    page.keyboard.press("Meta+s")
    page.wait_for_function("""async () => (await fixtureNote('read', {id:1})).version > 1""")
    keys = page.evaluate("window.firstKeys")
    assert [key["key"] for key in keys] == ["x", "y"] and all(key["trusted"] for key in keys), keys
    assert keys[0]["focused"] and not keys[0]["ready"], keys
    assert keys[1]["focused"] and keys[1]["ready"], keys
    body = page.evaluate("async () => (await fixtureNote('read', {id:1})).markdown")
    accepted = body == "xy" + source
    assert accepted or body == "y" + source, "First input changed unrelated text"
    print("First input " + json.dumps({"frames": page.evaluate("inputFrames"), "keys": keys,
                                       "firstKeySaved": accepted}), flush=True)
    assert accepted, "The trusted key sent at the first visible heading was absent from the saved Markdown"


def check_open_metadata(page, url):
    page.add_init_script("""window.cardReads = 0;
      const gate = new Promise(done => window.releaseCard = done);
      window.beforeReadCard = id => { if (id === 1) { window.cardReads++; return gate; } };""")
    page.goto(url, wait_until="commit")
    page.wait_for_function("window.cardReads > 0 && document.querySelector('[data-jot-editor-ready]')")
    assert page.evaluate("document.activeElement.matches('.cm-content')"), "Ready editor waits for display metadata"
    page.keyboard.press("x")
    assert page.evaluate("window.cardReads") == 1
    # A second writer committed after open_editor_note but before the initial card response.
    page.evaluate("fixtureNote('save', {id:1, version:1, markdown:'base text remote'})")
    page.evaluate("releaseCard()")
    page.wait_for_function("async () => (await fixtureNote('read', {id:1})).markdown === 'xbase text remote'")


def check_open_recovery(context, base, records):
    for label, typed, fail_storage in (("main", True, False), ("document-1", True, True), ("main", False, False)):
        original = {id: dict(records[id]) for id in (1, 2)}
        page = context.new_page()
        page.add_init_script(f"window.holdFirstOpen = true; window.failDraftSave = {json.dumps(fail_storage)}")
        page.goto(f"{base}?window={label}", wait_until="commit")
        page.wait_for_function("window.failFirstOpen && document.activeElement.matches('.cm-content')")
        assert not page.locator("[data-jot-editor-ready]").count()
        draft = "x" + original[1]["markdown"]
        if typed:
            page.keyboard.press("x")
            expect(page.locator(".cm-content")).to_have_text(draft)
        page.evaluate("failFirstOpen()")
        if fail_storage:
            recovery = page.get_by_role("dialog", name="草稿尚未保存")
            expect(recovery.get_by_role("textbox")).to_have_value(draft)
            expect(recovery.get_by_text("QA draft storage unavailable")).to_be_visible()
            assert not any(record["markdown"] == draft for record in records.values())
            recovery.get_by_role("button", name="复制正文").click()
            page.wait_for_function(
                "text => fileMenuCalls.some(call => call.key === 'copy_text' && call.args.text === text)", arg=draft
            )
            page.evaluate("window.failDraftSave = false; window.holdDraftSave = true")
            recovery.get_by_role("button", name="重试保存草稿").click()
            expect(recovery.get_by_role("button", name="放弃草稿")).to_be_disabled()
            page.wait_for_function("typeof window.releaseDraftSave === 'function'")
            page.evaluate("releaseDraftSave()")
            expect(recovery).to_have_count(0)
        if typed:
            expect(page.locator(".error")).to_contain_text("已保存到「未归档」")
            assert [note["markdown"] for id, note in records.items() if id > 2 and note["version"]] == [draft]
        else:
            expect(page.locator(".error")).to_contain_text("QA worker open failure")
            assert records == original
        assert all(records[id] == note for id, note in original.items())
        assert page.evaluate("workerMetrics.live") == 0
        page.close()
        records.clear()
        records.update(original)
