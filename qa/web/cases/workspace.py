from playwright.sync_api import expect

from fixtures import UI_IPC


def expect_hover_appearance(row):
    expect(row).to_be_focused()
    page = row.page
    page.mouse.move(0, 0)
    assert row.evaluate("row => row.matches(':focus') && !row.matches(':hover')")
    paint = """row => {
        const s = getComputedStyle(row);
        return [s.backgroundColor, s.color, s.borderColor, s.outlineStyle, s.boxShadow];
    }"""
    focused = row.evaluate(paint)
    expect(page.locator(".jot-tooltip:popover-open")).to_have_count(0)
    row.evaluate("row => row.blur()")
    row.hover()
    assert row.evaluate("row => row.matches(':hover') && !row.matches(':focus')")
    hovered = row.evaluate(paint)
    assert focused == hovered, (focused, hovered)
    assert focused[0] != "rgba(0, 0, 0, 0)" and focused[-2:] == ["none", "none"]
    page.mouse.move(0, 0)
    row.focus()


def verify_desktop_titlebar(browser, url, platform):
    for scale in (1, 1.25, 1.5):
        page = browser.new_page(color_scheme="light", device_scale_factor=scale, viewport={"width": 980, "height": 640})
        page.add_init_script(UI_IPC + f"\nwindow.__jotPlatform = {{os:'{platform}', hostWindows:true}};\n" + """
          const previous = window.__TAURI_INTERNALS__.invoke;
          window.__TAURI_INTERNALS__.invoke = (cmd,args) => {
            if(cmd==='plugin:window|is_maximized') return Promise.resolve(false);
            if(cmd==='application_menu') {window.appMenu=true; return Promise.resolve();}
            if(cmd==='system_window_menu') {window.systemMenu=true; return Promise.resolve();}
            return previous(cmd,args);
          };
        """)
        page.goto(url)
        bar = page.locator(".workspace-titlebar")
        search = bar.locator(".workspace-search")
        logo = bar.locator(".jot-titlebar-logo")
        expect(page.locator(".document-tools [role=tab]")).to_be_visible()
        expect(logo).to_be_visible()
        for width in (980, 700, 580):
            page.set_viewport_size({"width": width, "height": 640})
            page.locator(".cm-content").focus()
            field = search.bounding_box()
            caption = bar.locator(".caption-controls").bounding_box()
            terminal = bar.locator('[aria-controls="workspace-terminal"]').bounding_box()
            assert abs(field["x"] + field["width"] / 2 - width / 2) <= 1, (width, scale, field)
            assert field["x"] + field["width"] <= terminal["x"]
            assert terminal["x"] + terminal["width"] <= caption["x"]
            assert abs(caption["x"] + caption["width"] - width) <= 1
            if width <= 680:
                assert field["width"] <= 34
                search.locator("input").click()
                expect(search.locator("input")).to_be_focused()
                expanded = search.bounding_box()
                assert expanded["width"] > field["width"] and expanded["y"] >= bar.bounding_box()["height"] - 1
                assert bar.locator(".caption-controls").bounding_box() == caption
            page.keyboard.press("Escape")
        stroke = logo.locator(".logo-mark path").first
        expect(stroke).to_have_css("stroke", "rgb(80, 88, 102)")
        page.emulate_media(color_scheme="dark")
        expect(stroke).to_have_css("stroke", "rgb(191, 198, 209)")
        page.evaluate("""async () => testEvent('desktop:appearance-changed', {
          ...await window.__TAURI_INTERNALS__.invoke('read_appearance'), themeFile: 'logo.css',
          themeCss: ':root { --jot-color-titlebar-logo-fg: #6760ad; --jot-color-titlebar-logo-bg: #ebe7f5; }'
        })""")
        expect(stroke).to_have_css("stroke", "rgb(103, 96, 173)")
        expect(logo.locator(".logo-mark path").last).to_have_css("fill", "rgb(103, 96, 173)")
        expect(logo.locator(".logo-background")).to_have_css("fill", "rgb(235, 231, 245)")
        app_menu = bar.get_by_role("button", name="应用菜单")
        menu_x = app_menu.bounding_box()["x"]
        page.evaluate("""async () => testEvent('desktop:appearance-changed', {
          ...await window.__TAURI_INTERNALS__.invoke('read_appearance'),
          stylesheet: {name: 'global.css', css: ':root { --jot-titlebar-logo-display: none; }'}
        })""")
        expect(logo).to_be_hidden()
        assert app_menu.bounding_box()["x"] < menu_x
        app_menu.click()
        page.wait_for_function("window.appMenu === true")
        page.evaluate("""async () => testEvent('desktop:appearance-changed',
          await window.__TAURI_INTERNALS__.invoke('read_appearance'))""")
        expect(logo).to_be_visible()
        logo.click(button="right")
        if platform == "windows":
            page.wait_for_function("window.systemMenu === true")
        else:
            assert not page.evaluate("window.systemMenu === true")
        page.close()


def verify_tree_focus(browser, url):
    page = browser.new_page()
    page.add_init_script(UI_IPC)
    page.goto(url)
    editor = page.locator(".cm-content")
    expect(page.locator('.workspace-footer [role="status"]')).to_have_text("已保存")
    editor.click()
    for theme in ("light", "dark"):
        page.emulate_media(color_scheme=theme)
        for key, root in [("2", '[data-directory="/work"]'), ("3", '[data-archive-folder=""]')]:
            page.keyboard.press("Alt+" + key)
            row = page.locator(root)
            expect_hover_appearance(row)
            if row.get_attribute("aria-expanded") != "true":
                row.press("ArrowRight")
            file = page.locator(".library-tree [data-file]:visible").first
            expect(file).to_be_visible()
            page.keyboard.press("ArrowDown")
            expect_hover_appearance(file)
            page.keyboard.press("Alt+1")
            expect(editor).to_be_focused()
        page.get_by_role("button", name="文档窗口操作").press("Enter")
        expect_hover_appearance(page.locator("#document-windows:popover-open button").first)
        page.keyboard.press("Escape")


