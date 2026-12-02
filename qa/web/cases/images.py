"""Exercise the editor's picker, compression and failure path against the desktop IPC contract."""
from io import BytesIO

from PIL import Image
from playwright.sync_api import expect


def check_image_settings_and_picker(browser, url, ipc):
    context = browser.new_context()
    context.add_init_script(ipc + """
      const native = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.convertFileSrc = path => path.endsWith('.svg') ? '/fixture.svg' : '/fixture.png';
      window.__TAURI_INTERNALS__.invoke = async (cmd, args, options) => {
        if (['read_image_settings','save_image_settings','save_image_folder','preview_image_route',
          'save_image_upload_profile'].includes(cmd)) {
          const saved = localStorage.imageSettings
            ? JSON.parse(localStorage.imageSettings)
            : await native('read_image_settings');
          if (!localStorage.imageSettings) saved.config.directory = '/older-photos';
          const folder = () => args.folder ? {path:args.folder, inheritedRule:null,
            effectiveRule:saved.config.rules.find(rule => rule.path === args.folder) ?? null} : null;
          if (cmd === 'read_image_settings') return {...saved, folder:folder()};
          if (cmd === 'preview_image_route') {
            const rule = args.rule;
            const location = rule?.directory?.slice(11) || '';
            if (rule?.directory?.startsWith('/')) return {
              location:rule.directory, link:'file://' + rule.directory + '/diagram.png',
            };
            if (rule?.mode === 'http') {
              const profile = saved.config.uploads.find(p => p.id === (rule.uploadProfile ?? saved.config.defaultUpload));
              if (!profile) throw Error('请选择有效的图片上传配置。');
              const link = profile.method === 'put' ? profile.publicUrl.replace('{filename}', 'diagram.png') : null;
              return {location:profile.name, link};
            }
            return {
              location: rule?.directory === '${ruleDir}/../assets' ? '/assets' : args.folder + '/' + (location || '_assets'),
              link: (location ? location + '/' : rule?.directory === '${ruleDir}' ? '' : '_assets/') + 'diagram.png',
            };
          }
          if (args.revision !== saved.revision) throw Error('图片设置已在别处更新，请重新载入后再保存。');
          if (cmd === 'save_image_settings') saved.config = {...args.config, rules:saved.config.rules, uploads:saved.config.uploads};
          else if (cmd === 'save_image_upload_profile') {
            if (args.id) saved.config.uploads = saved.config.uploads.filter(profile => profile.id !== args.id);
            if (args.profile) saved.config.uploads.push({...args.profile, id:args.id ?? 'profile-' + (saved.revision + 1)});
          }
          else {
            saved.config.rules = saved.config.rules.filter(rule => rule.path !== args.folder);
            if (args.rule) saved.config.rules.push(args.rule);
          }
          saved.revision++;
          localStorage.setItem('imageSettings', JSON.stringify(saved));
          return {...saved, folder:folder()};
        }
        if (cmd === 'image_key') return args.address === 'https://upload.example.test/images';
        if (cmd === 'choose_folder') { window.pickedFolders = (window.pickedFolders || 0) + 1; return '/photos'; }
        if (cmd === 'workspace_roots') return ['/work', '/work/' + 'LongPath'.repeat(35)];
        if (cmd === 'list_folders') return [{id:10,name:'Meetings',path:'/archive/meetings',description:'',classify:false}];
        if (cmd === 'image_options') return {revision:3, mode:'relative', compress:JSON.parse(localStorage.imageSettings).config.compress};
        if (cmd === 'store_note_image') {
          if (window.failImage) throw new Error('fixture upload failed');
          const bytes = new Uint8Array(args);
          if (options.headers['x-jot-name'].endsWith('.svg')) {
            window.svgUpload = new TextDecoder().decode(bytes);
            return '_assets/fixture.svg';
          }
          window.upload = {size: bytes.length, headers: options.headers,
            width: (await createImageBitmap(new Blob([bytes]))).width};
          return '_assets/fixture.png';
        }
        if (cmd === 'save_note') { window.savedImageNote = note.markdown = args.markdown; return ++note.version; }
        return native(cmd, args, options);
      };
    """)
    settings = context.new_page()
    settings.goto(url + "?view=settings")
    expect(settings.get_by_role("button", name="图片管理", exact=True)).to_be_visible()
    def open_images():
        settings.get_by_role("button", name="图片管理", exact=True).click()

    def check_help(container, name, topic):
        trigger = container.get_by_role("button", name=name, exact=True)
        expect(trigger.locator("svg.jot-icon")).to_have_attribute("viewBox", "0 0 16 16")
        expect(trigger).to_have_css("border-top-width", "0px")
        bounds = trigger.bounding_box()
        assert abs(bounds["width"] - bounds["height"]) < 1 and bounds["width"] >= 24
        trigger.press("Enter")
        popover = settings.get_by_role("dialog", name=name, exact=True)
        expect(popover.get_by_text(topic, exact=True)).to_be_visible()
        expect(trigger).to_have_attribute("aria-expanded", "true")
        settings.keyboard.press("Escape")
        expect(popover).to_have_count(0)
        expect(trigger).to_be_focused()

    open_images()
    form = settings.locator(".image-settings-form")
    save = form.get_by_role("button", name="保存设置", exact=True)
    status = form.locator(".image-save-bar [role=status]")
    expect(form.locator("#image-directory")).to_have_value("_assets")
    form.locator("#image-group").check()
    expect(status).to_have_text("有未保存的更改")
    form.get_by_role("button", name="放弃更改").click()
    expect(form.locator("#image-group")).not_to_be_checked()
    expect(save).to_be_disabled()

    directory = form.locator("#image-directory")
    expect(form.get_by_role("radio")).to_have_count(2)
    expect(form.get_by_role("group", name="默认保存方式", exact=True)).to_be_visible()
    expect(form.locator("#image-mode-local")).to_be_checked()
    expect(directory).to_be_editable()
    check_help(form, "查看默认保存方式说明", "相对路径")
    local_pill = form.locator(".image-destination-row > .image-check").first.bounding_box()
    local_radio = form.locator("#image-mode-local").bounding_box()
    http_radio = form.locator("#image-mode-http").bounding_box()
    group_check = form.locator("#image-group").bounding_box()
    assert local_radio["x"] - local_pill["x"] >= 6
    assert abs(local_radio["x"] - http_radio["x"]) < 1.5
    assert abs(local_radio["x"] - group_check["x"]) < 1.5
    expect(form.get_by_text("默认按文档位置存放（如 ![](_assets/img.png)），如需多个目录共用请在下方单独设置。", exact=True)).to_be_visible()
    create_upload = form.get_by_role("button", name="新建上传配置…", exact=True)
    create_upload.click()
    settings.get_by_role("dialog", name="新建上传配置", exact=True).get_by_role("button", name="取消").click()
    expect(form.locator("#image-mode-local")).to_be_checked()
    directory.fill("media/images")
    form.get_by_role("button", name="选择文件夹…").click()
    expect(directory).to_have_value("/photos")
    expect(form.get_by_text("默认统一存于此目录并写入 file:// 链接，如需按目录区分请在下方单独设置。", exact=True)).to_be_visible()
    layout = [directory.bounding_box(), create_upload.bounding_box()]
    form.locator("#image-mode-http").check()
    expect(directory).to_be_editable()
    assert [directory.bounding_box(), create_upload.bounding_box()] == layout
    expect(save).to_be_disabled()
    form.locator("#image-mode-local").check()
    expect(directory).to_have_value("/photos")
    form.locator("#image-mode-http").check()
    form.locator("#image-compress").check()
    assert settings.evaluate("window.pickedFolders") == 1
    assert settings.evaluate("localStorage.getItem('imageSettings')") is None

    dialog = settings.get_by_role("dialog", name="文件夹图片规则", exact=True)
    apply = dialog.get_by_role("button", name="保存", exact=True)
    add = settings.get_by_role("button", name="添加目录规则", exact=True)
    def open_folder(name):
        add.click()
        picker = settings.get_by_role("dialog", name="添加目录规则")
        picker.get_by_role("searchbox").fill(name)
        picker.get_by_role("button", name=name).first.click()
        expect(dialog.locator(".image-folder-name")).to_be_visible()

    open_folder("work")
    dialog.get_by_role("button", name="取消", exact=True).click()
    expect(settings.locator(".image-rule")).to_have_count(0)
    open_folder("work")
    expect(dialog.get_by_role("radio")).to_have_count(2)
    expect(dialog.locator("select")).to_be_hidden()
    expect(dialog.get_by_role("radio", name="存到文件夹")).to_be_checked()
    check_help(dialog, "查看文件夹图片目录说明", "路径基准")
    relative = dialog.locator("#folder-image-directory")
    expect(dialog.get_by_role("textbox", name="图片目录", exact=True)).to_be_visible()
    for invalid in ("", "C:/assets"):
        relative.fill(invalid)
        expect(apply).to_be_disabled()
        expect(relative).to_have_attribute("aria-invalid", "true")
    relative.fill("/photos")
    routing = dialog.locator(".image-preview")
    expect(routing.locator("dt")).to_have_text(["保存位置", "引用示例"])
    expect(routing.locator("dd")).to_have_text(["/photos", "![](file:///photos/diagram.png)"])
    relative.fill("../assets")
    expect(dialog.get_by_text("相对路径生成相对链接，绝对路径生成 file:// 链接。", exact=True)).to_be_visible()
    expect(routing.locator("dt")).to_have_text(["保存位置", "当前目录引用", "两级子目录引用"])
    expect(routing.locator("dd")).to_have_text(["/assets", "![](../assets/diagram.png)", "![](../../../assets/diagram.png)"])
    expect(dialog.get_by_text("示例文档", exact=False)).to_have_count(0)
    apply.click()
    expect(dialog).to_have_count(0)
    first = settings.get_by_role("button", name="编辑 work 的图片规则", exact=True)
    expect(first).to_be_focused()
    persisted = settings.evaluate("JSON.parse(localStorage.imageSettings).config")
    assert persisted["rules"][0]["directory"] == "${ruleDir}/../assets"
    assert persisted["defaultMode"] == "relative" and not persisted["compress"]
    expect(form.locator("#image-mode-http")).to_be_checked()
    expect(form.locator("#image-compress")).to_be_checked()

    open_folder("Meetings")
    dialog.get_by_role("radio", name="上传到图床").check()
    expect(apply).to_be_disabled()
    dialog.get_by_role("button", name="新建上传配置…").click()
    expect(dialog).to_have_count(0)
    editor = settings.get_by_role("dialog", name="新建上传配置", exact=True)
    editor.locator("#image-name").fill("团队图床")
    editor.locator("#image-endpoint").fill("https://upload.example.test/images")
    editor.locator("#image-bearer").check()
    expect(editor.get_by_text("此服务已配置密钥。")).to_be_visible()
    editor.locator("#image-pointer").fill("/data/url")
    field = editor.locator("#image-field").bounding_box()
    pointer = editor.locator("#image-pointer").bounding_box()
    assert abs(field["x"] - pointer["x"]) < 2 and abs(field["width"] - pointer["width"]) < 2
    preview = editor.locator(".image-upload-preview")
    expect(preview).to_contain_text("POST https://upload.example.test/images")
    expect(preview).to_contain_text("multipart/form-data")
    expect(preview).to_contain_text("/data/url")
    expect(preview).to_contain_text("临时凭证")
    expect(editor.locator("#image-method")).to_have_css("appearance", "none")
    settings.set_viewport_size({"width": 680, "height": 510})
    editor.locator(".image-upload-body").evaluate("pane => { pane.scrollTop = pane.scrollHeight; }")
    expect(editor.get_by_role("heading", name="新建上传配置")).to_be_in_viewport()
    expect(preview.get_by_text("Markdown 引用示例", exact=True)).to_be_in_viewport()
    expect(editor.get_by_role("button", name="保存", exact=True)).to_be_in_viewport()
    editor.get_by_role("button", name="保存", exact=True).click()
    expect(editor).to_have_count(0)
    settings.get_by_role("button", name="继续编辑图片规则…").click()
    expect(dialog.get_by_role("radio", name="上传到图床")).to_be_checked()
    expect(routing.locator("dd")).to_have_text(["团队图床", "网络图片链接"])
    apply.click()
    expect(dialog).to_have_count(0)
    create_upload.click()
    editor.locator("#image-name").fill("项目对象存储")
    editor.locator("#image-method").select_option("put")
    editor.locator("#image-endpoint").fill("https://upload.example.test/assets/{filename}")
    editor.locator("#image-public-url").fill("https://cdn.example.test/pictures/{filename}")
    expect(preview).to_contain_text("PUT https://upload.example.test/assets/example.png")
    expect(preview).to_contain_text("image/png")
    expect(preview).to_contain_text("https://cdn.example.test/pictures/example.png")
    editor.get_by_role("button", name="保存", exact=True).click()
    expect(editor).to_have_count(0)
    form.locator("#image-default-upload").select_option(label="团队图床")
    profile_picker = form.locator("#image-default-upload").bounding_box()
    upload_button = form.get_by_role("button", name="编辑上传配置…", exact=True).bounding_box()
    assert abs(profile_picker["y"] - upload_button["y"]) < 2
    assert abs(profile_picker["height"] - upload_button["height"]) < 2
    form.get_by_role("button", name="编辑上传配置…", exact=True).click()
    profile_editor = settings.get_by_role("dialog", name="编辑上传配置", exact=True)
    expect(profile_editor.locator("#image-name")).to_have_value("团队图床")
    profile_editor.get_by_role("button", name="取消").click()
    directory.fill("media/screenshots")
    save.click()
    expect(status).to_have_text("已保存")
    settings.get_by_role("button", name="编辑 meetings 的图片规则", exact=True).click()
    dialog.locator("#folder-image-upload").select_option(label="项目对象存储")
    expect(routing.locator("dt")).to_have_text(["上传配置", "引用示例"])
    expect(routing.locator("dd")).to_have_text(["项目对象存储", "![](https://cdn.example.test/pictures/diagram.png)"])
    apply.click()
    expect(dialog).to_have_count(0)
    persisted = settings.evaluate("JSON.parse(localStorage.imageSettings).config")
    assert len(persisted["uploads"]) == 2
    assert persisted["defaultUpload"] != persisted["rules"][1]["uploadProfile"]
    assert persisted["directory"] == "/older-photos" and persisted["localDirectoryAbsolute"] is False

    settings.reload()
    open_images()
    expect(form.locator("#image-mode-http")).to_be_checked()
    expect(form.locator("#image-compress")).to_be_checked()
    expect(directory).to_have_value("media/screenshots")
    first.click()
    expect(relative).to_have_value("../assets")
    for preset in ("default", "material"):
        settings.evaluate("""async themePreset => testEvent('desktop:appearance-changed',
          {...await __TAURI_INTERNALS__.invoke('read_appearance'), themePreset, mode:'dark', baseSize:18})""", preset)
        settings.set_viewport_size({"width": 475, "height": 510})
        assert dialog.evaluate("dialog => dialog.scrollWidth <= dialog.clientWidth + 1")
        assert apply.bounding_box()["y"] + apply.bounding_box()["height"] <= 510
    dialog.get_by_role("button", name="取消", exact=True).click()
    settings.get_by_role("button", name="移除 work 的图片规则", exact=True).click()
    settings.get_by_role("dialog").get_by_role("button", name="移除规则", exact=True).click()
    expect(first).to_have_count(0)
    assert [r["path"] for r in settings.evaluate("JSON.parse(localStorage.imageSettings).config.rules")] == ["/archive/meetings"]

    page = context.new_page()
    page.goto(url)
    pixels = BytesIO()
    Image.new("RGB", (241, 128), "teal").save(pixels, format="PNG", compress_level=0)
    data = pixels.getvalue()
    page.route("**/fixture.png", lambda r: r.fulfill(body=data, content_type="image/png"))

    def select_image(*, keyboard=False, filename="test.png", mime="image/png", payload=data):
        page.locator('[data-jot-toolbar-command="toolbar.open-image"]').click()
        button = page.get_by_role("button", name="选择本地图片…")
        with page.expect_file_chooser() as chooser:
            if keyboard:
                button.press("Enter")
            else:
                button.click()
        chooser.value.set_files({"name": filename, "mimeType": mime, "buffer": payload})

    content = page.locator(".cm-content")
    content.focus()
    select_image()
    page.wait_for_function("window.savedImageNote?.includes('_assets/fixture.png')")
    upload = page.evaluate("window.upload")
    assert upload["width"] == 241 and 0 < upload["size"] < len(data)
    assert upload["headers"]["x-jot-revision"] == "3" and upload["headers"]["x-jot-note"] == "1"
    page.evaluate("window.priorVersion = window.savedImageNote; window.failImage = true")
    select_image(keyboard=True)
    expect(page.get_by_text("fixture upload failed", exact=True)).to_be_visible()
    assert page.evaluate("window.priorVersion === window.savedImageNote")
    svg = b'<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16" fill="teal"/></svg>'
    page.route("**/fixture.svg", lambda r: r.fulfill(body=svg, content_type="image/svg+xml"))
    page.evaluate("window.failImage = false")
    select_image(filename="test.svg", mime="image/svg+xml", payload=svg)
    page.wait_for_function("window.savedImageNote?.includes('_assets/fixture.svg')")
    assert page.evaluate("window.svgUpload") == svg.decode("utf-8")
    page.evaluate("document.querySelector('.cm-content').cmTile.root.view.dispatch({selection:{anchor:0}})")
    page.wait_for_function("""() => [...document.images].some(image =>
      image.src.endsWith('/fixture.svg') && image.complete && image.naturalWidth > 0
      && Math.abs(image.naturalWidth / image.naturalHeight - 2) < .01)""")
    context.close()
    print("Image copy, settings, PNG compression, original SVG and save failure all passed.")
