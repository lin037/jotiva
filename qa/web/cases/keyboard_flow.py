"""Verify keyboard focus and the visible source location after recreating a tab."""
import json
import math
import statistics
import time

from playwright.sync_api import expect


def check_keyboard_flow(context, base, records, *, rounds=3):
    records[1]["markdown"] = "# Start\n\n" + "".join(
        f"## Heading {i}\n\n- [ ] **任务 {i}** with inline `code` and text.\n\n" for i in range(2000)
    )
    for label in ("quick", "document-2", "main"):
        page = context.new_page()
        page.set_default_timeout(10000)
        page.goto(f"{base}?window={label}")
        page.wait_for_function("window.menu?.exists && document.activeElement.matches('.cm-content')")
        content = page.locator(".cm-content")
        page.keyboard.press("F6")
        expect(content).not_to_be_focused()
        page.keyboard.press("Alt+1")
        expect(content).to_be_focused()
        if label != "main":
            page.close()
            continue
        page.evaluate("notify('desktop:main-note', 2)")

        def active(note):
            page.wait_for_function("""id => document.querySelector('.document-tabs [aria-selected=true]')?.dataset.note === id
                && document.activeElement.matches('.cm-content')""", arg=str(note))

        def top_section():
            return page.evaluate("""async () => {
              const scroller = document.querySelector('.cm-scroller');
              // Let the live projection replace the initial Markdown and settle line heights.
              for (let i = 0; i < 24; i++) await new Promise(requestAnimationFrame);
              const bounds = scroller.getBoundingClientRect();
              for (const row of scroller.querySelectorAll('.cm-line')) {
                const rect = row.getBoundingClientRect();
                const index = row.textContent.match(/(?:Heading|任务) (\\d+)/);
                if (index && rect.height && rect.top >= bounds.top && rect.top < bounds.bottom) return +index[1];
              }
              throw Error('No visible section');
            }""")

        active(2)
        page.keyboard.press("Control+Shift+Tab")
        active(1)
        if rounds == 3:
            # The caret can reach the end before the last virtual line is visible.
            for _ in range(4):
                for direction, text in (("Down", "任务 1999"), ("Up", "Start")):
                    page.keyboard.press("Meta+Arrow" + direction)
                    page.wait_for_function("""text => {
                        const bounds = document.querySelector(".cm-scroller").getBoundingClientRect();
                        return [...document.querySelectorAll(".cm-line")].some(line => {
                            const rect = line.getBoundingClientRect();
                            return line.textContent.includes(text) && rect.height > 0 &&
                                rect.top < bounds.bottom && rect.bottom > bounds.top;
                        });
                    }""", arg=text)
        # Leave the caret at the beginning. It must not replace the reading position.
        page.locator(".cm-scroller").evaluate("el => el.scrollTop = el.scrollHeight * 0.57")
        before = top_section()
        assert before > 0
        timings = {1: [], 2: []}
        checkpoints = []
        for turn in range(1, rounds + 1):
            for shortcut, target in (("Control+Tab", 2), ("Control+Shift+Tab", 1)):
                start = time.perf_counter()
                page.keyboard.press(shortcut)
                active(target)
                timings[target].append(round((time.perf_counter() - start) * 1000, 2))
            if rounds > 3 and turn != 1 and turn != rounds and turn % 25:
                continue
            after = top_section()
            assert abs(after - before) <= 1, (turn, before, after)
            state = page.evaluate("""() => ({ ...workerMetrics,
                editors: document.querySelectorAll('.cm-editor').length,
                lines: document.querySelectorAll('.cm-line').length })""")
            assert state["peak"] == state["live"] == state["editors"] == 1, state
            assert 0 < state["lines"] < 2000, state
            checkpoints.append(dict(round=turn, section=after, **state))
            print(f"Tab return {turn}: section {before} -> {after}, {state}", flush=True)
        # User scrolling must replace the old anchor even if the selection did not move.
        page.locator(".cm-scroller").evaluate("el => el.scrollTop = el.scrollHeight * 0.25")
        moved = top_section()
        assert moved < before - 1
        page.keyboard.press("Control+Tab")
        active(2)
        page.keyboard.press("Control+Shift+Tab")
        active(1)
        restored = top_section()
        assert abs(restored - moved) <= 1, (moved, restored)
        if rounds > 3:
            def summary(samples):
                return dict(median=statistics.median(samples), p95=sorted(samples)[math.ceil(.95 * rounds) - 1])
            print("Tab benchmark " + json.dumps(dict(samplesMs=timings, longMs=summary(timings[1]),
                                                       shortMs=summary(timings[2]), checks=checkpoints)), flush=True)
        page.close()
