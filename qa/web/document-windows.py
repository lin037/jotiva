"""Exercise the built editor and Worker in WebKit with a versioned IPC fixture."""
import argparse
from pathlib import Path
import shutil
import tempfile
import time

from playwright.sync_api import expect

from cases.caret import check_heading_caret
from cases.keyboard_flow import check_keyboard_flow
from cases.composition import check_composition
from cases.first_input import check_first_input, check_open_metadata, check_open_recovery
from cases.outline import check_outline, sample_document
from cases.export_document import EXPORT_IPC, check_export_and_gallery, export_fixture, export_sample
from fixtures import DOCUMENT_IPC
from harness import add_dist_argument, webkit_session


# Just like the native note store, all windows read the same committed revision.
# Broadcasting from one WebKit page can outrun localStorage replication to a peer.
records = {}
external_edits = {}


def fixture_note(action, args):
    if action == "new":
        id = max(records) + 1
        records[id] = {"id": id, "source": "Jotiva", "version": 0, "markdown": ""}
        return id
    note = records[args["id"]]
    if action == "duplicate":
        duplicate = max(records) + 1
        records[duplicate] = {**note, "id": duplicate}
        return duplicate
    if action == "external":
        external_edits[note["id"]] = args["markdown"]
        return
    if action == "open":
        disk = external_edits.pop(note["id"], note["markdown"])
        changed = disk != note["markdown"]
        if changed:
            note["version"] += 1
            note["markdown"] = disk
        return {"note": note, "changed": changed}
    if action == "read":
        return note
    assert action == "save"
    if args["version"] != note["version"]:
        raise ValueError("revision conflict")
    note["version"] += 1
    note["markdown"] = args["markdown"]
    return note["version"]


def insert(page, text, at):
    page.bring_to_front()
    page.evaluate("""([text, at]) => {
      const input = document.querySelector('.cm-content');
      input.focus();
      const range = document.createRange();
      range.selectNodeContents(input);
      if (at !== "all") range.collapse(at === "start");
      const selection = getSelection();
      selection.removeAllRanges(); selection.addRange(range);
      if (!document.execCommand("insertText", false, text)) throw Error("WebKit rejected input");
    }""", [text, at])


def saved(page, text):
    # An async wait_for_function predicate can return a truthy Promise resolving to false.
    # Check the shared store directly, letting Playwright dispatch saves from either window.
    deadline = time.monotonic() + 9
    while records[1]["markdown"] != text:
        if time.monotonic() >= deadline:
            raise AssertionError(("Expected saved text", text, "but got", records[1]))
        page.wait_for_timeout(20)
    return records[1]["markdown"]


def visible(page, text):
    try:
        page.wait_for_function("text => document.querySelector('.cm-content').innerText.trim() === text", arg=text.strip())
        page.wait_for_function("count => document.querySelector('.workspace-count').textContent === count",
                               arg=f"{sum(not char.isspace() for char in text)} 字符")
    except Exception:
        print("Expected visible", repr(text), "in", page.url, "but visible / status / error are", page.evaluate(
            "[document.querySelector('.cm-content').innerText, document.querySelector('[role=status]').textContent, document.querySelector('.error').textContent]"))
        raise


def command(page, name):
    page.evaluate("name => notify('desktop:editor-action', name)", name)


def check_filename_menus(main, document):
    path = "/outside workspace/讨论 稿.md"
    records[1]["file"] = path
    for page in (main, document):
        page.bring_to_front()
        page.reload()
        filename = page.locator(f'.workspace-location[data-file-menu-path="{path}"]')
        filename.wait_for()
        assert filename.locator(".workspace-path-label").text_content() == path
        assert filename.get_attribute("title") == path
        box = filename.bounding_box()
        for index, pick in enumerate([None, "复制绝对路径", "移到废纸篓…"]):
            page.evaluate("pick => { window.pickFileAction = pick; }", pick)
            filename.click(button="right", position={"x": 4, "y": 4})
            page.wait_for_function("n => fileMenuCalls.filter(call => call.key === 'context_menu').length === n", arg=index + 1)
            args = page.evaluate("fileMenuCalls.filter(call => call.key === 'context_menu').at(-1).args")
            assert abs(args["x"] - box["x"] - 4) < 2 and abs(args["y"] - box["y"] - 4) < 2
            assert "复制绝对路径" in args["labels"] and "移到废纸篓…" in args["labels"]
            if pick == "复制绝对路径":
                page.wait_for_function("fileMenuCalls.some(call => call.key === 'copy_text')")
                assert page.evaluate("fileMenuCalls.find(call => call.key === 'copy_text').args") == {"text": path}
            if pick == "移到废纸篓…":
                confirm = page.get_by_role("dialog")
                assert "讨论 稿.md" in confirm.inner_text()
                confirm.get_by_role("button", name="取消").click()
                confirm.wait_for(state="hidden")
        assert page.evaluate("fileMenuCalls.map(call => call.key)") == ["context_menu", "context_menu", "copy_text", "context_menu"]
        assert page.locator(".error").is_hidden()
        assert records[1]["file"] == path
    text = records[1]["markdown"]
    for page, peer, suffix in [(main, document, " 主窗"), (document, main, " 独立窗")]:
        page.bring_to_front()
        page.locator(".cm-content").click()
        page.keyboard.press("Meta+ArrowDown")
        page.keyboard.insert_text(suffix)
        page.keyboard.press("Meta+s")
        text += suffix
        saved(page, text)
        peer.bring_to_front()
        visible(peer, text)
        assert records[1]["file"] == path
    del records[1]["file"]
    archive = "/tmp/Jotiva/inbox/" + "长目录/" * 20 + "会议.md"
    records[1]["archivePath"] = archive
    for page in (main, document):
        page.bring_to_front()
        page.set_viewport_size({"width": 580, "height": 400})
        page.reload()
        path_button = page.get_by_role("button", name="文件操作，" + archive, exact=True)
        path_button.wait_for()
        assert path_button.locator(".workspace-path-label").text_content() == archive
        assert path_button.locator(".workspace-path-label").evaluate("""label => {
          const style = getComputedStyle(label);
          return label.scrollWidth > label.clientWidth && style.direction === "rtl" && style.textOverflow === "ellipsis";
        }""")
        assert page.locator(".workspace-stats").evaluate("""e => {
          const path = document.querySelector('.workspace-metadata').getBoundingClientRect();
          return path.right < e.getBoundingClientRect().left && e.getBoundingClientRect().right <= innerWidth
            && [...e.children].every(child => child.scrollWidth <= child.clientWidth + 1);
        }"""), "The pathname displaced or truncated the character count or save status"
        page.evaluate("window.pickFileAction = '移到归档目录…'")
        path_button.click()
        dialog = page.get_by_role("dialog")
        dialog.wait_for()
        assert dialog.get_by_text("移动便签", exact=True).is_visible()
        dialog.get_by_role("button", name="取消", exact=True).click()
    print("Both windows exposed the full managed inbox path, retained its filename under truncation and opened the move dialog.", flush=True)
    print("Both filename menus sent viewport coordinates and copied the external path. After cancelling Trash, both windows typed, saved and synchronized.", flush=True)