def verify_workspace(browser, url):
    page = browser.new_page(viewport={"width": 1000, "height": 620})
    page.set_default_timeout(6000)
    page.add_init_script(UI_IPC + r"""
      if (label === 'quick') {
        if (new URL(location.href).searchParams.has('draft')) {
          note.markdown = ''; note.version = card.version = 0;
        } else {
          note.markdown += '\n\n会议记录'.repeat(80);
        }
      }
    """)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(url)
    tip = page.locator(".jot-tooltip:popover-open")
    page.wait_for_function('document.querySelector(".error:not([hidden])") || (document.querySelector(".cm-content") && document.querySelector(".workspace-footer [role=status]")?.textContent==="已保存")')
    expect(page.locator(".error")).to_be_hidden()

    finder = page.locator(".workspace-search")
    dropdown = finder.locator(".note-browser")
    query = finder.get_by_role("combobox")
    query.click()
    expect(query).to_be_focused()
    expect(query).to_have_attribute("aria-expanded", "true")
    expect(page.locator("dialog[open]")).to_have_count(0)
    field, results = finder.bounding_box(), dropdown.bounding_box()
    assert 0 <= results["y"] - field["y"] - field["height"] <= 12
    assert abs(results["x"] + results["width"] / 2 - field["x"] - field["width"] / 2) <= 1
    filters = finder.get_by_role("tablist", name="搜索范围")
    expect(filters.get_by_role("tab")).to_have_count(3)
    expect(filters.get_by_role("tab", name="全部")).to_have_attribute("aria-selected", "true")
    query.fill("混合")
    workspace_tab = filters.get_by_role("tab", name="工作区")
    workspace_tab.click()
    expect(workspace_tab).to_have_attribute("aria-selected", "true")
    expect(finder.get_by_role("tabpanel")).to_have_accessible_name("工作区")
    expect(finder.get_by_role("option").first).to_contain_text("混合-0.md")
    expect(finder.get_by_text("混合记录1")).to_have_count(0)
    workspace_tab.press("Home")
    expect(filters.get_by_role("tab", name="全部")).to_be_focused()
    expect(finder.get_by_text("混合记录1")).to_be_visible()
    expect(query).to_have_value("混合")
    page.keyboard.press("Escape")
    expect(dropdown).to_be_hidden()
    expect(page.locator(".cm-content")).to_be_focused()

    page.keyboard.press("Meta+k")
    expect(query).to_be_focused()
    expect(page.get_by_role("group", name="已贴靠的便签")).to_contain_text("会议窗口")
    expect(page.get_by_role("group", name="文档", exact=True)).to_contain_text("项目记录")
    query.dispatch_event("keydown", {"key": "Enter", "code": "Enter", "isComposing": True})
    assert page.evaluate("window.located === undefined")
    query.press("Enter")
    page.wait_for_function("window.located === 7")
    expect(dropdown).to_be_hidden()
    page.keyboard.press("Meta+k")
    expect(query).to_be_focused()
    notes_tab = filters.get_by_role("tab", name="便签", exact=True)
    notes_tab.click()
    expect(notes_tab).to_have_attribute("aria-selected", "true")
    unfiled = finder.get_by_role("group", name="未归档", exact=True)
    for title in ("HelloJotiva", "1MB大文本", "PGSQL"):
        expect(unfiled.get_by_role("option", name=title)).to_be_visible()
    expect(finder.get_by_role("group", name="文档", exact=True)).to_have_count(0)
    expect(finder.locator('[role="option"][data-note="1"]')).to_have_count(1)
    query.fill("脚本便签")
    expect(unfiled.get_by_role("option", name="脚本便签.md")).to_be_visible()
    query.fill("已归档文档")
    expect(finder.get_by_role("option")).to_have_count(0)
    filters.get_by_role("tab", name="全部").click()
    expect(finder.get_by_role("option", name="已归档文档")).to_be_visible()
    notes_tab.click()
    query.fill("跨屏会议")
    active_result = finder.get_by_role("option")
    expect(active_result).to_have_count(1)
    expect(active_result).to_have_attribute("data-note", "7")
    page.evaluate("window.pickStatus = '全局置顶'")
    active_result.click(button="right")
    page.wait_for_function("window.activePin?.id === 7 && activePin.pinned")
    page.evaluate("window.pickStatus = null")
    page.keyboard.press("Meta+k")
    expect(query).to_be_focused()
    expect(notes_tab).to_have_attribute("aria-selected", "true")
    filters.get_by_role("tab", name="全部").click()
    query.press("Escape")
    query.click()
    page.locator(".workspace-leading").click(position={"x": 4, "y": 4})
    expect(dropdown).to_be_hidden()

    def hover(control, text):
        page.mouse.move(0, 0)
        control.hover()
        expect(tip).to_have_text(text)

    page.locator(".cm-content").focus()
    page.keyboard.press("Alt+F6")
    expect(page.locator('[data-directory="/work"]')).to_be_focused()
    page.keyboard.press("F6")
    assert page.evaluate("Boolean(document.activeElement.closest('.source-panel'))")
    page.keyboard.press("Shift+F6")
    expect(page.locator('[data-directory="/work"]')).to_be_focused()
    side = page.get_by_role("button", name="显示或隐藏侧栏")
    terminal = page.locator('[aria-controls="workspace-terminal"]')
    hover(terminal, "终端")
    side.hover()
    expect(tip).to_have_count(0)
    expect(tip).to_have_text("侧栏")
    expect(side).to_have_attribute("aria-keyshortcuts", "Shift+Meta+L")
    expect(side).to_have_attribute("aria-description", "快捷键 ⇧⌘L")
    page.keyboard.press("Escape")
    expect(tip).to_have_count(0)
    page.locator('[data-jot-toolbar-command="format.bold"]').focus()
    page.keyboard.press("ArrowRight")
    expect(tip).to_have_text("斜体", timeout=350)
    page.keyboard.press("Escape")
    expect(tip).to_have_count(0)

    toggle = page.get_by_role("button", name="文档窗口操作")
    toggle.click()
    menu = page.locator("#document-windows:popover-open")
    first = menu.get_by_role("button", name="贴靠到应用")
    first.hover()
    page.wait_for_timeout(500)
    expect(tip).to_have_count(0)
    assert toggle.evaluate("b => getComputedStyle(b).backgroundColor === 'rgba(0, 0, 0, 0)'")
    assert not first.evaluate("row => row.matches(':focus-visible')")
    page.keyboard.press("Escape")
    toggle.focus()
    page.keyboard.press("Enter")
    expect(first).to_be_focused()
    page.keyboard.press("ArrowDown")
    expect(menu.get_by_role("button", name="以全局浮窗打开")).to_be_focused()
    page.keyboard.press("Escape")
    expect(toggle).to_be_focused()

    root = page.locator('[data-directory="/work"]')
    root.click()
    file = page.locator('[data-file="/work/会议.md"]')
    hover(file, "打开")
    expect(file).to_have_attribute("title", "")
    expect(file).to_have_attribute("aria-description", "/work/会议.md")
    file.dispatch_event("dragstart")
    expect(tip).to_have_count(0)

    def toolbar(command):
        return page.locator(f'[data-jot-toolbar-command="{command}"]')

    for command, label in [
        ("history.undo","撤销"), ("history.redo","重做"), ("toolbar.open-heading","标题"),
        ("format.bold","加粗"), ("format.italic","斜体"), ("format.code","行内代码"), ("format.link","链接"),
        ("format.bullet-list","无序列表"), ("format.ordered-list","有序列表"), ("format.quote","引用"),
        ("format.task-list","待办"), ("toolbar.open-image","图片"),
        ("toolbar.open-table","表格"), ("toolbar.open-more","更多"), ("search.open","搜索"), ("command.palette","命令"),
    ]:
        hover(toolbar(command), label)

    print("Passed workspace controls, keyboard access and the published toolbar buttons.", flush=True)
    bold = toolbar("format.bold")
    hover(bold, "加粗")
    expect(bold).to_have_attribute("title", "")
    assert "B" in bold.get_attribute("aria-description").upper()
    bold.evaluate("(b) => b.title = '加粗 · 新的快捷键'")
    expect(bold).to_have_attribute("title", "")
    expect(bold).to_have_attribute("aria-description", "加粗 · 新的快捷键")
    toolbar("toolbar.open-heading").click()
    level = page.locator('button[data-jot-heading-level="2"]')
    hover(level, "二级标题")
    assert tip.evaluate("el => !!el.parentElement.closest(':popover-open')")
    page.keyboard.press("Escape")
    expect(level).to_have_count(0)
    toolbar("toolbar.open-table").click()
    hover(page.locator('[data-rows="2"][data-columns="4"]'), "插表")
    page.keyboard.press("Escape")
    toolbar("toolbar.open-more").click()
    hover(page.locator('[data-jot-toolbar-choice="insert.code-block"]'), "代码块")
    page.keyboard.press("Escape")

    print("Passed tooltip restoration and the heading, table and extended format menus.", flush=True)
    outline = page.get_by_role("button", name="显示或隐藏右侧栏")
    outline.click()
    branch = page.locator('.jot-outline__row[aria-expanded]').first
    caret = branch.locator(".jot-outline__toggle")
    hover(branch.locator("span").last, "定位")
    hover(caret, "折叠")
    caret.click()
    expect(branch).to_have_attribute("aria-expanded","false")
    hover(caret, "展开")
    outline.click()

    bar = page.get_by_role("toolbar", name="Markdown 工具栏")
    for width, scale, split in [(810, 13, True), (580, 13, False), (580, 18, False)]:
        page.set_viewport_size({"width": width, "height": 620})
        page.evaluate("size => testScale(size)", scale)
        if (outline.get_attribute("aria-expanded") == "true") != split:
            outline.click()
        page.wait_for_function("size => parseFloat(getComputedStyle(document.documentElement).fontSize) === size", arg=scale)
        positions = bar.locator("[data-jot-toolbar-command]").evaluate_all(
            "buttons => buttons.map(button => button.getBoundingClientRect().top)")
        assert len(positions) == 16 and max(positions) - min(positions) < 1, positions
        size = bar.evaluate("t => [t.scrollWidth, t.clientWidth]")
        assert (size[0] > size[1]) == (scale == 18), (width, scale, size)
    # The component's roving focus must also expose the focused button on a narrow toolbar.
    toolbar("format.bold").focus()
    page.keyboard.press("End")
    last = toolbar("command.palette")
    expect(last).to_be_focused()
    assert bar.evaluate("t => t.scrollLeft > 0")
    def within_bar(button):
        return button.evaluate("""b => {
          const a = b.closest('[role=toolbar]').getBoundingClientRect(), r = b.getBoundingClientRect();
          return r.left >= a.left - 1 && r.right <= a.right + 1;
        }""")
    assert within_bar(last)
    page.keyboard.press("Home")
    assert within_bar(page.locator("[data-jot-toolbar-command]:focus"))
    toolbar("toolbar.open-more").click()
    choice = page.locator('[data-jot-toolbar-choice="insert.thematic-break"]')
    assert choice.evaluate("""b => {
      const r = b.getBoundingClientRect();
      return b.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
    }""")
    page.keyboard.press("Escape")
    expect(toolbar("toolbar.open-more")).to_be_focused()
    page.set_viewport_size({"width": 1000, "height": 620})
    page.evaluate("testScale(13)")
    print("Passed single-row toolbar, offscreen keyboard controls and uncropped picker with large type.", flush=True)

    fold = page.locator('.jot-heading-fold-button[aria-expanded="true"]').first
    hover(fold, "折叠")
    fold.click()
    hover(page.locator('.jot-heading-fold-button[aria-expanded="false"]').first, "展开")
    print("Passed outline navigation and document fold controls.", flush=True)
    toolbar("command.palette").click()
    for command_id, hint in (("table.next-cell", "下一格"), ("table.delete-row", "删行"),
                             ("format.heading-2", "二级标题"), ("search.replace-next", "替换当前")):
        page.get_by_role("searchbox", name="搜索编辑命令").fill(command_id)
        hover(page.locator(f'[data-jot-command="{command_id}"]'), hint)
    page.keyboard.press("Escape")
    for mode, label in [("source", "源码"), ("live-preview", "即时预览")]:
        toolbar("command.palette").click()
        page.get_by_role("searchbox", name="搜索编辑命令").fill("mode." + mode)
        command = page.locator(f'[data-jot-command="mode.{mode}"]')
        hover(command, label)
        command.click()
        expect(page.locator(".editor-root")).to_have_attribute("data-jot-editor-mode", mode)
        hover(toolbar("toolbar.open-heading"), "标题")

    print("Passed command palette and both editable modes.", flush=True)
    page.evaluate("testScale(20)")
    hover(side, "侧栏")
    assert tip.evaluate("n => parseFloat(getComputedStyle(n).fontSize)") > 16
    page.locator(".workspace").dispatch_event("scroll")
    expect(tip).to_have_count(0)
    page.get_by_role("button", name="添加要贴靠的应用").click()
    cancel = page.get_by_role("dialog").get_by_role("button", name="取消")
    hover(cancel, "取消")
    assert tip.evaluate("n => !!n.closest('dialog[open]')")
    cancel.click()
    expect(tip).to_have_count(0)

    print("Passed theme scale, scroll and modal close cleanup.", flush=True)
    page.goto(url + "?view=document-1")
    document_editor = page.locator(".cm-content")
    document_editor.focus()
    page.keyboard.press("Meta+Shift+p")
    popup = page.locator(".quick-input-popup:popover-open")
    expect(popup.get_by_role("combobox")).to_have_value(">")
    expect(page.locator("dialog[open]")).to_have_count(0)
    assert popup.bounding_box()["y"] >= page.locator(".secondary-titlebar").bounding_box()["height"]
    page.keyboard.press("Escape")
    expect(popup).to_have_count(0)
    expect(document_editor).to_be_focused()
    pin = page.get_by_role("button", name="置顶文档窗口")
    hover(pin, "置顶")
    pin.click()
    hover(pin, "取消置顶")
    box = tip.bounding_box()
    assert box["x"] >= 0 and box["x"]+box["width"] <= 1000 and box["y"]+box["height"] <= 620
    pin.evaluate("node => node.remove()")
    expect(tip).to_have_count(0)
    assert page.locator(".jot-tooltip").count()==1
    expect(page.locator(".error")).to_be_hidden()

    page.goto(url + "?view=quick")
    menu = page.get_by_role("button", name="便签操作")
    expect(menu).to_be_enabled()
    footer = page.locator(".quick-edit-pane .jot-statusbar")
    expect(footer.get_by_role("status")).to_have_text("已保存")
    expect(footer.locator(".workspace-count")).to_have_text("341 字符")
    rail = page.locator("body > .jot-direct-scrollbar:visible")
    expect(rail).to_have_count(1)
    path = footer.locator(".workspace-location")
    expect(path).to_be_hidden()
    page.evaluate("""() => {
      window.quickFilePath = '/Users/test/Documents/梧桐街/开放日/会议记录.md';
      testEvent('desktop:notes-changed', 1);
    }""")
    expect(path).to_have_text("/Users/test/Documents/梧桐街/开放日/会议记录.md")
    path.click()
    assert page.evaluate("window.focusOptions") == ["在 Finder 中显示", "复制绝对路径"]
    for width, height, size in ((384, 352, 13), (248, 145, 18)):
        page.set_viewport_size({"width": width, "height": height})
        page.evaluate("testScale", size)
        page.wait_for_function("size => parseFloat(getComputedStyle(document.documentElement).fontSize) === size", arg=size)
        title = page.locator(".quick-title").bounding_box()
        action = menu.bounding_box()
        count = footer.locator(".workspace-count").bounding_box()
        status = footer.get_by_role("status").bounding_box()
        assert abs(title["y"] + title["height"]/2 - action["y"] - action["height"]/2) < 1
        assert title["width"] >= size * 2
        assert footer.bounding_box()["y"] + footer.bounding_box()["height"] == height
        assert path.bounding_box()["x"] + path.bounding_box()["width"] <= count["x"] < status["x"]
        assert status["x"] + status["width"] <= width
    menu.focus()
    menu.press("ArrowUp")
    recall = page.get_by_role("button", name="取消贴靠并收起")
    expect(recall).to_be_focused()
    bounds = recall.bounding_box()
    assert 0 <= bounds["y"] and bounds["y"] + bounds["height"] <= 145
    recall.press("Escape")
    page.set_viewport_size({"width": 1000, "height": 620})
    page.evaluate("testScale(13)")
    hover(menu, "更多")
    assert menu.inner_text() == "" and menu.locator("svg").count() == 1
    page.evaluate("window.pickStatus = '切换应用时保持显示'")
    pin = page.locator(".quick-status-pill")
    pin.click()
    expect(pin).to_contain_text("•")
    assert page.evaluate("savedPin.id === 1 && savedPin.pinned")
    pin.click()
    expect(pin).not_to_contain_text("•")
    page.evaluate("window.pickStatus=null")
    handle = pin
    assert handle.evaluate("""node => {
      const dataTransfer = new DataTransfer();
      node.dispatchEvent(new DragEvent('dragstart', {dataTransfer, bubbles:true}));
      node.dispatchEvent(new DragEvent('dragend', {dataTransfer, bubbles:true}));
      return dataTransfer.getData('application/x-jot-note') === '1';
    }""")
    page.wait_for_function("window.attachedFromQuick?.id === 1 && attachedFromQuick.choice === 17 && window.dragTracking === false")
    menu.click()
    for name in ("新建便签", "编辑工具栏", "查找便签", "在主窗口编辑", "取消贴靠并收起"):
        page.get_by_role("button", name=name).hover()
        page.wait_for_timeout(460)
        expect(tip).to_have_count(0)
    create = page.get_by_role("button", name="新建便签")
    expect(create).to_have_attribute("aria-keyshortcuts", "Meta+N")
    page.evaluate("window.testEvent('desktop:dock-shortcut-changed','Control+Shift+D')")
    expect(page.get_by_role("button", name="靠边收起", exact=True)).to_have_attribute("aria-keyshortcuts", "Control+Shift+D")
    create.click()
    page.wait_for_function("window.createdQuick === 1")
    page.evaluate("window.testEvent('desktop:editor-action','new-quick')")
    page.wait_for_function("window.createdQuick === 2")
    page.keyboard.press("Meta+n")
    page.wait_for_function("window.createdQuick === 3")
    expect(page.locator("#quick-actions:popover-open")).to_have_count(0)
    menu.click()
    page.keyboard.press("Escape")
    expect(tip).to_have_count(0)
    expect(page.locator(".error")).to_be_hidden()

    page.evaluate("""() => {
      const invoke = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = (cmd, args) => {
        if (cmd !== 'show_find') return invoke(cmd, args);
        window.findArgs = args;
        testEvent('desktop:quick-view', {epoch:6, kind:'search', host:11});
        return Promise.resolve();
      };
    }""")
    page.keyboard.press("Meta+k")
    query = page.get_by_role("combobox", name="搜索便签和文档")
    expect(query).to_be_focused()
    assert page.evaluate("window.findArgs") == {}
    expect(page.get_by_role("group", name="当前窗口")).to_contain_text("本窗口议程")
    expect(page.get_by_role("group", name="其他应用的便签")).to_contain_text("会议窗口")
    expect(page.get_by_role("group", name="文档", exact=True)).to_contain_text("项目记录")
    query.press("PageDown")
    expect(page.get_by_role("option", name="下一页")).to_be_visible()
    query.press("PageUp")
    expect(page.get_by_role("option")).to_have_count(4)
    query.press("ArrowDown")
    query.press("Enter")
    page.wait_for_function("window.located === 7")

    query.fill("连续")
    expect(page.get_by_role("option")).to_have_count(12)
    for _ in range(12):
        query.press("ArrowDown")
    expect(query).to_have_attribute("aria-activedescendant", "jot-spotlight-option-112")
    results = page.locator("#jot-spotlight-results")
    results.evaluate("list => list.scrollTop = list.scrollHeight")
    expect(page.get_by_role("option")).to_have_count(26)
    assert page.evaluate("searchBatches") == [0, 1, 2]
    query.press("ArrowUp")
    query.press("Enter")
    page.wait_for_function("window.located === 111")
    # Type and submit within the same turn, before the normal debounce can replace the old row.
    query.evaluate("""input => {
      input.value = '待办';
      input.dispatchEvent(new Event('input', {bubbles:true}));
      input.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', code:'Enter', bubbles:true}));
    }""")
    page.wait_for_function("window.located === 8")
    page.evaluate("""async () => {
      window.activeSearchFixture = await window.__TAURI_INTERNALS__.invoke('active_notes');
      window.activeNotes = [];
    }""")
    expect(page.locator(".quick-results-titlebar").get_by_role("heading", name="查找便签和文档")).to_be_visible()
    query.fill("")
    notes_tab = page.get_by_role("tab", name="便签", exact=True)
    notes_tab.click()
    expect(notes_tab).to_have_attribute("aria-selected", "true")
    note_results = page.get_by_role("listbox", name="搜索结果")
    desktop_notes = note_results.get_by_role("group", name="桌面全局便签")
    attached_notes = note_results.get_by_role("group", name="已贴靠到应用")
    unfiled = note_results.get_by_role("group", name="未归档", exact=True)
    expect(unfiled.get_by_role("option")).to_have_count(4)
    expect(desktop_notes).to_have_count(0)
    expect(attached_notes).to_have_count(0)
    page.evaluate("window.activeNotes = window.activeSearchFixture.slice(0, 1); testEvent('desktop:notes-changed', null)")
    expect(desktop_notes.get_by_role("option")).to_have_count(1)
    expect(attached_notes).to_have_count(0)
    expect(unfiled.get_by_role("option")).to_have_count(3)
    page.evaluate("window.activeNotes = window.activeSearchFixture; testEvent('desktop:notes-changed', null)")
    expect(attached_notes.get_by_role("option")).to_have_count(1)
    expect(note_results.get_by_role("option")).to_have_count(5)
    assert query.evaluate("""el => el.dispatchEvent(new KeyboardEvent('keydown',
        {key:'ArrowRight', code:'ArrowRight', altKey:true, bubbles:true, cancelable:true}))""")
    query.press("Meta+Alt+1")
    page.wait_for_function("window.located === 1")
    page.evaluate("window.activeNotes = []; testEvent('desktop:notes-changed', null)")
    expect(desktop_notes).to_have_count(0)
    expect(attached_notes).to_have_count(0)
    expect(unfiled.get_by_role("option")).to_have_count(4)

    page.set_viewport_size({"width": 320, "height": 76})
    page.evaluate("""testEvent('desktop:quick-view', {epoch:8, kind:'summary', docked:false, rail:null,
      note:{id:1,title:'01-筹备周会.md',excerpt:'周五 17:00 前确认连廊照明和地面情况',attached:true,source:'会议'}})""")
    summary = page.locator(".quick-folded")
    title_button = summary.get_by_role("button", name="01-筹备周会.md")
    expand = summary.get_by_role("button", name="展开便签")
    expect(title_button).to_be_visible()
    expect(rail).to_have_count(0)
    title = title_button.bounding_box()
    excerpt = summary.locator(".quick-summary-excerpt").bounding_box()
    expander = expand.bounding_box()
    assert abs(title["y"] + title["height"]/2 - expander["y"] - expander["height"]/2) < 1
    assert abs(2 * excerpt["x"] + excerpt["width"] - 320) < 1 and title["y"] + title["height"] < excerpt["y"]
    assert excerpt["y"] + excerpt["height"] <= 76 and summary.bounding_box()["height"] == 76
    x, y = title["x"] + 12, title["y"] + title["height"]/2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x+20, y+2, steps=5)
    page.mouse.up()
    page.wait_for_function("window.windowDrags === 1")
    field = summary.get_by_role("textbox", name="重命名")
    expect(field).to_have_count(0)
    title_button.dblclick()
    expect(field).to_be_focused()
    assert field.evaluate("el => el.value.slice(el.selectionStart,el.selectionEnd)") == "01-筹备周会"
    field.press("Escape")
    expect(title_button).to_be_focused()
    title_button.press("F2")
    field.fill("重名.md")
    field.press("Enter")
    expect(summary.get_by_role("alert")).to_have_text("该名称已存在")
    expect(field).to_be_focused()
    field.fill("周会议程.md")
    page.evaluate("""testEvent('desktop:quick-view', {epoch:9, kind:'summary', docked:false, rail:null,
      note:{id:1,title:'01-筹备周会.md',excerpt:'另一窗口刚刚保存了正文',attached:true,source:'会议'}})""")
    expect(field).to_have_value("周会议程.md")
    expect(field).to_be_focused()
    field.press("Enter")
    expect(summary.get_by_role("button", name="周会议程.md")).to_be_visible()
    assert page.evaluate("renamedNote.id") == 1
    expand.press("Enter")
    page.wait_for_function("window.located === 1")
    page.set_viewport_size({"width": 248, "height": 145})
    page.goto(url + "?view=quick&draft")
    expect(footer.get_by_role("status")).to_have_text("新便签")
    expect(footer.locator(".workspace-count")).to_have_text("0 字符")
    expect(path).to_be_hidden()
    page.evaluate("testScale(18)")
    page.evaluate("window.failCardRead = true; testEvent('desktop:notes-changed', 1)")
    recover = footer.get_by_role("button", name="另存副本并重新加载")
    expect(recover).to_be_visible()
    expect(footer.get_by_role("button", name="AI 智能归档", include_hidden=True)).to_be_hidden()
    box = recover.bounding_box()
    assert box["x"] >= 0 and box["x"] + box["width"] <= 248
    expect(footer.locator(".workspace-count")).to_be_hidden()
    page.set_viewport_size({"width": 1000, "height": 620})
    page.goto(url + "?view=settings")
    hover(page.get_by_role("button", name="恢复系统默认"), "恢复系统默认")
    page.evaluate("window.permissionMissing=true")
    page.get_by_role("button", name="便签窗口", exact=True).click()
    expect(page.get_by_text("当前运行的 Jotiva 尚未获得授权")).to_be_visible()
    page.evaluate("window.permissionMissing=false")
    expect(page.get_by_text("✓ 已开启辅助功能权限（支持将便签贴靠到其他软件）", exact=True)).to_be_visible()
    expect(page.get_by_role("button", name="授权辅助功能…")).to_be_hidden()
    page.get_by_role("button", name="快捷键", exact=True).click()
    record = page.locator("#key-quick")
    hover(record, "录入")
    record.click()
    hover(record, "取消")
    record.click()
    expect(page.get_by_role("button", name="保存快捷键")).to_have_count(0)
    expect(page.locator(".error")).to_be_hidden()
    assert not errors, errors


