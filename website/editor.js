import '@jot-md/editor/math.css';
import { MarkdownEditor, createMermaidPlugin, createLazyKaTeXRenderer } from '@jot-md/editor';
import { adaptiveFlowcharts } from '@jot-md/editor/mermaid/elk';
import { samples } from './samples.js';

export async function mountPlayground(en) {
  const $ = (s) => document.querySelector(s);
  const shell = $('#playground'),
    root = $('#editor'),
    docs = samples(en),
    status = $('#engine-info');
  const list = [...shell.querySelectorAll('[data-doc]')],
    tabs = [...shell.querySelectorAll('[data-mode]')];
  const compact = matchMedia('(max-width: 720px)');
  const current = new Map();
  let index = 0,
    mode = 'live-preview',
    editor,
    worker,
    generation = 0,
    pending = Promise.resolve();
  const t = (zh, english) => (en ? english : zh);
  const label = (i) => docs[i][1] + '.md';
  const error = (e) => {
    console.error(e);
    status.textContent = t('编辑器加载异常，请刷新重试。', 'Editor unavailable. Reload to try again.');
    shell.dataset.error = 'true';
  };
  function count(text) {
    $('#characters').textContent =
      text.length.toLocaleString(en ? 'en' : 'zh-CN') + t(' 字符', ' characters');
  }
  function sync() {
    tabs.forEach((b) => b.setAttribute('aria-pressed', b.dataset.mode === mode));
    list.forEach((b, i) => b.setAttribute('aria-pressed', i === index));
    $('#file-title').textContent = label(index);
    status.textContent = tabs.find((b) => b.dataset.mode === mode).title;
    count(editor.value);
  }
  function sidebar(open) {
    shell.dataset.sidebar = open ? 'open' : 'closed';
    $('#sidebar-toggle').setAttribute('aria-expanded', String(open));
    $('#filename').setAttribute('aria-expanded', String(open));
  }
  function layout() {
    return {
      fontFamily: '-apple-system,BlinkMacSystemFont,"PingFang SC","Segoe UI",sans-serif',
      fontSize: compact.matches ? 15 : 17,
      codeBlockWrap: 'wrap',
      metrics: { paragraphLineHeight: compact.matches ? 25 : 29 },
    };
  }
  function dispose() {
    editor?.dispose();
    worker?.terminate();
  }
  function queue(fn) {
    pending = pending.then(fn).catch(error);
    return pending;
  }
  async function open(i, reset = false) {
    if (editor) {
      await editor.input.settled();
      current.set(index, { value: editor.confirmedValue, history: editor.captureHistory() });
      dispose();
    }
    if (reset) current.delete(i);
    index = i;
    const draft = current.get(i);
    worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    worker.onerror = error;
    editor = new MarkdownEditor({
      root,
      mode,
      locale: en ? 'en' : 'zh-CN',
      history: draft?.history,
      theme: { layout: layout() },
      resolveImageSrc: () => undefined,
      session: {
        endpoint: worker,
        documentId: 'example-' + i,
        generation: ++generation,
        source: draft?.value ?? docs[i][2](),
        syntaxProfile: {
          id: 'default',
          version: 1,
          enabledExtensions: [{ id: 'commonmark-fence-language', version: '1.0.0' }],
        },
      },
      plugins: [createMermaidPlugin({ enabled: true, ...adaptiveFlowcharts })],
      surface: { renderMath: createLazyKaTeXRenderer() },
      onError: error,
    });
    await editor.open();
    // Place the initial caret between blocks without scrolling the host page.
    // input.setSelection() requests scrollIntoView, even for an unfocused editor.
    if (!draft && i !== 5 && mode !== 'preview') {
      editor.input.view.dispatch({ selection: { anchor: editor.value.indexOf('\n') + 1 } });
    }
    editor.onDocumentChange(({ value }) => count(value));
    sync();
    shell.dataset.ready = 'true';
  }
  sidebar(!compact.matches);
  compact.addEventListener('change', () => {
    sidebar(!compact.matches);
    queue(() => editor.setLayoutStyle(layout()));
  });
  $('#filename').onclick = $('#sidebar-toggle').onclick = () => sidebar(shell.dataset.sidebar !== 'open');
  function select(i) {
    if (compact.matches) sidebar(false);
    queue(async () => {
      if (index !== i) await open(i);
    });
  }
  list.forEach((b, i) => (b.onclick = () => select(i)));
  tabs.forEach(
    (b) =>
      (b.onclick = () =>
        queue(async () => {
          await editor.input.settled();
          await editor.setMode(b.dataset.mode);
          mode = editor.mode;
          sync();
        })),
  );
  shell.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      shell.classList.remove('expanded');
      $('#expand').setAttribute('aria-pressed', 'false');
      if (compact.matches) sidebar(false);
    }
  });
  $('#expand').onclick = () => {
    $('#expand').setAttribute('aria-pressed', String(shell.classList.toggle('expanded')));
    queue(() => editor.invalidateLayout());
  };
  $('#restore').onclick = () =>
    queue(async () => {
      if (
        editor.value === docs[index][2]() ||
        confirm(t('重置这篇示例会清除对它的修改。继续吗？', 'Reset this sample and discard your edits?'))
      )
        await open(index, true);
      if (compact.matches) sidebar(false);
    });
  $('#save').onclick = () =>
    queue(async () => {
      await editor.input.settled();
      const link = document.createElement('a');
      link.download = label(index);
      link.href = URL.createObjectURL(
        new Blob([editor.confirmedValue], { type: 'text/markdown;charset=utf-8' }),
      );
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 30000);
    });
  window.addEventListener('pagehide', (e) => {
    if (!e.persisted) dispose();
  });
  await queue(() => open(0));

  // A focused CodeMirror can move the outer window when a diagram changes
  // height. Let the page finish moving first, including on older WebKit.
  function focusAfterJump() {
    let previousTop;
    function checkPosition() {
      if (document.activeElement !== shell || location.hash !== '#playground') return;
      const top = shell.getBoundingClientRect().top;
      if (top !== previousTop) {
        previousTop = top;
        requestAnimationFrame(checkPosition);
      } else if (top >= 0 && top < innerHeight / 2) {
        editor.input.view.contentDOM.focus({ preventScroll: true });
      }
    }
    requestAnimationFrame(checkPosition);
  }

  return function editSample(sample) {
    if (sample !== undefined) select(sample);
    queue(async () => {
      if (mode === 'preview') {
        await editor.setMode('live-preview');
        mode = editor.mode;
        sync();
      }
      focusAfterJump();
    });
  };
}
