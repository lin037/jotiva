import { imageSettings, type ImageUploadProfile } from "../../api";
import { localized, message } from "../../i18n";
import { button, element } from "../../ui/dom";
import { imageUploadFields } from "../../features/image-rules/controls";
import "../../styles/dialog.css";

export function editImageUpload(
  profile: ImageUploadProfile | undefined,
  revision: number,
  accept: (value: Awaited<ReturnType<typeof imageSettings.saveUpload>>) => void,
  origin: HTMLElement,
) {
  if (document.querySelector(".image-upload-dialog[open]")) return;
  const dialog = element("dialog", "sheet jot-dialog sheet-with-scroll-body image-upload-dialog");
  const title = localized(profile ? "编辑上传配置" : "新建上传配置");
  const heading = element("h2", undefined, title);
  heading.id = "image-upload-title";
  dialog.setAttribute("aria-labelledby", heading.id);
  const form = element("form");
  const fields = imageUploadFields("image");
  fields.set(profile ?? {
    name: "", method: "multipart", endpoint: "", field: "file", responsePointer: "/url", bearer: false, publicUrl: "",
  });
  const preview = element("section", "image-upload-preview");
  preview.append(element("h3", "image-section-title", localized("请求预览")), fields.preview,
    element("p", "image-help muted", localized("需要签名、临时凭证或自定义字段的 OSS，可通过自己的上传服务适配。")));
  const body = element("div", "sheet-scroll-body image-upload-body");
  body.append(fields.node, preview);
  const error = element("p", "image-error");
  error.setAttribute("role", "alert");
  const actions = element("div", "sheet-actions");
  const cancel = button(localized("取消"), () => dialog.close());
  const save = element("button", "primary", localized("保存"));
  save.type = "submit";
  actions.append(cancel, save);
  form.append(heading, body, error, actions);
  dialog.append(form);
  let saving = false;
  dialog.addEventListener("cancel", event => { if (saving) event.preventDefault(); });
  dialog.addEventListener("close", () => {
    dialog.remove();
    if (origin.isConnected) origin.focus({ preventScroll: true });
  }, { once: true });
  form.onsubmit = async event => {
    event.preventDefault();
    if (saving) return;
    saving = fields.node.inert = cancel.disabled = save.disabled = true;
    error.textContent = "";
    try {
      const value = await imageSettings.saveUpload(profile?.id ?? null, fields.read(), revision);
      accept(value);
      dialog.close("saved");
    } catch (reason) {
      error.textContent = message(String(reason));
    } finally { saving = fields.node.inert = cancel.disabled = save.disabled = false; }
  };
  document.body.append(dialog);
  dialog.showModal();
  fields.node.querySelector("input")?.focus();
}
