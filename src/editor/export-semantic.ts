import { readExportAsset, writeSemanticExport, type ExportInput } from "../api/exports";
import { t } from "../i18n";
import { prepareExportPage } from "./export-document";

const MAX_IMAGE_PIXELS = 12_000_000;
const MAX_IMAGE_DATA_LENGTH = Math.ceil(32 * 1024 * 1024 / 3) * 4 + 512;
const IMAGE_PLACEHOLDER = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==";

function math(source: string, display: boolean, document: Document) {
  const element = document.createElement(display ? "div" : "span");
  element.dataset.jotExportMath = "";
  element.textContent = display ? `\\[${source}\\]` : `\\(${source}\\)`;
  return element;
}

function preserveLiteralMathDelimiters(page: HTMLElement) {
  const walker = page.ownerDocument.createTreeWalker(page, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (!/\\[(\[]/u.test(node.textContent ?? "") || node.parentElement?.closest("code, [data-jot-export-math]")) continue;
    const original = node as Text;
    const pieces = original.data.split(/\\(?=[(\[])/u);
    original.data = pieces[0] ?? "";
    const rest = document.createDocumentFragment();
    for (const piece of pieces.slice(1)) {
      // Pandoc recognizes TeX delimiters inside a text run. Split literal delimiters across HTML nodes.
      const slash = document.createElement("span");
      slash.textContent = "\\";
      rest.append(slash, piece);
    }
    original.after(rest);
  }
  for (const element of page.querySelectorAll("[data-jot-export-math]")) element.removeAttribute("data-jot-export-math");
}

function normalizeLists(parent: HTMLElement) {
  for (const child of Array.from(parent.children)) normalizeLists(child as HTMLElement);
  const stack: { indent: number; list: HTMLOListElement | HTMLUListElement; entry: HTMLLIElement }[] = [];
  const last = () => stack[stack.length - 1];
  for (const child of Array.from(parent.children)) {
    if (!(child instanceof HTMLElement) || child.getAttribute("role") !== "listitem") {
      if (!child.hasAttribute("hidden")) stack.length = 0;
      continue;
    }
    const indent = Number(child.dataset.jotListIndent ?? 0);
    const ordinal = child.getAttribute("value");
    const tag = ordinal === null ? "ul" : "ol";
    while (stack.length && last()!.indent > indent) stack.pop();
    let current = last();
    if (current?.indent === indent && current.list.localName !== tag) {
      stack.pop();
      current = last();
    }
    const entry = document.createElement("li");
    if (current?.indent !== indent) {
      const list = document.createElement(tag);
      if (list instanceof HTMLOListElement) list.start = Number(ordinal);
      if (current) current.entry.append(list);
      else child.before(list);
      current = { indent, list, entry };
      stack.push(current);
    }
    while (child.firstChild) entry.append(child.firstChild);
    current.entry = entry;
    current.list.append(entry);
    child.remove();
  }
}

async function imageData(destination: string, signal: AbortSignal) {
  if (!destination) return;
  try {
    const data = /^data:image\//iu.test(destination) ? destination :
      /^(?:[a-z][a-z0-9+.-]*:|\/\/|\\\\)/iu.test(destination) && !destination.startsWith("file:///") ?
        null : await readExportAsset({ destination });
    if (!data || data.length > MAX_IMAGE_DATA_LENGTH) return;
    const image = new Image();
    image.src = data;
    await image.decode();
    signal.throwIfAborted();
    return image;
  } catch {
    signal.throwIfAborted();
    return undefined;
  }
}

function toPng(image: HTMLImageElement) {
  const { naturalWidth: width, naturalHeight: height } = image;
  if (image.src.startsWith("data:image/png;base64,")) return image.src;
  const scale = Math.min(1, Math.sqrt(MAX_IMAGE_PIXELS / (width * height)));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.floor(width * scale));
  canvas.height = Math.max(1, Math.floor(height * scale));
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Export image canvas is unavailable");
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/png");
}

function imageAlternative(image: HTMLImageElement, destination: string) {
  const description = image.alt || t("图片无法加载");
  if (/^https?:\/\//iu.test(destination)) {
    const link = document.createElement("a");
    link.href = destination;
    link.textContent = description;
    image.replaceWith(link);
  } else image.replaceWith(description);
}

export async function exportSemanticDocument(input: ExportInput, signal: AbortSignal) {
  const page = document.createElement("article");
  const destinations: string[] = [];
  await prepareExportPage(page, input, signal, () => {}, {
    renderMath: math, mode: "semantic",
    resolveImageSrc: destination => `${IMAGE_PLACEHOLDER}#${destinations.push(destination)}`,
  });
  // Relative TeX image paths belong to the ZIP, so keep them within inert DOM.
  document.createElement("template").content.append(page);
  for (const element of page.querySelectorAll("[hidden]")) element.remove();
  normalizeLists(page);
  for (const marker of page.querySelectorAll<HTMLInputElement>("input[type=checkbox]")) {
    marker.replaceWith(marker.checked ? "☑ " : "☐ ");
  }
  for (const element of page.querySelectorAll(".jot-soft-break")) element.replaceWith(" ");
  for (const code of page.querySelectorAll<HTMLElement>("pre > code[data-language]")) {
    code.className = code.dataset.language ?? "";
  }
  preserveLiteralMathDelimiters(page);
  const media: string[] = [];
  const assets = new Map<string, { source: string; width: number }>();
  for (const image of page.querySelectorAll("img")) {
    signal.throwIfAborted();
    const destination = destinations[Number(image.getAttribute("src")?.split("#").pop()) - 1] ?? "";
    let asset = assets.get(destination);
    if (!asset) {
      const original = await imageData(destination, signal);
      if (!original) {
        imageAlternative(image, destination);
        continue;
      }
      const png = toPng(original);
      asset = { source: png, width: original.naturalWidth };
      if (input.format === "latex") {
        media.push(png.slice(png.indexOf(",") + 1));
        asset.source = `media/${media.length}.png`;
      }
      assets.set(destination, asset);
    }
    const width = image.style.width || String(Math.min(asset.width, Math.round((input.layout.width - 2 * input.layout.margin) * 96 / 25.4)));
    image.removeAttribute("style");
    image.removeAttribute("height");
    image.setAttribute("width", width);
    image.setAttribute("src", asset.source);
  }
  signal.throwIfAborted();
  await writeSemanticExport({ payload: { html: `<!doctype html><html><body>${page.innerHTML}</body></html>`, media } });
}
