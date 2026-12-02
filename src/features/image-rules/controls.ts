import { folders, imageSettings, type ImageConfig, type ImageMode, type ImageRule, type ImageUpload } from "../../api";
import { desktopPlatform, displayPath, fileName } from "../../desktop/platform";
import { bindLabel, localized, message, t, type Label } from "../../i18n";
import { icon } from "../../ui/chrome";
import { button, element } from "../../ui/dom";
import "../../styles/images.css";

export const imageModes = ["local", "http"] as const;
export type ImageChoice = typeof imageModes[number];
export const imageModeName = {
  local: localized("存到文件夹"),
  http: localized("上传到图床"),
};
const ruleToken = "${ruleDir}";
export const imageChoice = (mode: ImageMode): ImageChoice => mode === "http" ? "http" : "local";

export function imagePath(value: string) {
  const windows = desktopPlatform.pathSeparator === "\\";
  const path = windows ? value.trim().replace(/\\/g, "/") : value.trim();
  const absolute = windows ? /^(?:[a-z]:\/|\/\/[^/]+\/[^/]+)/i.test(path) : path.startsWith("/");
  return { path, absolute };
}

export function defaultImageDirectory(config: ImageConfig) {
  const absolute = config.defaultMode === "fixed"
    || (config.defaultMode === "http" && (config.localDirectoryAbsolute ?? !!config.directory));
  return absolute ? displayPath(config.directory) : config.subfolder;
}

export function ruleFolder(rule: ImageRule, config: ImageConfig) {
  if (rule.mode === "relative") return rule.subfolder || config.subfolder;
  const path = rule.directory || config.directory;
  if (path === ruleToken || path.startsWith(ruleToken + "/") || path.startsWith(ruleToken + "\\")) {
    return path.slice(ruleToken.length + 1) || ".";
  }
  return displayPath(path);
}

export function folderRulePath(value: string) {
  const { path, absolute } = imagePath(value);
  return absolute ? path : path === "." ? ruleToken : `${ruleToken}/${path}`;
}

export function ruleSummary(rule: ImageRule, config: ImageConfig) {
  if (rule.mode !== "http") return ruleFolder(rule, config) || imageModeName.local();
  return config.uploads.find(profile => profile.id === (rule.uploadProfile ?? config.defaultUpload))?.name ?? imageModeName.http();
}

export function imageChoices(name: string, label: Label, onChange: (mode: ImageChoice) => void,
  fields?: Record<ImageChoice, HTMLElement>, help?: HTMLElement,
) {
  const group = element("fieldset", "image-choice-group");
  const legend = element("legend", "image-section-title", label);
  if (help) {
    bindLabel(group, "aria-label", label);
    legend.classList.add("image-title-with-help");
    legend.append(help);
  }
  group.append(legend);
  const radios = new Map<ImageChoice, HTMLInputElement>();
  const choices = element("div", "image-choices");
  for (const mode of imageModes) {
    const input = document.createElement("input");
    input.type = "radio";
    input.id = name + "-" + mode;
    input.name = name;
    input.value = mode;
    input.addEventListener("change", () => { if (input.checked) onChange(mode); });
    const choice = imageCheck(imageModeName[mode], input);
    if (fields) {
      const row = element("div", "image-destination-row");
      row.append(choice, fields[mode]);
      choices.append(row);
    } else choices.append(choice);
    radios.set(mode, input);
  }
  group.append(choices);
  return { group, select(mode: ImageChoice) { for (const [key, input] of radios) input.checked = key === mode; } };
}

