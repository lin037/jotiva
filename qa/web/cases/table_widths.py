"""Drive the real editor grid and IndexedDB in a fresh WebKit profile."""
from playwright.sync_api import expect

from fixtures import UI_IPC


def verify_table_widths(browser, url):
    page = browser.new_page(viewport={"width": 1240, "height": 820})
    page.add_init_script(UI_IPC + r"""
      note.markdown = "# Section\n\n| Field | Explanation |\n| --- | --- |\n" +
        ("| Short | " + "长文本和代码 ".repeat(30) + " |\n").repeat(5000);
      if (sessionStorage.shift) note.markdown = "Before\n\n" + note.markdown;
      if (sessionStorage.duplicate) note.markdown += "\n| Field | Explanation |\n| --- | --- |\n| A | B |";
    """)
    page.goto(url)
    grid = page.locator(".jot-table").first
    divider = grid.locator(".jot-table-column-resize")
    header = grid.locator(".jot-table-grid-header .jot-table-cell")

    def widths():
        return header.evaluate_all("cells => cells.map(c => c.getBoundingClientRect().width)")

    def settled():
        expect(divider).to_have_count(1)
        page.wait_for_function("""() => {
          const grid = document.querySelector('.jot-table');
          const cells = grid?.querySelectorAll('.jot-table-grid-header .jot-table-cell');
          return cells?.length === 2 && Math.abs([...cells].reduce((total, cell) =>
            total + cell.getBoundingClientRect().width, 0) - grid.clientWidth) < 1;
        }""")

    settled()
    initial = widths()
    assert initial[1] > initial[0] * 2
    assert grid.locator(".jot-table-row").count() < 200
    box = divider.bounding_box()
    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x + 80, y, steps=6)
    page.mouse.up()
    resized = widths()
    assert abs(resized[0] - initial[0] - 80) < 1 and abs(sum(initial) - sum(resized)) < 1
    page.evaluate("sessionStorage.shift = '1'")
    page.reload()
    settled()
    assert widths() == resized
    page.set_viewport_size({"width": 1450, "height": 820})
    page.wait_for_function("old => document.querySelector('.jot-table-cell').offsetWidth > old", arg=resized[0])
    settled()
    enlarged = widths()
    assert abs(enlarged[0] / sum(enlarged) - resized[0] / sum(resized)) < .002
    # The layout preview projects an excerpt in another Worker. It must load the same
    # document preference, including after a paper change, without editing the grid.
    page.evaluate("testEvent('desktop:editor-action', 'export')")
    dialog = page.get_by_role("dialog", name="导出文档")
    columns = dialog.locator(".jot-export-preview-frame table col")
    expect(columns).to_have_count(2)
    for paper, width in (("A4", "210mm"), ("A3", "297mm")):
        dialog.get_by_label("纸张大小").select_option(paper)
        page.wait_for_function("""width => document.querySelector('.jot-export-preview-sheet')?.style.width === width &&
            document.querySelector('.jot-export-preview-frame col')?.style.width.endsWith('%')""", arg=width)
        shares = columns.evaluate_all("cols => cols.map(c => parseFloat(c.style.width))")
        assert abs(sum(shares) - 100) < .01 and abs(shares[0] / 100 - resized[0] / sum(resized)) < .002, (shares, resized)
    dialog.get_by_role("button", name="取消", exact=True).click()
    expect(dialog).to_have_count(0)
    assert widths() == enlarged
    divider.dblclick()
    page.wait_for_function("old => document.querySelector('.jot-table-cell').offsetWidth < old", arg=resized[0])
    automatic = widths()
    page.reload()
    settled()
    assert widths() == automatic
    divider.press("ArrowRight")
    assert abs(widths()[0] - automatic[0] - 16) < 1
    page.evaluate("sessionStorage.duplicate = '1'")
    page.reload()
    settled()
    assert widths() == automatic
    page.close()
