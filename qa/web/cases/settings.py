from playwright.sync_api import expect

from fixtures import UI_IPC


def verify_language(browser, url):
    context = browser.new_context()
    context.add_init_script(UI_IPC + r"""
      const persisted = JSON.parse(localStorage.getItem('qa:appearance') ?? '{}');
      Object.assign(appearance, persisted);
      window.__jotPlatform.language = appearance.language ?? 'zh-CN';
      window.addEventListener('storage', event => {
        if (event.key !== 'qa:appearance') return;
        Object.assign(appearance, JSON.parse(event.newValue));
        window.testEvent('desktop:appearance-changed', appearance);
      });
      const nativeInvoke = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if (cmd === 'save_appearance') {
          localStorage.setItem('qa:appearance', JSON.stringify(args.preferences));
          Object.assign(appearance, args.preferences);
          window.testEvent('desktop:appearance-changed', appearance);
          return;
        }
        return nativeInvoke(cmd, args);
      };
    """)
    workspace = context.new_page()
    workspace.goto(url)
    expect(workspace.locator(".cm-content")).to_contain_text("会议纪要")
    workspace.evaluate("window.originalEditor = document.querySelector('.cm-content')")
    settings = context.new_page()
    settings.goto(url + "?view=settings")
    settings.get_by_label("界面语言").select_option("en")
    settings.wait_for_function("JSON.parse(localStorage.getItem('qa:appearance')).language === 'en'")
    expect(settings.locator("html")).to_have_attribute("lang", "en")
    expect(settings.get_by_label("Interface language")).to_have_value("en")
    settings.get_by_role("button", name="About interface themes").press("Enter")
    expect(settings.get_by_role("dialog", name="About interface themes")).to_contain_text("My themes")
    settings.keyboard.press("Escape")
    expect(workspace.locator('[data-jot-toolbar-command="format.bold"]')).to_have_attribute("aria-label", "Bold")
    workspace.locator('[aria-controls="workspace-terminal"]').hover()
    expect(workspace.locator(".jot-tooltip:popover-open")).to_have_text("Terminal")
    settings.get_by_role("button", name="Notes & Windows", exact=True).click()
    expect(settings.get_by_role("heading", name="Note shortcuts", exact=True)).to_be_visible()
    expect(settings.get_by_role("heading", name="Windows and drawer", exact=True)).to_be_visible()
    expect(settings.get_by_role("combobox", name="Drawer position")).to_have_value("right")
    settings.get_by_role("button", name="Images", exact=True).click()
    expect(settings.get_by_role("group", name="Default storage method").get_by_role("radio", name="Save to a folder")).to_be_checked()
    expect(settings.get_by_role("heading", name="Folder-specific rules")).to_be_visible()
    settings.get_by_role("button", name="Shortcuts", exact=True).click()
    expect(settings.get_by_label("Search actions or shortcuts")).to_be_visible()
    settings.get_by_label("Search actions or shortcuts").fill("task list")
    expect(settings.locator('[id="key-local-format.task-list"]')).to_be_visible()
    expect(workspace.get_by_role("combobox", name="Search notes and documents")).to_be_visible()
    # Titles and document text supplied by users retain the original language.
    expect(workspace.locator(".cm-content")).to_contain_text("会议纪要")
    workspace.get_by_role("combobox").focus()
    expect(workspace.get_by_role("group", name="Documents", exact=True)).to_contain_text("项目记录")
    settings.get_by_role("button", name="Appearance", exact=True).click()
    settings.get_by_label("Interface language").select_option("zh-CN")
    expect(workspace.get_by_role("combobox", name="搜索便签和文档")).to_be_visible()
    expect(workspace.get_by_role("group", name="文档", exact=True)).to_be_visible()
    expect(workspace.locator('[data-jot-toolbar-command="format.bold"]')).to_have_attribute("aria-label", "加粗")
    assert workspace.evaluate("originalEditor === document.querySelector('.cm-content')")
    query = workspace.get_by_role("combobox")
    query.fill("混合")
    results = workspace.get_by_role("listbox")
    expect(results.get_by_role("option")).to_have_count(12)
    for count in [24, 31]:
        results.hover()
        workspace.mouse.wheel(0, 1300)
        expect(results.get_by_role("option")).to_have_count(count)
    expect(results.get_by_role("option").last).to_contain_text("混合-27.md")
    query.fill("")
    query.fill("混合")
    expect(results.get_by_role("option")).to_have_count(12)
    for _ in range(30):
        query.press("ArrowDown")
    expect(results.get_by_role("option").last).to_have_attribute("aria-selected", "true")
    context.close()
    print("Live language switching preserved the mounted editor. The workspace dropdown reached 31 mixed results by wheel and keyboard.")