export function imageHelpTip(label: Label, entries: () => [Label, Label][]) {
  const trigger = element("button", "icon-button image-help-trigger");
  trigger.type = "button";
  trigger.append(icon("help"));
  trigger.setAttribute("aria-expanded", "false");
  trigger.setAttribute("aria-haspopup", "dialog");
  bindLabel(trigger, "aria-label", label);

  const popover = element("div", "image-help-popover");
  popover.popover = "manual";
  popover.setAttribute("role", "dialog");
  bindLabel(popover, "aria-label", label);
  const list = element("dl", "image-help-list");
  popover.append(list);

  let pinned = false;
  let openTimer: number | undefined;
  let closeTimer: number | undefined;
  const clearTimers = () => {
    window.clearTimeout(openTimer);
    window.clearTimeout(closeTimer);
    openTimer = closeTimer = undefined;
  };

  function place() {
    const anchor = trigger.getBoundingClientRect();
    const box = popover.getBoundingClientRect();
    const gap = 6;
    const x = Math.max(gap, Math.min(innerWidth - box.width - gap, anchor.left));
    const below = anchor.bottom + gap;
    const y = below + box.height + gap > innerHeight ? anchor.top - box.height - gap : below;
    popover.style.left = x + "px";
    popover.style.top = Math.max(gap, Math.min(innerHeight - box.height - gap, y)) + "px";
  }

  function show() {
    clearTimers();
    if (!trigger.isConnected) { hide(); return; }
    list.replaceChildren(...entries().flatMap(([term, detail]) => [
      element("dt", undefined, term),
      element("dd", undefined, detail),
    ]));
    const host = trigger.closest("dialog[open]") ?? document.body;
    if (popover.parentElement !== host) host.append(popover);
    if (!popover.matches(":popover-open")) {
      popover.showPopover();
      document.addEventListener("pointerdown", onOutside, true);
      document.addEventListener("keydown", onKeydown, true);
      window.addEventListener("resize", place);
      window.addEventListener("scroll", hide, true);
    }
    trigger.setAttribute("aria-expanded", "true");
    place();
  }

  function hide() {
    clearTimers();
    pinned = false;
    if (popover.matches(":popover-open")) popover.hidePopover();
    if (popover.isConnected) popover.remove();
    trigger.setAttribute("aria-expanded", "false");
    document.removeEventListener("pointerdown", onOutside, true);
    document.removeEventListener("keydown", onKeydown, true);
    window.removeEventListener("resize", place);
    window.removeEventListener("scroll", hide, true);
  }

  function onOutside(event: PointerEvent) {
    const target = event.target as Node | null;
    if (!target || (!trigger.contains(target) && !popover.contains(target))) hide();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      hide();
      trigger.focus();
    }
  }

  function scheduleClose() {
    if (pinned) return;
    clearTimers();
    closeTimer = window.setTimeout(hide, 150);
  }

  trigger.addEventListener("click", event => {
    event.preventDefault();
    event.stopPropagation();
    if (pinned && popover.matches(":popover-open")) hide();
    else { pinned = true; show(); }
  });
  trigger.addEventListener("pointerenter", event => {
    if (event.pointerType === "touch") return;
    clearTimers();
    if (!popover.matches(":popover-open")) openTimer = window.setTimeout(show, 120);
  });
  trigger.addEventListener("pointerleave", scheduleClose);
  popover.addEventListener("pointerenter", clearTimers);
  popover.addEventListener("pointerleave", scheduleClose);

  return trigger;
}

export function imageFolderName(path: string) {
  return fileName(displayPath(path)) || t("根目录");
}

export function imageFolderLabel(path: string, name?: Label) {
  const label = element("span", "image-folder-label");
  label.append(element("strong", undefined, name ?? (() => imageFolderName(path))));
  return label;
}

export function imageInput(id: string, type = "text") {
  const input = element("input");
  input.id = id;
  input.type = type;
  return input;
}

export function imageField(label: Label, input: HTMLElement, help?: Label, action?: HTMLElement) {
  const row = element("div", "image-field");
  const title = element("label", undefined, label);
  title.htmlFor = input.id;
  row.append(title);
  if (action) {
    const controls = element("div", "image-path-input");
    controls.append(input, action);
    row.append(controls);
  } else {
    row.append(input);
  }
  if (help) {
    const note = element("small", "image-help muted", help);
    note.id = input.id + "-help";
    input.setAttribute("aria-describedby", note.id);
    row.append(note);
  }
  return row;
}

