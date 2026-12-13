import { loadEditorModules } from "./modules";
import { createTaskQueue } from "../lib/async";
import { onDesktopEvent } from "../api/events";
import * as api from "../api";
import { t, bindLabel, language, localized, message } from "../i18n";
import { primaryPressed } from "../desktop/platform";
import type { MarkdownEditor, MarkdownEditorOptions } from "@jot-md/editor";
import { normalizeInsertedText } from "@jot-md/editor/adapter";
import { adaptiveFlowcharts } from "@jot-md/editor/mermaid/elk";
import { type UnlistenFn } from "@tauri-apps/api/event";
import { Channel } from "@tauri-apps/api/core";
import { currentAppearance, onAppearanceChange } from "../appearance/preferences";
import { events, notes, type Card, type EditorCursor as Cursor, type Note, type NoteId } from "../api";
import { commands, matchesShortcut } from "../desktop/shortcuts";
import { button, element, report } from "../ui/dom";
import { applyIncoming, waitForInput } from "./document-sync";
import { noteImages } from "./images";
import { diagramTheme } from "./diagram-theme";
import { trackCharacterCount } from "./character-count";
import { documentTableOptions } from "./table-widths";
import { trackListMarkers } from "./list-layout";
import { captureTabViewport, type TabSession, type TabViewport, type ViewportSnapshot } from "./tab-session";
import { retainScrollEnd } from "./scroll-end";
import { bindEditorShortcuts } from "./shortcuts";
import { filingPopover } from "./filing-popover";
import { documentSyntax } from "./document-syntax";
import { requestDocumentExport } from "./export-job";
import "./editor.css";
import "../styles/dialog.css";

type DocumentStorage = "draft" | "archive" | "file";

type DocumentId = MarkdownEditorOptions["session"]["documentId"];
const mermaidOptions = {
  ...adaptiveFlowcharts,
  theme: "base",
  themeVariables: diagramTheme,
} as const;

function editorLayout(root: HTMLElement) {
  const metric = document.createElement("span");
  metric.className = "jot-editor-metrics";
  metric.setAttribute("aria-hidden", "true");
  const headings = [1, 2, 3, 4, 5, 6].map(level => {
    const heading = document.createElement("span");
    heading.style.fontSize = `calc(1em * var(--jot-editor-heading-ratio-${level}))`;
    metric.append(heading);
    return heading;
  });
  root.append(metric);
  const style = getComputedStyle(metric);
  const canvas = document.createElement("canvas").getContext("2d")!;
  canvas.font = `${style.fontSize} ${style.fontFamily}`;
  root.style.setProperty("--jot-editor-source-space", `${canvas.measureText(" ").width}px`);
  // Pass the painted heading metrics to the engine's virtual layout, including imported CSS.
  const headingLineHeights = headings.map(heading => Number.parseFloat(getComputedStyle(heading).height)) as
    [number, number, number, number, number, number];
  const layout = {
    fontFamily: style.fontFamily,
    fontSize: Number.parseFloat(style.fontSize),
    codeBlockWrap: currentAppearance().editing.wrapCode ? "wrap" as const : "scroll" as const,
    metrics: {
      tableToolbarHeight: Math.round(Number.parseFloat(style.height)),
      listIndent: Number.parseFloat(style.width),
      headingLineHeights,
    },
  };
  metric.remove();
  return layout;
}

const colors = {
  background: "var(--jot-color-bg)",
  text: "var(--jot-color-text)",
  muted: "var(--jot-color-muted)",
  link: "var(--jot-color-accent)",
  codeBackground: "var(--jot-color-surface)",
  quote: "var(--jot-color-text)",
  quoteBackground: "var(--jot-color-quote)",
  quoteBorder: "var(--jot-color-line-strong)",
  searchMatch: "var(--jot-color-match)",
  searchCurrent: "var(--jot-color-match-current)",
  selection: "var(--jot-color-selection)",
};

