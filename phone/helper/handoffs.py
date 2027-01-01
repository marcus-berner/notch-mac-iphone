"""The handoff cards that wait, one small file each. A used one moves to the used folder, nothing is thrown away."""
import json
import os
import time

from conf import STORE

DIR = STORE / "handoffs"


def waiting():
    """Oldest first."""
    out = []
    for f in sorted(DIR.glob("*.json")):
        try:
            d = json.loads(f.read_text("utf-8"))
        except (OSError, ValueError):
            continue
        if isinstance(d, dict):
            out.append(dict(d, id=f.stem))
    return sorted(out, key=lambda d: d["t"] if isinstance(d.get("t"), (int, float)) else 0)


def _log(what, i):
    with open(DIR / "used" / "used.log", "a", encoding="utf-8") as fh:
        fh.write(json.dumps({"t": time.time(), "what": what, "id": i}) + "\n")


def retire(i, why):
    """False when it is not there any more. `i` must come from waiting(), never straight from outside."""
    (DIR / "used").mkdir(parents=True, exist_ok=True)
    try:
        os.replace(DIR / f"{i}.json", DIR / "used" / f"{i}.json")
    except FileNotFoundError:
        return False
    _log(why, i)
    return True


def restore(i):
    try:
        os.replace(DIR / "used" / f"{i}.json", DIR / f"{i}.json")
    except FileNotFoundError:
        return False
    _log("restored", i)
    return True