export function imageDirectoryField(id: string, onChange: () => void, helpTip?: HTMLElement) {
  const input = imageInput(id);
  input.placeholder = "_assets";
  input.spellcheck = false;
  input.oninput = onChange;
  const choose = button(localized("选择文件夹…"), async () => {
    const path = await folders.choose();
    if (path && input.isConnected) { input.value = displayPath(path); onChange(); }
  });
  const help = element("small", "image-help muted");
  help.id = `${id}-help`;
  input.setAttribute("aria-describedby", help.id);
  const row = imageField(localized("图片目录"), input, undefined, choose);
  if (helpTip) {
    const title = row.querySelector("label")!;
    const heading = element("div", "image-title-with-help");
    title.replaceWith(heading);
    heading.append(title, helpTip);
  }
  row.append(help);
  return { row, input, help };
}

export function imagePreview() {
  const node = element("dl", "image-preview");
  return { node, set(rows: [Label, Label][]) {
    node.replaceChildren(...rows.flatMap(([label, value]) => [
      element("dt", undefined, label), element("dd", undefined, value),
    ]));
  } };
}

export function imageCheck(label: Label, input: HTMLInputElement, help?: Label) {
  const row = element("label", "image-check");
  const text = element("span");
  text.append(element("span", undefined, label));
  if (help) text.append(element("small", "image-help muted", help));
  row.append(input, text);
  return row;
}

