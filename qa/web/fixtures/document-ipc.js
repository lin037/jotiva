const label = new URL(location.href).searchParams.get("window");
// Hold one real engine request so local typing can happen while it is in flight.
window.workerMetrics = {live: 0, created: 0, peak: 0};
window.Worker = class extends Worker {
  constructor(...args) {
    super(...args); ++workerMetrics.live; ++workerMetrics.created;
    workerMetrics.peak = Math.max(workerMetrics.peak, workerMetrics.live);
  }
  terminate() { --workerMetrics.live; super.terminate(); }
  postMessage(message, ...args) {
    if (window.holdEdit && message.body?.transaction) {
      window.holdEdit = false;
      window.releaseEdit = () => super.postMessage(message, ...args);
      return;
    }
    if (window.holdFirstOpen && message.body?.type === "open-document") {
      window.holdFirstOpen = false;
      window.releaseFirstOpen = () => super.postMessage(message, ...args);
      window.failFirstOpen = () => this.dispatchEvent(new ErrorEvent("error", { message: "QA worker open failure" }));
      return;
    }
    if (window.holdSync && message.body?.transaction?.origin === "system") {
      window.holdSync = false;
      window.releaseSync = () => super.postMessage(message, ...args);
      return;
    }
    super.postMessage(message, ...args);
  }
};
const subscribers = new Map();
const bus = new BroadcastChannel("jot-test");
window.notify = (name, payload) => {
  for (const subscription of subscribers.values()) {
    if (subscription.name === name) subscription.handler({event: name, payload});
  }
};
bus.onmessage = ({data}) => { if (!window.pauseEvents) notify("desktop:notes-changed", data); };
let sequence = 0;
window.fileMenuCalls = [];
window.filingRequests = [];
window.filingDecisions = [];
window.diskAnnouncements = 0;
window.presentedFrames = [];
window.__TAURI_INTERNALS__ = {
  metadata: {currentWindow:{label}}, transformCallback: handler => handler,
  invoke: async (key, args = {}) => {
    if (key === "context_menu" || key === "copy_text" || key.endsWith("_action")) fileMenuCalls.push({key, args});
    switch(key) {
      case "context_menu": {
        if (!window.pickFileAction) return null;
        const index = args.labels.indexOf(window.pickFileAction);
        if (index === -1) throw Error("Missing file action: " + window.pickFileAction);
        return index;
      }
      case "open_note_link": {
        (window.openedLinks ??= []).push(args);
        if (args.destination === "./2.md") notify("desktop:main-note", 2);
        return;
      }
      case "open_document_window": window.separateDocument = args.id; return;
      case "note_action": if (args.action.kind === "duplicate") return fixtureNote("duplicate", args);
        throw Error("Unexpected note action " + args.action.kind);
      case "copy_text": return;
      case "plugin:event|listen":
        subscribers.set(++sequence, {name:args.event,handler:args.handler}); return sequence;
      case "plugin:event|unlisten": return;
      case "plugin:window|set_title": return;
      case "plugin:window|close": notify("tauri://close-requested"); return;
      case "live_terminals": return 0;
      case "cancel_quit": window.quitCancelled = true; return;
      case "close_quick": case "close_editor_window": window.wasClosed = true; return;
      case "document_menu": window.menu = args; return;
      case "workspace_tab_menu": window.multipleTabs = args.multiple; return;
      case "read_settings": return {preferences:{quick:"Control+Shift+Space",search:null,dock:null,local:{}}};
      case "list_theme_files": return [];
      case "list_document_exports": return [];
      case "read_appearance": return {baseSize:null, systemSize:13, mode:"light", accent:null,
        workspace:{sidebar:null,inspector:null}, stylesheet:null,
        editing:{font:"system",wrapCode:true,foldHeadings:true,toolbar:true,headingScale:null,ruledPaper:false}};
      case "inbox_directory": return "/tmp/Jotiva/inbox";
      case "list_folders": case "list_sources": return [];
      case "workspace_roots": return window.previewIds ? ["/work"] : [];
      case "workspace_children": return previewIds.map(id => ({name:id+".md",path:"/work/"+id+".md",directory:false}));
      case "open_library_file": return Number(args.path.split("/").pop().split(".")[0]);
      case "list_notes": return {items:[],more:false};
      case "search_document_files": return { items: [], more: false };
      case "active_notes": return [];
      case "search_notes": return {current:[],attached:[],documents:[],more:false};
      case "take_workspace_requests": return [];
      case "take_dropped_tabs": return (window.droppedTabs ?? []).splice(0);
      case "read_tab_titles": return args.ids.map(id => ({id,title:window.tabNames?.[id] ?? "文档 "+id}));
      case "initial_note": return 1;
      case "quick_view": return {epoch:1,kind:"edit",id:2,pinned:false,standalone:true,source:null,
        cursor: JSON.parse(sessionStorage.getItem("fixture-bookmark"))?.state};
      case "quick_inactive": sessionStorage.setItem("fixture-bookmark", JSON.stringify(args.bookmark)); return;
      case "quick_presented":
        presentedFrames.push({epoch:args.epoch, mode:document.querySelector("#app").dataset.mode,
          text:document.querySelector(".cm-content")?.innerText, editable:document.activeElement?.isContentEditable});
        return;
      case "read_card": {
        if (window.beforeReadCard) await window.beforeReadCard(args.id);
        const note = await fixtureNote("read", args);
        return {id:note.id, title:"文档 " + note.id, excerpt:note.markdown.slice(0, 120), source:note.source,
          folder:note.location?.folder ?? null, attached:false,
          version:note.version, file:note.file, archivePath:note.location?.path ?? note.archivePath};
      }
      case "open_editor_note": case "read_note": case "refresh_editor_note": {
        if (key === "open_editor_note" && args.id === window.holdOpening) {
          window.holdOpening = null;
          await new Promise(resolve => { window.continueOpening = resolve; });
        }
        if (key === "refresh_editor_note" && args.cached) {
          const note = await fixtureNote("read", args);
          return note.version > args.version ? note : null;
        }
        const {note, changed} = await fixtureNote("open", args);
        if (changed) {
          ++diskAnnouncements;
          bus.postMessage(args.id);
          queueMicrotask(() => notify("desktop:notes-changed", args.id));
        }
        return key !== "refresh_editor_note" || note.version > args.version ? note : null;
      }
      case "save_note": {
        if (window.failDraftSave && args.id !== 1) throw Error("QA draft storage unavailable");
        if (window.holdDraftSave && args.id !== 1) await new Promise(resolve => { window.releaseDraftSave = resolve; });
        const version = await fixtureNote("save", args);
        bus.postMessage(args.id);
        queueMicrotask(() => notify("desktop:notes-changed", args.id));
        return version;
      }
      case "new_note": return fixtureNote("new", {});
      case "file_note": {
        const {id, version} = args;
        window.filingRequests.push({id, version});
        if (window.filingError) throw Error(window.filingError);
        const ticket = window.filingRequests.length;
        args.started.onmessage(ticket);
        if (window.holdFiling) await new Promise(resolve => { window.releaseFiling = resolve; });
        return window.filingReply?.kind === "suggestion" ? {...window.filingReply, ticket} : window.filingReply;
      }
      case "cancel_filing": case "confirm_filing":
        window.filingDecisions.push({command: key, ...args});
        return "已归档至「研发」";
      case "release_note": return;
      default: throw Error("Unexpected IPC " + key);
    }
  }
};
window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {unregisterListener: (_name,id) => subscribers.delete(id)};