def check_tabs_and_edges(page):
    page.set_viewport_size({"width": 900, "height": 650})
    page.bring_to_front()
    long_text = "\n\n".join(f"# {i} 会议纪要\n\n" + "讨论项目安排和待办事项。" * (i % 18 + 1) + "\n\n- [ ] 跟进" for i in range(320))
    for id in range(30, 50):
        records[id] = {"id": id, "source": "Jotiva", "version": 1, "markdown": long_text if id == 30 else f"文档 {id}"}
    before = page.evaluate("workerMetrics.created")
    page.evaluate("() => { window.droppedTabs = Array.from({length:20}, (_,i) => 30+i).concat(30).map(id => ({id, title:'文档 '+id})); notify('desktop:dropped-tabs'); }")
    active = page.get_by_role("tab", name="文档 30", exact=True)
    page.wait_for_function("document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 30'")
    assert page.locator(".document-tabs").get_by_role("tab").count() == 21
    assert page.evaluate("workerMetrics.live === 1 && workerMetrics.created === " + str(before + 1))
    page.wait_for_timeout(350)
    for end in (True, False, True, False):
        offsets = page.evaluate("""async end => {
          const view = document.querySelector('.cm-scroller');
          view.scrollTop = end ? view.scrollHeight : 0;
          const deltas = [];
          for (let i = 0; i < 26; ++i) {
            // Sample after WebKit has delivered the content ResizeObserver for this frame.
            await new Promise(done => requestAnimationFrame(() => setTimeout(done, 0)));
            deltas.push(end ? view.scrollHeight - view.clientHeight - view.scrollTop : view.scrollTop);
          }
          return deltas;
        }""", end)
        assert max(abs(delta) for delta in offsets) <= 1, (end, offsets)
    scroll = page.locator(".cm-scroller")
    scroll.hover()
    # Follow the rendered row at the center as well as the numerical scroll offset.
    scroll.evaluate("e => { e.scrollTop = e.scrollHeight / 2 }")
    page.wait_for_timeout(350)
    page.mouse.wheel(0, 480)
    page.wait_for_timeout(350)
    samples = page.evaluate("""async () => {
      const viewport = document.querySelector('.cm-scroller').getBoundingClientRect();
      const result = [];
      for (let frame = 0; frame < 16; ++frame) {
        await new Promise(requestAnimationFrame);
        const line = document.elementFromPoint(viewport.x + viewport.width / 2, viewport.y + viewport.height / 2)?.closest('.cm-line');
        if (line) result.push([line.textContent, line.getBoundingClientRect().top]);
      }
      return result;
    }""")
    assert len(samples) == 16 and all(row == samples[0][0] and abs(y - samples[0][1]) <= 1 for row, y in samples), samples
    # WebKitGTK caps the distance delivered by one wheel event. Use real wheel
    # input until the same bottom-edge assertion holds on either WebKit port.
    for _ in range(80):
        if scroll.evaluate("e => e.scrollTop > 0 && e.scrollHeight - e.clientHeight - e.scrollTop <= 1"):
            break
        page.mouse.wheel(0, 300000)
        page.wait_for_timeout(100)
    page.wait_for_function("() => { const e=document.querySelector('.cm-scroller'); return e.scrollTop > 0 && e.scrollHeight - e.clientHeight - e.scrollTop <= 1; }")
    page.mouse.wheel(0, -600)
    page.wait_for_function("() => { const e=document.querySelector('.cm-scroller'); return e.scrollHeight - e.clientHeight - e.scrollTop > 100; }")
    command(page, "mode.source")
    page.wait_for_function("menu.mode === 'source'")
    page.locator(".cm-content").click()
    page.keyboard.press("Meta+ArrowDown")
    page.keyboard.press("Shift+ArrowLeft")
    page.wait_for_timeout(180)
    selection = page.evaluate("getSelection().toString()")
    assert selection
    page.keyboard.press("Control+Shift+Tab")
    page.wait_for_function("document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 1'")
    page.keyboard.press("Control+Tab")
    page.wait_for_function("menu.mode === 'source' && document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 30'")
    page.wait_for_function("text => getSelection().toString() === text", arg=selection)
    assert page.locator(".cm-scroller").evaluate("e => e.scrollTop > e.clientHeight")
    # Closing a background label does not create an editor or change the current selection.
    before = page.evaluate("workerMetrics.created")
    page.get_by_role("button", name="关闭标签，文档 32", exact=True).click()
    assert active.get_attribute("aria-selected") == "true" and page.evaluate("workerMetrics.created") == before
    assert page.evaluate("multipleTabs && !window.wasClosed")
    page.keyboard.press("Meta+w")
    page.wait_for_function("document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 1'")
    assert page.evaluate("workerMetrics.live === 1")
    page.evaluate("() => { window.tabNames={31:'修改后的标题'}; notify('desktop:files-changed'); }")
    page.get_by_role("tab", name="修改后的标题").wait_for()
    # AppKit consumes Cmd+W as a menu equivalent. It sends this same action
    # only for a multi-tab main window; red close still asks to close the window.
    page.evaluate("notify('desktop:editor-action','close-tab')")
    page.wait_for_function("document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 31'")
    assert not page.evaluate("!!window.wasClosed")
    # Tabs 31 and 49 are now the first and last visible labels.
    for key, expected in [("Control+Tab", 33), ("Control+Tab", 34),
                          ("Control+Shift+Tab", 33), ("Control+Shift+Tab", 31),
                          ("Control+Shift+Tab", 49), ("Control+Tab", 31)]:
        page.keyboard.press(key)
        page.wait_for_function("id => document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 '+id", arg=expected)
    created = page.evaluate("""() => {
      const before = workerMetrics.created;
      const tabs = Array.from(document.querySelectorAll('.document-tabs [role=tab]'));
      for (const tab of tabs) tab.click();
      // Move backwards through a full wrap, then one more step from the last title.
      for (let i = 0; i <= tabs.length; i++) {
        window.dispatchEvent(new KeyboardEvent("keydown", {key:"Tab", code:"Tab", ctrlKey:true, shiftKey:true, cancelable:true}));
      }
      return before;
    }""")
    page.wait_for_function("document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.dataset.note === '48' && document.activeElement?.matches('.cm-content')")
    assert page.evaluate("workerMetrics.created") == created + 1, "Queued navigation mounted superseded documents"
    page.evaluate("""() => {
      const target = document.querySelector('.document-tabs [role=tab][data-note="36"]');
      target.click();
      target.closest('.document-tab').querySelector('.document-tab-close').click();
      window.dispatchEvent(new KeyboardEvent("keydown", {key:"Tab", code:"Tab", ctrlKey:true, shiftKey:true, cancelable:true}));
    }""")
    page.wait_for_function("""!document.querySelector('.document-tabs [role=tab][data-note="36"]') &&
      document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.dataset.note === '47' && document.activeElement?.matches('.cm-content')""")
    page.reload()
    page.wait_for_function("window.menu?.exists")
    # A single tab leaves the equivalent unconsumed for the system Close Window command.
    assert page.evaluate("""window.dispatchEvent(new KeyboardEvent('keydown',
      {code:'KeyW', key:'w', metaKey:true, bubbles:true, cancelable:true}))""")
    page.evaluate("notify('tauri://close-requested')")
    page.wait_for_function("window.wasClosed")
    page.reload()
    page.wait_for_function("window.menu?.exists")
    page.evaluate("() => { window.droppedTabs = [{id:31,title:'文档 31'}]; notify('desktop:dropped-tabs'); }")
    page.wait_for_function("window.multipleTabs && document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 31'")
    page.evaluate("notify('tauri://close-requested')")
    page.wait_for_function("window.wasClosed")
    print("20 dropped files used one editor and one worker. Ctrl+Tab and Ctrl+Shift+Tab cycled in display order across both ends and restored mode, selection and scroll. Four rapid boundary jumps stayed within one pixel.", flush=True)


