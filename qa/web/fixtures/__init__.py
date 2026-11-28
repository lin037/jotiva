"""Tauri IPC fixtures for the WebKit suites."""
from pathlib import Path

HERE = Path(__file__).resolve().parent
MACOS_ENV = (HERE / "macos-env.js").read_text()
UI_IPC = MACOS_ENV + (HERE / "ui-ipc.js").read_text()
DOCUMENT_IPC = MACOS_ENV + (HERE / "document-ipc.js").read_text()