def verify_terminal_layout(browser, url):
    page = browser.new_page(viewport={"width": 680, "height": 640})
    page.add_init_script(UI_IPC + """
      const nextInvoke = window.__TAURI_INTERNALS__.invoke;
      let session = 0;
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'open_terminal') return {id:++session,shell:'sh',directory:'/tmp',fileName:null};
        if (cmd === 'read_terminal') return new Promise(() => {});
        if (cmd === 'resize_terminal') return;
        return nextInvoke(cmd, args);
      };
    """)
    page.goto(url)
    page.locator('[aria-controls="workspace-terminal"]').click()
    panel = page.locator("#workspace-terminal")
    panel.locator(".terminal-actions button").first.click()
    tabs = panel.get_by_role("tab")
    expect(tabs).to_have_count(2)
    expect(panel.get_by_role("tablist")).to_have_attribute("aria-orientation", "horizontal")
    assert panel.locator(".terminal-body").bounding_box()["width"] >= panel.bounding_box()["width"] - 2
    tabs.last.focus()
    page.keyboard.press("ArrowLeft")
    expect(tabs.first).to_have_attribute("aria-selected", "true")
    page.set_viewport_size({"width": 1200, "height": 680})
    expect(panel.get_by_role("tablist")).to_have_attribute("aria-orientation", "vertical")
    assert panel.get_by_role("tablist").bounding_box()["x"] > panel.locator(".terminal-body").bounding_box()["x"]
    page.keyboard.press("ArrowDown")
    expect(tabs.last).to_have_attribute("aria-selected", "true")
    panel.locator(".terminal-actions button").last.click()
    expect(panel).to_be_hidden()
    page.close()


