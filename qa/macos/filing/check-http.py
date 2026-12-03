"""Verify the Rust HTTP client against a loopback server with a synthetic note."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import socket
import ssl
import subprocess
import tempfile
from threading import Event, Thread

HERE = Path(__file__).resolve().parent
PAYLOAD = {"state": "测试便签", "questions": {"destination": {"type": "choice"}}}
REPLY = b'{"answers":{"destination":{"type":"choice","choice":"other"}}}'


class Mock(BaseHTTPRequestHandler):
    def do_POST(self):
        content = self.rfile.read(int(self.headers["Content-Length"]))
        self.server.requests.append((
            self.path, self.headers["Authorization"], self.headers["Content-Type"], json.loads(content),
        ))
        mode = self.path.rsplit("/", 1)[-1]
        if mode == "timeout":
            self.server.done.wait(5)
            return
        status, data = {
            "ok": (200, REPLY), "redirect": (307, b""), "nul": (200, REPLY + b"\0extra"),
            "oversize": (200, b"x" * (128 * 1024 + 1)),
        }.get(mode, (int(mode) if mode.isdigit() else 500, b""))
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        if mode == "redirect":
            self.send_header("Location", f"http://127.0.0.1:{self.server.server_port}/must-not-follow")
        self.end_headers()
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory(prefix="jot-http-qa-") as directory:
    temp = Path(directory)
    def compile_probe(name):
        binary = temp / name
        subprocess.run([
            "clang", "-fobjc-arc", "-framework", "AppKit", "-framework", "Security",
            "-framework", "LocalAuthentication",
            str(HERE / f"{name}.m"), "-o", str(binary),
        ], check=True)
        return binary
    subprocess.run([compile_probe("filing-key")], check=True, timeout=4)
    build = subprocess.run(["cargo", "test", "--locked", "--manifest-path", "src-tauri/Cargo.toml",
                            "--no-run", "--message-format=json"], capture_output=True, text=True, check=True)
    client = next(obj["executable"] for obj in map(json.loads, build.stdout.splitlines())
                  if obj.get("executable") and obj["profile"]["test"])
    class IPv6Server(ThreadingHTTPServer):
        address_family = socket.AF_INET6

    cases = [("ok", "ok"), ("401", 401), ("403", 403), ("429", 429), ("503", 503),
             ("timeout", "timeout"), ("oversize", "invalid"), ("nul", "invalid"), ("redirect", 307)]

    def check(server, origin, cases, *, tls=False):
        if tls:
            cert, key = temp / "test-cert.pem", temp / "test-key.pem"
            subprocess.run(["/usr/bin/openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                            "-days", "1", "-subj", "/CN=127.0.0.1", "-keyout", key, "-out", cert],
                           check=True, capture_output=True)
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            context.load_cert_chain(cert, key)
            server.socket = context.wrap_socket(server.socket, server_side=True)
        server.requests, server.done = [], Event()
        Thread(target=server.serve_forever, daemon=True).start()
        # A loopback credential must reach the local service even with a proxy and no bypass list.
        env = {**os.environ, "no_proxy": "", "NO_PROXY": "", "http_proxy": "http://127.0.0.1:1",
               "https_proxy": "http://127.0.0.1:1", "ALL_PROXY": "http://127.0.0.1:1"}
        try:
            for mode, status in cases:
                url = f"{origin}:{server.server_port}/v1/systemone/{mode}"
                subprocess.run([client, "net::http::loopback_transport", "--exact", "--ignored"], check=True,
                               env={**env, "JOT_TEST_HTTP_URL": url, "JOT_TEST_HTTP_EXPECT": str(status),
                                    "JOT_TEST_HTTP_PAYLOAD": json.dumps(PAYLOAD)}, timeout=8)
        finally:
            server.done.set()
            server.shutdown()
        expected = [] if tls else [
            ("/v1/systemone/" + mode, "Bearer qa-fixture-key", "application/json", PAYLOAD)
            for mode, _ in cases
        ]
        assert server.requests == expected, server.requests

    with ThreadingHTTPServer(("127.0.0.1", 0), Mock) as server:
        check(server, "http://127.0.0.1", cases)
    with IPv6Server(("::1", 0), Mock) as server:
        check(server, "http://[::1]", [("ok", "ok")])
    with ThreadingHTTPServer(("127.0.0.1", 0), Mock) as server:
        check(server, "https://127.0.0.1", [("ok", "tls")], tls=True)
    print("Native client passed credential binding, HTTP errors, timeout, response limits, redirects, IPv4/IPv6 proxy bypass and rejection of an untrusted TLS certificate before POST.")