export function imageUploadFields(id: string) {
  const name = imageInput(id + "-name");
  name.maxLength = 80;
  const method = element("select");
  method.id = id + "-method";
  for (const [value, label] of [["multipart", "POST · multipart/form-data"], ["put", "PUT · 图片原始字节"]] as const) {
    const option = element("option", undefined, localized(label));
    option.value = value;
    method.append(option);
  }
  const endpoint = imageInput(id + "-endpoint");
  endpoint.placeholder = "https://example.com/upload";
  endpoint.spellcheck = false;
  const publicUrl = imageInput(id + "-public-url");
  publicUrl.spellcheck = false;
  publicUrl.placeholder = "https://cdn.example.com/{filename}";
  const publicRow = imageField(localized("图片访问地址"), publicUrl, localized("地址路径必须包含 {filename}，上传后替换为实际文件名。"));
  const field = imageInput(id + "-field");
  field.placeholder = "file";
  const pointer = imageInput(id + "-pointer");
  pointer.placeholder = "/data/url";
  const bearer = imageInput(id + "-bearer", "checkbox");
  const status = element("p", "image-help muted");
  status.setAttribute("role", "status");
  const buttons = element("div", "image-button-row");
  const configure = button(localized("配置密钥…"), () => editKey("set"));
  const remove = button(localized("移除密钥"), () => editKey("remove"));
  buttons.append(configure, remove);
  const keys = element("div", "image-credential-row");
  keys.append(status, buttons);
  const credentials = element("div", "image-upload-credentials");
  credentials.append(imageCheck(localized("需要身份验证密钥（Bearer Token）"), bearer,
    localized("密钥安全保存在本机系统密码库中，修改后立即生效。")), keys);
  const parameters = element("div", "image-upload-parameters");
  parameters.append(
    imageField(localized("图片字段名（通常填 file）"), field),
    imageField(localized("返回结果中的图片链接路径"), pointer, localized('例如返回 {"data":{"url":"…"}}，填写 /data/url。')),
  );
  const node = element("div", "image-fields");
  const preview = element("div", "image-upload-example");
  const request = element("code", "image-request-url");
  const verb = element("strong", "image-request-verb");
  const addressText = element("span");
  request.append(verb, " ", addressText);
  const headers = element("code", "image-request-headers");
  const contract = element("p", "image-help muted");
  const requestDetails = element("div", "image-request-details");
  requestDetails.append(request, headers, contract);
  const result = element("code", "image-request-url");
  const resultRow = element("div", "image-example-result");
  resultRow.append(element("span", "image-help muted", localized("Markdown 引用示例")), result);
  preview.append(requestDetails, resultRow);
  const endpointHint = localized("地址路径必须包含 {filename}，上传后替换为实际文件名。");
  const endpointRow = imageField(localized("上传接口地址"), endpoint, endpointHint);
  node.append(
    imageField(localized("配置名称"), name),
    imageField(localized("上传协议"), method),
    endpointRow,
    parameters,
    publicRow,
    credentials,
  );

  let lookup = 0;
  let timer: ReturnType<typeof setTimeout>;
  let editingKey = false;
  let hasKey = false;
  function address() {
    const value = endpoint.value.trim();
    if (!/^https?:\/\//i.test(value) || /[\s\\]/.test(value)) return "";
    try {
      const url = new URL(method.value === "put" ? value.replace("{filename}", "jotiva-image-filename") : value);
      return url.hostname && !url.username && !url.password && !/[?#]/.test(value) ? value : "";
    } catch {
      return "";
    }
  }
  function keyStatus(text: Label, available: boolean) {
    bindLabel(status, "text", text);
    configure.disabled = editingKey || !available;
    remove.disabled = configure.disabled || !hasKey;
  }
  function checkKey() {
    clearTimeout(timer);
    const turn = ++lookup;
    keys.hidden = !bearer.checked;
    hasKey = false;
    if (!bearer.checked || editingKey) return;
    const value = address();
    if (!value) {
      keyStatus(endpoint.value.trim() ? localized("请填写有效的上传接口地址。") : localized("请先填写上传接口地址。"), false);
      return;
    }
    keyStatus(localized("正在检查密钥…"), false);
    timer = setTimeout(async () => {
      if (!node.isConnected) return;
      try {
        const present = await imageSettings.key(value, read().method, "check");
        if (turn === lookup) {
          hasKey = present;
          keyStatus(present ? localized("此服务已配置密钥。") : localized("此服务尚未配置密钥。"), true);
        }
      } catch (error) {
        if (turn === lookup) keyStatus(() => message(error instanceof Error ? error.message : String(error)), true);
      }
    }, 180);
  }
  async function editKey(action: "set" | "remove") {
    const value = address();
    if (!value || editingKey) return;
    clearTimeout(timer);
    const turn = ++lookup;
    editingKey = true;
    keyStatus(localized("正在更新密钥…"), false);
    try {
      const present = await imageSettings.key(value, read().method, action);
      editingKey = false;
      if (turn === lookup) {
        hasKey = present;
        keyStatus(present ? localized("此服务已配置密钥。") : localized("此服务尚未配置密钥。"), true);
      } else checkKey();
    } catch (error) {
      editingKey = false;
      if (turn === lookup) keyStatus(() => message(error instanceof Error ? error.message : String(error)), true);
      else checkKey();
    }
  }

  const read = (): ImageUpload => ({
    name: name.value.trim(), method: method.value === "put" ? "put" : "multipart",
    endpoint: endpoint.value.trim(), field: field.value.trim(), responsePointer: pointer.value.trim(), bearer: bearer.checked,
    publicUrl: publicUrl.value.trim(),
  });
  function render() {
    const value = read();
    const put = value.method === "put";
    parameters.hidden = put;
    publicRow.hidden = !put;
    endpointRow.querySelector("small")!.hidden = !put;
    endpoint.placeholder = put ? "https://upload.example.com/images/{filename}" : "https://example.com/upload";
    const url = value.endpoint || endpoint.placeholder;
    verb.textContent = put ? "PUT" : "POST";
    addressText.textContent = put ? url.replace("{filename}", "example.png") : url;
    headers.textContent = `Content-Type: ${put ? "image/png" : "multipart/form-data"}`
      + (value.bearer ? "\nAuthorization: Bearer <token>" : "");
    bindLabel(contract, "text", put ? localized("请求体是图片本身。")
      : () => t("图片放在表单的 {field} 字段，链接从返回的 JSON 里取 {path}。", {
        field: value.field || "file", path: value.responsePointer || t("根节点"),
      }));
    result.textContent = put ? (value.publicUrl || publicUrl.placeholder).replace("{filename}", "example.png")
      : "https://cdn.example.com/a.png";
  }
  node.addEventListener("input", render);
  endpoint.addEventListener("input", checkKey);
  bearer.addEventListener("input", checkKey);
  method.addEventListener("change", () => { render(); checkKey(); });
  return { node, preview, read, set(value: ImageUpload) {
    name.value = value.name;
    method.value = value.method;
    endpoint.value = value.endpoint;
    field.value = value.field;
    pointer.value = value.responsePointer;
    bearer.checked = value.bearer;
    publicUrl.value = value.publicUrl;
    render();
    checkKey();
  } };
}