def verify_reference_panel(browser, url):
    page = browser.new_page(viewport={"width": 1100, "height": 680})
    page.add_init_script(UI_IPC + """
      const originalInvoke = window.__TAURI_INTERNALS__.invoke;
      window.activeNotes = [
        {note:{...card,id:2,title:'全局材料',excerpt:'预览'},current:false,pinned:false},
        {note:{...card,id:3,title:'会议材料',excerpt:'摘要',attached:true,source:'Safari · Session'},current:true,pinned:false}
      ];
      window.__TAURI_INTERNALS__.invoke = async (cmd,args) => {
        if (cmd === 'read_note' && args.id === 3) return {...note,id:3,markdown:'引用材料完整正文'};
        if (cmd === 'save_note') { Object.assign(note,{markdown:args.markdown,version:note.version+1}); return note.version; }
        if (cmd === 'float_note') { window.floated = args; return; }
        if (cmd === 'remove_reference') { window.activeNotes = window.activeNotes.filter(item => item.note.id !== args.id); return; }
        if (cmd === 'save_workspace') { window.savedWorkspace = args.layout; return; }
        if (cmd === 'new_global_note') { window.newGlobal = true; return; }
        return originalInvoke(cmd,args);
      };
    """)
    page.goto(url)
    editor = page.locator(".cm-content")
    editor.focus()
    page.keyboard.press("Meta+a")
    page.keyboard.press("Meta+Shift+y")
    pane = page.locator(".reference-panel")
    expect(pane).to_be_visible()
    search = pane.get_by_role("searchbox")
    expect(search).to_be_focused()
    inspector = page.locator(".workspace-inspector")
    assert round(inspector.bounding_box()["width"]) == 320
    inspector.get_by_role("separator").press("ArrowLeft")
    page.wait_for_function("window.savedWorkspace?.inspector === 336")
    cards = pane.locator(".reference-card")
    expect(cards).to_have_count(2)
    select = pane.get_by_role("combobox")
    select.select_option("global")
    expect(cards).to_have_count(1)
    expect(cards).to_contain_text("全局材料")
    # A single result keeps its actions next to it, even at the narrow pane width.
    for width in (810, 1100):
        page.set_viewport_size({"width": width, "height": 680})
        field, source = search.bounding_box(), select.bounding_box()
        assert (field["y"], field["height"]) == (source["y"], source["height"])
        card, actions = cards.first.bounding_box(), pane.locator(".reference-actions").bounding_box()
        assert 0 <= actions["y"] - card["y"] - card["height"] <= 10
        tops = pane.locator(".reference-actions button").evaluate_all("buttons => buttons.map(b => b.offsetTop)")
        assert len(set(tops)) == 1
    search.fill("没有结果的标题")
    expect(pane.locator(".reference-actions")).to_be_hidden()
    search.fill("")
    select.select_option("app:Safari")
    expect(cards).to_have_count(1)
    search.fill("Safari")
    search.press("ArrowDown")
    expect(pane.get_by_role("listbox")).to_be_focused()
    page.keyboard.press("Meta+Enter")
    expect(search).to_be_focused()
    search.press("Escape")
    expect(search).to_have_value("")
    search.press("Enter")
    expect(editor).to_be_focused()
    expect(editor).to_have_text("引用材料完整正文引用材料完整正文")
    pane.get_by_role("button", name="浮窗打开").click()
    page.wait_for_function("window.floated?.id === 3")
    pane.get_by_role("button", name="解除贴靠并收起").click()
    expect(pane.get_by_text("会议材料")).to_have_count(0)
    expect(editor).to_contain_text("引用材料完整正文")
    page.keyboard.press("Meta+Shift+y")
    expect(pane).to_be_hidden()

    editor.focus()
    center = page.locator(".workspace-search")
    query = center.get_by_role("combobox")
    page.keyboard.press("Meta+k")
    results = center.get_by_role("listbox", name="搜索结果")
    expect(results.get_by_role("option").first).to_be_visible()
    list_id = query.get_attribute("aria-controls")
    page.keyboard.press("Meta+Shift+p")
    expect(query).to_be_focused()
    expect(query).to_have_value(">")
    expect(query).to_have_attribute("aria-controls", list_id)
    commands = center.get_by_role("listbox", name="命令面板")
    expect(commands.get_by_role("option").first).to_have_attribute("aria-selected", "true")
    query.press("ArrowDown")
    expect(commands.get_by_role("option").nth(1)).to_have_attribute("aria-selected", "true")
    expect(center.get_by_role("tablist")).to_have_count(0)
    expect(page.locator("dialog[open]")).to_have_count(0)
    query.fill(">新建全局便签")
    expect(center.get_by_role("option")).to_have_count(1)
    query.press("Enter")
    page.wait_for_function("window.newGlobal")
    expect(center.locator(".note-browser")).to_be_hidden()
    page.close()


