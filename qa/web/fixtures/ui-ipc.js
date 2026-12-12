const note = { id:1, source:'Jotiva', version:1, markdown:'# 项目记录\n\n正文\n\n## 会议纪要\n\n计划\n\n# 下一章\n\n尾段' };
const card = {...note, title:'项目记录', excerpt:'正文', folder:null, attached:false};
const appearance = { baseSize:null, systemSize:13, mode:'system', accent:null,
  workspace:{sidebar:null, inspector:null}, stylesheet:null,
  editing:{font:'system', wrapCode:false, foldHeadings:true, toolbar:true, headingScale:null, ruledPaper:false} };
const label = new URL(location.href).searchParams.get('view') ?? 'main';
let serial = 0;
const callbacks = new Map(), events = new Map();
window.testEvent = (name, payload) => (events.get(name) ?? []).forEach(id => callbacks.get(id)({event:name,payload}));
window.testPreviewTabs = () => window.testEvent('desktop:appearance-changed', {...appearance, editing:{...appearance.editing, previewTabs:false}});
window.testScale = size => window.testEvent('desktop:appearance-changed', {...appearance,baseSize:size});
window.__TAURI_INTERNALS__ = {metadata:{currentWindow:{label},currentWebview:{label}},
  transformCallback: fn => { callbacks.set(++serial,fn); return serial; },
  invoke: async (cmd, args) => {
    if (cmd==='plugin:event|listen') {
      const listeners = events.get(args.event) ?? [];
      listeners.push(args.handler); events.set(args.event,listeners); return args.handler;
    }
    if (cmd==='read_image_settings') return {revision:0,folder:null,config:{defaultMode:'relative',rules:[],subfolder:'_assets',
      directory:'',groupByDocument:false,compress:false,uploads:[],defaultUpload:null}};
    if (cmd==='file_associations') {
      (window.associationRequests ??= []).push(args.change);
      if (args.change === 'system') return [];
      if (args.change === 'md' && !window.denyAssociation) window.defaultMarkdown = true;
      return [
        {extensions:['md', 'markdown'], current:window.defaultMarkdown ? 'Jotiva' : 'Editor A', isDefault:!!window.defaultMarkdown, available:true},
        {extensions:['txt'], current:'Editor B', isDefault:false, available:!window.missingHandler},
      ];
    }
    if (cmd==='login_start') {
      window.loginChecks = (window.loginChecks ?? 0) + 1;
      if (args.enabled !== null) {
        if (window.denyLogin) throw Error('Login denied');
        if (!window.ignoreLogin) window.loginEnabled = args.enabled;
      }
      return window.loginEnabled ?? false;
    }
    if (cmd==='system_tray') {
      if (args.restore) {
        window.trayRestores = (window.trayRestores ?? 0) + 1;
        window.trayStatus = 'available';
      }
      return window.trayStatus ?? 'missing';
    }
    if (cmd==='read_appearance') return appearance;
    if (cmd==='list_document_exports') return [];
    if (cmd==='list_theme_files') return [];
    if (cmd==='accessibility_trusted') return !window.permissionMissing;
    if (cmd==='quick_view') return {epoch:1, kind:'edit', id:1, standalone:false, pinned:false, source:'会议'};
    if (cmd==='save_settings') { window.savedSettings = args.preferences; return; }
    if (cmd==='read_settings') {
      const preferences = {quick:'Control+Alt+KeyJ', dock:null, search:null};
      return {preferences, defaults:preferences, trusted:false, shortcutError:null};
    }
    if (cmd==='record_shortcut') return args.session !== null;
    if (cmd==='quick_presented') return;
    if (cmd==='new_quick') { window.createdQuick=(window.createdQuick ?? 0)+1; return; }
    if (cmd==='drag_window') { window.windowDrags=(window.windowDrags || 0) + 1; return; }
    if (cmd==='note_action' && args.action.kind==='rename') {
      if (args.action.name==='重名.md') throw Error('该名称已存在');
      window.renamedNote=args;
      window.testEvent('desktop:quick-view',{epoch:10,kind:'summary',docked:false,rail:null,
        note:{...card,title:args.action.name,archivePath:'/tmp/'+args.action.name}});
      return;
    }
    if (cmd==='shortcut') { window.lastShortcut=args.action; return; }
    if (cmd==='pin_quick') { window.savedPin=args; return; }
    if (cmd==='observe_document_drag') { window.dragTracking = args.started; return; }
    if (cmd==='source_at_drop') return {outside:true, choice:17};
    if (cmd==='show_attachment_picker') { window.pickerNote=args.id; return; }
    if (cmd==='plugin:window|close') { window.pickerClosed=true; return; }
    if (cmd==='attach_note') { window.attachedFromQuick = args; return "host"; }
    if (cmd==='recent_attachment') return null;
    if (cmd==='active_notes') {
      const active = window.activeNotes ?? [
        {note:{...card,id:1},current:false,pinned:false},
        {note:{...card,id:7,attached:true,source:'会议',markdown:'正文中的跨屏会议'},current:true,pinned:false}
      ];
      const query = args?.query?.trim().toLowerCase() ?? '';
      return active.filter(({note}) => (note.title + '\n' + note.markdown).toLowerCase().includes(query));
    }
    if (cmd==='pin_active_note') { window.activePin = args; return; }
    if (cmd==='take_workspace_requests') return [];
    if (cmd==='new_global_note') { window.createdGlobal=(window.createdGlobal ?? 0)+1; return; }
    if (cmd==='take_dropped_tabs') return [];
    if (cmd==='initial_note') return 1;
    if (cmd==='open_editor_note' || cmd==='read_note') return note;
    if (cmd==='refresh_editor_note') return note.version > args.version ? note : null;
    if (cmd==='read_card') {
      if (window.failCardRead) throw Error('读取文档失败');
      return label==='quick' ? {...card, archivePath:window.quickFilePath} : card;
    }
    if (cmd==='inbox_directory') return '/tmp/Jotiva/inbox';
    if (cmd==='archive_entries') return [{path:'/tmp/Jotiva/inbox/1.md', id:null, managed:false}];
    if (cmd==='list_folders' || cmd==='list_sources' || cmd==='source_choices') return [];
    if (cmd==='workspace_roots') return ['/work'];
    if (cmd==='workspace_children') return [{name:'会议.md',path:'/work/会议.md',directory:false}];
    if (cmd==='context_menu') { window.focusOptions=args.labels; return window.pickStatus ? args.labels.findIndex(v=>v?.includes(window.pickStatus)) : args.labels.findIndex(v=>v?.endsWith('文件树')); }
    if (cmd==='locate') { window.located=args.id; return; }
    if (cmd==='list_notes') {
      if (args.scope?.kind !== 'folder' || args.scope.id !== null) return {items:[card], more:false};
      const query = args.query.trim().toLowerCase();
      const saved = [card, ...['HelloJotiva','1MB大文本','PGSQL'].map((title,index) =>
        ({...card, id:51+index, title, archivePath:'/tmp/Jotiva/inbox/'+title+'.md'}))];
      return {items:saved.filter(note => (note.title+'\n'+note.markdown).toLowerCase().includes(query)), more:false};
    }
    if (cmd==='search_document_files') {
      const files = args.query === '混合' && args.scope !== 'notes'
        ? Array.from({length:28}, (_,i)=>({path:`/work/混合-${i}.md`, unfiled:false}))
        : args.query === '脚本便签' && args.scope !== 'workspace'
        ? [{path:'/tmp/Jotiva/inbox/脚本便签.md', unfiled:true}] : [];
      const start = args.after ? files.findIndex(file => file.path === args.after) + 1 : 0;
      return {items:files.slice(start, start + args.limit), more:files.length > start + args.limit};
    }
    if (cmd==='search_notes') {
      if (args.query === '混合') return {current:[], attached:[], documents:[1,2,3].map(id=>({...card,id,title:'混合记录'+id})), more:false};
      const live={...card,id:7,title:'议程',source:'会议窗口',attached:true};
      if (args.query === '连续') {
        const start = args.page * 12;
        (window.searchBatches ??= []).push(args.page);
        return {current:[], attached:[], documents:Array.from({length:Math.min(12,26-start)}, (_,i)=>({...card,id:100+start+i,title:'结果 '+(start+i)})), more:start+12<26};
      }
      if (args.query === '待办') return {current:[],attached:[{...live,id:8,title:'待办'}],documents:[],more:false};
      if (args.query === '已归档文档') return {current:[],attached:[],documents:[{...card,id:90,title:args.query,
        folder:3,archivePath:'/archive/已归档文档.md'}],more:false};
      if (args.page) return {current:[],attached:[],documents:[{...card,id:9,title:'下一页'}],more:false};
      return {current:args.host===11?[{...live,id:6,title:'本窗口议程'}]:[], attached:[live],documents:[card],more:true};
    }
    if (cmd==='release_note' || cmd==='clear_source_choices' || cmd==='document_menu' || cmd==='plugin:window|set_title' || cmd==='plugin:window|set_always_on_top') return;
    throw Error('Unexpected IPC ' + cmd);
  }
};