def check_tab_history(page):
    records.update({id: {"id": id, "source": "Jotiva", "version": 1, "markdown": "相同的起点"} for id in [60, 61]})

    def active(id):
        page.wait_for_function("""id => document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent
            === '文档 '+id && document.activeElement?.isContentEditable""", arg=id)

    def select(id):
        page.get_by_role("tab", name=f"文档 {id}", exact=True).click()
        active(id)

    def drop(ids):
        page.evaluate("""ids => { window.droppedTabs = ids.map(id => ({id, title:'文档 '+id}));
            notify('desktop:dropped-tabs'); }""", ids)
        active(ids[0])

    drop([60, 61])
    insert(page, "甲", "end")
    select(61)  # Switch before the debounce has saved the change.
    assert records[60]["markdown"] == "相同的起点甲"
    insert(page, "乙", "end")
    select(60)
    page.keyboard.press("Meta+z")
    visible(page, "相同的起点")
    select(61)
    page.keyboard.press("Meta+z")
    visible(page, "相同的起点")
    select(60)
    page.keyboard.press("Meta+Shift+z")
    visible(page, "相同的起点甲")
    select(61)
    page.keyboard.press("Meta+Shift+z")
    visible(page, "相同的起点乙")

    # A parked snapshot is valid only for the source it was captured against.
    select(60)
    fixture_note("external", {"id": 61, "markdown": "磁盘上的新正文"})
    select(61)
    visible(page, "磁盘上的新正文")
    page.keyboard.press("Meta+z")
    insert(page, "！", "end")
    visible(page, "磁盘上的新正文！")

    # Closing a tab drops its history even if its source is unchanged when opened again.
    page.get_by_role("button", name="关闭标签，文档 60", exact=True).click()
    drop([60])
    page.keyboard.press("Meta+z")
    insert(page, "。", "end")
    visible(page, "相同的起点甲。")
    # A command can request a tab change before compositionend. Keep the
    # editor alive until the input method confirms the composition.
    page.evaluate("""() => {
      const input = document.querySelector('.cm-content');
      input.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
      const other = [...document.querySelectorAll('.document-tabs [role=tab]')].find(tab => tab.textContent === '文档 61');
      other.click();
      window.endComposition = () => {
        if (!input.isConnected) throw Error('Editor was disposed before IME confirmation');
        input.dispatchEvent(new CompositionEvent('compositionend', {bubbles:true}));
      };
    }""")
    page.wait_for_function("!document.activeElement?.isContentEditable")
    page.evaluate("endComposition()")
    active(61)
    assert records[60]["markdown"] == "相同的起点甲。"
    assert page.evaluate("workerMetrics.live === 1 && workerMetrics.peak === 1")
    def menu(id, action):
        page.evaluate("action => window.pickFileAction = action", action)
        page.locator(f'.document-tabs [role=tab][data-note="{id}"]').click(button="right")

    insert(page, "!", "end")
    menu(61, "复制文档内容")
    page.wait_for_function("fileMenuCalls.some(call => call.key === 'copy_text' && call.args.text === '磁盘上的新正文！!')")
    menu(61, "制作副本")
    active(62)
    assert records[62]["markdown"] == records[61]["markdown"] == "磁盘上的新正文！!"
    menu(60, "在新窗口打开")
    page.wait_for_function("separateDocument === 60")
    menu(61, "关闭右侧标签")
    page.wait_for_function("document.querySelectorAll('.document-tabs [role=tab]').length === 2")
    menu(61, "关闭左侧标签")
    page.wait_for_function("document.querySelectorAll('.document-tabs [role=tab]').length === 1")
    drop([60, 1])
    menu(61, "关闭其他标签")
    page.wait_for_function("document.querySelectorAll('.document-tabs [role=tab]').length === 1")
    assert page.locator('.document-tabs [role=tab][aria-selected=true]').get_attribute("data-note") == "61"
    print("Two tabs restored independent Undo and Redo with one live Worker. Switching waited for compositionend. External changes and closed tabs discarded stale history.", flush=True)