def verify_recovery_notes(browser, url):
    page = browser.new_page()
    page.add_init_script(UI_IPC + """
      const native = window.__TAURI_INTERNALS__.invoke;
      window.recoveryFixture = [
        {id:12,title:'原便签.md',path:'/notes/其他/原便签.md',hasSnapshot:true,matchingInboxId:1},
        {id:13,title:'离线.md',path:'/offline/离线.md',hasSnapshot:false},
      ];
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'list_recovery_notes') return window.recoveryFixture;
        if (cmd === 'forget_recovery_note') {
          window.recoveryFixture = window.recoveryFixture.filter(note => note.id !== args.id);
          return;
        }
        if (cmd === 'locate_recovery_note') { window.locatedRecovery = args.id; return false; }
        if (cmd === 'restore_recovery_note') { window.restoredRecovery = args.id; return 1; }
        return native(cmd, args);
      };
    """)
    page.goto(url)
    page.get_by_role("button", name="归档", exact=True).click()
    trigger = page.get_by_role("button", name="待恢复", exact=True)
    expect(trigger).to_have_attribute("aria-expanded", "false")
    trigger.click()
    expect(trigger).to_have_attribute("aria-expanded", "true")
    expect(page.get_by_role("dialog", name="待恢复")).to_have_count(0)
    records = page.locator("#archive-recovery-items")
    old = records.locator(".archive-recovery-item").filter(has_text="原便签.md")
    offline = records.locator(".archive-recovery-item").filter(has_text="离线.md")
    expect(old.get_by_role("button", name="原便签.md")).to_be_visible()
    expect(old.locator(".icon-button")).to_have_count(2)
    expect(offline.locator(".icon-button")).to_have_count(2)
    expect(offline.get_by_role("button", name="恢复选项")).to_have_count(0)
    offline.get_by_role("button", name="重新定位…").click()
    page.wait_for_function("window.locatedRecovery === 13")
    old.get_by_role("button", name="忘记记录…").click()
    confirmation = page.get_by_role("dialog", name="忘记「原便签.md」的记录？")
    expect(confirmation.get_by_text("此操作会移除保存的正文副本。")).to_be_visible()
    confirmation.get_by_role("button", name="取消").click()
    expect(old).to_be_visible()
    offline.get_by_role("button", name="忘记记录…").click()
    page.get_by_role("dialog", name="忘记「离线.md」的记录？").get_by_role("button", name="忘记记录", exact=True).click()
    expect(offline).to_have_count(0)
    page.evaluate("window.pickStatus = '恢复副本'")
    old.get_by_role("button", name="恢复选项").click()
    page.wait_for_function("window.restoredRecovery === 12")
    expect(old).to_be_visible()
    page.close()


