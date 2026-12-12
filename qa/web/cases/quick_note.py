from playwright.sync_api import expect

from fixtures import UI_IPC


def verify_quick_search_chrome(browser, url):
    for os, width, size in (("macos", 472, 13), ("windows", 320, 18), ("linux", 280, 18)):
        page = browser.new_page(color_scheme="dark", viewport={"width": width, "height": 416})
        page.add_init_script(UI_IPC + f"\nwindow.__jotPlatform = {{os:'{os}', hostWindows:true}};\n" + """
          const invoke = __TAURI_INTERNALS__.invoke;
          __TAURI_INTERNALS__.invoke = async (cmd, args) => {
            if (cmd === 'quick_view') return {epoch:1, kind:'search', host:11};
            if (cmd === 'plugin:window|close') return testEvent('tauri://close-requested');
            if (cmd === 'close_quick') {
              window.closedSearchEpoch = args.epoch;
              return testEvent('desktop:quick-view', {epoch:2, kind:'edit',id:1,pinned:false,source:'会议'});
            }
            return invoke(cmd, args);
          };
        """)
        page.goto(url + "?view=quick")
        query = page.locator(".spotlight input")
        expect(query).to_be_focused()
        page.evaluate("testScale", size)
        page.wait_for_function("size => parseFloat(getComputedStyle(document.documentElement).fontSize) === size", arg=size)
        assert query.bounding_box()["y"] >= 42, f"{os}: search overlaps the titlebar at {query.bounding_box()}"
        header = page.locator("header.jot-titlebar")
        expect(header.get_by_role("heading", name="查找便签和文档")).to_be_visible()
        bar = header.bounding_box()
        assert query.bounding_box()["y"] >= bar["y"] + bar["height"]
        expect(page.get_by_role("tablist", name="搜索范围")).to_be_visible()
        expect(page.get_by_role("group", name="当前窗口")).to_contain_text("本窗口议程")
        expect(page.get_by_role("group", name="其他应用的便签")).to_contain_text("会议窗口")
        query.fill(">")
        expect(page.get_by_role("listbox", name="搜索结果")).to_be_visible()
        expect(page.get_by_text("> 命令模式", exact=True)).to_have_count(0)
        if os == "macos":
            page.evaluate("testEvent('tauri://close-requested')")
        else:
            close = header.get_by_role("button", name="关闭窗口")
            expect(close).to_be_visible()
            box = close.bounding_box()
            assert box["y"] >= bar["y"] and box["y"] + box["height"] <= bar["y"] + bar["height"]
            close.click()
        page.wait_for_function("window.closedSearchEpoch === 1")
        expect(page.locator(".cm-content")).to_be_focused()
        page.close()


def verify_quick_appearance(browser, url):
    context = browser.new_context()
    context.add_init_script(UI_IPC + """
      appearance.themePreset = 'ink';
      appearance.mode = 'dark';
      const invoke = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'source_choices') return Array.from({length:20}, (_, i) =>
          ({app:'测试应用',title:'窗口 ' + i,choice:i}));
        if (cmd === 'note_action' && args.action.kind === 'rename') {
          window.quickFilePath = '/tmp/' + args.action.name;
          testEvent('desktop:notes-changed', args.id);
          return args.id;
        }
        return invoke(cmd, args);
      };
    """)
    main, quick = context.new_page(), context.new_page()
    quick.set_viewport_size({"width":384, "height":352})
    main.goto(url)
    quick.goto(url + "?view=quick")
    problems = []
    def compare(label, actual, expected):
        if actual != expected:
            problems.append(f"{label}: {actual!r} != {expected!r}")

    def css(locator, prop):
        return locator.evaluate("(node, prop) => getComputedStyle(node).getPropertyValue(prop)", prop)

    title = quick.locator(".quick-note .quick-title")
    attach = quick.locator(".quick-status-pill")
    for size in (13, 18):
        for page in (main, quick):
            page.evaluate("testScale", size)
        for page in (main, quick):
            expect(page.locator(".cm-content")).to_be_visible()
        for prop in ("font-size", "font-family"):
            compare("正文 " + prop, css(quick.locator(".cm-content"), prop), css(main.locator(".cm-content"), prop))
        for prop in ("font-size", "font-weight"):
            compare("文件名 " + prop, css(title, prop), css(main.locator(".document-tab-name"), prop))
    attach.hover()
    tip = quick.get_by_role("tooltip")
    expect(tip).to_be_visible()
    compare("贴靠提示", tip.inner_text(), "已贴靠到「会议」（点击切换或取消贴靠）")
    tip_surface = css(tip, "background-color")
    quick.evaluate("window.pickStatus='选择其他软件窗口…'")
    attach.click()
    quick.wait_for_function("window.pickerNote === 1")
    expect(quick.get_by_role("dialog")).to_have_count(0)
    picker = context.new_page()
    picker.set_viewport_size({"width":460, "height":380})
    picker.goto(url + "?view=attach-1-quick")
    dialog = picker.get_by_role("dialog")
    expect(dialog.get_by_role("option")).to_have_count(20)
    picker.evaluate("testScale", 18)
    compare("提示使用弹层底色", tip_surface, css(dialog, "background-color"))
    compare("选择器避开标题栏", dialog.bounding_box()["y"] >= picker.locator(".secondary-titlebar").bounding_box()["height"], True)
    compare("列表字号", css(dialog.get_by_role("option").first, "font-size"), css(main.locator(".document-tab-name"), "font-size"))
    dialog.get_by_role("combobox").press("ArrowDown")
    dialog.get_by_role("combobox").press("Enter")
    picker.wait_for_function("window.pickerClosed && attachedFromQuick.id === 1 && attachedFromQuick.choice === 1")
    expect(quick.locator(".cm-content")).to_be_visible()
    for mode in ("edit", "summary"):
        if mode == "summary":
            quick.evaluate("""testEvent('desktop:quick-view', {epoch:8, kind:'summary', docked:false,
              pinned:true, rail:null, note:{id:1,title:'会议.md',excerpt:'',attached:true}})""")
            expect(quick.locator(".quick-folded")).to_be_visible()
        title.dblclick()
        field = quick.get_by_role("textbox", name="重命名")
        compare(mode + " 双击改名", field.is_visible(), True)
        if field.is_visible():
            field.fill("工作记录.md")
            field.press("Enter")
            if mode == "edit":
                expect(title).to_have_text("工作记录.md")
        title.focus()
        title.press("F2")
        compare(mode + " F2 改名", field.is_visible(), True)
        if field.is_visible():
            field.press("Escape")
            expect(field).to_have_count(0)
    context.close()
    assert not problems, "\n".join(problems)