def check_quick_resume(page):
    epoch = 1

    def show(kind, **options):
        nonlocal epoch
        epoch += 1
        page.evaluate("view => notify('desktop:quick-view', view)", {"kind": kind, "epoch": epoch, **options})
        page.wait_for_function("kind => document.querySelector('#app').dataset.mode === kind", arg=kind)
        if kind == "edit":
            page.wait_for_function("document.activeElement?.isContentEditable && menu.exists")
        if kind != "hidden":
            page.wait_for_function("epoch => presentedFrames.at(-1)?.epoch === epoch", arg=epoch)
        else:
            assert page.evaluate("epoch => !presentedFrames.some(frame => frame.epoch === epoch)", epoch)

    current = {"id": 2, "pinned": False, "standalone": False, "source": "会议"}
    card = {"id": 2, "title": "会议", "excerpt": "记录", "source": "测试", "folder": None, "attached": True}
    folded = {"note": card, "rail": None, "docked": False}
    peer = page.context.new_page()
    peer.goto(page.url.replace("window=quick", "window=document-2"))
    peer.wait_for_function("window.menu?.exists")
    page.bring_to_front()
    before = page.evaluate("workerMetrics.created")
    page.evaluate("""() => {
      window.originalInput = document.querySelector('.cm-content');
      window.originalTitlebar = document.querySelector('.quick-titlebar');
      window.originalPin = document.querySelector('.quick-status-pill');
    }""")
    insert(page, "-quick", "end")
    show("summary", **folded)
    assert page.evaluate("""originalTitlebar === document.querySelector('.quick-folded-bar')
      && originalPin === originalTitlebar.querySelector('.quick-status-pill')
      && originalInput.isConnected && !originalInput.checkVisibility()"""), "folding should only hide the editor body"
    assert records[2]["markdown"] == "base text-quick"
    visible(peer, "base text-quick")
    show("edit", **current)
    assert page.evaluate("document.activeElement === window.originalInput && getSelection().focusOffset > 0")
    command(page, "history.undo")
    visible(page, "base text")
    show("hidden")
    assert records[2]["markdown"] == "base text"
    visible(peer, "base text")
    # A user saved externally while the host was hidden. There is no desktop event.
    fixture_note("external", {"id": 2, "markdown": "external edit"})
    show("edit", **current)
    visible(page, "external edit")
    visible(peer, "external edit")
    assert page.evaluate("diskAnnouncements") == 1 and peer.evaluate("diskAnnouncements") == 0
    assert page.evaluate("workerMetrics.created") == before
    insert(page, "-parked", "end")
    show("summary", **folded)
    # Leave the note folded beyond the previous eviction deadline.
    page.wait_for_timeout(16000)
    assert page.evaluate("originalInput.isConnected && workerMetrics.live === 1"), "folded note lost its live editor"
    # Only the latest presentation should be acknowledged.
    page.evaluate("views => views.forEach(view => notify('desktop:quick-view', view))", [
        {"kind": "edit", "epoch": epoch + 1, **current},
        {"kind": "search", "epoch": epoch + 2, "host": None},
    ])
    epoch += 2
    page.wait_for_function("document.querySelector('#app').dataset.mode === 'search'")
    page.wait_for_function("epoch => presentedFrames.at(-1)?.epoch === epoch", arg=epoch)
    assert page.evaluate("epoch => !presentedFrames.some(frame => frame.epoch === epoch)", epoch-1)
    show("edit", **current)
    assert page.evaluate("workerMetrics.created") == before
    assert page.evaluate("originalTitlebar === document.querySelector('.quick-titlebar') && document.activeElement === originalInput")
    visible(page, "external edit-parked")
    command(page, "history.undo")
    visible(page, "external edit")
    command(page, "history.redo")
    visible(page, "external edit-parked")
    show("summary", **folded)
    long_text = "\n".join(f"第 {index} 行 · 临时记录" for index in range(320))
    fixture_note("external", {"id": 2, "markdown": long_text})
    show("edit", **current)
    page.wait_for_function("count => document.querySelector('.workspace-count').textContent === count.toLocaleString()+' 字符'",
                           arg=sum(not char.isspace() for char in long_text))
    command(page, "mode.source")
    page.wait_for_function("menu.mode === 'source'")
    page.keyboard.press("Meta+ArrowDown")
    page.keyboard.press("Shift+ArrowLeft")
    page.wait_for_function("getSelection().toString() === '录' && document.querySelector('.cm-scroller').scrollTop > innerHeight")
    show("hidden")
    page.wait_for_function("JSON.parse(sessionStorage.getItem('fixture-bookmark'))?.state.mode === 'source'")
    position = page.evaluate("JSON.parse(sessionStorage.getItem('fixture-bookmark')).state")
    assert set(position) == {"anchor", "head", "top", "mode"}
    assert position["head"] == len(long_text) - 1 and position["top"] > page.viewport_size["height"]
    # Simulate the native WebView being reclaimed. Only its numeric bookmark/mode survives.
    page.reload()
    page.wait_for_function("window.menu?.mode === 'source' && document.activeElement?.isContentEditable")
    page.wait_for_function("getSelection().toString() === '录' && document.querySelector('.cm-scroller').scrollTop > innerHeight")
    def hold_open(id):
        nonlocal epoch
        epoch += 1
        page.evaluate("""view => {
          window.holdOpening = view.id;
          window.continueOpening = null;
          notify('desktop:quick-view', view);
        }""", {**current, "kind": "edit", "epoch": epoch, "id": id})
        page.wait_for_function("typeof continueOpening === 'function'")
        assert page.evaluate("epoch => !presentedFrames.some(frame => frame.epoch === epoch)", epoch)

    hold_open(1)
    page.evaluate("continueOpening()")
    page.wait_for_function("epoch => presentedFrames.at(-1)?.epoch === epoch", arg=epoch)
    frame = page.evaluate("presentedFrames.at(-1)")
    assert frame["mode"] == "edit" and frame["editable"] and frame["text"].strip() == records[1]["markdown"]
    page.wait_for_function("workerMetrics.created === 2 && menu.exists")
    hold_open(2)
    page.evaluate("""summary => {
      notify('desktop:quick-view', summary);
      continueOpening();
    }""", {**folded, "kind": "summary", "epoch": epoch+1})
    page.wait_for_function("epoch => presentedFrames.at(-1)?.epoch === epoch", arg=epoch+1)
    assert page.evaluate("epoch => !presentedFrames.some(frame => frame.epoch === epoch)", epoch)
    epoch += 1
    for mode, selector, destination in (("summary", ".quick-summary-title", 1), ("search", ".spotlight input", 2)):
        if mode == "search":
            show("search", host=None)
        source = page.locator(selector)
        assert source.is_visible()
        hold_open(destination)
        assert page.locator("#app").get_attribute("data-mode") == mode and source.is_visible()
        page.evaluate("continueOpening()")
        page.wait_for_function("epoch => presentedFrames.at(-1)?.epoch === epoch", arg=epoch)
        assert page.evaluate("presentedFrames.at(-1).mode === 'edit' && presentedFrames.at(-1).editable")
        assert not source.is_visible()
    assert page.evaluate("workerMetrics.peak") == 1
    print("Quick resume retained input and undo. The same editor and Worker survived 16 seconds folded with working Undo and Redo. Reload restored the bookmark. Only ready, current frames were acknowledged.", flush=True)


