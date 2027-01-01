"""The file shelf, a list of paths in shelf.json that the notch keeps.

It never moves, copies or deletes a file. Taking an item off the shelf only
drops its line from that list. A file that is gone shows greyed until removed.
"""
from __future__ import annotations

import json
import os
from pathlib import Path

MAX = 12


def _key(path):
    return os.path.normcase(os.path.normpath(str(path)))


def load(path) -> list[dict]:
    """Items in the order they were added, [] when the file is missing or broken."""
    try:
        raw = json.loads(Path(path).read_text("utf-8"))
    except Exception:
        return []
    items = raw.get("items") if isinstance(raw, dict) else raw
    out, seen = [], set()
    for it in items if isinstance(items, list) else []:
        if not isinstance(it, dict) or not it.get("path"):
            continue
        k = _key(it["path"])
        if k in seen:
            continue
        seen.add(k)
        out.append({"path": str(it["path"]), "name": str(it.get("name") or Path(it["path"]).name),
                    "added": float(it.get("added") or 0)})
    return out[:MAX]


def save(items, path):
    """Writes the list through a temp file, so a crash never leaves half a file."""
    p = Path(path)
    p.parent.mkdir(parents=True, exist_ok=True)
    tmp = p.with_name(p.name + ".tmp")
    tmp.write_text(json.dumps({"items": [{"path": i["path"], "name": i["name"], "added": i["added"]}
                                         for i in items]}, indent=1), "utf-8")
    os.replace(tmp, p)


def with_status(items):
    """Copies of the items with "missing" and "folder" filled in for the card."""
    out = []
    for i in items:
        p = Path(i["path"])
        out.append(dict(i, missing=not p.exists(), folder=p.is_dir()))
    return out
