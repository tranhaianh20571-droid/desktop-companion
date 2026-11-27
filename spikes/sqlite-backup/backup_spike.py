"""P0-3 spike: back up two live SQLite databases (WAL) plus media/files.

This uses synthetic data only. It does not read the real notice-hub database.
"""

from __future__ import annotations

import hashlib
import json
import os
import random
import shutil
import sqlite3
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent
WORK = ROOT / f"work-{os.getpid()}"
REPORT = ROOT / "backup-report.json"
BLOB_COUNT = 50
TASK_SEED = 1200
MEDIA_SEED = 600


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def open_db(path: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(path, timeout=10)
    conn.execute("PRAGMA journal_mode=WAL")
    conn.execute("PRAGMA synchronous=NORMAL")
    return conn


def make_data() -> tuple[sqlite3.Connection, sqlite3.Connection, Path, Path]:
    main = WORK / "data" / "digest.sqlite3"
    media = WORK / "data" / "source-media" / "index.sqlite3"
    files = WORK / "data" / "files"
    blobs = WORK / "data" / "source-media"
    main.parent.mkdir(parents=True, exist_ok=True)
    media.parent.mkdir(parents=True, exist_ok=True)
    files.mkdir(parents=True, exist_ok=True)

    main_conn = open_db(main)
    main_conn.executescript(
        """
        CREATE TABLE task (
            id INTEGER PRIMARY KEY,
            summary TEXT NOT NULL,
            deadline TEXT,
            source TEXT
        );
        CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT);
        INSERT INTO setting VALUES ('whitelist', 'group-a,group-b');
        """
    )
    for index in range(1, TASK_SEED + 1):
        main_conn.execute(
            "INSERT INTO task VALUES (?, ?, ?, ?)",
            (index, f"合成待办 {index}", "2026-11-21 10:00", "dingtalk"),
        )
    main_conn.commit()

    media_conn = open_db(media)
    media_conn.executescript(
        """
        CREATE TABLE media (
            id TEXT PRIMARY KEY,
            task_id INTEGER NOT NULL,
            sha TEXT NOT NULL,
            name TEXT NOT NULL
        );
        """
    )
    for index in range(1, MEDIA_SEED + 1):
        media_conn.execute(
            "INSERT INTO media VALUES (?, ?, ?, ?)",
            (f"{index:064x}", index, f"sha-{index}", f"file-{index}.bin"),
        )
    media_conn.commit()

    random.seed(20261120)
    for index in range(1, BLOB_COUNT + 1):
        (blobs / f"{index:064x}.blob").write_bytes(os.urandom(4096))
        (files / f"file-{index}.bin").write_bytes(os.urandom(2048))
    return main_conn, media_conn, main, media


def writer(db_path: Path, table: str, start_id: int, stop: threading.Event) -> None:
    conn = open_db(db_path)
    next_id = start_id
    try:
        while not stop.is_set():
            if table == "task":
                conn.execute(
                    "INSERT INTO task VALUES (?, ?, ?, ?)",
                    (next_id, f"写入中 {next_id}", "2026-11-22 09:00", "wechat"),
                )
            else:
                conn.execute(
                    "INSERT INTO media VALUES (?, ?, ?, ?)",
                    (f"{next_id:064x}", next_id, f"sha-{next_id}", f"file-{next_id}.bin"),
                )
            conn.commit()
            next_id += 1
            time.sleep(0.002)
    finally:
        conn.close()


def copy_tree(source: Path, target: Path) -> dict[str, int]:
    target.mkdir(parents=True, exist_ok=True)
    count = 0
    total = 0
    for item in source.rglob("*"):
        if not item.is_file():
            continue
        relative = item.relative_to(source)
        destination = target / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(item, destination)
        count += 1
        total += destination.stat().st_size
    return {"files": count, "bytes": total}


def copy_blobs(source: Path, target: Path) -> dict[str, int]:
    target.mkdir(parents=True, exist_ok=True)
    count = 0
    total = 0
    for item in source.glob("*.blob"):
        destination = target / item.name
        shutil.copy2(item, destination)
        count += 1
        total += destination.stat().st_size
    return {"files": count, "bytes": total}


def main() -> int:
    if WORK.exists():
        shutil.rmtree(WORK)
    WORK.mkdir(parents=True)
    main_conn, media_conn, main_db, media_db = make_data()
    stop = threading.Event()
    threads = [
        threading.Thread(target=writer, args=(main_db, "task", TASK_SEED + 1, stop), daemon=True),
        threading.Thread(target=writer, args=(media_db, "media", MEDIA_SEED + 1, stop), daemon=True),
    ]
    for thread in threads:
        thread.start()
    time.sleep(0.8)

    started = time.time()
    backup_main = WORK / "backup" / "digest.sqlite3"
    backup_media = WORK / "backup" / "source-media" / "index.sqlite3"
    backup_main.parent.mkdir(parents=True, exist_ok=True)
    backup_media.parent.mkdir(parents=True, exist_ok=True)

    with sqlite3.connect(backup_main) as destination:
        main_conn.backup(destination)
    with sqlite3.connect(backup_media) as destination:
        media_conn.backup(destination)

    media_copy = copy_blobs(WORK / "data" / "source-media", WORK / "backup" / "source-media")
    files_copy = copy_tree(WORK / "data" / "files", WORK / "backup" / "files")
    stop.set()
    for thread in threads:
        thread.join(timeout=2)
    elapsed_ms = int((time.time() - started) * 1000)

    def counts(conn: sqlite3.Connection, table: str) -> tuple[int, int]:
        row = conn.execute(f"SELECT COUNT(*), COALESCE(MAX(rowid), 0) FROM {table}").fetchone()
        return int(row[0]), int(row[1])

    source_tasks = counts(main_conn, "task")
    source_media = counts(media_conn, "media")
    with sqlite3.connect(backup_main) as conn:
        backup_tasks = counts(conn, "task")
        integrity_main = conn.execute("PRAGMA integrity_check").fetchone()[0]
    with sqlite3.connect(backup_media) as conn:
        backup_media_counts = counts(conn, "media")
        integrity_media = conn.execute("PRAGMA integrity_check").fetchone()[0]

    blob_matches = 0
    for source in (WORK / "data" / "source-media").glob("*.blob"):
        target = WORK / "backup" / "source-media" / source.name
        if target.is_file() and sha256(source) == sha256(target):
            blob_matches += 1
    file_matches = 0
    for source in (WORK / "data" / "files").glob("*"):
        target = WORK / "backup" / "files" / source.name
        if target.is_file() and sha256(source) == sha256(target):
            file_matches += 1

    report = {
        "source": {
            "tasks": source_tasks[0],
            "max_task_id": source_tasks[1],
            "media": source_media[0],
            "max_media_id": source_media[1],
        },
        "backup": {
            "tasks": backup_tasks[0],
            "max_task_id": backup_tasks[1],
            "media": backup_media_counts[0],
            "max_media_id": backup_media_counts[1],
            "integrity_main": integrity_main,
            "integrity_media": integrity_media,
            "blobs": media_copy["files"],
            "blob_matches": blob_matches,
            "files": files_copy["files"],
            "file_matches": file_matches,
        },
        "duration_ms": elapsed_ms,
        "pass": (
            integrity_main == "ok"
            and integrity_media == "ok"
            and backup_tasks[0] >= TASK_SEED
            and backup_media_counts[0] >= MEDIA_SEED
            and backup_tasks[0] <= source_tasks[0]
            and backup_media_counts[0] <= source_media[0]
            and blob_matches == BLOB_COUNT
            and file_matches == BLOB_COUNT
        ),
    }
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report["pass"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