def check_document_sync(context, url):
    pages = []
    for role in ("main", "document-1", "quick"):
        page = context.new_page()
        page.set_default_timeout(9000)
        page.goto(f"{url}?window={role}")
        page.wait_for_function("window.menu?.exists")
        for mode in ("source", "live-preview"):
            page.keyboard.press("Meta+Slash")
            page.wait_for_function("m => window.menu?.mode === m", arg=mode)
            assert page.evaluate("menu.editable")
        pages.append(page)
    main, document, _ = pages
    command(document, "mode.source")
    document.wait_for_function("menu.mode === 'source'")
    insert(main, "-main", "end")
    command(main, "save")
    saved(main, "base text-main")
    visible(document, "base text-main")
    document.wait_for_function("document.querySelector('.workspace-count').textContent === '13 字符' && menu.editable")
    command(document, "mode.live-preview")
    document.wait_for_function("menu.mode === 'live-preview'")
    visible(document, "base text-main")
    insert(document, "doc-", "start")
    command(document, "save")
    saved(main, "doc-base text-main")
    visible(main, "doc-base text-main")
    command(main, "history.undo")
    command(main, "save")
    saved(main, "doc-base text")
    visible(document, "doc-base text")
    # Both change a different range before the suspended window receives a notification.
    document.evaluate("window.pauseEvents = true")
    insert(main, "-again", "end")
    command(main, "save")
    saved(main, "doc-base text-again")
    insert(document, "start-", "start")
    command(document, "save")
    saved(main, "start-doc-base text-again")
    visible(main, "start-doc-base text-again")
    insert(main, "other version", "all")
    command(main, "save")
    saved(main, "other version")
    insert(document, "my version", "all")
    command(document, "save")
    document.get_by_role("button", name="另存副本并重新加载").click()
    visible(document, "other version")
    assert records[3]["markdown"] == "my version"
    # Start a separate typing gesture after the released editor's 500 ms undo grouping interval.
    main.wait_for_timeout(550)
    document.evaluate("window.pauseEvents = false")
    main.evaluate("window.holdSync = true")
    insert(document, "-remote", "end")
    command(document, "save")
    main.wait_for_function("!!window.releaseSync")
    insert(main, "typed-", "start")
    main.evaluate("window.releaseSync()")
    command(main, "save")
    saved(main, "typed-other version-remote")
    visible(document, "typed-other version-remote")
    command(main, "history.undo")
    command(main, "save")
    saved(main, "other version-remote")
    visible(document, "other version-remote")
    # Removing the active document before autosave must recover pending text.
    insert(document, " while deleting", "end")
    document.evaluate("notify('desktop:notes-removed', [1])")
    document.wait_for_function("window.wasClosed")
    assert records[4]["markdown"] == "other version-remote while deleting"
    saved(main, "other version-remote")
    check_filename_menus(main, document)
    print("Document sync passed: mode changes, concurrent edits, undo isolation and conflict recovery.")


def check_document_refocus(context, url):
    for role in ("main", "document-1"):
        page = context.new_page()
        page.set_default_timeout(9000)
        page.goto(f"{url}?window={role}")
        page.wait_for_function("window.menu?.editable")
        visible(page, records[1]["markdown"])
        page.evaluate("window.originalInput = document.querySelector('.cm-content')")

        reloaded = f"external edit in {role}"
        fixture_note("external", {"id": 1, "markdown": reloaded})
        assert records[1]["markdown"] != reloaded
        page.evaluate("window.dispatchEvent(new Event('focus'))")
        visible(page, reloaded)
        assert page.evaluate("document.querySelector('.cm-content') === window.originalInput")

        insert(page, "unsaved local replacement", "all")
        fixture_note("external", {"id": 1, "markdown": "different disk replacement"})
        page.evaluate("window.dispatchEvent(new Event('focus'))")
        recovery = page.get_by_role("button", name="另存副本并重新加载")
        expect(recovery).to_be_visible()
        expect(page.locator(".cm-content")).to_have_text("unsaved local replacement")
        assert records[1]["markdown"] == "different disk replacement"
        recovery.click()
        visible(page, "different disk replacement")
        assert records[max(records)]["markdown"] == "unsaved local replacement"
        page.close()


