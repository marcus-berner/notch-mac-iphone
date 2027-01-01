"""Send a handoff blurb to the notch Handoffs card.

The wrap skill calls this. The blurb text comes on stdin.

    python3 -I "$HOME/Library/Application Support/Notch/hooks/handoff.py" work "Project plan call" <<'EOF'
    ...blurb...
    EOF

On Windows it is python, with the folder the notch is in.
The blurb is always saved to the handoffs folder of the notch, also when the
notch is not running. Standard library only, any Python works.

One card per job. Waiting blurbs
in the same area 5+ days old are auto retired (restorable). Fresher ones are
printed after the save so the caller can retire what the new card covers.
    --replaces ID[,ID]   the new blurb covers these, they move to used
    --keep               the other waiting ones are different jobs, do not list them
Cleanup without a new blurb
    handoff.py --list [area]      waiting blurbs with their age, 5+ days flagged STALE
    handoff.py --retire ID[,ID]   move done or stale blurbs to used
    handoff.py --restore ID[,ID]  move used blurbs back to the card
Retired blurbs go to handoffs/used with a used.log line, never deleted.
"""
import json
import os
import re
import sys
import time
from pathlib import Path

def data_dir():
    """Where the notch keeps its files, on a Mac and on Windows."""
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "Notch"
    return Path(os.environ.get("LOCALAPPDATA", str(Path.home()))) / "notch"


DIR = data_dir()
ROOT = Path(__file__).resolve().parent.parent


PROMPT_ASSIST = ("Prompt assist, on. Fill gaps from the files first, state what you assume in one line, "
                 "ask pre filled questions, end with Assumed. Rule in 04 AI Stack/rules/asking.md.")


def area_names():
    """{key: name} for your areas from capture_config.json, {} when there is none."""
    p = os.environ.get("NOTCH_CAPTURE_CONFIG") or ROOT / "capture_config.json"
    try:
        areas = json.loads(Path(p).read_text("utf-8")).get("areas") or {}
    except Exception:
        return {}
    return {str(k).lower(): ((v or {}).get("name") if isinstance(v, dict) else None)
            or (str(k).upper() if len(str(k)) <= 2 else str(k).title()) for k in areas for v in [areas[k]]}


def notch_alive():
    try:
        return time.time() - float((DIR / "notch.alive").read_text()) < 15
    except Exception:
        return False


def save(area, title, text, names=None):
    area = area.strip().lower()
    names = area_names() if names is None else names
    if names and area not in names:
        raise SystemExit(f"area must be one of {', '.join(names)}")
    if not area.replace("_", "").replace("-", "").isalnum():
        raise SystemExit("area must be one word, like work")
    text = text.strip("\n")
    if not text.lstrip().lower().startswith("/start"):
        text = f"/start {area}\n{text}"        # the copy always carries the /start line
    hid = time.strftime("%Y%m%d-%H%M%S") + f"-{os.getpid()}"
    folder = DIR / "handoffs"
    folder.mkdir(parents=True, exist_ok=True)
    tmp = folder / f"{hid}.tmp"
    tmp.write_text(json.dumps({"id": hid, "area": area, "title": title.strip(),
                               "text": text, "t": time.time()}, ensure_ascii=False), "utf-8")
    os.replace(tmp, folder / f"{hid}.json")
    return hid, text


def waiting(area=None):
    """Waiting blurbs, oldest first, optionally one area."""
    out = []
    for f in sorted((DIR / "handoffs").glob("*.json")):
        try:
            d = json.loads(f.read_text("utf-8"))
        except Exception:
            continue
        d["id"] = f.stem
        if area is None or d.get("area") == area.strip().lower():
            out.append(d)
    return sorted(out, key=lambda d: d.get("t", 0))


def show(items):
    now = time.time()
    for d in items:
        days = (now - d.get("t", now)) / 86400
        age = f"{days:.0f} days old" if days >= 1 else f"{days * 24:.0f} hours old"
        stale = ", STALE, check it is still open" if days >= 5 else ""
        print(f"\n--- {d['id']} | {d.get('area')} | {d.get('title')} | {age}{stale}")
        print(d.get("text", "").strip())


def retire(ids, why):
    folder = DIR / "handoffs"
    used = folder / "used"
    used.mkdir(parents=True, exist_ok=True)
    done = []
    for hid in [i.strip() for i in ids if i.strip()]:
        try:
            os.replace(folder / f"{hid}.json", used / f"{hid}.json")
        except FileNotFoundError:
            print(f"not waiting, skipped {hid}")
            continue
        with open(used / "used.log", "a", encoding="utf-8") as fh:
            fh.write(json.dumps({"t": time.time(), "what": why, "id": hid}) + "\n")
        done.append(hid)
    return done


