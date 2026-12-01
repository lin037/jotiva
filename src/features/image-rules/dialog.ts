import { folders, imageSettings, showSettings, type ImageRule, type NoteId } from "../../api";
import { displayPath } from "../../desktop/platform";
import { bindLabel, localized, message, t, type Label } from "../../i18n";
import { button, element } from "../../ui/dom";
import { confirmDialog } from "../../ui/feedback";
import {
  defaultImageDirectory, folderRulePath, imageChoice, imageChoices, imageDirectoryField, imageField,
  imageFolderName, imageInput, imageModeName, imagePath, imagePreview, ruleFolder, ruleSummary,
  type ImageChoice,
} from "./controls";
import "../../styles/dialog.css";

type Snapshot = Awaited<ReturnType<typeof imageSettings.read>>;
type FolderChoice = { path: string; title: Label };
type FolderGroup = { title?: Label; items: FolderChoice[] };

export function pickRuleFolder(title: Label, groups: FolderGroup[], browse = false): Promise<string | undefined> {
  return new Promise(resolve => {
    const dialog = element("dialog", "sheet jot-dialog image-folder-picker");
    const search = imageInput("image-folder-search", "search");
    bindLabel(dialog, "aria-label", title);
    bindLabel(search, "placeholder", localized("搜索文件夹…"));
    bindLabel(search, "aria-label", localized("搜索文件夹…"));
    const results = element("div", "image-folder-results");
    const footer = element("div", "sheet-actions");
    let selected: string | undefined;
    function choose(path: string) {
      selected = path;
      dialog.close();
    }
    if (browse) footer.append(button(localized("选择其他文件夹…"), async () => {
      const path = await folders.choose();
      if (path && dialog.open) choose(path);
    }));
    footer.append(button(localized("取消"), () => dialog.close()));
    function draw() {
      const query = search.value.trim().toLocaleLowerCase();
      results.replaceChildren();
      for (const group of groups) {
        const items = group.items.filter(({ title, path }) =>
          ((typeof title === "string" ? title : title()) + " " + path).toLocaleLowerCase().includes(query));
        if (!items.length) continue;
        if (group.title) results.append(element("h3", "image-folder-group", group.title));
        for (const { title, path } of items) {
          const row = button(title, () => choose(path), "image-folder-choice");
          row.append(element("small", "image-help muted", displayPath(path)));
          results.append(row);
        }
      }
      if (!results.childElementCount) results.append(element("p", "image-help muted", localized("没有匹配的文件夹")));
    }
    search.oninput = draw;
    search.onkeydown = event => {
      if (event.isComposing || !["ArrowDown", "Enter"].includes(event.key)) return;
      event.preventDefault();
      const first = results.querySelector("button");
      if (event.key === "Enter") first?.click();
      else first?.focus();
    };
    dialog.append(element("h2", undefined, title), search, results, footer);
    dialog.addEventListener("close", () => { dialog.remove(); resolve(selected); }, { once: true });
    document.body.append(dialog);
    draw();
    dialog.showModal();
    search.focus();
  });
}

export function confirmRemoveImageRule(name: string, inherited?: string) {
  return confirmDialog(t("移除「{name}」的图片规则？", { name }), t("移除规则"), {
    detail: inherited ? t("移除后将继承「{name}」的规则。", { name: inherited }) : t("移除后将使用全局默认。"),
  });
}

interface RuleDialogOptions {
  id?: NoteId;
  initial?: ImageRule;
  onSaved?: (view: Snapshot) => void;
  configureUpload?: (draft: ImageRule) => void;
  focusAfterClose?: () => void;
}

