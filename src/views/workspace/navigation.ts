import type { Card, NoteId } from "../../api";
import { createTaskQueue } from "../../lib/async";
import type { documentTabs, OpenMode } from "./document-tabs";

export function tabNavigation(
  tabs: ReturnType<typeof documentTabs>,
  currentId: () => NoteId | undefined,
  present: (id?: NoteId, dismiss?: boolean, mode?: OpenMode) => Promise<void>,
) {
  const queue = createTaskQueue();
  let pendingTab: { id?: NoteId; offset: number } | undefined;

  function enqueue(action: () => Promise<void>) {
    pendingTab = undefined;
    return queue.run(action);
  }

  function open(id: NoteId, mode: OpenMode = "keep") {
    if (mode === "select") return navigateTab(id, 0);
    return enqueue(() => present(id, false, mode));
  }

  function openTabs(cards: Pick<Card, "id" | "title">[]) {
    return enqueue(async () => {
      for (const card of cards) {
        tabs.pin(card.id);
        tabs.add(card.id);
        tabs.rename(card.id, card.title);
      }
      if (cards.length) await present(cards[0].id);
    });
  }

  // Only consecutive selections may share a queue entry. Opens, closes and removals
  // retain their position, and an editor already closing still finishes saving.
  function navigateTab(id: NoteId | undefined, offset: number) {
    if (pendingTab) {
      if (id !== undefined) {
        pendingTab.id = id;
        pendingTab.offset = offset;
      } else pendingTab.offset += offset;
      return queue.idle();
    }
    const request = { id, offset };
    const done = enqueue(async () => {
      // Clicks arrive synchronously. Window shortcuts from the same input batch
      // arrive in a microtask, so collect them before choosing the editor to mount.
      await Promise.resolve();
      if (pendingTab === request) pendingTab = undefined;
      const target = tabs.destination(request.id, request.offset);
      if (target !== undefined) await present(target, false, "select");
    });
    pendingTab = request;
    return done;
  }

  function closeActive() {
    const id = currentId();
    if (id !== undefined) return closeTabs([id]);
  }

  function closeTabs(ids: NoteId[]) {
    return enqueue(async () => {
      const current = currentId();
      if (current !== undefined && ids.includes(current)) {
        const remaining = tabs.previous(id => !ids.includes(id));
        await present(remaining, true);
      }
      for (const id of ids) tabs.remove(id);
    });
  }

  return { open, openTabs, closeActive, closeTabs, navigateTab, enqueue, idle: queue.idle };
}