def check_filing_triggers(page):
    action = page.get_by_role("button", name="AI 智能归档", exact=True)
    prompt = page.get_by_role("dialog", name="AI 智能归档", exact=True)
    status = page.locator(".workspace-stats [role=status]")
    expect(page.locator(".workspace-count")).to_have_text("0 字符")
    expect(status).to_have_text("已保存")
    action.click()
    expect(prompt).to_contain_text("请输入正文后再归档")
    expect(action).not_to_have_attribute("data-progress", "")
    assert page.evaluate("filingRequests.length === 0")
    page.keyboard.press("Escape")
    expect(prompt).not_to_be_visible()
    page.mouse.move(2, 2)

    body = "本周研发会议的记录，包括代码审查结论和下周的测试安排。"
    insert(page, body, "all")
    saved(page, body)
    page.keyboard.press("Meta+s")
    command(page, "save")
    footer = page.locator(".workspace-footer")
    expect(action).to_be_enabled()
    assert page.evaluate("filingRequests.length") == 0
    layout = (footer.bounding_box(), action.bounding_box(), status.bounding_box())
    action.hover()
    expect(prompt).to_contain_text("点击获取归档建议。")
    assert page.evaluate("filingRequests.length === 0")
    page.wait_for_timeout(500)
    expect(page.locator(".jot-tooltip:popover-open")).to_have_count(0)
    page.mouse.move(2, 2)
    expect(prompt).not_to_be_visible()
    page.evaluate("window.filingReply = {kind:'setup'}")
    action.click()
    expect(prompt.get_by_role("button", name="打开 AI 归档设置")).to_be_visible()
    assert (footer.bounding_box(), action.bounding_box(), status.bounding_box()) == layout
    page.evaluate("window.filingError = '模拟网络失败'")
    command(page, "file")
    expect(prompt).to_contain_text("模拟网络失败")
    expect(status).to_have_text("已保存")
    saved(page, body)
    page.evaluate("window.filingError = null; window.filingReply = {kind:'message',message:'保留在其他'}")
    page.keyboard.press("Escape")
    expect(prompt).not_to_be_visible()
    action.click()
    expect(prompt).to_contain_text("保留在其他")
    expect(status).to_have_text("已保存")
    assert page.evaluate("filingDecisions") == []
    page.keyboard.press("Escape")
    expect(prompt).not_to_be_visible()
    page.evaluate("""window.holdFiling = true;
        window.filingReply = {kind:'suggestion',folder:'研发',reason:'正文主要讨论研发评审。'}""")
    action.click()
    page.wait_for_function("typeof releaseFiling === 'function'")
    expect(prompt).to_contain_text("AI 正在分析归档目录")
    page.mouse.move(2, 2)
    # Let the hover dismissal timer expire before the analysis returns.
    page.wait_for_timeout(250)
    expect(prompt).to_be_visible()
    page.evaluate("window.holdFiling = false; releaseFiling(); delete window.releaseFiling")
    expect(prompt).to_contain_text("AI 建议归入「研发」")
    expect(prompt).to_contain_text("正文主要讨论研发评审。")
    expect(page.locator("dialog[open]")).to_have_count(0)
    assert page.evaluate("filingDecisions") == []
    expect(prompt.get_by_role("button", name="确认移动")).to_be_visible()
    assert page.evaluate("filingRequests.length === 4 && filingDecisions.length === 0")
    prompt.get_by_role("button", name="取消").click()
    expect(prompt).not_to_be_visible()
    expect(action).to_be_focused()
    action.click()
    prompt.get_by_role("button", name="确认移动").click()
    expect(prompt).to_contain_text("已归档至「研发」")
    expect(status).to_have_text("已保存")
    assert page.evaluate("filingDecisions") == [
        {"command":"cancel_filing", "id":1, "version":2, "ticket":4},
        {"command":"confirm_filing", "id":1, "version":2, "ticket":5},
    ]
    page.keyboard.press("Escape")
    page.evaluate("window.holdFiling = true")
    action.click()
    page.wait_for_function("typeof releaseFiling === 'function'")
    expect(prompt).to_contain_text("AI 正在分析归档目录")
    expect(action).to_have_attribute("data-progress", "")
    expect(status).to_have_text("已保存")
    assert (footer.bounding_box(), action.bounding_box(), status.bounding_box()) == layout
    assert action.evaluate("node => getComputedStyle(node, '::after').animationName") == "jot-progress-sweep"
    assert action.evaluate("node => getComputedStyle(node, '::after').animationDirection") == "normal"
    assert action.evaluate("node => getComputedStyle(node, '::after').backgroundImage.startsWith('linear-gradient')")
    bubble, anchor = prompt.bounding_box(), action.bounding_box()
    assert bubble["y"] + bubble["height"] < anchor["y"]
    assert bubble["height"] < 3 * anchor["height"]
    page.emulate_media(reduced_motion="reduce")
    assert action.evaluate("node => getComputedStyle(node, '::after').animationName") == "none"
    page.mouse.move(2, 2)
    expect(prompt).to_contain_text("AI 正在分析归档目录")
    insert(page, "追加修改", "end")
    saved(page, body + "追加修改")
    page.evaluate("window.releaseFiling()")
    expect(prompt).not_to_be_visible()
    expect(action).not_to_have_attribute("data-progress", "")
    assert page.evaluate("filingDecisions.at(-1)") == {"command":"cancel_filing", "id":1, "version":2, "ticket":6}
    assert page.evaluate("filingRequests") == [{"id":1, "version":2}] * 6
    page.evaluate("notify('tauri://close-requested')")
    page.wait_for_function("window.wasClosed")
    assert page.evaluate("filingRequests.length") == 6
    records[1]["location"] = {"folder": 5, "path": "/archive/原目录/文档.md"}
    page.reload()
    page.wait_for_function("window.menu?.storage === 'archive'")
    expect(action).to_be_visible()
    page.evaluate("""window.filingReply = {kind:'message', message:'未找到合适的归档目录。文档仍在原位置。'}""")
    action.click()
    expect(prompt).to_contain_text("文档仍在原位置")
    assert page.evaluate("filingDecisions.length") == 0
    page.keyboard.press("Escape")
    page.evaluate("window.filingReply = {kind:'suggestion',folder:'项目评审'}")
    action.click()
    expect(prompt).to_contain_text("AI 建议归入「项目评审」")
    assert page.evaluate("filingDecisions.length") == 0
    prompt.get_by_role("button", name="确认移动").click()
    page.wait_for_function("filingDecisions[0]?.command === 'confirm_filing'")
    print("Filing passed: empty saved notes stay local and a delayed reply updates the open popover. Only confirmation moves the note. Editing cancels stale suggestions.")


