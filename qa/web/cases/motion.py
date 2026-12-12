"""Opening a search panel must never gate typing, dismissal or editor focus."""
from playwright.sync_api import expect

from fixtures import UI_IPC


def verify_motion(browser, url):
    page = browser.new_page(reduced_motion="no-preference")
    page.add_init_script(UI_IPC + """
      appearance.stylesheet = { css: ':root { --jot-motion-popup: 5s; --jot-motion-control: 60ms; }' };
    """)
    page.goto(url)
    editor = page.locator(".cm-content")
    editor.click()
    popup = page.locator(".workspace-search > .note-browser")
    query = page.locator(".workspace-search [role=combobox]")
    for preference in ("no-preference", "reduce"):
        page.emulate_media(reduced_motion=preference)
        page.keyboard.press("Meta+k")
        expect(query).to_be_focused()
        expect(popup).to_be_visible()
        if preference == "reduce":
            expect(popup).to_have_css("animation-name", "none")
            expect(page.locator(".icon-button").first).to_have_css("transition-duration", "0s")
        else:
            expect(popup).to_have_css("animation-duration", "5s")
            expect(page.locator(".icon-button").first).to_have_css("transition-duration", "0.06s")
        page.keyboard.press("a")
        expect(query).to_have_value("a")
        assert popup.evaluate("node => node.getAnimations().length") == (1 if preference == "no-preference" else 0)
        page.keyboard.press("Escape")
        expect(popup).to_be_hidden()
        expect(editor).to_be_focused()
    page.close()
