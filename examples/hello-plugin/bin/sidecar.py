#!/usr/bin/env python3
"""Minimal example sidecar: stdin token, HTTP on 127.0.0.1, JSON responses."""
import argparse
import json
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TOKEN = ""


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        sys.stderr.write("%s - %s\n" % (self.address_string(), fmt % args))

    def _authorized(self):
        return self.headers.get("X-Token", "") == TOKEN

    def _send(self, code, payload):
        body = json.dumps(payload).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if not self._authorized():
            self._send(401, {"error": "token_invalid"})
            return
        if self.path == "/health":
            self._send(200, {"ok": True})
        else:
            self._send(404, {"error": "invalid_request"})

    def do_POST(self):
        if not self._authorized():
            self._send(401, {"error": "token_invalid"})
            return
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length) if length else b"{}"
        try:
            payload = json.loads(raw or b"{}")
        except json.JSONDecodeError:
            self._send(400, {"error": "invalid_request"})
            return
        if self.path == "/api/echo":
            self._send(200, {"echo": payload})
        elif self.path == "/api/slow":
            import time

            time.sleep(5)
            self._send(200, {"slept": 5, "echo": payload})
        else:
            self._send(404, {"error": "invalid_request"})


def read_token():
    line = sys.stdin.readline()
    return line.strip()


def watch_stdin(server):
    while True:
        line = sys.stdin.readline()
        if not line:
            return
        if line.strip() == "shutdown":
            server.shutdown()
            return


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--log-file", default="")
    parser.add_argument("--data-dir", default="")
    args = parser.parse_args()

    global TOKEN
    TOKEN = read_token()
    if not TOKEN:
        print("missing token on stdin", file=sys.stderr)
        return 2

    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    print("listening on %d" % args.port, flush=True)
    threading.Thread(target=watch_stdin, args=(server,), daemon=True).start()
    server.serve_forever()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
