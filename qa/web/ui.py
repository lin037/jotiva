"""Run the WebKit UI suite or replay a single settings or window scenario."""
import argparse

from cases.images import check_image_settings_and_picker
from cases.motion import verify_motion
from cases.quick_note import verify_cover_action, verify_folded_actions, verify_quick_appearance, verify_quick_search_chrome
from cases.settings import verify_associations, verify_filing_settings, verify_language, verify_startup, verify_settings_help, verify_shortcut_settings
from cases.table_widths import verify_table_widths
from cases.workspace import verify_archive_move, verify_desktop_titlebar, verify_tree_focus, verify_workspace, verify_terminal_layout, verify_reference_panel
from fixtures import UI_IPC
from harness import add_dist_argument, webkit_session


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--quick-appearance", action="store_true")
    mode.add_argument("--folded", action="store_true")
    mode.add_argument("--windows-titlebar", action="store_true")
    mode.add_argument("--tree-focus", action="store_true")
    mode.add_argument("--shortcut-settings", action="store_true")
    mode.add_argument("--filing-settings", action="store_true")
    mode.add_argument("--image-settings", action="store_true")
    mode.add_argument("--terminal-layout", action="store_true")
    mode.add_argument("--table-widths", action="store_true")
    mode.add_argument("--archive-move", action="store_true")
    add_dist_argument(parser)
    options = parser.parse_args()
    with webkit_session(options.dist) as (browser, url):
        if options.table_widths:
            verify_table_widths(browser, url)
        elif options.archive_move:
            verify_archive_move(browser, url)
        elif options.terminal_layout:
            verify_terminal_layout(browser, url)
        elif options.quick_appearance:
            verify_quick_search_chrome(browser, url)
            verify_quick_appearance(browser, url)
        elif options.folded:
            verify_folded_actions(browser, url)
        elif options.windows_titlebar:
            verify_desktop_titlebar(browser, url, "windows")
        elif options.shortcut_settings:
            verify_shortcut_settings(browser, url)
        elif options.filing_settings:
            verify_filing_settings(browser, url)
        elif options.image_settings:
            check_image_settings_and_picker(browser, url, UI_IPC)
        else:
            verify_tree_focus(browser, url)
            if not options.tree_focus:
                for platform in ("windows", "linux"):
                    verify_desktop_titlebar(browser, url, platform)
                verify_quick_search_chrome(browser, url)
                verify_quick_appearance(browser, url)
                verify_folded_actions(browser, url)
                verify_motion(browser, url)
                verify_cover_action(browser, url)
                verify_language(browser, url)
                verify_startup(browser, url)
                verify_associations(browser, url)
                verify_settings_help(browser, url)
                verify_reference_panel(browser, url)
                verify_archive_move(browser, url)
                verify_workspace(browser, url)
                verify_terminal_layout(browser, url)
    print("WebKit checks passed.")
