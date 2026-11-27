import argparse
import json
import os
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--log-file", required=True)
    args = parser.parse_args()

    token = sys.stdin.readline().strip()
    if not token:
        return 2

    def log(message: str) -> None:
        with open(args.log_file, "a", encoding="utf-8") as handle:
            handle.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} pid={os.getpid()} {message}\n")

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self) -> None:  # noqa: N802
            if self.path != "/health":
                self.send_response(404)
                self.end_headers()
                return
            allowed = self.headers.get("X-Token") == token
            body = json.dumps(
                {"ok": allowed, "token_ok": allowed, "pid": os.getpid()},
                ensure_ascii=False,
            ).encode("utf-8")
            self.send_response(200 if allowed else 401)
            self.send_header("content-type", "application/json; charset=utf-8")
            self.send_header("content-length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, _format: str, *_args: object) -> None:
            return

    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    log(f"listening on 127.0.0.1:{args.port}")
    threading.Thread(target=server.serve_forever, daemon=True).start()

    while True:
        line = sys.stdin.readline()
        if line.strip() == "shutdown":
            log("shutdown requested")
            break
        if line == "":
            time.sleep(0.2)

    server.shutdown()
    server.server_close()
    log("stopped")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
