"""Replay outline clicks in a narrow Live Preview pane and observe the actual heading on every frame."""


def sample_document():
    # Wrap nested list items and table cells at desktop sidebar widths, as in a project issue log.
    detail = "窄窗口里这段内容会换行，滚动定位应跟随标题。" * 4
    items = "\n".join(f"- [x] 检查项目 {i} {detail}\n  - 验证结果 {detail}" for i in range(18))
    table = "\n".join(f"| 项目 {i} | `verify-document-window-{i}` | {detail} |" for i in range(6))
    table = f"| 范围 | 测试入口 | 结果 |\n| --- | --- | --- |\n{table}"
    return (f"### 待优化问题\n{items}\n\n### 折叠便签与靠边收起\n{detail}\n\n"
            f"### 便签复核\n\n{table}\n\n{detail}\n\n### 历史验证记录\n\n{table}\n")


def check_outline(page, url):
    failures = []
    for width, height, target in ((940, 640, 1), (940, 640, -1), (890, 600, -1)):
        page.set_viewport_size({"width": width, "height": height})
        page.goto(url)
        page.add_style_tag(content=".workspace { --workspace-preferred-sidebar: 232px; --workspace-preferred-inspector: 305px; }")
        page.locator(".cm-content").wait_for()
        page.get_by_role("button", name="显示或隐藏右侧栏").click()
        rows = page.locator(".jot-outline__row")
        rows.nth(1).wait_for()
        rows.first.click()
        page.wait_for_function("""title => {
          const line = window.getSelection()?.anchorNode?.parentElement?.closest('.cm-line');
          const top = document.querySelector('.cm-scroller').getBoundingClientRect().top;
          return line?.textContent.includes(title) && Math.abs(line.getBoundingClientRect().top - top) < line.offsetHeight * 2;
        }""", arg=rows.first.inner_text().strip())
        # Let the first click's Live Preview layout settle before triggering the distant jump.
        page.evaluate("""() => new Promise((resolve, reject) => {
          const scroller = document.querySelector('.cm-scroller');
          const start = performance.now();
          let height = -1, stable = 0;
          function sample() {
            if (scroller.scrollHeight === height) stable++;
            else { height = scroller.scrollHeight; stable = 0; }
            if (stable >= 4) resolve();
            else if (performance.now() - start > 2000) reject(Error('First heading layout did not settle'));
            else requestAnimationFrame(sample);
          }
          requestAnimationFrame(sample);
        })""")
        heading = rows.nth(target)
        title = heading.inner_text().strip()
        # Arm before Playwright clicks. Merely checking the eventual selected row misses both regressions.
        heading.evaluate("""(button, title) => {
          window.outlineTrace = new Promise(resolve => button.addEventListener('click', () => {
            const scroller = document.querySelector('.cm-scroller');
            const content = scroller.querySelector('.cm-content');
            const start = performance.now(), frames = [];
            function sample() {
              const line = [...content.querySelectorAll('.cm-line')].find(el =>
                el.textContent.trim().replace(/^#{1,6}\\s+/, '') === title);
              const y = line && Math.round(line.getBoundingClientRect().top - scroller.getBoundingClientRect().top);
              const scroll = scroller.scrollTop, remaining = scroller.scrollHeight - scroller.clientHeight - scroll;
              frames.push({scroll, y, remaining, lineHeight: line?.offsetHeight ?? 0});
              if (performance.now() - start < 1500) requestAnimationFrame(sample);
              else resolve(frames);
            }
            requestAnimationFrame(sample);
          }, {once:true}));
        }""", title)
        heading.click()
        frames = page.evaluate("window.outlineTrace")
        last = frames[-1]
        # At EOF it may be physically impossible to place a heading on the first line.
        y = last.get("y")
        viewport = page.locator(".cm-scroller").evaluate("el => el.clientHeight")
        aligned = y is not None and 0 <= y < viewport and (
            y <= last["lineHeight"] * 2 or last["remaining"] <= 1)
        # scrollTop can legitimately change to keep the heading still as the table above it grows.
        # Once the heading appears, track its pixels relative to the viewport instead.
        best_y = None
        stable = True
        for frame in frames:
            position = frame.get("y")
            if position is None or not 0 <= position < viewport:
                if best_y is not None:
                    stable = False
                continue
            if best_y is not None and position > best_y + frame["lineHeight"] and frame["remaining"] > 1:
                stable = False
            best_y = position if best_y is None else min(best_y, position)
        trace = [(frame["scroll"], frame.get("y")) for frame in frames]
        changes = [entry for i, entry in enumerate(trace) if not i or entry != trace[i - 1]]
        print(f"{width}x{height} {title}: viewport={viewport}, {len(changes)} distinct frames, "
              f"(scroll, heading top)={changes[:8]}, final={changes[-1]}", flush=True)
        if not aligned or not stable:
            failures.append(f"{title}: aligned={aligned}, stayed in position={stable}, final top={y}px")
    assert not failures, "\n".join(failures)
