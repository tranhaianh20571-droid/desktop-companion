import argparse
import json
import os
import re
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TASKS = [
    {
        "id": 1,
        "title": "提交周五实验报告",
        "source": "钉钉 · 合成",
        "deadline": "今天 18:00",
        "status": "open",
        "overdue": True,
    },
    {
        "id": 2,
        "title": "确认体测补测预约",
        "source": "钉钉 · 合成",
        "deadline": "11-23 08:30",
        "status": "open",
        "overdue": False,
    },
    {
        "id": 3,
        "title": "整理课程作业清单",
        "source": "微信 · 合成",
        "deadline": "11-24",
        "status": "done",
        "overdue": False,
    },
]


def stats() -> dict:
    open_tasks = [task for task in TASKS if task["status"] == "open"]
    return {
        "open": len(open_tasks),
        "done": len([task for task in TASKS if task["status"] == "done"]),
        "overdue": len([task for task in open_tasks if task["overdue"]]),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--log-file", required=True)
    parser.add_argument("--data-dir", required=True)
    args = parser.parse_args()

    token = sys.stdin.readline().strip()
    if not token:
        return 2

    os.makedirs(args.data_dir, exist_ok=True)

    def log(message: str) -> None:
        with open(args.log_file, "a", encoding="utf-8") as handle:
            handle.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} pid={os.getpid()} {message}\n")

    class Handler(BaseHTTPRequestHandler):
        def _send(self, status: int, body: dict) -> None:
            payload = json.dumps(body, ensure_ascii=False).encode("utf-8")
            self.send_response(status)
            self.send_header("content-type", "application/json; charset=utf-8")
            self.send_header("content-length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def _auth(self) -> bool:
            return self.headers.get("X-Token") == token

        def do_GET(self) -> None:  # noqa: N802
            if not self._auth():
                self._send(401, {"ok": False, "error": "unauthorized"})
                return
            if self.path == "/health":
                self._send(200, {"ok": True, "token_ok": True, "pid": os.getpid()})
                return
            if self.path == "/api/tasks":
                self._send(200, {"tasks": TASKS, "stats": stats()})
                return
            if self.path == "/api/migration/plan":
                self._send(
                    200,
                    {
                        "source": "合成旧库（未触碰真实群务台）",
                        "tasks": len(TASKS),
                        "media": 0,
                        "estimatedSeconds": 1,
                        "canRun": True,
                    },
                )
                return
            self._send(404, {"ok": False, "error": "not found"})

        def do_POST(self) -> None:  # noqa: N802
            if not self._auth():
                self._send(401, {"ok": False, "error": "unauthorized"})
                return
            length = int(self.headers.get("content-length", "0") or 0)
            raw = self.rfile.read(length) if length else b"{}"
            try:
                body = json.loads(raw.decode("utf-8"))
            except Exception:
                self._send(400, {"ok": False, "error": "invalid json"})
                return

            if self.path == "/api/migration/dry-run":
                self._send(
                    200,
                    {
                        "ok": True,
                        "tasks": len(TASKS),
                        "media": 0,
                        "note": "合成数据演练，不读取或写入真实群务台",
                    },
                )
                return

            match = re.fullmatch(r"/api/tasks/([1-9][0-9]{0,17})", self.path)
            if match:
                task_id = int(match.group(1))
                task = next((item for item in TASKS if item["id"] == task_id), None)
                if task is None:
                    self._send(404, {"ok": False, "error": "task not found"})
                    return
                action = body.get("action")
                if action == "done":
                    task["status"] = "done"
                elif action == "reopen":
                    task["status"] = "open"
                elif action == "delete":
                    TASKS.remove(task)
                    self._send(200, {"ok": True, "deleted": task_id})
                    return
                else:
                    self._send(400, {"ok": False, "error": "unknown action"})
                    return
                self._send(200, {"ok": True, "task": task, "stats": stats()})
                return

            self._send(404, {"ok": False, "error": "not found"})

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