def verify_shortcut_settings(browser, url):
    context = browser.new_context()
    context.add_init_script(UI_IPC + r"""
      const nativeInvoke = window.__TAURI_INTERNALS__.invoke;
      const defaults = {quick:'Control+Shift+Space',standalone:'Alt+Shift+Space',focusNote:'Control+Shift+KeyJ',
        search:null,dock:null,notes:{dockEdge:'right',close:'dismiss'},local:{}};
      const saved = () => JSON.parse(localStorage.getItem('qa:keys')) ?? defaults;
      window.addEventListener('storage', e => {
        if(e.key==='qa:keys') window.testEvent('desktop:shortcuts-changed', saved().local);
      });
      window.__TAURI_INTERNALS__.invoke = async (cmd, args) => {
        if(cmd==='read_settings') return {preferences:saved(), defaults, trusted:true, shortcutError:null};
        if(cmd==='record_shortcut') {
          if (args.session !== null) window.lastCaptureSession = args.session;
          window.captureSession = args.session;
          return args.session !== null;
        }
        if(cmd==='save_settings') {
          if(window.rejectKey) throw Error('该组合已被其他应用登记');
          localStorage.setItem('qa:keys', JSON.stringify(args.preferences));
          window.testEvent('desktop:shortcuts-changed', saved().local);
          return;
        }
        return nativeInvoke(cmd, args);
      };
    """)
    workspace = context.new_page()
    workspace.goto(url)
    side = workspace.get_by_role("button", name="显示或隐藏侧栏")
    expect(side).to_have_attribute("aria-keyshortcuts", "Shift+Meta+L")
    settings = context.new_page()
    settings.goto(url + "?view=settings")
    settings.get_by_role("button", name="快捷键", exact=True).click()
    find = settings.get_by_role("searchbox", name="搜索操作或快捷键")
    record = settings.locator("#key-local-sidebar")
    expect(settings.get_by_role("button", name="保存快捷键", exact=True)).to_have_count(0)
    find.fill("侧栏")
    expect(record).to_be_visible()
    expect(settings.locator("#key-local-openFile")).to_be_hidden()
    find.evaluate("""el => {
      el.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true}));
      el.value = "Aa'a";
      el.dispatchEvent(new InputEvent('input', {bubbles:true, isComposing:true, data:"Aa'a"}));
    }""")
    expect(record).to_be_visible()
    expect(settings.get_by_text("没有匹配的快捷键")).to_be_hidden()
    find.evaluate("""el => {
      el.value = "打开文档";
      el.dispatchEvent(new CompositionEvent('compositionend', {bubbles:true, data:"打开文档"}));
    }""")
    expect(record).to_be_hidden()
    expect(settings.locator("#key-local-openFile")).to_be_visible()

    search_key = settings.get_by_role("button", name="按组合键搜索")
    scope = settings.get_by_role("combobox", name="筛选快捷键")
    find.fill("")
    scope.select_option("global")
    expect(settings.locator("#key-quick")).to_be_visible()
    expect(record).to_be_hidden()
    scope.select_option("local")
    expect(record).to_be_visible()
    expect(settings.locator("#key-quick")).to_be_hidden()
    scope.select_option("all")
    search_key.click()
    expect(search_key).to_have_attribute("aria-pressed", "true")
    settings.keyboard.press("Meta+Shift+l")
    expect(find).to_have_value("⇧⌘L")
    expect(record).to_be_visible()
    expect(settings.locator("#key-local-openFile")).to_be_hidden()
    expect(search_key).to_have_attribute("aria-pressed", "false")
    settings.wait_for_function("window.captureSession === null")

    search_key.click()
    expect(search_key).to_have_attribute("aria-pressed", "true")
    settings.evaluate("""testEvent('desktop:shortcut-recorded', {
      session: lastCaptureSession - 1, chord: 'shift+control+Space'
    })""")
    expect(search_key).to_have_attribute("aria-pressed", "true")
    settings.evaluate("""testEvent('desktop:shortcut-recorded', {
      session: captureSession, chord: 'shift+control+Space'
    })""")
    expect(find).to_have_value("⌃⇧空格")
    expect(settings.locator("#key-quick")).to_be_visible()
    expect(record).to_be_hidden()
    scope.select_option("custom")
    expect(settings.get_by_text("没有匹配的快捷键")).to_be_visible()
    scope.select_option("all")

    search_key.click()
    expect(search_key).to_have_attribute("aria-pressed", "true")
    settings.keyboard.press("F6")
    expect(find).to_have_value("F6")
    expect(settings.get_by_text("切换界面区域（前进 / 后退）")).to_be_visible()
    search_key.click()
    expect(search_key).to_have_attribute("aria-pressed", "true")
    find.click()
    settings.wait_for_function("window.captureSession === null")
    expect(search_key).to_have_attribute("aria-pressed", "false")
    find.fill("侧栏")
    record.click()
    expect(record).to_have_text("正在录入…")
    settings.keyboard.press("Escape")
    expect(record).to_have_text("⇧⌘L")
    record.click()
    expect(record).to_have_text("正在录入…")
    # AppKit recorded a menu equivalent before it could reach the WebView.
    settings.evaluate("testEvent('desktop:shortcut-recorded', {session:captureSession, chord:'Super+Shift+KeyY'})")
    conflict = settings.get_by_role("button", name="替换原快捷键")
    expect(conflict).to_be_visible()
    expect(settings.get_by_text("该快捷键已被「显示或隐藏素材便签栏」使用")).to_be_visible()
    settings.evaluate("window.rejectKey=true")
    conflict.click()
    expect(settings.locator(".shortcut-actions").get_by_role("status")).to_contain_text("该组合已被其他应用登记")
    expect(side).to_have_attribute("aria-keyshortcuts", "Shift+Meta+L")
    settings.evaluate("window.rejectKey=false")
    record.click()
    expect(record).to_have_text("正在录入…")
    settings.evaluate("testEvent('desktop:shortcut-recorded', {session:captureSession, chord:'Super+Shift+KeyY'})")
    conflict.click()
    expect(side).to_have_attribute("aria-keyshortcuts", "Shift+Meta+Y")
    find.fill("全局")
    find.fill("")
    quick = settings.locator("#key-quick")
    quick.click()
    settings.keyboard.press("Control+Shift+u")
    expect(quick).to_have_text("⌃⇧U")
    settings.reload()
    settings.get_by_role("button", name="快捷键", exact=True).click()
    expect(record).to_have_text("⇧⌘Y")
    expect(quick).to_have_text("⌃⇧U")
    settings.get_by_role("button", name="清除“显示或隐藏侧栏”的快捷键").click()
    expect(side).not_to_have_attribute("aria-keyshortcuts", "Shift+Meta+Y")
    workspace.reload()
    expect(side).to_be_visible()
    assert not side.get_attribute("aria-keyshortcuts")
    settings.get_by_role("button", name="恢复默认", exact=True).click()
    expect(side).to_have_attribute("aria-keyshortcuts", "Shift+Meta+L")
    expect(quick).to_have_text("⌃⇧空格")
    windows_tab = settings.get_by_role("button", name="便签与窗口", exact=True)
    shortcuts_tab = settings.get_by_role("button", name="快捷键", exact=True)
    windows_tab.click()
    page = settings.locator(".settings-page:visible")
    group = page.locator(".settings-group").filter(has=settings.get_by_role("heading", name="便签快捷键"))
    assert group.locator("[data-command]").evaluate_all("rows => rows.map(row => row.dataset.command)") == [
        "global:quick", "global:standalone", "global:dock", "global:focusNote",
    ]
    inline_dock = group.locator('[data-command="global:dock"] .recording-key')
    dock = settings.locator("#key-dock")
    inline_dock.click()
    expect(inline_dock).to_have_text("正在录入…")
    expect(dock).to_have_text("正在录入…")
    settings.keyboard.press("Alt+Shift+Space")
    expect(group.get_by_text("该快捷键已被「为当前应用新建贴靠便签」使用")).to_be_visible()
    expect(conflict).to_be_visible()
    conflict.click()
    expect(inline_dock).to_have_text("⌥⇧空格")
    shortcuts_tab.click()
    expect(dock).to_have_text("⌥⇧空格")
    expect(settings.locator("#key-standalone")).to_have_text("未设置")
    dock.click()
    settings.keyboard.press("Alt+ArrowRight")
    expect(dock).to_have_text("⌥→")
    windows_tab.click()
    expect(inline_dock).to_have_text("⌥→")
    group.get_by_role("button", name="清除“靠边收起 / 展开”的快捷键").click()
    expect(inline_dock).to_have_text("未设置")
    expect(dock).to_have_text("未设置")
    inline_dock.click()
    settings.keyboard.press("Alt+ArrowRight")
    expect(inline_dock).to_have_text("⌥→")

    behaviors = page.locator(".settings-group").filter(has=settings.get_by_role("heading", name="窗口与抽屉"))
    expect(behaviors.get_by_role("combobox")).to_have_count(2)
    expect(page.locator("#note-capture, #dock-hover")).to_have_count(0)
    settings.locator("#dock-edge").select_option("left")
    settings.wait_for_function("JSON.parse(localStorage.getItem('qa:keys')).notes.dockEdge === 'left'")
    settings.locator("#note-close").select_option("collapse")
    settings.wait_for_function("JSON.parse(localStorage.getItem('qa:keys')).notes.close === 'collapse'")
    tip = settings.locator(".settings-autosave")
    expect(tip).to_have_text("已自动保存")
    rect = tip.bounding_box()
    group = settings.locator(".settings-page:visible .settings-group").last.bounding_box()
    assert abs(rect["x"] + rect["width"] - group["x"] - group["width"]) < 2
    assert settings.evaluate("innerWidth") - rect["x"] - rect["width"] >= 12
    settings.reload()
    windows_tab.click()
    expect(inline_dock).to_have_text("⌥→")
    expect(settings.locator("#dock-edge")).to_have_value("left")
    expect(settings.locator("#note-close")).to_have_value("collapse")
    context.close()
    print("Recording, conflicts, filtering, saving, clearing, reopening and reset passed in WebKit.")