def check_missing_history(page, url):
    records.update({id: {"id": id, "source": "Jotiva", "version": 1, "markdown": "相同的起点"} for id in [60, 61]})
    warnings = []
    page.on("console", lambda message: warnings.append(message.text) if message.type == "warning" else None)
    page.goto(url)
    page.wait_for_function("window.menu?.exists")
    page.evaluate("""() => { window.droppedTabs = [60,61].map(id => ({id,title:'文档 '+id}));
          notify('desktop:dropped-tabs'); }""")
    page.wait_for_function("document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 60'")
    insert(page, "已保存", "end")
    for id in [61, 60, 61]:
        page.get_by_role("tab", name=f"文档 {id}", exact=True).click()
        page.wait_for_function("""id => document.querySelector('.document-tabs [role=tab][aria-selected=true]')?.textContent === '文档 '+id
            && document.activeElement?.isContentEditable""", arg=id)
    assert "已保存" in records[60]["markdown"]
    assert page.evaluate("window.qaMissingHistory === true")
    assert any("未保留本次撤销记录" in w for w in warnings), warnings
    assert page.evaluate("workerMetrics.peak === 1")
    print("Missing captureHistory reproduced. Markdown saved and three further switches remained editable.", flush=True)


def check_preview_tabs(page):
    for id in range(3, 7):
        records[id] = {"id": id, "source": "Jotiva", "version": 1, "markdown": f"document {id}"}
    page.evaluate("window.previewIds = [2,3,4,5,6]; notify('desktop:files-changed')")
    page.locator('[data-directory="/work"]').click()
    def row(id):
        return page.locator(f'[data-file="/work/{id}.md"]')
    def tab(id):
        return page.locator(f'.document-tabs [role=tab][data-note="{id}"]')
    def active(id):
        expect(tab(id)).to_have_attribute("aria-selected", "true")
    row(2).click()
    active(2)
    expect(page.locator("[data-preview] [role=tab]")).to_have_attribute("data-note", "2")
    page.evaluate("window.holdFirstOpen = true")
    row(3).click()
    page.wait_for_function("""!!window.releaseFirstOpen && !document.querySelector('[data-jot-editor-ready]')
                             && document.activeElement.matches('.cm-content')""")
    editor = page.locator(".cm-content")
    editor.press("End")
    page.keyboard.insert_text(" edited")
    page.evaluate("releaseFirstOpen()")
    active(3)
    expect(tab(2)).to_have_count(0)
    expect(page.locator("[data-preview]")).to_have_count(0)
    row(4).click()
    active(4)
    row(4).dblclick()
    expect(page.locator("[data-preview]")).to_have_count(0)
    row(5).click()
    active(5)
    expect(tab(3)).to_be_visible()
    expect(tab(4)).to_be_visible()
    page.evaluate("""async () => {
      const value = await __TAURI_INTERNALS__.invoke('read_appearance');
      value.editing.previewTabs = false;
      notify('desktop:appearance-changed', value);
    }""")
    expect(page.locator("[data-preview]")).to_have_count(0)
    row(6).click()
    active(6)
    expect(tab(5)).to_be_visible()
    expect(page.locator("[data-preview]")).to_have_count(0)
    assert records[3]["markdown"] == "document 3 edited"
    expect(page.locator(".error")).to_be_hidden()
    print("Preview replacement, typing, double-click pinning and opt-out passed.")


def check_text_file(page):
    editor = page.locator("[data-jot-editor-mode]")
    page.locator(".cm-content[contenteditable=true]").wait_for()
    original = records[1]["markdown"]
    assert editor.get_attribute("data-jot-editor-mode") == "source", editor.get_attribute("data-jot-editor-mode")
    visible(page, original)
    expect(page.locator(".cm-content a, .cm-content img, .cm-content .jot-table")).to_have_count(0)
    page.locator(".cm-content").focus()
    page.keyboard.press("Meta+ArrowDown" if page.evaluate("/Mac/.test(navigator.platform)") else "Control+End")
    page.keyboard.press("Enter")
    page.keyboard.type("literal")
    expected = original + "\nliteral"
    saved(page, expected)
    command(page, "mode.cycle")
    expect(editor).to_have_attribute("data-jot-editor-mode", "live-preview")
    expect(page.locator('.cm-content a[href="./a.md"]')).to_have_count(1)
    command(page, "mode.cycle")
    expect(editor).to_have_attribute("data-jot-editor-mode", "source")
    visible(page, expected)
    page.reload()
    page.locator(".cm-content[contenteditable=true]").wait_for()
    expect(editor).to_have_attribute("data-jot-editor-mode", "source")
    visible(page, expected)


def check_links(page):
    page.bring_to_front()
    primary = page.evaluate("/Mac|iPhone|iPad/.test(navigator.platform) ? 'Meta' : 'Control'")
    website = page.locator('a[href="https://example.test/help"]')
    local = page.locator('a[href="./2.md"]')
    website.click(modifiers=[primary])
    page.wait_for_function("openedLinks?.length === 1")
    assert page.evaluate("openedLinks[0]") == {"id": 1, "destination": "https://example.test/help"}
    expect(page.locator(".document-tabs").get_by_role("tab", include_hidden=True)).to_have_count(1)

    for count in (2, 3):
        local.click(modifiers=[primary])
        page.wait_for_function("count => openedLinks.length === count", arg=count)
        expect(page.locator(".document-tabs").get_by_role("tab", selected=True)).to_have_text("文档 2")
        expect(page.locator(".document-tabs").get_by_role("tab")).to_have_count(2)
        page.get_by_role("tab", name="文档 1").click()
        local.wait_for()
    assert page.evaluate("openedLinks.slice(1)") == [{"id": 1, "destination": "./2.md"}] * 2
    scroller = page.locator(".cm-scroller")
    page.locator('a[href="#%E7%9B%AE%E6%A0%87-1"]').click(modifiers=[primary])
    page.wait_for_function("document.querySelector('.cm-scroller').scrollTop > 1000")
    assert scroller.evaluate("e => e.textContent.includes('第二处目标')"), "Duplicated anchor did not reveal the second heading"
    assert page.evaluate("openedLinks.length") == 3