export class NoteEditor {
  #timer = 0;
  #keptCopy?: { id: NoteId; markdown: string };
  #queue = createTaskQueue();
  #closing = false;
  #afterComposition?: number;
  #removed = false;
  #unlisten?: UnlistenFn;
  #keys = new AbortController();
  #filing?: AbortController;
  #filingPopover = filingPopover(focus => this.file(focus), () => this.#filing?.abort());
  #openedFiling?: { version: number; ticket: number };
  #stopAppearance?: () => void;
  #modeWatcher?: MutationObserver;
  #disposeOutline?: () => void;
  #stopCount?: () => void;
  #menuActive = false;
  #menuAttached = false;
  #restoredTab?: TabViewport;
  #pausedViewport: {
    top: number;
    snapshot: ViewportSnapshot;
  } | undefined;

  private constructor(
    readonly id: NoteId,
    readonly source: string,
    private version: number,
    private markdown: string,
    private readonly editor: MarkdownEditor,
    private readonly worker: Worker,
    private readonly status: HTMLElement,
    private storage: DocumentStorage,
    private readonly onCard?: (card: Card) => void,
    private readonly onEdit?: () => void,
  ) {}

  static async open(root: HTMLElement, id: NoteId, status: HTMLElement, {
    compact = false, counter, mode, history, onCard, onEdit, initialFocus,
  }: {
    compact?: boolean;
    counter?: HTMLElement;
    mode?: MarkdownEditor["mode"];
    history?: MarkdownEditorOptions["history"];
    onCard?: (card: Card) => void;
    onEdit?: () => void;
    initialFocus?: { cursor?: TabSession | undefined; allowed: () => boolean };
  } = {}) {
    root.classList.add("jot-editor");
    root.dataset.jotContext = compact ? "quick" : "workspace";
    const focusOrigin = root.ownerDocument.activeElement;
    const worker = new Worker(new URL("./editor.worker.ts", import.meta.url), { type: "module" });
    let editor: MarkdownEditor | undefined;
    let session: NoteEditor | undefined;
    try {
      const opening = api.openEditorNote({ id });
      const [
        note,
        [
          { MarkdownEditor, createHeadingFoldPlugin },
          { createToolbarPlugin },
          { createMermaidPlugin },
          { createLazyKaTeXRenderer },
        ],
        table,
      ] = await Promise.all([
        opening, loadEditorModules(),
        opening.then(note => documentTableOptions(id, note.markdown, () => editor?.session.adapter)),
      ]);
      const renderMath = createLazyKaTeXRenderer(undefined, async () => {
        const [renderer] = await Promise.all([
          import("@jot-md/editor/math"),
          import("@jot-md/editor/math.css"),
        ]);
        return renderer;
      });
      const preferences = currentAppearance().editing;
      root.style.removeProperty("--jot-ordered-width");
      root.style.removeProperty("--jot-ordered-task-width");
      const initial = normalizeInsertedText(note.markdown);
      let layout = editorLayout(root);
      let anchor: AbortController | undefined;
      const openLink = (destination: string) => {
        anchor?.abort();
        const active = editor;
        if (destination.startsWith("#") && active) {
          const request = anchor = new AbortController();
          const { signal } = request;
          active.disposeSignal.addEventListener("abort", () => request.abort(), { once: true, signal });
          void import("./document-anchors").then(async ({ revealDocumentAnchor }) => {
            if (!await revealDocumentAnchor(active, destination, signal) && !signal.aborted) {
              report(t("找不到此链接指向的标题"));
            }
          }).catch(error => { if (!signal.aborted) report(error); });
          return;
        }
        void (async () => {
          if (!/^(https?|mailto|tel):/i.test(destination)) await session?.save();
          await api.openNoteLink({ id, destination });
        })().catch(report);
      };
      const livePreview = {
        onOpenLink: openLink,
        onLink: (destination: string, event: MouseEvent) => {
          if (primaryPressed(event) && !event.altKey && !event.shiftKey) openLink(destination);
        },
      };
      const plainTextSource = /\.txt$/i.test(note.file ?? note.location?.path ?? "");
      editor = new MarkdownEditor({
        observability: { maxOperations: 64, detail: "summary" },
        root,
        mode: mode ?? (plainTextSource ? "source" : "live-preview"),
        ...(plainTextSource ? { plainTextSource } : {}),
        history,
        locale: language,
        ...noteImages(id),
        openShortcutSettings: () => { void api.showSettings({ section: "shortcuts" }).catch(report); },
        plugins: [
          createHeadingFoldPlugin({ enabled: preferences.foldHeadings }),
          createMermaidPlugin(mermaidOptions),
          compact ? createToolbarPlugin({
            enabled: false,
            groups: [
              ["history.undo", "history.redo"],
              ["toolbar.open-heading", "format.bold", "format.italic", "format.link"],
              ["toolbar.open-table", "toolbar.open-more"],
              ["search.open", "command.palette"],
            ],
          }) : createToolbarPlugin({ enabled: preferences.toolbar }),
        ],
        livePreview,
        surface: { renderMath, table, onLink: openLink },
        theme: { colors, layout },
        session: {
          endpoint: worker,
          documentId: String(id) as DocumentId,
          generation: 1,
          source: initial,
          syntaxProfile: documentSyntax,
        },
        input: { typewriter: preferences.typewriter, onInputTransaction: () => session?.changed() },
        onError: report,
      });
      editor.commands.unregister("mode.preview");
      const refreshShortcuts = bindEditorShortcuts(editor);
      session = new NoteEditor(id, note.source, note.version, initial, editor, worker, status,
        note.file ? "file" : note.location?.folder != null ? "archive" : "draft", onCard, onEdit);
      if (note.filingTicket !== undefined) session.#openedFiling = { version: note.version, ticket: note.filingTicket };
      session.#filingPopover.setAvailable(session.canFile);
      status.before(session.#filingPopover.trigger);
      const ready = editor;
      const refreshLayout = (themeChanged = false) => {
        const next = editorLayout(root);
        if (Number.isFinite(next.fontSize) && next.metrics.tableToolbarHeight > 0
          && JSON.stringify(next) !== JSON.stringify(layout)) {
          layout = next;
          void ready.setLayoutStyle(layout).catch(report);
        } else if (themeChanged) {
          void ready.invalidateLayout().catch(report);
        }
      };
      trackListMarkers(ready, root, refreshLayout);
      const active = root.ownerDocument.activeElement;
      if (!ready.inputPane.hidden && initialFocus?.allowed() &&
          (active === focusOrigin || active === root.ownerDocument.body)) {
        // A fresh live view starts with source line heights. Restore the source anchor
        // across projection changes only when it belongs to this document version.
        const tab = initialFocus.cursor;
        if (tab && tab.version === note.version) {
          session.#pausedViewport = { top: tab.top, snapshot: tab.snapshot };
          session.#restoredTab = { mode: tab.mode, version: tab.version, snapshot: tab.snapshot };
        }
        session.focus(tab);
      }
      await editor.open();
      ready.setLocale(language);
      retainScrollEnd(editor.input.view, session.#keys.signal);
      if (counter) session.#stopCount = trackCharacterCount(editor, counter);
      const opened = session;
      session.#modeWatcher = new MutationObserver(() => {
        if (opened.#menuActive) opened.publishMenu();
      });
      session.#modeWatcher.observe(root, { attributes: true, attributeFilter: ["data-jot-editor-mode"] });
      let previous = currentAppearance();
      session.#stopAppearance = onAppearanceChange((appearance, themeChanged) => {
        const { editing } = appearance;
        ready.input.setTypewriterMode(editing.typewriter ?? false);
        ready.setLocale(language);
        if (themeChanged || appearance.language !== previous.language ||
          (appearance.baseSize ?? appearance.systemSize) !== (previous.baseSize ?? previous.systemSize) ||
          editing.font !== previous.editing.font || editing.wrapCode !== previous.editing.wrapCode ||
          editing.ruledPaper !== previous.editing.ruledPaper ||
          JSON.stringify(editing.headingScale) !== JSON.stringify(previous.editing.headingScale)) {
          refreshLayout(themeChanged);
        }
        previous = appearance;
        if (ready.isPluginEnabled("heading-fold") !== editing.foldHeadings) {
          void ready.setPluginEnabled("heading-fold", editing.foldHeadings).then(refreshShortcuts).catch(report);
        }
        if (!compact && ready.isPluginEnabled("toolbar") !== editing.toolbar) {
          void ready.setPluginEnabled("toolbar", editing.toolbar).catch(report);
        }
      });
      if (note.fileUnavailable) {
        session.showRecovery(t("原文件当前不可用，显示上次保存的内容"));
      } else if (localStorage.getItem("jot:recovered-note") === String(id)) {
        localStorage.removeItem("jot:recovered-note");
        bindLabel(status, "text", localized("原文件位置暂时无法访问，正在编辑「未归档」中的副本"));
      } else {
        bindLabel(status, "text", () => note.version ? t("已保存") : t("新便签"));
      }
      root.addEventListener("focusin", event => {
        const button = event.target;
        if (button instanceof HTMLElement && button.hasAttribute("data-jot-toolbar-command")) {
          // The component moves arrow-key focus with preventScroll so the document stays put.
          button.scrollIntoView({ block: "nearest", inline: "nearest" });
        }
      }, { signal: session.#keys.signal });
      ready.input.view.contentDOM.addEventListener("compositionend", () => {
        if (!opened.#closing && !opened.#removed) opened.scheduleSave();
        const version = opened.#afterComposition;
        if (version !== undefined) {
          opened.#afterComposition = undefined;
          window.setTimeout(() => { void opened.synchronize(version).catch(report); }, 0);
        }
      }, { signal: session.#keys.signal });
      session.#unlisten = await onDesktopEvent(events.notesChanged, ({ payload }) => {
        if (payload === null || payload === id) void opened.synchronize().catch(report);
      });
      // Catch a disk revision that committed while the editor and its Worker were mounting.
      if (onCard) await session.synchronize();
      else void session.synchronize(session.version + 1).catch(report);
      window.addEventListener("keydown", event => {
        if (!opened.#menuActive || event.defaultPrevented || event.isComposing || event.repeat
          || document.querySelector("dialog[open]")) return;
        const cycle = matchesShortcut(event, "mode.cycle");
        if (!cycle) {
          // The source editor also assigns Command-/ to commenting out text.
          // Releasing Jotiva's shortcut must not expose that destructive fallback.
          if (event.code !== "Slash" || !primaryPressed(event) || event.altKey || event.shiftKey
            || !(event.target instanceof Node) || !root.contains(event.target)
            || commands.some(command => matchesShortcut(event, command.id))) return;
        }
        event.preventDefault();
        event.stopPropagation();
        if (cycle) void opened.cycleMode().catch(report);
      }, { capture: true, signal: session.#keys.signal });
      return session;
    } catch (error) {
      // The visible draft may still be ahead of the Worker. Keep it before tearing down the editor.
      const draft = session?.editor.value;
      try {
        session?.dispose();
        if (!session) { editor?.dispose(); worker.terminate(); }
        if (session && draft !== undefined && draft !== session.markdown) {
          try {
            await session.preserveCopy(draft);
          } catch (saveError) {
            session.showUnsavedDraft(draft, saveError);
            throw error;
          }
          throw Object.assign(new Error(t("打开失败，修改已保存到「未归档」")), { cause: error });
        }
      } finally {
        await notes.release(id).catch(report);
      }
      throw error;
    }
  }

  openFocusedLink(event: KeyboardEvent): boolean {
    const view = this.editor.input.view;
    return event.code === "Enter" && primaryPressed(event) && !event.altKey && !event.shiftKey
      && event.target instanceof Node && view.dom.contains(event.target)
      && this.editor.canExecuteCommand("link.open") && this.editor.executeCommand("link.open");
  }

  private changed() {
    if (this.#closing || this.#removed) return;
    this.onEdit?.();
    this.#filing?.abort();
    this.#filing = undefined;
    this.#filingPopover.close();
    if (this.#openedFiling) {
      void api.cancelFiling({ id: this.id, ...this.#openedFiling }).catch(report);
      this.#openedFiling = undefined;
    }
    if (this.status.textContent !== t("正在编辑")) bindLabel(this.status, "text", localized("正在编辑"));
    this.scheduleSave();
  }

  private scheduleSave() {
    window.clearTimeout(this.#timer);
    this.#timer = window.setTimeout(() => { void this.save().catch(report); }, 650);
  }

  get savedVersion() {
    return this.version;
  }

  private async applyDisk(disk: Note) {
    if (this.#removed || disk.version <= this.version) return;
    const incoming = normalizeInsertedText(disk.markdown);
    if (!await applyIncoming(this.editor, this.markdown, incoming)) {
      this.#afterComposition = disk.version;
      return;
    }
    this.#filing?.abort();
    this.#filingPopover.close();
    this.markdown = incoming;
    this.version = disk.version;
    if (this.editor.value === incoming) {
      bindLabel(this.status, "text", localized("已保存"));
    } else {
      bindLabel(this.status, "text", localized("正在编辑"));
      this.scheduleSave();
    }
  }

  synchronize(knownVersion?: number | "disk") {
    if (this.#closing || this.#removed) return Promise.resolve();
    const synced = this.#queue.run(async () => {
      if (this.#closing || this.#removed) return;
      if (knownVersion === "disk") {
        const disk = await api.refreshEditorNote({ id: this.id, version: this.version });
        if (disk) await this.applyDisk(disk);
        return;
      }
      let version = knownVersion;
      if (version === undefined) {
        const card = await notes.card(this.id);
        this.setMenuContext(this.#menuActive, this.#menuAttached, card.file ? "file" : card.folder === null ? "draft" : "archive");
        this.onCard?.(card);
        version = card.version;
      }
      if (version > this.version) {
        const disk = await api.refreshEditorNote({ id: this.id, version: this.version, cached: true });
        if (disk) await this.applyDisk(disk);
      }
    });

    return synced.catch(error => {
      this.showRecovery();
      throw error;
    });
  }

  save(): Promise<void> {
    window.clearTimeout(this.#timer);
    const save = this.#queue.run(async () => {
      await waitForInput(this.editor);
      if (this.#removed) return;
      let markdown = this.editor.confirmedValue;
      if (markdown === this.markdown) {
        if (this.editor.value === markdown && this.status.textContent === t("正在编辑")) {
          bindLabel(this.status, "text", localized(this.version ? "已保存" : "新便签"));
        }
        return;
      }
      this.onEdit?.();
      try {
        this.version = await notes.save(this.id, this.version, markdown);
      } catch (error) {
        const base = this.version;
        // A published revision can be merged. A write not yet reconciled must pass the disk guard.
        if ((await notes.card(this.id)).version <= base) throw error;
        await this.applyDisk(await notes.read(this.id));
        if (base === this.version) throw error;
        await waitForInput(this.editor);
        markdown = this.editor.confirmedValue;
        if (markdown === this.markdown) return;
        this.version = await notes.save(this.id, this.version, markdown);
      }
      this.markdown = markdown;
      if (this.editor.value === markdown) window.clearTimeout(this.#timer);
      bindLabel(this.status, "text", () => this.editor.value === markdown ? t("已保存") : t("正在编辑"));
    });

    return save.catch(error => {
      this.showRecovery();
      throw error;
    });
  }

  private showRecovery(message = t("保存失败")) {
    this.status.textContent = message;
    const recover = button(localized("另存副本并重新加载"), () => {
      recover.disabled = true;
      const task = this.#queue.run(() => this.keepEdits());

      return task.finally(() => { recover.disabled = false; });
    });
    bindLabel(recover, "title", localized("把当前修改另存到「未归档」，然后重新读取原文档"));
    this.status.append(recover);
  }

  private async preserveCopy(draft: string) {
    if (this.#keptCopy?.markdown !== draft) {
      const id = await notes.create();
      try {
        await notes.save(id, 0, draft);
      } catch (error) {
        await notes.release(id);
        throw error;
      }
      this.#keptCopy = { id, markdown: draft };
    }
    return this.#keptCopy.id;
  }

  private showUnsavedDraft(draft: string, error: unknown) {
    const title = localized("草稿尚未保存");
    const dialog = element("dialog", "sheet jot-dialog");
    bindLabel(dialog, "aria-label", title);
    const detail = element("p", "form-message", () => message(error instanceof Error ? error.message : String(error)));
    const field = element("label", "sheet-field", localized("打开失败。请重试保存草稿，或复制正文。"));
    const text = element("textarea");
    text.readOnly = true;
    text.rows = 8;
    text.value = draft;
    field.append(text);
    const discard = button(localized("放弃草稿"), () => dialog.close());
    const retry = button(localized("重试保存草稿"), async () => {
      retry.disabled = discard.disabled = true;
      try {
        await this.preserveCopy(draft);
        dialog.close();
        report(t("修改副本已保存到「未归档」"));
      } catch (saveError) {
        detail.textContent = message(saveError instanceof Error ? saveError.message : String(saveError));
      } finally {
        retry.disabled = discard.disabled = false;
      }
    }, "primary");
    const controls = element("div", "sheet-actions");
    controls.append(discard, button(localized("复制正文"), () => api.copyText({ text: draft })), retry);
    dialog.append(element("h2", undefined, title), detail, field, controls);
    dialog.addEventListener("cancel", event => event.preventDefault());
    dialog.addEventListener("close", () => dialog.remove(), { once: true });
    document.body.append(dialog);
    dialog.showModal();
  }

  async removed() {
    this.#removed = true;
    this.#filing?.abort();
    this.#filingPopover.close();
    window.clearTimeout(this.#timer);
    this.editor.setReadOnly(true);
    await this.#queue.idle();
    if (this.editor.value !== this.markdown) await this.preserveCopy(this.editor.value);
  }

  private async keepEdits() {
    this.editor.setReadOnly(true);
    try {
      const draft = this.editor.value;
      const copy = await this.preserveCopy(draft);
      await waitForInput(this.editor);
      let disk;
      try {
        disk = await notes.read(this.id);
      } catch {
        // The snapshot is durable. Leaving this editor can now succeed even on a disconnected volume.
        this.markdown = draft;
        localStorage.setItem("jot:recovered-note", String(copy));
        await api.showMain({ id: copy });
        return;
      }
      this.version = disk.version;
      this.markdown = normalizeInsertedText(disk.markdown);
      this.editor.setValue(this.markdown);
      await waitForInput(this.editor);
      window.clearTimeout(this.#timer);
      bindLabel(this.status, "text", localized("修改副本已保存到「未归档」"));
    } finally {
      this.editor.setReadOnly(false);
      this.editor.focus();
    }
  }

  get canFile() { return this.storage !== "file" && !this.#removed && !this.#closing; }

  async file(focus = true) {
    if (!this.canFile) return;
    const popover = this.#filingPopover;
    if (this.#filing && !this.#filing.signal.aborted) {
      popover.open(focus);
      return;
    }
    const empty = localized("请输入正文后再归档");
    if (!this.editor.value.trim()) {
      popover.show(empty);
      popover.open(focus);
      return;
    }
    const request = new AbortController();
    this.#filing = request;
    popover.show(localized("AI 正在分析归档目录…"), { analyzing: true });
    popover.open(focus);
    try {
      await this.save();
      if (request.signal.aborted) return;
      if (!this.canFile || !this.version || this.editor.value !== this.markdown) {
        popover.show(localized("请先输入并保存正文"));
        return;
      }
      if (!this.markdown.trim()) {
        popover.show(empty);
        return;
      }
      const version = this.version;
      let ticket: number | undefined;
      const cancel = () => {
        if (ticket !== undefined) void api.cancelFiling({ id: this.id, version, ticket }).catch(report);
      };
      request.signal.addEventListener("abort", cancel, { once: true });
      const started = new Channel<number>(value => {
        ticket = value;
        if (request.signal.aborted) cancel();
      });

      const reply = await api.fileNote({ id: this.id, version, started });
      if (request.signal.aborted) return;
      if (!reply) {
        popover.show(localized("归档建议已失效，请重试。"));
      } else if (reply.kind === "setup") {
        popover.show(localized("请先配置 AI 归档"), {
          actions: [button(localized("打开 AI 归档设置"), () => {
            popover.close();
            return api.showSettings({ section: "filing" });
          })],
        });
      } else if (reply.kind === "message") {
        popover.show(() => message(reply.message));
      } else {
        ticket = reply.ticket;
        const confirmed = await popover.confirm(reply.folder, reply.reason, request.signal);
        if (!confirmed || request.signal.aborted) return;
        request.signal.removeEventListener("abort", cancel);
        popover.show(localized("正在移动文档…"));
        const result = await api.confirmFiling({ id: this.id, version, ticket });
        if (!request.signal.aborted) popover.show(() => message(result));
      }
    } catch (error) {
      if (!request.signal.aborted) popover.show(() => message(error instanceof Error ? error.message : String(error)));
    } finally {
      if (this.#filing === request) this.#filing = undefined;
    }
  }

  get canInsertReference() { return this.editor.canEdit && !this.#removed && !this.#closing; }

  insertReference(text:string, point?:{x:number;y:number}) {
    if (!this.canInsertReference) return;
    const view = this.editor.input.view;
    const drop = point && view.posAtCoords(point);
    const {from,to} = view.state.selection.main;
    const start = drop ?? from;
    const insert = normalizeInsertedText(text);
    view.dispatch({changes:{from:start,to:drop ?? to,insert},selection:{anchor:start + insert.length}, userEvent:"input.paste"});
    this.focus();
  }

  cursor(): Cursor {
    const { state, scrollDOM } = this.editor.input.view;
    return {
      anchor: state.selection.main.anchor,
      head: state.selection.main.head,
      top: this.#pausedViewport?.top ?? scrollDOM.scrollTop,
      mode: this.editor.mode,
    };
  }

  rememberViewport() {
    const view = this.editor.input.view;
    this.#pausedViewport ??= { top: view.scrollDOM.scrollTop, snapshot: view.scrollSnapshot() };
  }

  focus(cursor?: Cursor) {
    const view = this.editor.input.view;
    if (cursor) {
      const length = view.state.doc.length;
      view.dispatch({
        selection: { anchor: Math.min(cursor.anchor, length), head: Math.min(cursor.head, length) },
      });
    }
    if (this.editor.inputPane.hidden) this.editor.focus();
    else this.editor.input.focus();
    if (this.#pausedViewport) {
      view.dispatch({ effects: this.#pausedViewport.snapshot });
      this.#pausedViewport = undefined;
    } else if (cursor) {
      view.scrollDOM.scrollTop = cursor.top;
    }
  }

  async setToolbarVisible(visible: boolean) {
    await this.editor.setPluginEnabled("toolbar", visible);
    this.editor.focus();
  }

  async showOutline(container: HTMLElement) {
    const { mountOutline } = await import("@jot-md/editor/outline");
    if (this.#closing || container.hidden) return;
    this.#disposeOutline ??= mountOutline(container, this.editor, { onError: report }).dispose;
  }

  hideOutline() {
    this.#disposeOutline?.();
    this.#disposeOutline = undefined;
  }

  private async cycleMode() {
    const next = this.editor.mode === "source" ? "live-preview" : "source";
    await this.editor.setMode(next);
    this.editor.focus();
  }

  async exportSnapshot() {
    const [card] = await Promise.all([notes.card(this.id), waitForInput(this.editor)]);
    this.#keys.signal.throwIfAborted();
    return { noteId: this.id, source: this.editor.confirmedValue, title: card.title };
  }

  command(id: string) {
    if (id.startsWith("format.heading-") &&
        document.activeElement?.closest('[data-window-shortcuts="search"], dialog[open], .terminal-screen')) return false;
    if (id === "mode.cycle") { void this.cycleMode().catch(report); return true; }
    if (id === "export") {
      if (!this.#closing) void requestDocumentExport(() => this.exportSnapshot()).catch(report);
      return true;
    }
    if (id === "tile") {
      void this.save().then(() => api.tileDocument({ id: this.id })).catch(report);
      return true;
    }
    if (id === "open-window") {
      void this.save().then(() => api.openDocumentWindow({ id: this.id })).catch(report);
      return true;
    }
    return this.editor.executeCommand(id, undefined, { preserveViewport: true });
  }

  setMenuContext(active: boolean, attached = false, storage = this.storage) {
    if (this.#menuActive === active && this.#menuAttached === attached && this.storage === storage) return;
    this.storage = storage;
    this.#filingPopover.setAvailable(this.canFile);
    this.#menuActive = active;
    this.#menuAttached = attached;
    this.publishMenu();
  }

  private publishMenu() {
    void api.documentMenu({
      exists: this.#menuActive,
      storage: this.storage,
      mode: this.editor.mode,
      editable: this.#menuActive && this.editor.canEdit,
      attached: this.#menuActive && this.#menuAttached,
    }).catch(report);
  }

  remeasure() {
    return this.editor.invalidateLayout();
  }

  async saveForClose() {
    try {
      await waitForInput(this.editor, "close");
      if (this.#closing) this.editor.setReadOnly(true);
      await this.save();
      if (!this.#removed && (this.editor.input.view.compositionStarted || this.editor.value !== this.markdown)) {
        throw new Error(t("有内容尚未同步完成，请先另存副本再重新加载"));
      }
    } catch (error) {
      if (!this.#removed) { this.editor.setReadOnly(false); this.showRecovery(); }
      this.#closing = false;
      throw error;
    }
  }

  async close(keepTab = false): Promise<TabSession | undefined> {
    this.#closing = true;
    await this.saveForClose();
    let tab: TabSession | undefined;
    if (keepTab && this.version) {
      tab = { ...this.cursor(), history: undefined, ...captureTabViewport(this.editor, this.version, this.#restoredTab) };
      try {
        tab.history = this.editor.captureHistory();
      } catch (error) {
        // The Markdown is already saved. A failed undo snapshot must not block navigation.
        console.warn(t("未保留本次撤销记录"), error);
      }
    }
    this.dispose();
    await notes.release(this.id);
    return tab;
  }

  private dispose() {
    window.clearTimeout(this.#timer);
    this.#filing?.abort();
    this.#filingPopover.dispose();
    this.#keys.abort();
    this.#unlisten?.();
    this.#stopAppearance?.();
    this.#stopCount?.();
    this.#modeWatcher?.disconnect();
    this.hideOutline();
    this.setMenuContext(false);
    this.editor.dispose();
    this.worker.terminate();
  }
}