export async function manageFolderImages(path: string, origin: HTMLElement, options: RuleDialogOptions = {}) {
  if (document.querySelector(".image-folder-dialog[open]")) return;
  const dialog = element("dialog", "sheet jot-dialog sheet-with-scroll-body image-folder-dialog");
  const form = element("form");
  form.noValidate = true;
  const title = element("h2", undefined, localized("文件夹图片规则"));
  title.id = "image-folder-dialog-title";
  dialog.setAttribute("aria-labelledby", title.id);

  const name = element("strong", "image-folder-name");
  const context = element("p", "image-help muted");
  const header = element("header", "image-dialog-header");
  const copy = button(localized("复制已有规则…"), async () => {
    const path = await pickRuleFolder(localized("复制已有规则…"), [{
      items: others().map(rule => ({ path: rule.path, title: imageFolderName(rule.path) })),
    }]);
    const original = others().find(rule => rule.path === path);
    if (original && dialog.open) setDraft(original);
  }, "image-plain-action");
  const identity = element("div");
  identity.append(name, context);
  header.append(identity, copy);

  const choices = imageChoices("folder-image-mode", localized("图片保存方式"), value => {
    selected = value;
    render();
  });
  const directory = imageDirectoryField("folder-image-directory", render);
  const upload = element("select");
  upload.id = "folder-image-upload";
  const configure = button(localized("新建上传配置…"), async () => {
    if (options.configureUpload) {
      options.configureUpload(draft());
      dialog.close("configure");
    } else await showSettings({ section: "imageUpload" });
  });
  const uploadField = imageField(localized("上传配置"), upload, undefined, configure);
  const fields = element("div", "image-fields");
  const fieldError = element("p", "image-error");
  fieldError.id = "folder-image-field-error";
  fieldError.setAttribute("role", "status");
  fields.append(directory.row, uploadField, fieldError);
  const preview = imagePreview();
  const body = element("div", "sheet-scroll-body image-dialog-body");
  body.append(header, choices.group, fields, preview.node);
  const error = element("p", "image-error");
  error.setAttribute("role", "alert");
  const actions = element("div", "sheet-actions");
  const remove = button(localized("移除规则"), async () => {
    const inherited = snapshot.folder?.inheritedRule;
    if (await confirmRemoveImageRule(name.textContent || "", inherited && imageFolderName(inherited.path) || undefined))
      await persist(null);
  }, "image-plain-action image-remove-rule");
  const cancel = button(localized("取消"), () => dialog.close());
  const reload = button(localized("重新载入"), () => load(true));
  const save = element("button", "primary", localized("保存"));
  save.type = "submit";
  const primaryActions = element("div", "image-dialog-primary");
  primaryActions.append(reload, cancel, save);
  actions.append(remove, primaryActions);
  form.append(title, body, error, actions);
  dialog.append(form);

  let snapshot: Snapshot;
  let selected: ImageChoice = "local";
  let originalStorage: { rule: ImageRule; path: string } | undefined;
  let uploadId: string | undefined;
  let loading = true;
  let saving = false;
  let stale = false;
  let valid = false;
  let closing = false;
  let inboxPath: string | undefined;
  let serial = 0;
  let readSerial = 0;
  let timer: ReturnType<typeof setTimeout>;
  const own = () => snapshot.folder?.effectiveRule?.path === path ? snapshot.folder.effectiveRule : null;
  const others = () => snapshot.config.rules.filter(rule => rule.path !== path);
  function draft(): ImageRule {
    if (selected === "http") return { path, mode: "http", directory: "", subfolder: "", uploadProfile: uploadId };
    if (originalStorage && imagePath(directory.input.value).path === originalStorage.path) {
      return { ...originalStorage.rule, path };
    }
    return { path, mode: "fixed", directory: folderRulePath(directory.input.value), subfolder: "" };
  }

  function setDraft(rule?: ImageRule | null) {
    selected = rule ? imageChoice(rule.mode) : "local";
    directory.input.value = rule && rule.mode !== "http" ? ruleFolder(rule, snapshot.config) : defaultImageDirectory(snapshot.config);
    originalStorage = rule && rule.mode !== "http" ? { rule, path: imagePath(directory.input.value).path } : undefined;
    uploadId = rule?.uploadProfile ?? undefined;
    render();
  }

  function showError(text: string, fieldValidation = false) {
    error.textContent = fieldValidation ? "" : text;
    fieldError.textContent = fieldValidation ? text : "";
    const input = selected === "local" ? directory.input : upload;
    if (fieldValidation && text) {
      input.setAttribute("aria-invalid", "true");
      input.setAttribute("aria-errormessage", fieldError.id);
    } else {
      input.removeAttribute("aria-invalid");
      input.removeAttribute("aria-errormessage");
    }
  }

  function render() {
    bindLabel(name, "text", () => path === inboxPath ? t("收件箱") : imageFolderName(path));
    name.title = displayPath(path);
    const effective = snapshot.folder?.effectiveRule;
    bindLabel(context, "text", () => {
      if (own()) return t("此文件夹有独立规则");
      const description = effective ? ruleSummary(effective, snapshot.config) : imageModeName[imageChoice(snapshot.config.defaultMode)]();
      return effective
        ? t("继承自 {name} · {location}", { name: imageFolderName(effective.path), location: description })
        : t("使用全局默认 · {location}", { location: description });
    });
    choices.select(selected);
    copy.hidden = !others().length;
    remove.hidden = !own();
    directory.row.hidden = selected !== "local";
    uploadField.hidden = selected !== "http";
    upload.value = uploadId ?? "";
    const input = imagePath(directory.input.value);
    const followsDocuments = originalStorage?.rule.mode === "relative" && originalStorage.path === input.path;
    bindLabel(directory.help, "text", () => {
      if (input.absolute) return t("绝对路径直接指向指定文件夹。");
      const folder = name.textContent || imageFolderName(path);
      return followsDocuments
        ? t("这条规则从每篇文档所在的文件夹算起。修改路径后会从「{name}」算起。", { name: folder })
        : t("图片存放目录以「{name}」为起点。../assets 指该文件夹旁边的 assets。", { name: folder });
    });
    preview.node.hidden = true;
    valid = false;
    syncActions();
    clearTimeout(timer);
    const turn = ++serial;
    if (stale) return;
    showError("");
    const value = draft();
    if (selected === "http" && !snapshot.config.uploads.some(profile => profile.id === (uploadId ?? snapshot.config.defaultUpload))) return;
    if (selected === "local") {
      if (!input.path) { showError(t("请输入图片目录。"), true); return; }
      if ((!input.absolute && (input.path.startsWith("/") || input.path.includes(":"))) || /[\x00-\x1f\x7f]/u.test(input.path)) {
        showError(t("请输入有效的图片目录。"), true);
        return;
      }
    }
    timer = setTimeout(async () => {
      try {
        const result = await imageSettings.preview(path, value, options.id);
        if (turn !== serial || !dialog.open) return;
        const uploading = value.mode === "http";
        const reference = uploading ? "网络链接"
          : result.link?.startsWith("file:") ? "本机文件链接" : "Markdown 相对链接";
        const rows: [Label, Label][] = [];
        if (result.location !== null) {
          rows.push(uploading ? [localized("上传配置"), result.location]
            : [localized("绝对路径"), displayPath(result.location)]);
        }
        rows.push([localized("引用方式"), localized(reference)]);
        preview.set(rows);
        preview.node.hidden = false;
        valid = true;
      } catch (reason) {
        if (turn === serial && dialog.open) {
          showError(message(String(reason)), true);
        }
      }
      syncActions();
    }, 120);
  }

  function drawUploadOptions() {
    const defaultUpload = snapshot.config.uploads.find(profile => profile.id === snapshot.config.defaultUpload);
    const defaultOption = element("option", undefined, defaultUpload
      ? () => t("默认 · {name}", { name: defaultUpload.name }) : localized("选择上传配置"));
    defaultOption.value = "";
    upload.replaceChildren(defaultOption, ...snapshot.config.uploads.map(profile => {
      const option = element("option", undefined, profile.name);
      option.value = profile.id;
      return option;
    }));
    upload.hidden = !snapshot.config.uploads.length;
    uploadField.querySelector("label")!.hidden = upload.hidden;
    configure.classList.toggle("image-full-row", upload.hidden);
  }

  function syncActions() {
    body.inert = loading || saving || stale;
    save.disabled = loading || saving || stale || !valid;
    reload.hidden = !stale;
    reload.disabled = loading || saving;
    cancel.disabled = saving;
  }

  async function load(reset = false) {
    const turn = ++readSerial;
    if (!snapshot || reset) loading = true;
    syncActions();
    try {
      const [next, inbox] = await Promise.all([imageSettings.read(path),
        inboxPath ?? folders.inbox().catch(() => undefined)]);
      if (!dialog.open || turn !== readSerial || saving) return;
      inboxPath = inbox;
      if (!next.folder) throw Error(t("无法读取文件夹的图片设置。"));
      if (!reset && snapshot && next.revision === snapshot.revision) return;
      if (!reset && snapshot && JSON.stringify(next.folder) !== JSON.stringify(snapshot.folder)) {
        stale = true;
        showError(t("图片设置已在别处更新，请重新载入后再保存。"));
        return;
      }
      path = next.folder.path;
      snapshot = next;
      drawUploadOptions();
      stale = false;
      if (reset) setDraft(own());
      else if (loading) setDraft(options.initial ?? own());
      else render();
    } catch (reason) {
      stale = true;
      showError(message(String(reason)));
    } finally {
      if (turn === readSerial) { loading = false; syncActions(); }
    }
  }

  async function persist(rule: ImageRule | null) {
    if (loading || saving || stale) return;
    saving = true;
    syncActions();
    showError("");
    try {
      const view = await imageSettings.saveFolder(path, rule, snapshot.revision);
      options.onSaved?.(view);
      dialog.close("saved");
    } catch (reason) {
      const latest = await imageSettings.read(path).catch(() => undefined);
      stale = latest !== undefined && latest.revision !== snapshot.revision;
      showError(message(String(reason)));
    } finally {
      saving = false;
      syncActions();
    }
  }

  const refresh = () => { if (dialog.open && !closing && !saving && !loading && !stale) void load(); };
  upload.onchange = () => { uploadId = upload.value || undefined; render(); };
  form.onsubmit = event => { event.preventDefault(); if (valid) void persist(draft()); };
  dialog.addEventListener("cancel", event => { if (saving) event.preventDefault(); });
  dialog.addEventListener("close", () => {
    closing = true;
    clearTimeout(timer);
    window.removeEventListener("focus", refresh);
    dialog.remove();
    if (dialog.returnValue === "configure") return;
    requestAnimationFrame(() => {
      if (options.focusAfterClose) options.focusAfterClose();
      else origin.focus({ preventScroll: true });
    });
  }, { once: true });
  window.addEventListener("focus", refresh);
  document.body.append(dialog);
  dialog.showModal();
  await load();
  if (dialog.open && !stale) {
    (choices.group.querySelector<HTMLInputElement>("input:checked") ?? choices.group.querySelector("input"))?.focus();
  }
}