def main():
    cases = {
        "links": ("main", "Check heading anchors, website delegation and local document tab reuse"),
        "open-metadata": ("main", "A pending card read must not prevent typing in a ready workspace editor"),
        "tab-soak": ("main", "Measure 500 keyboard tab switches, Worker lifetime and virtualized DOM size"),
        "keyboard-flow": ("main", "Keyboard focus across windows and reading position across tabs"),
        "text-file": ("main", "Open TXT in source mode, save and opt into Markdown preview"),
        "plain-text-source": ("main", "Verify plainTextSource prevents Markdown list continuation in TXT"),
        "first-input": ("main", "Type at the first visible heading of a 20,000-line document and verify the saved text"),
        "open-recovery": ("main", "Recover text typed before the editor Worker fails to open"),
        "sync": ("main", "Multi-window revision sync, conflicts, document actions and tabs"),
        "refocus": ("main", "Reload external changes on focus and preserve conflicting edits"),
        "preview": ("main", "Preview tab replacement, pinning and opt-out"),
        "history": ("main", "Tab undo/redo and history reset after an external edit"),
        "composition": ("main", "IME cancellation, close retries in all window types and a stalled Worker"),
        "resume": ("quick", "Quick note resume, folded editor retention and stale frames"),
        "capacity": ("main", "Many tabs and scroll stability in a long document"),
        "filing": ("main", "Filing triggers and manual retry with mocked IPC"),
        "caret": ("main", "Native caret pixels after typing a Markdown heading"),
        "export": ("main", "Export preview, formats, independent tasks and recovery"),
        "history-compat": ("main", "Diagnostic: replay a missing captureHistory method"),
    }
    parser = argparse.ArgumentParser(description=__doc__)
    for name, (_, description) in cases.items():
        parser.add_argument(f"--{name}", action="append_const", const=name, dest="cases", help=description)
    parser.add_argument("--outline", nargs="?", const="", metavar="MARKDOWN",
                        help="Check outline alignment and scrolling with a sample or a supplied Markdown file")
    add_dist_argument(parser)
    options = parser.parse_args()
    selected = options.cases or []
    outline_document = None
    if options.outline is not None:
        selected.append("outline")
        outline_document = Path(options.outline).read_text(encoding="utf-8") if options.outline else sample_document()
    selected = selected or ["sync", "refocus", "text-file", "first-input", "keyboard-flow", "history", "composition", "resume", "preview", "outline", "open-metadata", "open-recovery", "export"]
    dist = options.dist
    if not (dist / "index.html").is_file():
        parser.error("Run pnpm build first")
    if "history-compat" in selected and len(selected) != 1:
        parser.error("--history-compat requires its own invocation")
    if selected == ["history-compat"]:
        # Inject a fault into a copy. The default suite uses the shipped component unchanged.
        with tempfile.TemporaryDirectory(prefix="jot-history-compat-") as directory:
            copied = Path(directory) / "dist"
            shutil.copytree(dist, copied)
            component, = copied.glob("assets/component-*.js")
            source = component.read_text()
            assert "captureHistory(){" in source, "Update the fault injection for this editor bundle"
            component.write_text("globalThis.qaMissingHistory = true;\n" + source.replace("captureHistory(){", "missingHistory(){"))
            run(copied, selected, cases)
    else:
        run(dist, selected, cases, outline_document)


def run(dist, selected, cases, outline_document=None):
    with webkit_session(dist) as (browser, base):
        for case in selected:
            print(f"WebKit: {case}", flush=True)
            records.clear()
            records.update({id: {"id": id, "source": "Jotiva", "version": 1, "markdown": "base text"} for id in [1, 2]})
            external_edits.clear()
            context = browser.new_context()
            context.expose_function("fixtureNote", fixture_note)
            if case == "export":
                context.expose_function("fixtureExport", export_fixture())
            context.add_init_script(DOCUMENT_IPC + (EXPORT_IPC if case == "export" else ""))
            if case == "outline":
                records[1]["markdown"] = outline_document if outline_document is not None else sample_document()
                check_outline(context.new_page(), f"{base}?window=main")
            elif case == "open-metadata":
                check_open_metadata(context.new_page(), f"{base}?window=main", saved)
            elif case == "open-recovery":
                check_open_recovery(context, base, records)
            elif case == "tab-soak":
                check_keyboard_flow(context, base, records, rounds=250)
            elif case == "keyboard-flow":
                check_keyboard_flow(context, base, records)
            elif case == "first-input":
                source = "# Launch benchmark heading\n\n" + "".join(
                    f"## Section {i}\n\n- [ ] **任务 {i}** with inline `code` and text.\n\n" for i in range(4999)
                ) + "End of launch benchmark\n\n"
                records[1]["markdown"] = source
                check_first_input(context.new_page(), f"{base}?window=main", source, saved)
            elif case == "sync":
                check_document_sync(context, base)
            elif case == "composition":
                check_composition(context, base, records, saved)
            elif case == "refocus":
                check_document_refocus(context, base)
            else:
                url = f"{base}?window={cases[case][0]}"
                if case == "caret":
                    records[1]["markdown"] = ""
                if case == "export":
                    records[1]["markdown"] = export_sample()
                    records[2]["markdown"] = ("# Unopened file\n\n" + ("A long printable paragraph. " * 40 + "\n\n") * 1000
                                              + "# End of large document\n")
                if case == "filing":
                    records[1]["markdown"] = ""
                    records[1]["location"] = {"folder": None, "path": "/notes/inbox/新便签.md"}
                if case in ("text-file", "plain-text-source"):
                    records[1].update(file="/work/notes.TXT", markdown="# title\n\n**bold** [text](./a.md)")
                    if case == "plain-text-source":
                        records[1]["markdown"] += "\n\n- item"
                if case == "links":
                    records[1]["markdown"] = (
                        "开头\n\n[帮助](https://example.test/help) [本地文档](./2.md) "
                        "[跳到第二处](#%E7%9B%AE%E6%A0%87-1)\n\n# 目标\n\n第一处目标\n\n"
                        + "中间段落\n\n" * 120 + "# 目标\n\n第二处目标\n"
                    )
                    records[1]["file"] = "/work/1.md"
                    records[2]["file"] = "/work/2.md"
                page = context.new_page()
                page.set_default_timeout(9000)
                if case == "history-compat":
                    check_missing_history(page, url)
                else:
                    page.goto(url)
                    page.wait_for_function("window.menu?.exists")
                    if case == "caret":
                        check_heading_caret(page)
                    elif case == "export":
                        check_export_and_gallery(page, base)
                    elif case in ("text-file", "plain-text-source"):
                        check_text_file(page)
                    elif case == "links":
                        check_links(page)
                    elif case == "preview":
                        check_preview_tabs(page)
                    elif case == "resume":
                        check_quick_resume(page)
                    elif case == "history":
                        check_tab_history(page)
                    elif case == "capacity":
                        check_tabs_and_edges(page)
                    elif case == "filing":
                        check_filing_triggers(page)
            context.close()


if __name__ == "__main__":
    main()
