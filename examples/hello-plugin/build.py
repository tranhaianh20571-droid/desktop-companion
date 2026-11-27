#!/usr/bin/env python3
"""Build hello-<version>.zip from this folder."""
import json
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "dist"


def main() -> int:
    manifest = json.loads((ROOT / "plugin.json").read_text(encoding="utf-8"))
    version = manifest["version"]
    OUT.mkdir(exist_ok=True)
    target = OUT / f"hello-{version}.zip"
    files = [ROOT / "plugin.json"]
    for folder in ("ui", "bin"):
        files.extend(path for path in (ROOT / folder).rglob("*") if path.is_file())
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(files):
            archive.write(path, path.relative_to(ROOT).as_posix())
    print(target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