def verify_filing_settings(browser, url):
    page = browser.new_page()
    page.add_init_script(UI_IPC + r"""
      const desktopInvoke = window.__TAURI_INTERNALS__.invoke;
      window.filingSaves = [];
      window.editKeys = [];
      const keys = new Set();
      let state = {enabled:false, endpoint:'', protocol:'jevSystemOne', model:'jev-latest', customInstructions:'', loadError:'missing field protocol'};
      window.__TAURI_INTERNALS__.invoke = async (command, args) => {
        if (command === 'read_filing') return {...state};
        if (command === 'test_filing_connection') { window.probeFields=args; if (window.probeFailure) throw '连接失败：API 密钥无效（401）'; return; }
        if (command === 'save_filing') {
          if (Object.keys(args).sort().join() !== 'customInstructions,enabled,endpoint,model,protocol') throw Error('unexpected save fields');
          window.filingSaves.push(args);
          state = {...args};
          return state;
        }
        if (command !== 'filing_key') return desktopInvoke(command, args);
        if (Object.keys(args).sort().join() !== 'action,endpoint,protocol') throw Error('unexpected key fields');
        const id = args.protocol + ':' + args.endpoint;
        if (args.action === 'check') {
          if (window.locked) throw Error('钥匙串已锁定');
          if (args.endpoint === window.delayAddress) {
            return new Promise(resolve => {window.finishCheck = () => resolve(true)});
          }
        } else {
          window.editKeys.push(args);
          if (window.cancelKeyEntry) throw Error('已取消配置密钥');
          if (args.action === 'set') keys.add(id);
          else if (args.action === 'remove') keys.delete(id);
          else throw Error('unknown action');
        }
        return keys.has(id);
      };
    """)
    page.goto(url + "?view=settings")
    page.get_by_role("button", name="AI 智能归档", exact=True).click()
    mode = page.locator("#filing-protocol")
    address = page.locator("#filing-endpoint")
    model = page.locator("#filing-model")
    allow = page.locator("#filing-enabled")
    form = page.locator("form").filter(has=address)
    save = form.get_by_role("button", name="保存设置")
    key_status = page.locator("#filing-key-status")
    configure = page.get_by_role("button", name="配置密钥…")
    replace = page.get_by_role("button", name="更换密钥…")
    remove = page.get_by_role("button", name="移除密钥")
    expect(form.get_by_role("alert")).to_contain_text("归档配置无法读取")
    expect(mode).to_have_value("jevSystemOne")
    expect(model).to_have_value("jev-latest")
    expect(configure).to_be_disabled()
    expect(key_status).to_contain_text("填写接口地址")
    expect(page.locator('input[type=password]')).to_have_count(0)

    base = "https://gateway.example.invalid/team"
    custom = "https://gateway.example.invalid/custom/classify"
    prefs = page.locator("#filing-preferences")
    expect(prefs).to_be_hidden()
    mode.select_option("openAiChat")
    expect(model).to_have_value("")
    expect(prefs).to_be_visible()
    mode.select_option("jevSystemOne")
    address.fill(base)
    model.fill("my-choice-model")
    allow.check()
    expect(key_status).to_have_text("此服务尚未配置密钥。")
    save.click()
    expect(form.get_by_role("alert")).to_be_hidden()
    expect(form.get_by_role("status")).to_have_text("设置已保存。")
    settings = dict(enabled=True, protocol="jevSystemOne", endpoint=base, model="my-choice-model", customInstructions="")
    assert page.evaluate("filingSaves") == [settings]
    assert page.evaluate("editKeys") == []

    configure.click()
    expect(key_status).to_have_text("此服务已配置密钥。")
    page.evaluate("window.cancelKeyEntry = true")
    replace.click()
    expect(page.get_by_role("status").filter(has_text="已取消配置密钥")).to_be_visible()
    expect(key_status).to_have_text("此服务已配置密钥。")
    page.evaluate("window.cancelKeyEntry = false")
    mode.select_option("customEndpoint")
    address.fill(custom)
    model.fill("unsaved-model")
    expect(key_status).to_have_text("此服务尚未配置密钥。")
    expect(remove).to_have_count(0)
    configure.click()
    expect(replace).to_be_visible()
    assert page.evaluate("filingSaves") == [settings]
    assert page.evaluate("editKeys") == [
        dict(action="set", protocol="jevSystemOne", endpoint=base),
        dict(action="set", protocol="jevSystemOne", endpoint=base),
        dict(action="set", protocol="customEndpoint", endpoint=custom),
    ]

    remove.click()
    expect(key_status).to_have_text("此服务尚未配置密钥。")
    expect(allow).to_be_checked()
    expect(model).to_have_value("unsaved-model")
    assert page.evaluate("editKeys.at(-1)") == dict(action="remove", protocol="customEndpoint", endpoint=custom)
    assert page.evaluate("filingSaves") == [settings]
    mode.select_option("jevSystemOne")
    address.fill(base)
    expect(key_status).to_have_text("此服务已配置密钥。")
    page.evaluate("window.locked = true")
    mode.select_option("customEndpoint")
    expect(key_status).to_contain_text("无法确认此服务的密钥状态")
    expect(remove).to_have_count(0)
    page.evaluate("window.locked = false")

    delayed = "https://delayed.invalid/test"
    page.evaluate("(address) => {window.delayAddress = address}", delayed)
    address.fill(delayed)
    page.wait_for_function("typeof window.finishCheck === 'function'")
    address.fill(custom)
    expect(key_status).to_have_text("此服务尚未配置密钥。")
    page.evaluate("window.finishCheck()")
    expect(key_status).to_have_text("此服务尚未配置密钥。")
    expect(page.locator('input[type=password]')).to_have_count(0)
    form.get_by_role("button", name="测试连接").click()
    expect(form.get_by_role("status")).to_have_text("连接成功，服务可用")
    assert page.evaluate("window.probeFields.endpoint") == custom
    page.evaluate("window.probeFailure=true")
    form.get_by_role("button", name="测试连接").click()
    expect(form.get_by_role("status")).to_have_text("连接失败：API 密钥无效（401）")
    page.get_by_role("button",name="编辑选项",exact=True).click()
    confirm = page.get_by_role("dialog",name="有未保存的更改")
    expect(confirm.get_by_role("button",name="留在当前页")).to_be_focused()
    confirm.get_by_role("button",name="留在当前页").click()
    expect(address).to_have_value(custom)
    page.get_by_role("button",name="编辑选项",exact=True).click()
    confirm.get_by_role("button",name="放弃更改并切换").click()
    page.get_by_role("button",name="AI 智能归档",exact=True).click()
    expect(address).to_have_value(base)
    assert page.evaluate("filingSaves") == [settings]
    mode.select_option("customEndpoint")
    address.fill(custom)
    prefs.fill("多个目录都匹配时，优先项目记录。")
    save.click()
    expect(form.get_by_role("status")).to_have_text("设置已保存。")
    assert page.evaluate("filingSaves.at(-1).customInstructions") == prefs.input_value()
    page.close()
    print("Filing settings passed: independent settings and native key actions, per-address presence, cancellation and stale checks.")
