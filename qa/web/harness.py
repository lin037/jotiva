"""Serve the built app on loopback and run an isolated Playwright WebKit session."""
from contextlib import contextmanager
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
from threading import Thread

from playwright.sync_api import sync_playwright

PROJECT = Path(__file__).resolve().parents[2]


def add_dist_argument(parser):
    parser.add_argument("--dist", type=Path, default=PROJECT / "dist",
                        help="Built desktop frontend to test, including isolated local builds")


class Static(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


@contextmanager
def webkit_session(dist=PROJECT / "dist"):
    assert (dist / "index.html").is_file(), "Run pnpm build first"
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(Static, directory=dist)) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.webkit.launch(executable_path=os.getenv("WEBKIT_EXECUTABLE"))
                try:
                    yield browser, f"http://127.0.0.1:{server.server_port}/"
                finally:
                    browser.close()
        finally:
            server.shutdown()
            thread.join()