def verify_folded_actions(browser, url):
    context = browser.new_context(viewport={"width":384, "height":352})
    page = context.new_page()
    page.add_init_script(UI_IPC + """
      const originalInvoke = __TAURI_INTERNALS__.invoke;
      let view = {epoch:1, kind:'edit', id:1, pinned:true, source:'会议'};
      window.dockCards = [
        {note:{...card,id:7,attached:true,archivePath:'/tmp/会议.md',excerpt:''}, current:true},
        {note:{...card,id:1}, current:false},
        {note:{...card,id:8,attached:true}, current:false},
      ];
      window.showTestDock = () => {
        view = {epoch:view.epoch+1, kind:'dock'};
        testEvent('desktop:quick-view', view);
      };
      __TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'context_menu') { window.focusOptions=args.labels; return window.pickStatus ? args.labels.findIndex(v=>v?.includes(window.pickStatus)) : null; }
        if (cmd === 'quick_view') return view;
        if (cmd === 'locate' && view.kind === 'dock') return originalInvoke(cmd, args);
        if (cmd === 'dismiss_quick' || cmd === 'locate') {
          view = cmd === 'dismiss_quick'
            ? {epoch:view.epoch+1, kind:'summary', pinned:true, docked:false, rail:null,
               note:{...card, title:'会议.md', attached:true,source:'会议'}}
            : {epoch:view.epoch+1, kind:'edit', id:args.id, pinned:true, source:'会议'};
          if (cmd === 'locate') window.located = args.id;
          testEvent('desktop:quick-view', view);
          return;
        }
        return originalInvoke(cmd, args);
      };
    """)
    page.goto(url + "?view=quick")
    expect(page.locator(".cm-content")).to_be_visible()
    controls = page.locator(".quick-note .quick-titlebar > button:not(.quick-title):visible")
    assert controls.evaluate_all("nodes => nodes.map(node => node.getAttribute('aria-label'))") == [
        "已贴靠到「会议」（点击切换或取消贴靠）", "折叠便签", "便签操作",
    ]
    page.evaluate("""() => {
      window.metricProbes = 0;
      const original = Element.prototype.append;
      Element.prototype.append = function(...nodes) {
        if (nodes.some(n => n?.classList?.contains('jot-editor-metrics'))) ++window.metricProbes;
        return original.apply(this, nodes);
      };
      window.testPreviewTabs();
    }""")
    assert page.evaluate("window.metricProbes") == 0, "tab preference remeasured editor typography"
    before = controls.evaluate_all("buttons => { window.titleButtons = buttons; return buttons.map(b => b.getBoundingClientRect().toJSON()) }")
    controls.nth(1).click()
    folded = page.locator(".quick-folded")
    expect(folded).to_be_visible()
    page.set_viewport_size({"width":384, "height":76})
    labels = controls.evaluate_all("buttons => buttons.map(b => b.getAttribute('aria-label'))")
    assert labels == ["已贴靠到「会议」（点击切换或取消贴靠）", "展开便签", "便签操作"], labels
    assert controls.evaluate_all("buttons => buttons.every((b, i) => b === titleButtons[i])")
    assert controls.evaluate_all("buttons => buttons.map(b => b.getBoundingClientRect().toJSON())") == before
    title = folded.locator(".quick-summary-title")
    expect(title).to_be_focused()
    expect(folded.get_by_role("textbox")).to_have_count(0)
    pin = folded.locator(".quick-status-pill")
    expect(pin).to_contain_text("•")
    page.evaluate("window.pickStatus='切换应用时保持显示'")
    page.keyboard.press("Meta+Shift+a")
    expect(pin).not_to_contain_text("•")
    assert page.evaluate("window.savedPin") == {"id": 1, "pinned": False}
    page.get_by_role("button", name="便签操作").click()
    assert page.evaluate("window.focusOptions?.some(label => label?.startsWith('在主窗口编辑'))"), "folded More did not open a native menu"
    page.evaluate("window.pickStatus='选择其他软件窗口…'")
    pin.click()
    page.wait_for_function("window.pickerNote === 1")
    expect(folded).to_be_visible()
    expect(page.locator(".cm-content")).to_be_hidden()
    assert page.evaluate("window.located === undefined")
    title.focus()
    title.press("Enter")
    expect(page.locator(".cm-content")).to_be_visible()
    assert controls.evaluate_all("buttons => buttons.every((b, i) => b === titleButtons[i])")
    page.set_viewport_size({"width": 240, "height": 240})
    page.evaluate("window.showTestDock()")
    drawer = page.locator(".dock-drawer")
    expect(drawer).to_be_visible()
    expect(page.locator(".dock-handle")).to_have_count(0)
    header = drawer.locator(".quick-titlebar.dock-header")
    expect(header.get_by_text("便签抽屉")).to_be_visible()
    search = drawer.get_by_role("searchbox", name="搜索便签…")
    expect(search).to_be_focused()
    assert header.evaluate("(el) => getComputedStyle(el).paddingLeft") == "38px"
    box = search.bounding_box()
    assert box["y"] >= header.bounding_box()["height"] and box["height"] == 28, box
    for name in ("新建全局便签", "展开全部便签"):
        box = header.get_by_role("button", name=name).bounding_box()
        assert box["width"] == box["height"] == 24 and box["x"] + box["width"] <= 240, (name, box)
    header.get_by_role("button", name="新建全局便签").click()
    assert page.evaluate("window.createdGlobal") == 1
    page.mouse.move(0, 239)
    expect(drawer.get_by_role("heading", name="当前应用的便签")).to_be_visible()
    expect(drawer.get_by_role("heading", name="全局便签")).to_be_visible()
    rows = drawer.get_by_role("listbox").get_by_role("option")
    expect(rows).to_have_count(2)
    selected = drawer.locator(".note-rail-row.is-selected")
    expect(selected).to_have_attribute("data-note", "7")
    search.press("ArrowUp")
    expect(selected).to_have_attribute("data-note", "1")
    search.press("ArrowDown")
    expect(selected).to_have_attribute("data-note", "7")
    assert search.evaluate("""el => el.dispatchEvent(new KeyboardEvent('keydown',
        {key:'ArrowDown', code:'ArrowDown', altKey:true, bubbles:true, cancelable:true}))""")
    expect(selected).to_have_attribute("data-note", "7")
    expect(selected).to_have_attribute("aria-selected", "true")
    search.fill("不存在")
    expect(rows).to_have_count(0)
    expect(drawer.get_by_role("status")).to_have_text("没有匹配的便签")
    page.evaluate("window.lastShortcut = null")
    search.press("Escape")
    expect(search).to_have_value("")
    expect(selected).to_have_attribute("data-note", "7")
    assert page.evaluate("window.lastShortcut") is None
    search.press("Escape")
    assert page.evaluate("window.lastShortcut") == "dock"
    page.evaluate("""window.activeNotes = []; testEvent('desktop:notes-changed', null)""")
    expect(drawer.get_by_role("status")).to_have_text("暂无正在使用的便签")
    page.evaluate("""window.activeNotes = window.dockCards; testEvent('desktop:notes-changed', null)""")
    expect(rows).to_have_count(2)
    expect(selected.locator(".dock-row-excerpt")).to_have_text("暂无正文")
    search.fill("会议.md")
    expect(rows).to_have_count(1)
    expect(selected.locator(".dock-row-title")).to_have_text("会议.md")
    page.evaluate("window.lastShortcut = null")
    header.get_by_role("button", name="展开全部便签").click()
    assert page.evaluate("window.lastShortcut") == "dock"
    search.press("Enter")
    assert page.evaluate("window.located") == 7
    expect(drawer).to_be_visible()
    for platform in ("macos", "windows", "linux"):
        sample = context.new_page()
        sample.add_init_script(UI_IPC + f"\nwindow.__jotPlatform.os = '{platform}';")
        for base in (13, 18):
            sample.set_viewport_size({"width":320, "height":352})
            sample.goto(url + "?view=quick")
            expect(sample.locator(".cm-content")).to_be_visible()
            sample.evaluate("testScale", base)
            sample.wait_for_function("size => parseFloat(getComputedStyle(document.documentElement).fontSize) === size", arg=base)
            paragraph = sample.locator(".cm-content .cm-line").filter(has_text="正文").first
            expect(paragraph).to_be_visible()
            editor_edges = paragraph.evaluate("""line => {
              const range = document.createRange();
              range.selectNodeContents(line);
              const css = getComputedStyle(line);
              return [range.getBoundingClientRect().left,
                line.closest(".cm-content").getBoundingClientRect().right - line.getBoundingClientRect().right + parseFloat(css.paddingRight)];
            }""")
            sample.evaluate("""testEvent('desktop:quick-view',{epoch:11,kind:'summary',docked:false,rail:null,
              note:{id:1,title:'会议.md',attached:true,excerpt:'长段正文'.repeat(80)}})""")
            for height in (76, 96, 140):
                sample.set_viewport_size({"width":320, "height":height})
                preview = sample.locator(".quick-summary-preview")
                expect(preview).to_be_visible()
                measurement = preview.evaluate("""node => {
                  const text = node.firstChild, rect = text.getBoundingClientRect(), box = node.getBoundingClientRect();
                  const sample = text.cloneNode(false);
                  sample.textContent = "字";
                  sample.style.position = "absolute";
                  node.append(sample);
                  const line = sample.getBoundingClientRect().height;
                  sample.remove();
                  const css = getComputedStyle(text);
                  return {left:rect.left, right:innerWidth-rect.right, top:rect.top-box.top,
                    bottom:innerHeight-rect.bottom, lines:Math.round(rect.height/line), clamp:Number(css.webkitLineClamp), visible:css.visibility !== 'hidden',
                    available:box.height-parseFloat(getComputedStyle(node).paddingTop)-parseFloat(getComputedStyle(node).paddingBottom), line};
                }""")
                assert measurement["left"] == measurement["right"] > 0, (platform, base, height, measurement)
                assert max(abs(measurement[k] - edge) for k, edge in zip(("left", "right"), editor_edges)) <= 1, (
                    platform, base, height, editor_edges, measurement)
                lines = min(2, int((measurement["available"] + .1) / measurement["line"]))
                assert measurement["visible"] == (lines > 0), (platform, base, height, measurement)
                if lines:
                    assert measurement["lines"] == measurement["clamp"] == lines and min(measurement["top"], measurement["bottom"]) > 0, (platform, base, height, measurement)
        sample.close()
    context.close()


