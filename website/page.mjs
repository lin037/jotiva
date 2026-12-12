import { samples } from './samples.js';

const repo = 'https://github.com/lin037/jotiva';
const component = 'https://github.com/lin037/jot-md-engine';
const release = '0.4.0';
const iconsOS = ['mac', 'win', 'linux'];
const systems = ['macOS', 'Windows', 'Linux'];
const svg = (id) => '<svg class="icon" aria-hidden="true"><use href="#' + id + '"/></svg>';

export function render({ en, icons, stats, version }) {
  const t = (cn, english) => (en ? english : cn);
  const root = en ? '../' : './',
    lang = t('zh-CN', 'en'),
    site = 'https://lin037.github.io/jotiva/';
  const docs = repo + '/blob/main/docs/' + t('', 'en/');
  const here = site + (en ? 'en/' : '');
  const title = t(
    'Jotiva · 让书写，跟上思考。免费开源的 Markdown 编辑器',
    'Jotiva — Write as fast as you think. Free Markdown editor',
  );
  const description = t(
    '在浏览器里试写 Markdown，体验即时排版、表格与流程图。下载 Jotiva 桌面版，随窗记便签，用键盘写长文，把笔记保存在本地。',
    'Try live Markdown editing in your browser. Download Jotiva to keep notes beside any window, write with the keyboard, and save local files on Mac, Windows or Linux.',
  );
  const menu = (id, label) => '<a href="#' + id + '">' + label + '</a>';
  const button = (id, icon, label) =>
    '<button id="' + id + '" aria-label="' + label + '" title="' + label + '">' + svg(icon) + '</button>';
  const sys = (name) =>
    '<div class="os-select" role="group" aria-label="' +
    name +
    '">' +
    systems
      .map((s, i) => '<button data-os="' + iconsOS[i] + '">' + svg(iconsOS[i]) + s + '</button>')
      .join('') +
    '</div>';
  const starters = samples(en);
  const modes = [
    ['live-preview', 'pen', t('即时排版', 'Live editing')],
    ['split', 'split', t('分栏预览', 'Split view')],
    ['source', 'source', t('Markdown 源码', 'Markdown source')],
    ['preview', 'book', t('只读预览', 'Preview')],
  ];
  const tour = [
    [
      'note',
      t('在当前窗口记一笔', 'Capture a thought'),
      t(
        '看着日历，忽然想到一个好点子？给这个窗口贴一张便签，写完接着做原来的事。',
        'An idea while you check the calendar? Attach a note to that window, then go right back to it.',
      ),
    ],
    [
      'pen',
      t('标记一件待办', 'Check off a task'),
      t(
        '光标放在待办行，一组按键就能勾选。切到其他窗口，未置顶的便签会隐藏，回来时还在原处。',
        'With the cursor on a task, mark it done. Unpinned notes hide when you leave the linked window and reappear in the same spot when you return.',
      ),
    ],
    [
      'source',
      t('看懂 AI 给你的格式', 'See past the symbols'),
      t(
        '把 AI 给出的 Markdown 粘贴进来，标题和清单当场排好。随时切回源码，检查每个符号。',
        'Paste a Markdown answer from AI. Headings and lists appear in place. Switch to source to see exactly how they were written.',
      ),
    ],
    [
      'ai',
      t('让 AI 帮你找文件夹', 'Find a home for your note'),
      t(
        'AI 归档默认关闭。开启后，它会建议放在哪里，你确认后才会移动。下载 Cascade 模型后也可以离线归档。',
        'AI filing is off by default. Turn it on to get folder suggestions. You approve every move. Download Cascade for offline filing.',
      ),
    ],
    [
      'book',
      t('从任意一行接着写', 'Pick up where you left off'),
      t(
        '搜标题或正文，找回便签和文档。打开关联便签，还能回到记下想法时的那个窗口。',
        'Search your notes and documents by title or text. Open an attached note to return to the window where you wrote it.',
      ),
    ],
  ];
  const metrics = [
    [
      t('正文首次显示', 'First visible text'),
      t('屏幕上出现第一段文字。', 'The first text appears on screen.'),
    ],
    [
      t('首次输入可见', 'First edit visible'),
      t('刚刚键入的字已经出现。', 'The first typed character appears.'),
    ],
    [
      t('首次保存完成', 'First save complete'),
      t('本轮改动通过保存校验。', 'The edited document passes the save check.'),
    ],
  ];
  const installers = [
    [
      t('macOS 14 及以上 · Apple 芯片与 Intel 通用', 'macOS 14 or later · Apple silicon and Intel'),
      [
        ['DMG', 'universal.dmg', t('磁盘映像', 'Disk image')],
        ['PKG', 'universal.pkg', t('安装程序', 'Installer')],
        ['ZIP', 'universal.zip', t('压缩包', 'Archive')],
      ],
    ],
    [
      t('Windows x64 · 需要 Microsoft Edge WebView2', 'Windows x64 · Requires Microsoft Edge WebView2'),
      [['EXE', 'x64-setup.exe', t('安装程序', 'Installer')]],
    ],
    [
      t(
        'Linux x86_64 · 关联窗口需要兼容 EWMH 的 X11 会话。Wayland 下可用独立便签和主窗口。',
        'Linux x86_64 · Attached notes need EWMH-compatible X11. Standalone notes and the main window work on Wayland.',
      ),
      [
        ['AppImage', 'amd64.AppImage', t('独立运行', 'Standalone')],
        ['DEB', 'amd64.deb', 'Debian / Ubuntu'],
      ],
    ],
  ];
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${title}</title>
<meta name="description" content="${description}">
<meta name="theme-color" content="#e8f3ff">
<link rel="canonical" href="${here}">
<link rel="alternate" hreflang="zh-CN" href="${site}">
<link rel="alternate" hreflang="en" href="${site}en/">
<link rel="alternate" hreflang="x-default" href="${site}en/">
<meta property="og:type" content="website">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${description}">
<meta property="og:url" content="${here}">
<meta property="og:image" content="${site}assets/lake.webp">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="${root}assets/jot.svg">
<link rel="preload" as="image" href="${root}assets/lake.webp">
<link rel="stylesheet" href="${root}site.css">
<script type="module" src="${root}runtime.js"></script>
<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@type': 'SoftwareApplication', name: 'Jotiva', url: here, description, inLanguage: lang, operatingSystem: 'macOS, Windows, Linux', applicationCategory: 'ProductivityApplication', softwareVersion: release, license: repo + '/blob/main/LICENSE', offers: { '@type': 'Offer', price: 0, priceCurrency: 'USD' } })}</script>
<noscript><style>#playground{display:block;height:auto;padding:30px;background:white}#playground>:not(noscript),.os-select,.stage,.waiting,#theme,#toggle{display:none!important}.steps{display:block}.steps li{min-height:0}</style></noscript>
</head>
<body>
${icons}
<a href="#playground" class="skip">${t('跳到编辑器', 'Skip to editor')}</a>

<header>
 <div class="bar wrap">
  <a class="brand" href="#top"><img src="${root}assets/jot.svg" width="41" height="41" alt="">Jotiva</a>
  <nav id="nav" aria-label="${t('主导航', 'Main menu')}">
   ${menu('playground', t('在线体验', 'Try it'))}
   ${menu('film', t('介绍视频', 'Watch'))}
   ${menu('tour', t('键盘之旅', 'Keyboard tour'))}
   ${menu('performance', t('性能', 'Performance'))}
   ${menu('download', t('下载', 'Download'))}
  </nav>
  <div class="tools">
   <a id="language" lang="${en ? 'zh-CN' : 'en'}" href="${en ? '../' : './en/'}" aria-label="${t('Switch to English', '切换到中文')}">${svg('language-icon')}${t('EN', '中文')}</a>
   ${button('theme', 'moon', t('切换主题', 'Change theme'))}
   <a class="repo" href="${repo}" aria-label="GitHub">${svg('github')}</a>
   ${button('toggle', 'menu', t('菜单', 'Menu'))}
  </div>
 </div>
</header>
<main>
 <section id="top" class="hero">
  <div class="scenery"><canvas aria-hidden="true" id="water"></canvas></div>
  <div class="hero-copy">
    <a class="release" href="${repo}/releases/tag/v${release}"><b>v${release}</b>${t('新版本已发布', 'Release notes')}${svg('chev')}</a>
    <h1>${t('让书写，跟上', 'Write as fast ')}<span>${t('思考', 'as you think')}<svg aria-hidden="true" viewBox="0 0 210 27" preserveAspectRatio="none"><path d="M5 21Q85 0 204 9Q86 6 5 21M85 23Q133 13 200 19"/></svg></span>${t('。', '.')}
     <svg class="plane" aria-hidden="true" viewBox="0 0 154 114">
      <path class="route" d="M2 104C37 87 20 59 52 67C88 76 41 114 43 72Q48 45 84 47"/>
      <g class="paper-plane"><path fill="#eaf6ff" d="M88 40 149 6 132 61 116 49 110 62 110 45Z"/><path fill="#8cbcff" d="M110 45 149 6 116 49 110 62Z"/></g>
     </svg>
    </h1>
    <p>${t('随手记便签，专心写长文。', 'Catch a thought. Finish a draft. ')}<span>${t('免费开源的本地 Markdown 编辑器。', 'Free, open-source Markdown for your desktop.')}</span></p>
    <div class="actions">
      <a href="#download" class="cta primary">${svg('download-icon')}${t('免费下载', 'Free download')}<i></i>${svg('chev')}</a>
      <a href="#playground" class="cta secondary" id="try-editor">${svg('pen')}${t('在线体验', 'Try it now')}</a>
      <a href="./watch/" class="watch play">${svg('play')}${t('看演示', 'Watch')} <small>1:14</small></a>
    </div>
    <div class="systems">${systems.map((s, i) => '<a href="#download" data-pick="' + iconsOS[i] + '">' + svg(iconsOS[i]) + s + '</a>').join('')}</div>
  </div>
  <div id="playground" tabindex="-1" data-sidebar="open" class="playground">
    <noscript>${t('启用 JavaScript 后可在线编辑，其他介绍和下载可直接浏览。', 'Enable JavaScript to use the editor. You can still browse features and downloads.')}</noscript>
    <div class="rail">
      <div class="traffic" aria-hidden="true"><i></i><i></i><i></i></div>
      ${button('sidebar-toggle', 'side', t('展开或收起示例文档', 'Toggle sample list'))}
    </div>
    <aside id="files">
     <strong>${t('示例文档', 'Sample documents')}</strong>
     ${starters.map(([icon, name], i) => '<button data-doc="' + i + '" aria-pressed="' + (i === 0) + '">' + svg(icon) + name + '.md</button>').join('')}
     <button id="restore">${svg('undo')}${t('重置当前文档', 'Reset sample')}</button>
    </aside>
    <div class="doc-tools">
      <button id="filename" aria-controls="files"><span id="file-title">${starters[0][1]}.md</span>${svg('chev')}</button>
      <div class="modes" role="group" aria-label="${t('编辑模式', 'Editor mode')}">
      ${modes.map(([id, icon, label], i) => '<button data-mode="' + id + '" aria-pressed="' + (i === 0) + '" aria-label="' + label + '" title="' + label + '">' + svg(icon) + '</button>').join('')}
      </div>
      ${button('expand', 'full', t('切换全屏', 'Toggle full screen'))}
    </div>
    <div class="sheet"><div id="editor"></div>
      <div class="waiting">${t('正在载入编辑器…', 'Opening the editor…')}</div>
      <div class="unavailable">${t('编辑器未能加载。请用浏览器通过 HTTP 打开，或访问', 'The editor could not load. Serve this page over HTTP or use the ')}<a href="${root}../jot-md-engine/">${t('组件体验页', 'component demo')} ↗</a></div>
    </div>
    <div class="doc-foot">
     <span id="engine-info">${modes[0][2]}</span><span id="characters"></span>
     <button id="save">${svg('download-icon')}${t('保存 .md', 'Save .md')}</button>
    </div>
  </div>
  <p class="under">${t('与桌面版共用', 'Powered by')} <a href="${component}/tree/main/packages/editor">@jot-md/editor ${version} ${svg('arrow')}</a> ${t('。修改只保留在当前页面，离开前请保存。', '· Save your file before leaving this page.')}</p>
 </section>
 <section id="film" class="wrap block film">
  <div><div class="eyebrow">${t('产品短片', 'Product film')}　/　01:14</div>
   <h2>${t('让灵感不丢失。', 'Keep every idea.')}</h2>
   <p>${t('从一条临时便签，到发给朋友的换书会邀请。看看怎么把 AI 的回答整理成清单、画出流程图，再导出一张长图。', 'Turn a quick thought into a book swap invitation. Format an AI reply, map out the event and share the finished plan as a single image.')}</p>
   <a class="play textlink" href="./watch/">${svg('play')}${t('播放横屏版', 'Watch in landscape')}</a>
   <a class="textlink" href="./watch/portrait/">${svg('play')}${t('播放竖屏版', 'Watch in portrait')}</a>
  </div>
  <a class="screen play" href="./watch/" aria-label="${t('播放宣传片', 'Play the film')}"><img src="${root}assets/jot.svg" width="86" height="86" alt=""><b>Jotiva</b><span>${svg('play')} 01:14</span></a>
 </section>
 <dialog id="player" aria-label="${t('Jotiva 介绍', 'Introducing Jotiva')}">
  ${button('close-player', 'close', t('关闭视频', 'Close film'))}
  <video playsinline controls preload="none" data-file="${root}assets/${en ? 'jotiva-en' : 'jotiva'}.mp4"></video>
 </dialog>
 <section id="tour" class="tour">
  <div class="wrap">
   <div class="eyebrow">${t('键盘之旅 · 交互演示', 'Keyboard tour · Interactive demo')}</div>
   <h2>${t('全程用键盘，从记录到归档。', 'From note to folder, all by keyboard.')}</h2>
   <p>${t('向下滚动看演示，或点键帽亲手试试。每次操作展示完，会自动进入下一步。开启按键体验后，也可以用 ← → 自由切换。', 'Scroll to watch, or tap the keys to try it. Each action plays out, then the next step is ready. Enable shortcuts to use your keyboard and move between steps with ← and →.')}</p>
   ${sys(t('演示系统', 'Shortcut platform'))}
   <p class="tour-note" id="os-note"></p>
   <div class="steps">
    <div class="stage" id="stage" tabindex="0" role="region" aria-label="${t('按键体验区', 'Keyboard practice area')}">
      <div class="count"><span id="step-id">01 / 05</span><strong id="action-title" aria-live="polite"></strong><span id="os-label">macOS</span></div>
      <div class="reel" aria-live="polite">
       <article><div class="paper calendar"><b>${t('周六 · 活动日历', 'Saturday · Calendar')}</b><p>13:30　${t('布置长桌', 'Set up')}</p><p>14:00　${t('换书会', 'Book swap')}</p><p>15:00　${t('分享故事', 'Story time')}</p></div>
       <div class="slip">${svg('pin')} ${t('活动日历', 'Calendar')}<strong>${t('给每本书夹一张手写书签。', 'Tuck a handwritten note into each book.')}</strong></div></article>
       <article hidden><div class="paper checklist"><b>${t('提前准备', 'Before Saturday')}</b><p>☑　${t('印好 30 张书签', 'Print 30 bookmarks')}</p><p id="task">${t('借两张长桌', 'Reserve two tables')}</p></div></article>
       <article hidden><div class="paper paste"><b><em># </em>${t('周末换书会', 'Book Swap')}</b><p><em>**</em>${t('周六下午两点', 'Saturday at 2 pm')}<em>**</em></p><p><em>&gt; </em>${t('带一本书，换一段故事。', 'Bring a book. Take home a story.')}</p></div></article>
       <article hidden><div class="paper suggestion"><b>${svg('ai')} ${t('智能归档', 'AI filing')}</b><p>${t('周末换书会', 'Book Swap')}.md</p><div>${t('建议移到「读书活动」', 'Suggested folder: Book Club')}</div></div></article>
       <article hidden><div class="paper search"><b>${t('查找笔记', 'Find a note')}</b><p>${t('书签', 'Bookmark')}</p><div>${svg('file')} ${t('周末换书会 · 书签寄语', 'Book Swap · Bookmarks')}</div></div></article>
      </div>
      <button class="caps" id="caps"></button>
      <p class="coach" aria-live="polite" id="coach">${t('点击键帽播放，或在此处按组合键', 'Click the keys or try the shortcut here')}</p>
      <div class="controls">
       ${button('prev', 'right', t('上一步', 'Previous step'))}
       <button id="practice">${t('开启按键体验', 'Try shortcuts')}</button>
       ${button('next', 'right', t('下一步', 'Next step'))}
       <button id="replay" hidden>${svg('undo')} ${t('重来', 'Replay')}</button>
      </div>
    </div>
    <ol>
      ${tour.map(([ico, title, body], i) => '<li><button data-step="' + i + '">' + svg(ico) + title + '</button><p>' + body + '</p></li>').join('')}
    </ol>
   </div>
   <p class="tour-note">${t('组合键仅在体验区获得焦点时生效。系统可能占用部分快捷键，可随时改用点击、触控或滚动，按 Esc 退出。', 'Shortcuts only work while the practice area is focused. If your system reserves a key, click, tap or scroll instead. Press Esc to exit.')} <a href="${docs}shortcuts.md">${t('全部快捷键', 'All shortcuts')} ↗</a></p>

  </div>
 </section>

 <section class="wrap block extras" id="features">
   <div class="eyebrow">${t('桌面端功能', 'On the desktop')}</div>
   <h2>${t('小便签，也能写成长文。', 'A quick note can grow.')}</h2>
   <div class="feature-pair">
    <article><div class="diagram">
      <img loading="lazy" src="${root}assets/${en ? 'en-' : ''}map.png" alt="${t('从带书到场到带书回家，12 个步骤折回三行', 'Twelve steps from arrival to taking a book home, folded into rows')}">
     </div>
     <h3>${t('复杂的流程，顺着读', 'Follow the whole flow')}</h3><p>${t('表格里直接改单元格，公式就地显示。横向 Mermaid 流程图太长时，步骤会折回下一行。', 'Edit tables in place and see formulas as you write. A long Mermaid flowchart folds back at the edge of the page.')}</p>
     <a href="#playground" id="flow-example">${t('试着改一个步骤', 'Edit the flowchart')} ${svg('right')}</a>
    </article>
    <article><div class="exports">
      <img loading="lazy" src="${root}assets/${en ? 'en-' : ''}pdf-sheet.png" alt="PDF">
      <img loading="lazy" src="${root}assets/${en ? 'en-' : ''}long-sheet.png" alt="PNG">
     </div>
     <h3>${t('打印成册，或分享长图', 'Print a page or share an image')}</h3><p>${t('先看清每一页在哪里断开，再导出 PDF。要发到群里，可以把整篇内容导成一张长图。', 'Check page breaks before exporting a PDF, or share the entire document as one long PNG in a group chat.')}</p>
     <a href="${docs}user-guide.md">${t('使用手册', 'User guide')} ${svg('arrow')}</a>
    </article>
   </div>
   <div class="more">
    <article>${svg('book')}<h3>${t('你的本地文件夹', 'Your own folders')}</h3><p>${t('直接打开 .md、.markdown 和 .txt 文件。把已有目录加进工作区，换个编辑器也能接着写。', 'Open .md, .markdown and .txt files directly. Add an existing folder and keep your notes readable in other editors.')}</p></article>
    <article>${svg('note')}<h3>${t('图片跟着文档走', 'Images travel with the file')}</h3><p>${t('粘贴的图片可保存在文档旁边，也可以为不同文件夹设置自己的图片目录。', 'Keep pasted images next to each document, or give different folders their own image rules.')}</p></article>
    <article>${svg('moon')}<h3>${t('把页面调成你喜欢的样子', 'Make the page yours')}</h3><p>${t('切换明暗主题时保留字号和行距。可以导入 CSS 主题，也可以开启打字机模式。', 'Keep your type size and spacing when switching themes. Import a CSS theme or turn on typewriter mode.')}</p></article>
   </div>
 </section>
 <section id="performance" class="performance">
  <div class="wrap">
   <div class="eyebrow">Jot Markdown Engine　/　${stats.date}</div>
   <h2>${t('一篇长文，多久能动笔？', 'How soon can you start writing?')}</h2>
   <p>${t('Jotiva 和上面的体验区都用了开源的 Jot Markdown 编辑器。长文在后台解析，先把你眼前这一段显示出来。', 'Jotiva and the playground share the open-source Jot Markdown editor. It parses long files in a worker and prioritizes the text in view.')}</p>
   <div class="actions"><a id="long-read" class="cta primary" href="#playground">${svg('book')}${t('试写约 1 MiB 长文', 'Try a 1 MiB document')}</a><a class="textlink" href="${component}">${svg('github')}${t('查看引擎源码', 'Engine source')}</a></div>
   <div class="metrics">
    ${metrics.map(([name, sub], i) => '<div><strong>' + stats.values[i] + '<small> ms</small></strong><h3>' + name + '</h3><p>' + sub + '</p></div>').join('')}
   </div>
   <p class="conditions">${t('引擎基准 · Apple M3，Chrome 158，约 1 MiB 混合文档，预热 1 次后取 5 次中位数。三项都从已运行的编辑器开始打开文档时计时，均不含应用启动。体验区的长文是独立示例。', 'Engine benchmark · Apple M3, Chrome 158, 1 MiB mixed document. Medians of 5 runs after one warm-up. All times start when the running editor opens the document, excluding app launch. The playground uses a separate sample.')} <a href="${root}data/first-edit-${stats.date}.json">${t('原始样本', 'Raw samples')} ↗</a></p>
   <details><summary>${t('更多实测结果与测试方法', 'More measurements and methodology')}</summary>
    <p>${t('表格排版 · 完成内容解析和挂载后，200 张表格首次布局的中位数为', 'Table layout · After parsing and mounting 200 tables, median initial layout took')} ${stats.layout} ms${t('，第二轮为', ', with a second run of')} ${stats.repeat} ms${t('。每轮各 10 次。仅计布局，不含导出。', '. Ten samples per run. Export time is excluded.')} <a href="${root}data/static-tables-${stats.date}.json">${t('布局样本', 'Layout data')} ↗</a></p>
    <p>${t('桌面前端 · Apple M3、Playwright WebKit、模拟 IPC，编辑器 ' + stats.switchEditor + '。用键盘在长短文之间往返 250 次，返回长文到正文获焦的中位数为', 'Desktop frontend · Apple M3, Playwright WebKit with simulated IPC, editor ' + stats.switchEditor + '. Across 250 round trips between two tabs, the median from keypress to focus on the long document was')} ${stats.switchLong} ms${t('。11 个抽查点都回到第 1154 节。计时含自动化调度，不代表页面完成布局。', '. All 11 checks returned to section 1154. Timing includes automation overhead and ends before layout is checked.')} <a href="${root}data/webkit-${stats.date}.json">${t('切换样本', 'Tab data')} ↗</a></p>
    <p>${t('实际表现因设备和内容而异。体验区使用桌面版锁定的编辑器，基准来自引擎仓库的测试构建。', 'Results depend on the device and document. The live demo uses the desktop dependency. Engine results come from the benchmark build.')} <a href="${component}/tree/main/benchmarks">${t('测试方法', 'Benchmark suite')} ↗</a></p>
   </details>
  </div>
 </section>
 <section id="download" class="wrap block downloads">
  <div>
   <div class="eyebrow">Jotiva v${release}</div>
   <h2>${t('下载 Jotiva', 'Get Jotiva')}</h2>
   <p>${t('免费开源，采用 MIT 许可证。', 'Free and open source under the MIT license.')}</p>
   <div class="download-links"><a href="${docs}user-guide.md">${svg('book')}${t('安装指南', 'Install guide')}</a><a href="${repo}/releases/latest">${svg('undo')}${t('最新版本', 'Latest release')}</a></div>
  </div>
  <div class="packages">
    ${sys(t('下载安装包', 'Download platform'))}
    ${installers.map(([desc, files], i) => '<div data-platform="' + iconsOS[i] + '"><p>' + desc + '</p>' + files.map(([label, file, help]) => '<a href="' + repo + '/releases/download/v' + release + '/Jotiva_' + release + '_' + file + '">' + svg('download-icon') + '<b>' + label + '</b><span>' + help + '</span>' + svg('right') + '</a>').join('') + '</div>').join('')}
  </div>
 </section>
</main>
<footer class="wrap"><a href="#top" class="brand"><img src="${root}assets/jot.svg" alt="" width="34" height="34">Jotiva</a>
 <a href="${repo}">${svg('star')} GitHub Star</a>
 <a href="${en ? docs + 'contributing.md' : repo + '/blob/main/CONTRIBUTING.md'}">${svg('branch')} ${t('参与贡献', 'Contribute')}</a>
 <a href="${root}../jot-md-engine/">${t('组件体验', 'Engine demo')} ↗</a>
 <a href="${repo}/issues">${t('反馈问题', 'Issues')}</a>
 <a href="${repo}/blob/main/LICENSE">MIT</a>
 <a href="${root}licenses.txt">${t('第三方许可', 'Licenses')}</a>
 <a href="${root}rust-notices.html">Rust</a>
</footer>
</body>
</html>`;
}
