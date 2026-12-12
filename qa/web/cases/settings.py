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
    expect(settings.locator(".settings-autosave")).to_have_text("更改自动保存")
    expect(settings.locator(".recording-key")).to_have_count(0)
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
    settings.get_by_role("button", name="Note Windows", exact=True).click()
    expect(settings.get_by_role("heading", name="Global shortcuts", exact=True)).to_be_visible()
    expect(settings.get_by_role("heading", name="In-app shortcuts", exact=True)).to_be_visible()
    expect(settings.get_by_role("heading", name="Windows and drawer", exact=True)).to_be_visible()
    expect(settings.get_by_role("combobox", name="Drawer position")).to_have_value("right")
    settings.get_by_role("button", name="Images", exact=True).click()
    expect(settings.get_by_role("group", name="Default storage method").get_by_role("radio", name="Save to a folder")).to_be_checked()
    expect(settings.get_by_role("heading", name="Folder-specific rules")).to_be_visible()
    expect(settings.locator(".settings-autosave")).to_have_text("Save global settings manually")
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
    fixed_summary = settings.locator("summary").filter(has_text="内置导航与系统快捷键（只读）")
    fixed = settings.locator("details").filter(has=fixed_summary)
    chevron = fixed_summary.locator(".jot-chevron")
    expect(chevron).to_be_visible()
    assert fixed_summary.evaluate("el => getComputedStyle(el).listStyleType") == "none"
    closed_icon = chevron.evaluate("el => getComputedStyle(el).transform")
    fixed_summary.press("Enter")
    expect(fixed).to_have_attribute("open", "")
    assert chevron.evaluate("el => getComputedStyle(el).transform") != closed_icon
    fixed_summary.press("Enter")
    expect(fixed).not_to_have_attribute("open", "")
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
    expect(fixed).to_have_attribute("open", "")
    expect(settings.get_by_text("切换界面区域（前进 / 后退）")).to_be_visible()
    search_key.click()
    expect(search_key).to_have_attribute("aria-pressed", "true")
    find.click()
    settings.wait_for_function("window.captureSession === null")
    expect(search_key).to_have_attribute("aria-pressed", "false")
    find.fill("")
    expect(fixed).not_to_have_attribute("open", "")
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
    windows_tab = settings.get_by_role("button", name="便签窗口", exact=True)
    shortcuts_tab = settings.get_by_role("button", name="快捷键", exact=True)
    windows_tab.click()
    page = settings.locator(".settings-page:visible")
    group = page.locator(".settings-group").filter(has=settings.get_by_role("heading", name="全局快捷键", exact=True))
    assert group.locator("[data-command]").evaluate_all("rows => rows.map(row => row.dataset.command)") == [
        "global:quick", "global:standalone", "global:focusNote", "global:search", "global:dock",
    ]
    settings.get_by_role("button", name="启动与托盘", exact=True).click()
    reopen = page.locator('[data-command="global:openWorkspace"] .recording-key')
    expect(reopen).to_have_text("未设置")
    reopen.click()
    settings.keyboard.press("Control+Shift+F8")
    expect(reopen).to_have_text("⌃⇧F8")
    expect(settings.locator("#key-openWorkspace")).to_have_text("⌃⇧F8")
    windows_tab.click()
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

    in_app = page.locator(".settings-group").filter(has=settings.get_by_role("heading", name="应用内快捷键"))
    assert in_app.locator("[data-command]").evaluate_all("rows => rows.map(row => row.dataset.command)") == [
        "move", "fileNote", "search", "toggleReferences", "main", "quickStatus", "pin", "returnHost", "attach", "locate", "editor", "dockWindow",
    ]
    status_row = in_app.locator('[data-command="quickStatus"]')
    inline_status = status_row.locator(".recording-key")
    shared_status = settings.locator("#key-local-quickStatus")
    expect(inline_status).to_have_text("⇧⌘A")
    inline_status.click()
    expect(inline_status).to_have_text("正在录入…")
    settings.keyboard.press("Meta+Shift+r")
    expect(status_row.get_by_role("status")).to_have_text("该快捷键已被「切回关联应用」使用")
    status_row.get_by_role("button", name="取消", exact=True).click()
    expect(inline_status).to_have_text("⇧⌘A")
    inline_status.click()
    expect(inline_status).to_have_text("正在录入…")
    settings.keyboard.press("Meta+Shift+j")
    expect(inline_status).to_have_text("⇧⌘J")
    shortcuts_tab.click()
    expect(shared_status).to_have_text("⇧⌘J")
    shared_status.click()
    expect(shared_status).to_have_text("正在录入…")
    settings.keyboard.press("Meta+Alt+j")
    expect(shared_status).to_have_text("⌥⌘J")
    windows_tab.click()
    expect(inline_status).to_have_text("⌥⌘J")
    fixed_note = page.locator("summary").filter(has_text="内置快捷键（只读）")
    expect(fixed_note.locator(".jot-chevron")).to_be_visible()
    fixed_note.click()
    expect(page.get_by_text("折叠便签或离开便签查找", exact=True)).to_be_visible()
    fixed_note.click()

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
    expect(inline_status).to_have_text("⌥⌘J")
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
      window.keyChecks = 0;
      const keys = new Set();
      let state = {
        enabled:false, mode:'online', protocol:'jevSystemOne', configurationUnreadable:true, loadError:'missing field protocol at line 1 column 73',
        profiles:{
          jevSystemOne:{endpoint:'', model:'jev-latest', customInstructions:''},
          openAiChat:{endpoint:'', model:'', customInstructions:''},
        },
      };
      window.modelChecks = [];
      window.modelStatus = {releaseConfigured:true, installed:null, available:null, activity:{kind:'idle'}};
      window.__TAURI_INTERNALS__.invoke = async (command, args) => {
        if (command === 'read_filing') return {...state};
        if (command === 'read_filing_model') return {...window.modelStatus};
        if (command === 'check_filing_model') {
          window.modelChecks.push(args.install);
          window.modelStatus.available = args.install ? null : {version:'0.1.0',bytes:26780672};
          if (args.install) window.modelStatus.installed = {version:'0.1.0',bytes:33753661};
          return;
        }
        if (command === 'remove_filing_model') { window.modelStatus.installed = null; return; }
        if (command === 'test_filing_connection') { window.probeFields=args; if (window.probeFailure) throw window.probeFailure; return; }
        if (command === 'save_filing') {
          if (Object.keys(args).join() !== 'config' || Object.keys(args.config).sort().join() !== 'enabled,mode,profiles,protocol'
              || Object.values(args.config.profiles).some(profile => Object.keys(profile).sort().join() !== 'customInstructions,endpoint,model'))
            throw Error('unexpected save fields');
          window.filingSaves.push(args.config);
          state = {...args.config};
          return state;
        }
        if (command !== 'filing_key') return desktopInvoke(command, args);
        if (Object.keys(args).sort().join() !== 'action,protocol') throw Error('unexpected key fields');
        const id = args.protocol;
        if (args.action === 'check') {
          window.keyChecks++;
          if (window.locked) throw Error('钥匙串已锁定');
          if (id === window.delayProtocol) {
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
    probe = form.get_by_role("button", name="测试连接")
    key_button = form.locator("#filing-key")
    configure = form.get_by_role("button", name="配置密钥…")
    replace = form.get_by_role("button", name="更换密钥…")
    remove = page.get_by_role("button", name="移除密钥")
    warning = form.locator(".settings-filing-warning")
    action_error = form.locator(":scope > .settings-filing-error")
    activation = form.locator("#filing-activation-status")
    result = form.locator("#filing-save-status")
    expect(warning).to_contain_text("无法读取原设置")
    expect(page.get_by_text("missing field protocol", exact=False)).to_have_count(0)
    expect(activation).to_have_text("已停用")
    page.get_by_role("button", name="查看 AI 归档说明").press("Enter")
    help_panel = page.get_by_role("dialog", name="查看 AI 归档说明")
    expect(help_panel).to_contain_text("前 6000 字")
    expect(help_panel).not_to_contain_text("无法读取原设置")
    page.keyboard.press("Escape")
    expect(mode).to_have_value("jevSystemOne")
    assert mode.locator("option").evaluate_all("options => options.map(option => option.value)") == ["jevSystemOne", "openAiChat"]
    expect(model).to_have_value("jev-latest")
    expect(configure).to_be_enabled()
    expect(form.locator(".settings-filing-key [role=status]")).to_have_count(0)
    expect(key_button).to_have_text("配置密钥…")
    expect(address).to_have_value("")
    configure.click()
    expect(key_button).to_have_text("更换密钥…")
    checks = page.evaluate("keyChecks")
    address.fill("invalid")
    address.fill("")
    expect(key_button).to_have_text("更换密钥…")
    expect(replace).to_be_enabled()
    assert page.evaluate("keyChecks") == checks
    expect(page.locator('input[type=password]')).to_have_count(0)

    base = "https://gateway.example.invalid/team"
    alternate = "https://gateway.example.invalid/alternate/v1"
    prefs = page.locator("#filing-preferences")
    expect(prefs).to_be_visible()
    page.get_by_role("button", name="查看归档偏好说明").press("Enter")
    expect(page.get_by_role("dialog", name="查看归档偏好说明")).to_have_text("用于在多个合适的目录之间取舍。")
    page.keyboard.press("Escape")
    expect(probe).to_be_disabled()
    assert probe.bounding_box()["x"] < save.bounding_box()["x"]
    mode.select_option("openAiChat")
    expect(model).to_have_value("")
    expect(prefs).to_be_visible()
    mode.select_option("jevSystemOne")
    address.fill(base)
    model.fill("my-choice-model")
    jev_pref = "多个合适目录时，优先项目记录。"
    prefs.fill(jev_pref)
    allow.check()
    expect(key_button).to_have_text("更换密钥…")
    expect(activation).to_have_text("已停用")
    save.click()
    expect(warning).to_be_hidden()
    expect(activation).to_have_text("当前已启用")
    expect(result).to_have_text("设置已保存。")
    settings = dict(enabled=True, mode="online", protocol="jevSystemOne", profiles=dict(
        jevSystemOne=dict(endpoint=base, model="my-choice-model", customInstructions=jev_pref),
        openAiChat=dict(endpoint="", model="", customInstructions=""),
    ))
    assert page.evaluate("filingSaves") == [settings]
    assert page.evaluate("editKeys") == [dict(action="set", protocol="jevSystemOne")]

    page.evaluate("window.cancelKeyEntry = true")
    replace.click()
    expect(replace).to_be_enabled()
    expect(key_button).to_have_text("更换密钥…")
    page.evaluate("window.cancelKeyEntry = false")
    mode.select_option("openAiChat")
    expect(prefs).to_have_value("")
    address.fill(base)
    model.fill("unsaved-model")
    expect(result).to_have_text("有未保存的更改")
    expect(key_button).to_have_text("配置密钥…")
    expect(remove).to_have_count(0)
    configure.click()
    expect(replace).to_be_visible()
    assert page.evaluate("filingSaves") == [settings]
    assert page.evaluate("editKeys") == [
        dict(action="set", protocol="jevSystemOne"),
        dict(action="set", protocol="jevSystemOne"),
        dict(action="set", protocol="openAiChat"),
    ]

    remove.click()
    expect(key_button).to_have_text("配置密钥…")
    expect(allow).to_be_checked()
    expect(model).to_have_value("unsaved-model")
    assert page.evaluate("editKeys.at(-1)") == dict(action="remove", protocol="openAiChat")
    expect(result).to_have_text("有未保存的更改")
    assert page.evaluate("filingSaves") == [settings]
    mode.select_option("jevSystemOne")
    expect(address).to_have_value(base)
    expect(prefs).to_have_value(jev_pref)
    expect(key_button).to_have_text("更换密钥…")
    page.evaluate("window.locked = true")
    mode.select_option("openAiChat")
    expect(key_button).to_have_attribute("aria-description", "无法确认密钥状态。")
    expect(key_button).to_have_text("配置密钥…")
    expect(remove).to_have_count(0)
    page.evaluate("window.locked = false")

    page.evaluate("window.delayProtocol = 'jevSystemOne'")
    mode.select_option("jevSystemOne")
    page.wait_for_function("typeof window.finishCheck === 'function'")
    mode.select_option("openAiChat")
    address.fill(alternate)
    expect(key_button).to_have_text("配置密钥…")
    page.evaluate("window.finishCheck()")
    expect(key_button).to_have_text("配置密钥…")
    page.evaluate("window.delayProtocol = null")
    expect(page.locator('input[type=password]')).to_have_count(0)
    probe.click()
    expect(result).to_have_text("连接成功，服务可用")
    assert page.evaluate("window.probeFields") == dict(endpoint=alternate, model="unsaved-model", protocol="openAiChat")
    page.evaluate("window.probeFailure='AI 未接受此 API 密钥，请检查归档设置'")
    probe.click()
    expect(action_error).to_have_text("API 密钥未通过验证，请检查后重试。")
    page.evaluate("window.probeFailure='upstream returned raw detail'")
    probe.click()
    expect(action_error).to_have_text("连接失败。请检查接口地址、模型和 API 密钥。")
    expect(page.get_by_text("upstream returned raw detail", exact=False)).to_have_count(0)
    page.get_by_role("button",name="编辑选项",exact=True).click()
    confirm = page.get_by_role("dialog",name="有未保存的更改")
    expect(confirm.get_by_role("button",name="留在当前页")).to_be_focused()
    confirm.get_by_role("button",name="留在当前页").click()
    expect(address).to_have_value(alternate)
    page.get_by_role("button",name="编辑选项",exact=True).click()
    confirm.get_by_role("button",name="放弃更改并切换").click()
    page.get_by_role("button",name="AI 智能归档",exact=True).click()
    expect(address).to_have_value(base)
    expect(result).to_be_empty()
    assert page.evaluate("filingSaves") == [settings]
    mode.select_option("openAiChat")
    address.fill(alternate)
    model.fill("my-chat-model")
    chat_pref = "多个目录都匹配时，优先会议纪要。" * 40
    prefs.fill(chat_pref)
    save.click()
    expect(result).to_have_text("设置已保存。")
    saved = page.evaluate("filingSaves.at(-1)")
    assert saved["profiles"]["openAiChat"]["customInstructions"] == chat_pref
    assert saved["profiles"]["jevSystemOne"] == settings["profiles"]["jevSystemOne"]
    mode.select_option("jevSystemOne")
    expect(prefs).to_have_value(jev_pref)
    mode.select_option("openAiChat")
    expect(prefs).to_have_value(chat_pref)

    keys_before_local = page.evaluate("keyChecks")
    online_tab = form.get_by_role("tab", name="在线服务")
    local_tab = form.get_by_role("tab", name="本地模型")
    online_tab.press("ArrowRight")
    expect(local_tab).to_have_attribute("aria-selected", "true")
    expect(probe).to_be_hidden()
    expect(address).to_be_hidden()
    expect(key_button).to_be_hidden()
    expect(form.locator("#filing-disclosure")).to_have_text("文档和目录参考摘录只在本机处理。")
    expect(form.get_by_text("模型 0.1.0 · 下载", exact=False)).to_be_visible()
    form.get_by_role("button", name="下载模型", exact=True).click()
    expect(form.get_by_text("已安装 0.1.0", exact=False)).to_be_visible()
    save.click()
    expect(result).to_have_text("设置已保存。")
    assert page.evaluate("filingSaves.at(-1).mode") == "local"
    assert page.evaluate("filingSaves.at(-1).profiles") == saved["profiles"]
    assert page.evaluate("keyChecks") == keys_before_local
    assert page.evaluate("modelChecks") == [False, True]
    form.get_by_role("button", name="移除模型", exact=True).click()
    expect(form.get_by_text("未安装", exact=True)).to_be_visible()
    online_tab.click()
    expect(prefs).to_have_value(chat_pref)
    expect(probe).to_be_visible()
    page.close()
    print("Filing settings passed: online profiles, stale key checks, local download and removal.")


def verify_settings_help(browser, url):
    page = browser.new_page(viewport={"width": 640, "height": 460}, color_scheme="dark")
    page.add_init_script(UI_IPC + """
      const native = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = (command, args) => command === 'read_filing'
        ? Promise.resolve({enabled:false, mode:'online', protocol:'jevSystemOne', profiles:{
            jevSystemOne:{endpoint:'', model:'jev-latest', customInstructions:''},
            openAiChat:{endpoint:'', model:'', customInstructions:''},
          }})
        : native(command, args);
    """)
    page.goto(url + "?view=settings")
    tip = page.get_by_role("button", name="查看界面主题说明", exact=True)
    popover = page.get_by_role("dialog", name="查看界面主题说明")
    tip.hover()
    expect(popover).to_contain_text("我的主题")
    popover.hover()
    expect(popover).to_be_visible()
    page.locator("#interface-language").hover()
    expect(popover).to_have_count(0)

    for section, label, text in (
        ("界面外观", "查看自定义 CSS 说明", "所有主题"),
        ("编辑选项", "查看预览标签说明", "双击标签"),
        ("便签窗口", "查看关闭便签窗口说明", "重新打开便签"),
        ("图片管理", "查看图片压缩说明", "PNG/JPEG"),
        ("AI 智能归档", "查看接口格式说明", "/v1/chat/completions"),
        ("快捷键", "查看快捷键录入说明", "按下新组合键"),
        ("软件更新", "查看软件更新说明", "包管理器"),
    ):
        nav = page.get_by_role("button", name=section, exact=True)
        nav.click()
        trigger = page.get_by_role("button", name=label, exact=True)
        trigger.press("Enter")
        panel = page.get_by_role("dialog", name=label)
        expect(panel).to_contain_text(text)
        expect(panel).to_be_focused()
        expect(trigger).to_have_attribute("aria-expanded", "true")
        bounds = panel.bounding_box()
        x, y, width, height = (bounds[key] for key in ("x", "y", "width", "height"))
        assert x >= 0 and y >= 0 and x + width <= 640 and y + height <= 460
        if section == "界面外观":
            expect(page.locator(".settings-global-css")).not_to_have_attribute("open", "")
        elif section == "编辑选项":
            expect(page.locator("#previewTabs")).to_be_checked()
        elif section == "图片管理":
            expect(page.locator("#image-compress")).not_to_be_checked()
        elif section == "AI 智能归档":
            expect(page.get_by_text("手动归档时会向 AI 服务发送文档片段。", exact=True)).to_be_visible()
        page.keyboard.press("Escape")
        expect(panel).to_have_count(0)
        expect(trigger).to_be_focused()

    trigger.click()
    expect(panel).to_be_visible()
    page.get_by_role("button", name="界面外观", exact=True).click()
    expect(panel).to_have_count(0)
    page.close()


def verify_startup(browser, url):
    page = browser.new_page(viewport={"width": 640, "height": 460})
    page.add_init_script(UI_IPC)
    page.goto(url + "?view=settings")
    page.get_by_role("button", name="便签窗口").wait_for()
    assert not page.evaluate("window.loginChecks")
    page.get_by_role("button", name="便签窗口").click()
    expect(page.locator("#login-start")).to_have_count(0)
    assert not page.evaluate("window.loginChecks")
    page.evaluate("window.testEvent('desktop:settings-section', 'startup')")
    login = page.get_by_role("checkbox", name="登录系统后自动启动")
    expect(login).to_be_enabled()
    expect(login).not_to_be_checked()
    page.get_by_text("未注册", exact=True).wait_for()
    hide_dock = page.get_by_role("checkbox", name="关闭最后一个窗口后隐藏程序坞图标")
    expect(hide_dock).not_to_be_checked()
    expect(hide_dock).to_be_disabled()
    page.get_by_role("button", name="重建图标").press("Enter")
    page.get_by_text("已注册", exact=True).wait_for()
    page.evaluate("window.trayStatus = 'crowded'; window.dispatchEvent(new Event('focus'))")
    page.get_by_text("空间不足", exact=True).wait_for()
    expect(page.get_by_text("已保留程序坞图标", exact=False)).to_be_visible()
    expect(hide_dock).to_be_disabled()
    page.evaluate("window.trayStatus = 'available'")
    page.get_by_role("button", name="重新检查").click()
    expect(hide_dock).to_be_enabled()
    assert page.evaluate("window.trayRestores") == 1
    hide_dock.press("Space")
    page.get_by_role("button", name="保留程序坞图标").click()
    expect(hide_dock).not_to_be_checked()
    assert not page.evaluate("window.savedSettings")
    hide_dock.press("Space")
    page.get_by_role("button", name="已看到，开启").click()
    expect(hide_dock).to_be_checked()
    assert page.evaluate("window.savedSettings.hideDockWhenClosed")
    page.get_by_role("button", name="快捷键", exact=True).click()
    page.get_by_role("button", name="恢复默认", exact=True).click()
    assert page.evaluate("window.savedSettings.hideDockWhenClosed")
    page.get_by_role("button", name="启动与托盘", exact=True).click()
    page.evaluate("window.trayStatus = 'hidden'; window.dispatchEvent(new Event('focus'))")
    page.get_by_text("暂不可用", exact=True).wait_for()
    hide_dock.press("Space")
    expect(hide_dock).not_to_be_checked()
    assert not page.evaluate("window.savedSettings.hideDockWhenClosed")
    expect(hide_dock).to_be_disabled()
    login.press("Space")
    page.wait_for_function("window.loginEnabled === true")
    expect(login).to_be_checked()
    login.uncheck()
    page.wait_for_function("window.loginEnabled === false")
    page.evaluate("window.ignoreLogin = true")
    login.press("Space")
    page.get_by_text("登录项未生效，请检查系统设置。").wait_for()
    expect(login).not_to_be_checked()
    page.evaluate("window.denyLogin = true")
    login.press("Space")
    page.get_by_text("Error: Login denied", exact=True).wait_for()
    expect(login).to_be_disabled()
    page.get_by_role("button", name="重试登录项").click()
    expect(login).to_be_enabled()
    page.evaluate("window.loginEnabled = true; window.dispatchEvent(new Event('focus'))")
    expect(login).to_be_checked()
    page.get_by_role("button", name="编辑选项").click()
    assert page.evaluate("""() => {
        const reads = window.loginChecks;
        window.dispatchEvent(new Event('focus'));
        return window.loginChecks === reads;
    }""")
    page.close()
    for platform in ("windows", "linux"):
        page = browser.new_page()
        page.add_init_script(UI_IPC + f'\nwindow.__jotPlatform.os = "{platform}";')
        page.goto(url + "?view=settings")
        page.get_by_role("button", name="启动与托盘").click()
        page.get_by_text("系统托盘", exact=True).wait_for()
        expect(page.locator("#hide-dock-when-closed")).to_have_count(0)
        expect(page.locator("#key-openWorkspace-2")).to_be_visible()
        page.close()
    print("Startup, tray recovery, Dock confirmation and platform-specific controls passed.")


def verify_associations(browser, url):
    for platform in ("macos", "linux", "windows"):
        page = browser.new_page(viewport={"width": 475, "height": 395})
        page.set_default_timeout(6000)
        page.add_init_script(UI_IPC + f'\nwindow.__jotPlatform.os = "{platform}";')
        page.goto(url + "?view=settings")
        editor = page.get_by_role("button", name="编辑选项")
        editor.wait_for()
        assert not page.evaluate("window.associationRequests")
        editor.click()
        if platform == "windows":
            page.get_by_role("button", name="打开系统默认应用…").click()
            assert page.evaluate("associationRequests") == ["system"]
        else:
            change = page.get_by_role("button", name="将 Jotiva 设为 .md / .markdown 的默认应用")
            txt = page.get_by_role("button", name="将 Jotiva 设为 .txt 的默认应用")
            change.press("Enter")
            prompt = page.get_by_role("dialog")
            prompt.get_by_role("button", name="取消").click()
            expect(prompt).to_have_count(0)
            assert not page.evaluate("associationRequests.some(Boolean)")
            page.evaluate("window.denyAssociation = true")
            change.click()
            prompt.get_by_role("button", name="设为默认").click()
            page.get_by_text("系统未更改默认应用，请检查系统设置。").wait_for()
            page.evaluate("window.denyAssociation = false")
            change.click()
            prompt.get_by_role("button", name="设为默认").click()
            expect(change).to_be_hidden()
            expect(txt).to_be_visible()
            expect(page.get_by_text("Editor B", exact=True)).to_be_visible()
            assert page.evaluate("associationRequests.filter(Boolean)") == ["md", "md"]
            page.evaluate("window.missingHandler=true; window.defaultMarkdown=false; window.dispatchEvent(new Event('focus'))")
            expect(change).to_be_visible()
            expect(txt).to_be_hidden()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.close()
    print("File associations: confirmation, cancellation, independent defaults, readback and system settings passed.")
