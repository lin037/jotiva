import { activeNotes, notes, type Card, type FileSearchScope, type SearchPage } from "../api";
import { fileName } from "./platform";

export type SearchHit = (Card & { pinned?: boolean }) | {
  id: null;
  file: string;
  title: string;
  attached: false;
  source: "";
  excerpt: "";
  unfiled: boolean;
  archivePath?: never;
};

export const hitKey = (hit: SearchHit) => hit.id ?? hit.file;
export const isUnfiled = (hit: SearchHit) => hit.id === null ? hit.unfiled : !hit.file && hit.folder == null;

/** Each query keeps its own file cursor and resumes after the last visible path. */
export function documentSearch(query: string, host: number | null, scope: FileSearchScope) {
  const batchSize = scope === "notes" ? 40 : 12;
  let after: string | undefined;
  const activity = scope === "workspace" ? Promise.resolve([]) : activeNotes({ query });
  let firstFilePage = Infinity;
  return async (page: number): Promise<SearchPage<SearchHit>> => {
    let result: SearchPage<SearchHit> = { current: [], attached: [], documents: [], more: false };
    const indexed = async () => {
      if (scope === "workspace" || page > firstFilePage) return;
      if (scope === "all") result = await notes.search(query, host, page);
      else {
        const saved = await notes.list(query, page * batchSize, { kind: "folder", id: null });
        result.documents = saved.items;
        result.more = saved.more;
      }
    };
    const [open] = await Promise.all([activity, indexed()]);
    if (!result.more) {
      if (firstFilePage === Infinity) firstFilePage = page;
      const limit = page === firstFilePage
        ? Math.max(0, batchSize - result.current.length - result.attached.length - result.documents.length)
        : batchSize;
      const files = await notes.searchFiles(query, scope, limit, after);
      for (const { path: file, unfiled } of files.items) {
        result.documents.push({ id: null, file, title: fileName(file), attached: false, source: "", excerpt: "", unfiled });
      }
      after = files.items[files.items.length - 1]?.path ?? after;
      result.more = files.more;
    }
    const pinned = new Map(open.map(({ note, pinned }) => [note.id, pinned]));
    for (const group of ["current", "attached", "documents"] as const) {
      result[group] = result[group].map(hit => {
        const pin = hit.id === null ? undefined : pinned.get(hit.id);
        return pin === undefined ? hit : { ...hit, pinned: pin };
      });
    }
    if (scope === "notes" && page === 0) {
      for (const { note, pinned } of open) {
        if (isUnfiled(note)) result[note.attached ? "attached" : "current"].push({ ...note, pinned });
      }
    }
    return result;
  };
}