def home():
    """The folder that holds 01 Brain, from capture_config.json."""
    p = os.environ.get("NOTCH_CAPTURE_CONFIG") or ROOT / "capture_config.json"
    try:
        return Path(os.path.expanduser(json.loads(Path(p).read_text("utf-8"))["brain_dir"])).parent
    except Exception:
        return Path.home()


def card_gaps(text):
    """What a new chat would miss. Warns only, the card is already saved."""
    gaps = [w for w in ("Model", "Open", "Files", "First step")
            if not re.search(rf"^\W*{w}\b", text, re.I | re.M)]
    stop = "Model|Open|Done|Decided|Tried|Not yet|First step|Prompt assist"
    m = re.search(rf"^\W*Files\b[^\n]*(?:\n(?!\W*(?:{stop})\b)[^\n]+)*", text, re.I | re.M)
    for p in re.findall(r"(?:[A-Za-z]:[\\/]|0[1-4] )[^\n,;`\"*?<>|]*?\.(?:md|py|html|json|docx|pptx|xlsx|pdf|txt)\b",
                        m.group(0) if m else ""):
        if not (Path(p) if p[1:2] == ":" else home() / p).exists():
            gaps.append(f"no such file, {p}")
    return gaps


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")   # wide characters crashed --list
    args = sys.argv[1:]
    if args[:1] == ["--list"]:
        items = waiting(args[1] if len(args) > 1 else None)
        print(f"{len(items)} waiting")
        show(items)
        return
    if args[:1] == ["--restore"]:              # put used blurbs back on the card
        if len(args) < 2:
            raise SystemExit("give the ids, comma separated (see handoffs/used)")
        folder, n = DIR / "handoffs", 0
        for hid in [i.strip() for i in ",".join(args[1:]).split(",") if i.strip()]:
            try:
                os.replace(folder / "used" / f"{hid}.json", folder / f"{hid}.json")
            except FileNotFoundError:
                print(f"not in used, skipped {hid}")
                continue
            with open(folder / "used" / "used.log", "a", encoding="utf-8") as fh:
                fh.write(json.dumps({"t": time.time(), "what": "restored", "id": hid}) + "\n")
            n += 1
        print(f"restored {n}, back on the Handoffs card")
        return
    if args[:1] == ["--retire"]:
        if len(args) < 2:
            raise SystemExit("give the ids, comma separated")
        done = retire(",".join(args[1:]).split(","), "retired")
        print(f"retired {len(done)}, moved to handoffs/used")
        return
    replaces, keep, rest = [], False, []
    i = 0
    while i < len(args):
        if args[i] == "--replaces" and i + 1 < len(args):
            replaces += args[i + 1].split(",")
            i += 2
            continue
        if args[i] == "--keep":
            keep = True
        else:
            rest.append(args[i])
        i += 1
    if len(rest) < 2:
        raise SystemExit(__doc__)
    area, title = rest[0], " ".join(rest[1:])
    sys.stdin.reconfigure(encoding="utf-8")
    text = sys.stdin.read()
    if not text.strip():
        raise SystemExit("no blurb text on stdin")
    # prompt assist, every card ends with the same standing line so the
    # new chat knows how to start.
    if PROMPT_ASSIST not in text:
        text = text.rstrip() + "\n\n" + PROMPT_ASSIST + "\n"
    # never refuse. Save first,
    # auto retire 5+ day old blurbs in this area, then list fresh ones to fold.
    hid, full = save(area, title, text)
    gaps = card_gaps(text)
    if gaps:
        print(f"card gaps, {'; '.join(gaps)}. Saved anyway as {hid}, send a fixed one with --replaces {hid}")
    if replaces:
        done = retire(replaces, f"replaced by {hid}")
        print(f"replaced {len(done)} older handoff(s), moved to handoffs/used")
    others = [d for d in waiting(area) if d["id"] != hid]
    stale = [d["id"] for d in others if time.time() - d.get("t", time.time()) >= 5 * 86400]
    if stale:
        retire(stale, f"auto retired, 5+ days old, when {hid} saved")
        print(f"auto retired {len(stale)} stale handoff(s), undo with --restore {','.join(stale)}")
    others = [d for d in others if d["id"] not in stale]
    if others and not keep:
        print(f"SAVED, and {area} still has {len(others)} other waiting handoff(s), shown below.")
        print(f"Retire the ones the new card covers with --retire ID[,ID]. Leave other jobs alone.")
        show(others)
    if notch_alive():
        name = area_names().get(area.lower()) or area.title()
        print(f"notch: saved to Handoffs, {name}, {title}")
        return
    print("notch off: saved, the card shows when the notch opens")


if __name__ == "__main__":
    main()