def verify_archive_move(browser, url):
    page = browser.new_page()
    page.add_init_script(UI_IPC + """
      const native = window.__TAURI_INTERNALS__.invoke;
      const timeout = window.setTimeout.bind(window);
      window.setTimeout = (action, delay, ...args) => timeout(action, delay === 650 ? 60000 : delay, ...args);
      const entries = [
        {path:'/tmp/Jotiva/inbox/当前.md',id:1,managed:true},
        {path:'/tmp/Jotiva/inbox/另一篇.md',id:2,managed:true},
      ];
      const folders = [{id:1,name:'已有目录',path:'/archive',description:'',classify:false}];
      window.moveCalls = [];
      window.pickStatus = '移到归档目录';
      window.__TAURI_INTERNALS__.invoke = async (command, args) => {
        if (command === 'archive_entries') return args.folder === null ? entries : [];
        if (command === 'list_folders') return folders;
        if (command === 'choose_folder') return '/new-archive';
        if (command === 'save_folder') {
          const folder = {...args.input,id:2}; folders.push(folder); return folder;
        }
        if (command === 'save_note') {
          window.moveCalls.push({save:args.id});
          return ++note.version;
        }
        if (command === 'move_note') {
          window.moveCalls.push({move:args.id,folder:args.folder});
          return {path:null,warning:null};
        }
        return native(command, args);
      };
    """)
    page.goto(url)
    page.get_by_role("button", name="归档", exact=True).click()
    editor = page.locator(".cm-content")
    editor.press("End")
    editor.press("x")
    assert page.evaluate("window.moveCalls") == []
    page.get_by_role("button", name="当前.md", exact=True).click(button="right")
    move = page.locator("dialog[open]").filter(has_text="移动便签")
    move.get_by_label("目标文件夹").select_option("1")
    move.get_by_role("button", name="移动", exact=True).click()
    expect(move).to_have_count(0)
    assert page.evaluate("window.moveCalls") == [{"save": 1}, {"move": 1, "folder": 1}]

    page.get_by_role("button", name="另一篇.md", exact=True).click(button="right")
    move.get_by_role("button", name="添加文件夹…").click()
    folder = page.locator("dialog[open]").filter(has_text="导入归档目录")
    folder.get_by_role("button", name="保存文件夹").click()
    expect(move.get_by_label("目标文件夹")).to_have_value("2")
    move.get_by_role("button", name="移动", exact=True).click()
    expect(move).to_have_count(0)
    assert page.evaluate("window.moveCalls.at(-1)") == {"move": 2, "folder": 2}
    page.close()
