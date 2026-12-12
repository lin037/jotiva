import type { EditorDocumentAdapter } from "@jot-md/editor/adapter";
import type { MarkdownEditorOptions } from "@jot-md/editor/component";
import type { NoteId } from "../api";

type TableOptions = NonNullable<NonNullable<MarkdownEditorOptions["surface"]>["table"]>;
type WidthStorage = NonNullable<TableOptions["widthStorage"]>;
type Preference = NonNullable<ReturnType<WidthStorage["load"]>>;
type Stored = { id: NoteId; key: string; preference: Preference; updated: number };

const STORE = "widths";
const MAX_TABLES = 1024;
let database: Promise<IDBDatabase> | undefined;

function connect() {
  return database ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open("jot-table-layout", 1);
    request.onupgradeneeded = () => {
      const store = request.result.createObjectStore(STORE, { keyPath: ["id", "key"] });
      store.createIndex("document", "id");
      store.createIndex("updated", "updated");
    };
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error("Table preferences are unavailable"));
    request.onsuccess = () => {
      const db = request.result;
      db.onversionchange = () => { db.close(); database = undefined; };
      resolve(db);
    };
  });
}

async function read(id: NoteId) {
  const db = await connect();
  return new Promise<Stored[]>((resolve, reject) => {
    const request = db.transaction(STORE).objectStore(STORE).index("document").getAll(id);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function write(id: NoteId, key: string, preference: Preference | null) {
  const db = await connect();
  const store = db.transaction(STORE, "readwrite").objectStore(STORE);
  if (!preference) {
    store.delete([id, key]);
    return;
  }
  store.put({ id, key, preference, updated: Date.now() } satisfies Stored);
  const count = store.count();
  count.onsuccess = () => {
    let excess = count.result - MAX_TABLES;
    if (excess <= 0) return;
    const oldest = store.index("updated").openKeyCursor();
    oldest.onsuccess = () => {
      const cursor = oldest.result;
      if (!cursor) return;
      store.delete(cursor.primaryKey);
      if (--excess > 0) cursor.continue();
    };
  };
}

// Only fingerprint the heading and header. Body edits and preceding paragraphs
// do not affect identity, and no Markdown or file names enter the preference DB.
function fingerprint(text: string) {
  let hash = 2166136261;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 16777619);
  return (hash >>> 0).toString(36);
}

function tableKeys({ blocks, text }: EditorDocumentAdapter) {
  const keys = new Map<number, string>();
  const seen = new Map<string, number>();
  let section = "";
  for (const block of blocks.blocks) {
    if (block.kind !== "heading" && block.kind !== "table") continue;
    const start = block.sourceRange.from;
    if (start > text.utf16Length) continue;
    const line = text.lineRange(text.lineAt(start));
    const hash = fingerprint(text.text.slice(start, line.to).trim());
    if (block.kind === "heading") {
      section = hash;
      continue;
    }
    const key = section + "." + hash;
    const previous = seen.get(key);
    // Duplicate headers in one section are ambiguous after a reorder.
    if (previous !== undefined) keys.delete(previous);
    else { seen.set(key, start); keys.set(start, key); }
  }
  return keys;
}

export async function documentTableOptions(id: NoteId, source: string, current: () => EditorDocumentAdapter | undefined) {
  // A pipe is required for a Markdown table. Keep the save adapter for tables added later.
  const records = source.includes("|") ? await read(id).catch(() => []) : [];
  const values = new Map(records.map(row => [row.key, row.preference]));
  let keys: ReturnType<typeof tableKeys> | undefined;
  let version: number | undefined;
  const resolveTableKey: TableOptions["resolveTableKey"] = ({ sourceRange }) => {
    const adapter = current();
    if (!adapter) return;
    const revision = adapter.blocks.version;
    if (!keys || revision !== version) {
      keys = tableKeys(adapter);
      version = revision;
    }
    return keys.get(sourceRange.from);
  };
  const widthStorage = {
    load: (key: string) => values.get(key),
    save(key: string, preference: Preference | null) {
      if (preference) values.set(key, preference);
      else values.delete(key);
      void write(id, key, preference).catch(() => { /* Session-only on storage failure. */ });
    },
  };
  return { mode: "adaptive" as const, resolveTableKey, widthStorage };
}