def verify_cover_action(browser, url):
    page = browser.new_page(viewport={"width": 360, "height": 416})
    page.add_init_script(UI_IPC + """
      const invoke = __TAURI_INTERNALS__.invoke;
      window.visibilityCalls = [];
      __TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'set_cover_hidden') return visibilityCalls.push(args);
        if (cmd === 'quick_view') return {...await invoke(cmd, args), cover:{name:'Original application', hidden:false}};
        return invoke(cmd, args);
      };
    """)
    page.goto(url + "?view=quick")
    editor = page.locator(".cm-content")
    expect(editor).to_be_focused()
    action = page.locator(".quick-cover")
    expect(action).to_have_accessible_name("文档被「Original application」遮挡。隐藏该应用的全部窗口")
    assert page.evaluate("visibilityCalls") == []
    assert page.locator(".quick-titlebar").evaluate("node => node.scrollWidth <= node.clientWidth")
    action.press("Enter")
    expect(action).to_have_accessible_name("重新显示「Original application」的窗口")
    expect(editor).to_be_focused()
    action.click()
    expect(editor).to_be_focused()
    assert page.evaluate("visibilityCalls") == [{"epoch": 1, "hidden": True}, {"epoch": 1, "hidden": False}]
    page.evaluate("""testEvent('desktop:quick-view', {epoch:2,kind:'edit',id:1,pinned:false,source:'会议'})""")
    expect(action).to_have_count(0)
    page.close()
