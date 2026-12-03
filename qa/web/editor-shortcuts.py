"""Use the bundled editor and Worker to verify custom shortcuts in WebKit."""
import json

from playwright.sync_api import expect

from cases.images import check_image_settings_and_picker
from fixtures import UI_IPC
from harness import PROJECT, webkit_session

TEST_IPC = """
const original = window.__TAURI_INTERNALS__.invoke;
const stored = () => JSON.parse(localStorage.getItem('shortcutOverrides') || '{}');
window.changeKeys = changes => {
  localStorage.setItem('shortcutOverrides', JSON.stringify(changes));
  window.testEvent('desktop:shortcuts-changed', changes);
};
note.markdown = 'hello';
window.savedNote = note;
window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
  if (cmd === 'save_note') { note.markdown = args.markdown; return ++note.version; }
  if (cmd === 'document_menu') { window.menu = args; return; }
  const result = await original(cmd, args);
  if (cmd === 'read_settings') return {...result, preferences: {...result.preferences, local: stored()}};
  return result;
};
"""


def verify(page, url):
    page.add_init_script(UI_IPC + TEST_IPC)
    page.goto(url)
    content = page.locator(".cm-content")
    expect(content).to_be_visible()
    page.wait_for_function("window.menu?.editable")
    content.focus()
    page.keyboard.press("Meta+Shift+P")
    palette = page.get_by_role("listbox", name="命令面板")
    expect(palette).to_be_visible()
    catalog = json.loads((PROJECT / "src/desktop/shortcut-editor.json").read_text())
    registered = set(palette.get_by_role("option").all_text_contents())
    assert {row["label"] for row in catalog if row["id"] != "command.palette"} <= registered
    assert {"新建全局便签", "靠边收起", "AI 智能归档"} <= registered
    assert "查找活跃便签" not in registered
    page.keyboard.press("Escape")
    content.focus()
    quick_open = page.locator(".workspace-search").get_by_role("combobox")
    quick_open.focus()
    page.evaluate("testEvent('desktop:editor-action','format.heading-2')")
    quick_open.press("Escape")
    expect(content).to_have_text("hello")
    page.keyboard.press("Meta+/")
    page.wait_for_function("menu.mode === 'source'")
    page.evaluate("changeKeys({'mode.cycle':'Control+F8','format.bold':'Control+F9','search.open':'Control+F10'})")
    page.keyboard.press("Meta+/")
    assert page.evaluate("menu.mode") == "source"
    page.keyboard.press("Control+F8")
    page.wait_for_function("menu.mode === 'live-preview'")
    page.keyboard.press("Control+F8")
    page.wait_for_function("menu.mode === 'source'")

    content.focus()
    page.keyboard.press("Meta+a")
    page.keyboard.press("Meta+b")
    assert "**" not in content.inner_text()
    page.keyboard.press("Control+F9")
    expect(content).to_have_text("**hello**")
    page.keyboard.press("Meta+f")
    expect(page.locator(".cm-search")).to_have_count(0)
    page.keyboard.press("Control+F10")
    expect(page.locator(".cm-search")).to_be_visible()
    page.locator(".cm-search input[name=search]").press("Escape")

    page.reload()
    expect(content).to_be_visible()
    page.wait_for_function("window.menu?.editable")
    content.focus()
    page.keyboard.press("Control+F10")
    expect(page.locator(".cm-search")).to_be_visible()
    page.locator(".cm-search input[name=search]").press("Escape")
    expect(page.locator(".cm-search")).to_have_count(0)
    page.evaluate("changeKeys({'search.open':null})")
    content.focus()
    page.keyboard.press("Control+F10")
    page.keyboard.press("Meta+f")
    expect(page.locator(".cm-search")).to_have_count(0)
    page.evaluate("changeKeys({})")
    page.keyboard.press("Meta+f")
    expect(page.locator(".cm-search")).to_be_visible()
    page.locator(".cm-search input[name=search]").press("Escape")
    print("Editor format, document search and display-mode bindings changed, cleared, reloaded and restored.")


def verify_markdown(page, url, windows=False):
    platform = """
    window.__jotPlatform.os = 'windows';
    Object.defineProperty(navigator,'platform',{configurable:true,value:'Win32'});
    """ if windows else ""
    page.add_init_script(UI_IPC + TEST_IPC + platform)
    page.goto(url)
    content = page.locator(".cm-content")
    expect(content).to_be_visible()
    page.wait_for_function("window.menu?.editable")
    primary = "Control" if windows else "Meta"
    content.focus()

    def saved(markdown):
        page.wait_for_function("text => window.savedNote.markdown === text", arg=markdown, timeout=6000)

    for level in range(1, 7):
        page.keyboard.press(f"{primary}+Digit{level}")
        saved("#" * level + " hello")
    page.keyboard.press(primary + "+a")
    page.keyboard.insert_text("hello")
    saved("hello")
    page.keyboard.press("Control+Shift+Digit9")
    saved("- [ ] hello")
    page.keyboard.press(primary + "+Alt+Enter")
    saved("- [x] hello")
    page.locator(".jot-live-preview-task-checkbox").click()
    saved("- [ ] hello")
    page.keyboard.press(primary + "+z")
    saved("- [x] hello")
    if windows:
        page.evaluate("""async () => {
          const card = await window.__TAURI_INTERNALS__.invoke('read_card', {id: 1});
          window.activeNotes = Array.from({length: 9}, (_, index) => ({
            note: {...card, id: 11 + index, title: '测试便签 ' + (index + 1)}, pinned: false,
          }));
        }""")
        finder = page.locator(".workspace-search")
        query = finder.get_by_role("combobox")
        active = finder.get_by_role("group", name="桌面全局便签")
        page.keyboard.press("Control+k")
        finder.get_by_role("tab", name="便签", exact=True).click()
        expect(active.get_by_role("option")).to_have_count(9)
        query.press("Control+1")
        expect(active).to_be_visible()
        assert page.evaluate("window.located === undefined")
        query.press("Control+Alt+1")
        page.wait_for_function("window.located === 11")
        content.focus()
        page.keyboard.press("Control+k")
        expect(active.get_by_role("option")).to_have_count(9)
        query.press("Control+Alt+9")
        page.wait_for_function("window.located === 19")
        print("Windows keyboard profile: Ctrl+1–6 sets headings and Ctrl+Alt+1–9 opens active notes.")
        return

    def replace(value):
        content.focus()
        page.keyboard.press("Meta+a")
        page.keyboard.insert_text(value)
        saved(value)

    rows = "9) A\n2) B\n  5. child\n2) C"
    replace(rows)
    page.locator('[data-jot-toolbar-command="toolbar.open-more"]').click()
    page.locator('[data-jot-toolbar-choice="list.renumber"]').click()
    saved("9) A\n10) B\n  5. child\n11) C")
    page.keyboard.press("Meta+z")
    saved(rows)
    for fence in ["~~~", chr(96)*3]:
        replace(fence)
        page.keyboard.press("Enter")
        page.keyboard.insert_text("x")
        saved(fence+"\nx\n"+fence)
    replace(r"Inline \(x+1\)" + "\n\n" + r"\[" + "\ny+2\n" + r"\]" + "\n\nend")
    expect(page.locator(".katex")).to_have_count(2)
    print("Passed task shortcuts, checkbox, undo, list renumbering, code fences and inline/display math.")


if __name__ == "__main__":
    with webkit_session() as (browser, url):
        verify(browser.new_page(), url)
        for windows in (False, True):
            test_page = browser.new_page()
            verify_markdown(test_page, url, windows)
            test_page.close()
        check_image_settings_and_picker(browser, url, UI_IPC)
