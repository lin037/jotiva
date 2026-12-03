import { t, bindLabel, type Label, localized } from "../../i18n";
import { displayPath } from "../../desktop/platform";
import { fileName } from "../document-bar/file-name";
import { folders, type Folder, type NoteId } from "../../api";
import { button, element, report } from "../../ui/dom";

export function folderEditor(onSaved: (folder: Folder) => unknown) {
  const dialog = element("dialog", "sheet jot-dialog");
  const form = element("form");
  const heading = element("h2");
  const name = element("input");
  name.required = true;
  name.maxLength = 72;
  const description = element("textarea");
  description.rows = 3;
  description.maxLength = 400;
  const path = element("input");
  path.required = true;
  const place = element("div", "path-field");
  place.append(path, button(localized("选择…"), async () => {
    const choice = await folders.choose();
    if (choice) {
      path.value = choice;
      if (!name.value) name.value = fileName(choice).slice(0, 72);
    }
  }));
  const classify = element("input");
  classify.type = "checkbox";
  const option = element("label", "sheet-check");
  option.append(classify, element("span", undefined, localized("允许 AI 自动归入此目录")));
  const notice = element("p", "form-message");
  notice.setAttribute("role", "status");
  const save = element("button", "primary", localized("保存文件夹"));
  save.type = "submit";
  const cancel = button(localized("取消"), () => dialog.close());
  const actions = element("div", "sheet-actions");
  actions.append(cancel, save);
  function field(title: Label, control: HTMLElement) {
    const label = element("label", "sheet-field");
    label.append(element("span", undefined, title), control);
    return label;
  }
  form.append(heading, field(localized("路径"), place), field(localized("名称"), name), field(localized("用途说明"), description), option, notice, actions);
  dialog.append(form);
  document.body.append(dialog);
  let id: number | null = null;
  let saved = onSaved;
  form.addEventListener("submit", async event => {
    event.preventDefault();
    save.disabled = cancel.disabled = true;
    notice.textContent = "";
    try {
      const folder = await folders.save({ id, name: name.value, description: description.value, path: path.value, classify: classify.checked });
      dialog.close();
      await Promise.resolve().then(() => saved(folder)).catch(report);
    } catch (error) {
      notice.textContent = String(error);
    } finally {
      save.disabled = cancel.disabled = false;
    }
  });
  dialog.addEventListener("cancel", event => { if (save.disabled) event.preventDefault(); });
  return async (folder?: Folder, afterSave = onSaved) => {
    const directory = folder?.path ?? await folders.choose().catch(report);
    if (!directory) return;
    saved = afterSave;
    id = folder?.id ?? null;
    bindLabel(heading, "text", () => folder ? t("归档目录设置") : t("导入归档目录"));
    name.value = folder?.name ?? fileName(directory);
    classify.checked = folder?.classify ?? false;
    description.value = folder?.description ?? "";
    path.value = directory;
    notice.textContent = "";
    dialog.showModal();
    name.focus();
  };
}

export function moveDocument(
  onMoved: (result: { path: string | null; warning: string | null }, folder: number | null) => void,
  saveDocument: (id: NoteId) => Promise<void>,
  addFolder: (id: NoteId, folder: number | null) => unknown,
) {
  const dialog = element("dialog", "sheet jot-dialog");
  const form = element("form");
  const label = element("label", "sheet-field");
  const select = element("select");
  label.append(element("span", undefined, localized("目标文件夹")), select);
  const path = element("p", "folder-location muted");
  const notice = element("p", "form-message");
  notice.setAttribute("role", "status");
  const actions = element("div", "sheet-actions");
  const save = element("button", "primary", localized("移动"));
  save.type = "submit";
  const cancel = button(localized("取消"), () => dialog.close());
  const add = button(localized("添加文件夹…"), () => { dialog.close(); return addFolder(id, current); });
  actions.append(add, cancel, save);
  form.append(element("h2", undefined, localized("移动便签")), label, path, notice, actions);
  dialog.append(form);
  document.body.append(dialog);
  let id: NoteId;
  let current: number | null = null;
  let choices: Folder[] = [];
  let inbox = "";
  function target() {
    return select.value ? Number(select.value) : null;
  }
  function update() {
    const choice = choices.find(folder => folder.id === target());
    path.textContent = choice ? [choice.description, displayPath(choice.path)].filter(Boolean).join("\n") : displayPath(inbox);
    save.disabled = target() === current;
  }
  select.addEventListener("change", update);
  form.addEventListener("submit", async event => {
    event.preventDefault();
    save.disabled = cancel.disabled = select.disabled = add.disabled = true;
    notice.textContent = "";
    try {
      const destination = target();
      await saveDocument(id);
      const moved = await folders.move(id, destination);
      dialog.close();
      onMoved(moved, destination);
    } catch (error) {
      notice.textContent = String(error);
    } finally {
      cancel.disabled = select.disabled = add.disabled = false;
      update();
    }
  });
  dialog.addEventListener("cancel", event => { if (select.disabled) event.preventDefault(); });
  return async (note: NoteId, location: number | null, destination = location) => {
    id = note;
    current = location;
    [choices, inbox] = await Promise.all([folders.list(), folders.inbox()]);
    const other = element("option", undefined, localized("收件箱"));
    other.value = "";
    select.replaceChildren(other, ...choices.map(folder => {
      const option = element("option", undefined, folder.name);
      option.value = String(folder.id);
      return option;
    }));
    select.value = destination === null ? "" : String(destination);
    notice.textContent = "";
    update();
    dialog.showModal();
    select.focus();
  };
}
