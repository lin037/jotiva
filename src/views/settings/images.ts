import { helpTip, withHelp } from "../../ui/help-tip";
import * as api from "../../api";
import { folders, imageSettings, type ImageConfig, type ImageUploadProfile } from "../../api";
import { displayPath } from "../../desktop/platform";
import { bindLabel, localized, message, t } from "../../i18n";
import { iconButton } from "../../ui/chrome";
import { button, element, report } from "../../ui/dom";
import {
  defaultImageDirectory, imageCheck, imageChoices, imageFolderLabel, imageFolderName,
  imageChoice, imageDirectoryField, imageField, imageInput, imagePath, ruleSummary,
  type ImageChoice,
} from "../../features/image-rules/controls";
import { confirmRemoveImageRule, manageFolderImages, pickRuleFolder } from "../../features/image-rules/dialog";
import { confirmDialog } from "../../ui/feedback";
import { editImageUpload } from "./image-upload";

type Snapshot = Awaited<ReturnType<typeof imageSettings.read>>;
const globalValues = ({ rules: _rules, uploads: _uploads, ...defaults }: ImageConfig) => JSON.stringify(defaults);

export function mountImageSettings(page: HTMLElement) {
  const form = element("form", "image-settings-form");
  form.noValidate = true;
  form.hidden = true;
  const content = element("div");
  const defaults = element("section", "settings-group image-settings-defaults");
  const directory = imageDirectoryField("image-directory", applyDestination);
  directory.row.classList.add("image-directory-settings");
  const pathHelp = element("div", "image-directory-help");
  pathHelp.append(directory.help);
  directory.row.append(pathHelp);
  const grouping = imageInput("image-group", "checkbox");
  grouping.onchange = () => { draft.groupByDocument = grouping.checked; changed(); };
  const compress = imageInput("image-compress", "checkbox");
  compress.onchange = () => { draft.compress = compress.checked; changed(); };
  const processing = element("div", "image-processing");
  processing.append(
    withHelp(imageCheck(localized("按文档名称自动建子文件夹"), grouping),
      helpTip(localized("查看图片子文件夹说明"), localized("如 _assets/文档名/img.png，仅本地保存生效。"))),
    withHelp(imageCheck(localized("自动压缩静态图片"), compress),
      helpTip(localized("查看图片压缩说明"), localized("压缩静态 PNG/JPEG 体积，保持原尺寸，不处理动图。"))),
  );
  const uploadPanel = element("section", "image-upload-panel");
  uploadPanel.hidden = true;
  uploadPanel.id = "image-upload-panel";
  const defaultUpload = element("select");
  defaultUpload.id = "image-default-upload";
  defaultUpload.onchange = () => {
    draft.defaultUpload = defaultUpload.value || null;
    drawUploadAction();
    changed();
  };
  const addUpload = button(localized("新建上传配置…"), () => newUpload());
  const editDefaultUpload = button(localized("编辑上传配置…"), () => {
    const profile = saved.config.uploads.find(item => item.id === draft.defaultUpload);
    if (profile) openUpload(profile, editDefaultUpload);
    else return newUpload(editDefaultUpload);
  });
  const uploadControls = imageField(localized("默认上传配置"), defaultUpload, undefined, editDefaultUpload);
  const uploadRows = element("div", "image-rule-list");
  const uploadStatus = element("p", "image-help muted");
  uploadStatus.setAttribute("role", "status");
  const uploadHeading = element("header", "image-list-heading");
  uploadHeading.append(element("h2", "image-section-title", localized("上传配置")), addUpload);
  uploadPanel.append(uploadHeading, uploadRows, uploadStatus);
  const defaultHelpTip = helpTip(localized("查看默认保存方式说明"), () => [
    [localized("相对路径"), localized("如 _assets：图片保存在每篇文档同级目录，写作 ![](_assets/img.png)。")],
    [localized("绝对路径"), localized("如 /Users/…/assets：所有文档统一存到此目录，写作 ![](file:///…/img.png)。")],
    [localized("按目录共用"), localized("如需某个文件夹及其子文件夹共用同一图片目录，请在下方「按目录单独设置」中添加规则。")],
  ]);
  const choices = imageChoices("image-mode", localized("默认保存方式"), value => {
    destination = value;
    applyDestination();
  }, { local: directory.row, http: uploadControls }, defaultHelpTip);
  defaults.append(choices.group, uploadPanel, processing);

  const status = element("p", "image-help");
  status.setAttribute("role", "status");
  const error = element("p", "image-error");
  error.setAttribute("role", "alert");
  const discard = button(localized("放弃更改"), async () => {
    await load(true);
  });
  const save = element("button", "primary", localized("保存设置"));
  save.type = "submit";
  const actions = element("div", "image-button-row");
  actions.append(discard, save);
  const footer = element("div", "image-save-bar");
  footer.append(error, status, actions);
  content.append(defaults);
  form.append(content, footer);

  const rules = element("section", "settings-group image-rule-settings");
  rules.hidden = true;
  const ruleRows = element("div", "image-rule-list");
  const ruleButtons = new Map<string, HTMLButtonElement>();
  const ruleFeedback = element("p", "image-help muted");
  ruleFeedback.setAttribute("role", "status");
  const newRule = button(localized("添加目录规则"), async () => {
    const path = await pickRuleFolder(localized("添加目录规则"), folderGroups, true);
    if (path) await editRule(path, newRule);
    else newRule.focus();
  });
  let pendingUpload: { path: string; draft: api.ImageRule } | undefined;
  const resume = button(localized("继续编辑图片规则…"), async () => {
    if (pendingUpload) await editRule(pendingUpload.path, resume, pendingUpload.draft);
  });
  resume.hidden = true;
  uploadControls.append(resume);
  const ruleHeading = element("header", "image-list-heading");
  ruleHeading.append(withHelp(element("h2", "image-section-title", localized("按目录单独设置")),
    helpTip(localized("查看目录规则说明"), localized("子文件夹沿用上级的图片规则。若多个上级都有规则，使用最近的一条。没有匹配规则时使用默认保存方式。"))), newRule);
  rules.append(ruleHeading, ruleRows, ruleFeedback);
  page.append(form, rules);

  let saved: Snapshot;
  let draft: ImageConfig;
  let destination: ImageChoice;
  let remoteUpdate = false;
  let saving = false;
  let loadNumber = 0;
  let inboxPath = "";
  let folderGroups: Parameters<typeof pickRuleFolder>[1] = [];
  const dirty = () => globalValues(draft) !== globalValues(saved.config);
  const folderName = (path: string) => path === inboxPath ? t("收件箱") : imageFolderName(path);

  function applyDestination() {
    const { path, absolute } = imagePath(directory.input.value);
    draft.subfolder = saved.config.subfolder;
    draft.directory = saved.config.directory;
    if (absolute) {
      if (path !== imagePath(displayPath(draft.directory)).path) draft.directory = path;
    } else {
      draft.subfolder = path;
    }
    draft.defaultMode = destination === "http" ? "http" : absolute ? "fixed" : "relative";
    if (destination === "http") draft.localDirectoryAbsolute = absolute;
    else delete draft.localDirectoryAbsolute;
    drawDirectoryHelp();
    changed();
  }

  function drawDirectoryHelp() {
    const { path, absolute } = imagePath(directory.input.value);
    bindLabel(directory.help, "text", () => absolute
      ? t("写入 file:// 绝对链接。")
      : t("写入相对链接，如 ![]({folder}/img.png)。", { folder: path || "_assets" }));
  }

  function changed(feedback = false) {
    const unsaved = dirty();
    save.disabled = saving || !unsaved || remoteUpdate
      || !directory.input.value.trim()
      || (destination === "http" && !draft.defaultUpload);
    discard.hidden = !unsaved && !remoteUpdate;
    discard.disabled = saving;
    footer.toggleAttribute("data-dirty", unsaved);
    bindLabel(status, "text", remoteUpdate ? localized("图片设置已在别处更新，放弃当前更改可载入新设置。")
      : feedback ? localized("已保存") : unsaved ? localized("有未保存的更改") : "");
  }

  function drawRules() {
    ruleButtons.clear();
    if (!saved.config.rules.length) {
      ruleRows.replaceChildren(element("p", "image-help muted image-empty-rules", localized("尚无文件夹规则，当前使用默认设置。")));
      return;
    }
    ruleRows.replaceChildren(...saved.config.rules.map(rule => {
      const row = element("div", "image-rule");
      const edit = button("", () => editRule(rule.path, edit), "image-rule-edit");
      ruleButtons.set(rule.path, edit);
      const name = () => folderName(rule.path);
      edit.append(imageFolderLabel(rule.path, name), element("span", "image-help muted", () => ruleSummary(rule, saved.config)));
      edit.title = displayPath(rule.path);
      bindLabel(edit, "aria-label", () => t("编辑 {name} 的图片规则", { name: name() }));
      const remove = iconButton("close", () => t("移除 {name} 的图片规则", { name: name() }), localized("移除规则"), async () => {
        remove.disabled = true;
        ruleFeedback.textContent = "";
        try {
          const current = await imageSettings.read(rule.path);
          const inherited = current.folder?.inheritedRule;
          if (!await confirmRemoveImageRule(name(), inherited ? folderName(inherited.path) : undefined)) return;
          acceptRule(await imageSettings.saveFolder(rule.path, null, current.revision));
          newRule.focus();
        } catch (reason) {
          ruleFeedback.textContent = message(String(reason));
          void load().catch(report);
        } finally { remove.disabled = false; }
      });
      row.append(edit, remove);
      return row;
    }));
  }

  function drawUploadAction() {
    editDefaultUpload.hidden = !defaultUpload.hidden && !draft.defaultUpload;
    editDefaultUpload.classList.toggle("image-full-row", Boolean(defaultUpload.hidden));
    bindLabel(editDefaultUpload, "text", localized(defaultUpload.hidden ? "新建上传配置…" : "编辑上传配置…"));
  }

  function drawUploads() {
    const option = element("option", undefined, localized("选择上传配置"));
    option.value = "";
    defaultUpload.replaceChildren(option, ...saved.config.uploads.map(profile => {
      const item = element("option", undefined, profile.name);
      item.value = profile.id;
      return item;
    }));
    defaultUpload.value = draft.defaultUpload ?? "";
    defaultUpload.hidden = !saved.config.uploads.length;
    drawUploadAction();
    uploadRows.replaceChildren(...saved.config.uploads.map(profile => {
      const row = element("div", "image-rule");
      const edit = button("", () => openUpload(profile, edit), "image-rule-edit");
      edit.append(element("strong", undefined, profile.name), element("small", "image-help muted",
        profile.method === "put" ? "PUT" : "POST · multipart/form-data"));
      const remove = iconButton("close", () => t("移除上传配置「{name}」", { name: profile.name }), localized("移除"),
        async () => {
          if (!await confirmDialog(t("移除上传配置「{name}」？", { name: profile.name }), t("移除"))) return;
          try {
            const view = await imageSettings.saveUpload(profile.id, null, saved.revision);
            if (view.config.defaultUpload !== saved.config.defaultUpload) {
              if (draft.defaultUpload === profile.id) draft.defaultUpload = view.config.defaultUpload;
              saved.config.defaultUpload = view.config.defaultUpload;
            }
            accept(view);
            addUpload.focus();
          } catch (reason) { uploadStatus.textContent = message(String(reason)); }
        });
      row.append(edit, remove);
      return row;
    }));
    uploadPanel.hidden = !saved.config.uploads.length;
  }

  function openUpload(profile: ImageUploadProfile | undefined, origin: HTMLElement) {
    uploadStatus.textContent = "";
    const existing = new Set(saved.config.uploads.map(item => item.id));
    editImageUpload(profile, saved.revision, view => {
      accept(view);
      const created = view.config.uploads.find(item => !existing.has(item.id));
      if (created && pendingUpload) pendingUpload.draft.uploadProfile = created.id;
      bindLabel(uploadStatus, "text", localized("已保存"));
      if (pendingUpload) requestAnimationFrame(() => resume.focus({ preventScroll: true }));
    }, origin);
  }

  async function newUpload(origin?: HTMLElement) {
    if (!saved) await load();
    if (!saved) return;
    openUpload(undefined, origin ?? (uploadPanel.hidden ? editDefaultUpload : addUpload));
  }

  function editRule(path: string, origin: HTMLElement, initial?: api.ImageRule) {
    return manageFolderImages(path, origin, {
      initial,
      onSaved: view => {
        pendingUpload = undefined;
        resume.hidden = true;
        acceptRule(view);
      },
      configureUpload: draft => {
        pendingUpload = { path, draft };
        resume.hidden = false;
        // Open after the rule dialog has closed and left the top layer.
        requestAnimationFrame(() => { void newUpload().catch(report); });
      },
      focusAfterClose: () => (ruleButtons.get(path) ?? (origin.isConnected ? origin : newRule)).focus({ preventScroll: true }),
    });
  }

  function acceptRule(value: Snapshot) {
    accept(value);
    bindLabel(ruleFeedback, "text", localized("规则已保存"));
  }

  function setDraft(value: Snapshot, feedback = false) {
    saved = value;
    draft = structuredClone(value.config);
    remoteUpdate = false;
    destination = imageChoice(draft.defaultMode);
    choices.select(destination);
    directory.input.value = defaultImageDirectory(draft);
    drawDirectoryHelp();
    grouping.checked = draft.groupByDocument;
    compress.checked = draft.compress;
    error.textContent = "";
    form.hidden = rules.hidden = uploadPanel.hidden = false;
    drawRules();
    drawUploads();
    changed(feedback);
  }

  function accept(value: Snapshot, discardChanges = false) {
    if (saved && value.revision < saved.revision) return;
    if (discardChanges || !saved || !dirty()) {
      setDraft(value);
    } else if (globalValues(saved.config) === globalValues(value.config)) {
      saved = value;
      draft.rules = value.config.rules;
      drawRules();
      drawUploads();
      changed();
    } else {
      remoteUpdate = true;
      saved = { ...saved, config: { ...saved.config, rules: value.config.rules, uploads: value.config.uploads } };
      drawRules();
      drawUploads();
      changed();
    }
  }

  form.addEventListener("input", () => { error.textContent = ""; });
  form.addEventListener("submit", async event => {
    event.preventDefault();
    if (!saved || saving || !dirty() || remoteUpdate) return;
    saving = content.inert = true;
    error.textContent = "";
    changed();
    try {
      setDraft(await imageSettings.save(draft, saved.revision), true);
    } catch (reason) {
      error.textContent = message(String(reason));
      const latest = await imageSettings.read().catch(() => undefined);
      if (latest && latest.revision !== saved.revision) accept(latest);
    } finally {
      saving = content.inert = false;
      changed(error.textContent === "");
    }
  });

  async function load(discardChanges = false) {
    const turn = ++loadNumber;
    const [value, roots, archives, inbox] = await Promise.all([
      imageSettings.read(), api.workspaceRoots(), folders.list(), folders.inbox(),
    ]);
    if (turn !== loadNumber || saving) return;
    inboxPath = inbox;
    const current = new Set(value.config.rules.map(rule => rule.path));
    const option = (path: string, name?: string) => ({
      path, title: () => current.has(path) ? t("{name} · 已配置", { name: name || folderName(path) }) : name || folderName(path),
    });
    folderGroups = [
      { title: localized("工作区"), items: roots.map(path => option(path)) },
      { title: localized("归档"), items: [option(inbox), ...archives.map(({ path, name }) => option(path, name))] },
    ];
    accept(value, discardChanges);
  }
  return { isDirty: () => !!saved && dirty(), discard: () => { if (saved) setDraft(saved); }, load, newUpload };
}
