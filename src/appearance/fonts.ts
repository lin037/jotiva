import type { WritingFont } from "../api/settings";

const preset = {
  system: "var(--jot-font-ui)",
  serif: "var(--jot-font-serif)",
  mono: "var(--jot-font-mono)",
  maple: '"Maple Mono NF CN", "Maple Mono CN", "Maple Mono NF", "Maple Mono", var(--jot-font-mono)',
  kai: 'Kaiti SC, STKaiti, KaiTi, var(--jot-font-serif)',
  georgia: 'Georgia, var(--jot-font-serif)',
  jetbrains: '"JetBrains Mono", var(--jot-font-mono)',
};
const family = (id: string) => "JotLocal-" + id;
const validId = /^[0-9a-f]{64}$/u;

// Keep binaries out of the settings JSON and IPC. Listing names never reads the font data.
async function fonts<T>(mode: IDBTransactionMode, run: (tx: IDBTransaction) => IDBRequest<T>) {
  return new Promise<T>((resolve, reject) => {
    const open = indexedDB.open("jot-writing-fonts", 1);
    open.onupgradeneeded = () => {
      open.result.createObjectStore("names");
      open.result.createObjectStore("files");
    };
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const tx = db.transaction(["names", "files"], mode);
      const request = run(tx);
      tx.oncomplete = () => resolve(request.result);
      tx.onabort = () => reject(tx.error);
      db.close();
    };
  });
}

export function listFonts(): Promise<{ id: string; name: string }[]> {
  return fonts("readonly", tx => tx.objectStore("names").getAll());
}

export async function installFont(file: File) {
  const data = await file.arrayBuffer();
  const hash = await crypto.subtle.digest("SHA-256", data);
  const id = Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2, "0")).join("");
  await new FontFace(family(id), data).load();
  await fonts("readwrite", tx => {
    tx.objectStore("names").put({ id, name: file.name.replace(/\.[^.]+$/u, "") }, id);
    return tx.objectStore("files").put(data, id);
  });
  return id;
}

export async function removeFont(id: string) {
  await fonts("readwrite", tx => {
    tx.objectStore("names").delete(id);
    return tx.objectStore("files").delete(id);
  });
}

let active: FontFace | undefined;
async function ensureFont(id: string) {
  if (!validId.test(id) || active?.family === family(id)) return;
  const data = await fonts<ArrayBuffer>("readonly", tx => tx.objectStore("files").get(id));
  if (!data) return;
  const face = await new FontFace(family(id), data).load();
  if (active) document.fonts.delete(active);
  document.fonts.add(face);
  active = face;
}

export async function loadExportFont(css: string) {
  const id = /JotLocal-([0-9a-f]{64})/u.exec(css)?.[1];
  if (id) await ensureFont(id);
}

export async function loadWritingFont(font: WritingFont) {
  if (typeof font === "string") {
    if (active) document.fonts.delete(active);
    active = undefined;
    return preset[font];
  }
  await ensureFont(font.imported);
  return validId.test(font.imported) ? family(font.imported) + ", " + preset.system : preset.system;
}
