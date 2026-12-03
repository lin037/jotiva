"""Use actual WebKit key events at the first visible heading and after editor readiness."""
import json


def check_first_input(page, url, source):
    page.add_init_script("""window.firstKeys = []; window.inputFrames = {};
      function sample() {
        const editor = document.querySelector('.cm-content');
        const line = editor?.querySelector('.cm-line');
        const viewport = editor?.closest('.cm-scroller').getBoundingClientRect();
        const box = line?.getBoundingClientRect();
        if (line?.textContent.includes('Launch benchmark heading') &&
            line.checkVisibility() && box.height && box.top < viewport.bottom && box.bottom > viewport.top) {
          const time = performance.now();
          inputFrames.heading ??= time;
          if (editor.closest('[data-jot-editor-ready]')) inputFrames.ready ??= time;
          if (document.activeElement === editor) inputFrames.focus ??= time;
        }
        if (inputFrames.focus === undefined || inputFrames.ready === undefined) requestAnimationFrame(sample);
      }
      requestAnimationFrame(sample);
      addEventListener('keydown', e => {
        if (!['x', 'y'].includes(e.key)) return;
        firstKeys.push({key: e.key, at: performance.now(), trusted: e.isTrusted,
          focused: e.target.matches('.cm-content'),
          ready: !!document.querySelector('[data-jot-editor-ready]')});
      }, true);""")
    page.goto(url, wait_until="commit")
    page.wait_for_function("window.inputFrames?.heading !== undefined")
    page.keyboard.press("x")
    page.wait_for_function("window.inputFrames.focus !== undefined && window.inputFrames.ready !== undefined")
    page.keyboard.press("y")
    page.keyboard.press("Meta+s")
    page.wait_for_function("""async () => (await fixtureNote('read', {id:1})).version > 1""")
    keys = page.evaluate("window.firstKeys")
    assert [key["key"] for key in keys] == ["x", "y"] and all(key["trusted"] for key in keys), keys
    assert keys[1]["focused"] and keys[1]["ready"], keys
    body = page.evaluate("async () => (await fixtureNote('read', {id:1})).markdown")
    accepted = body == "xy" + source
    assert accepted or body == "y" + source, "First input changed unrelated text"
    if keys[0]["ready"] and keys[0]["focused"]:
        assert accepted, "First key was lost in the ready, focused editor"
    print("First input " + json.dumps({"frames": page.evaluate("inputFrames"), "keys": keys,
                                       "firstKeySaved": accepted}), flush=True)
    assert accepted, "The trusted key sent at the first visible heading was absent from the saved Markdown"


def check_open_metadata(page, url):
    page.add_init_script("""window.cardReads = 0;
      const gate = new Promise(done => window.releaseCard = done);
      window.beforeReadCard = id => { if (id === 1) { window.cardReads++; return gate; } };""")
    page.goto(url, wait_until="commit")
    page.wait_for_function("window.cardReads > 0 && document.querySelector('[data-jot-editor-ready]')")
    assert page.evaluate("document.activeElement.matches('.cm-content')"), "Ready editor waits for display metadata"
    page.keyboard.press("x")
    assert page.evaluate("window.cardReads") == 1
    # A second writer committed after open_editor_note but before the initial card response.
    page.evaluate("fixtureNote('save', {id:1, version:1, markdown:'base text remote'})")
    page.evaluate("releaseCard()")
    page.wait_for_function("async () => (await fixtureNote('read', {id:1})).markdown === 'xbase text remote'")
