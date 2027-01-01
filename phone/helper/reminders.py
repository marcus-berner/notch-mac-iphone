"""Reminders, tasks that are due and the Short term list, read from the notes the same way as the notch.

  Reminders.md   "- [ ] YYYY-MM-DD | what | context"  or  "- [ ] what (YYYY-MM-DD)"
  Tasks.md       "- [ ] what (area, due Sun Dec 6, ...)"  or  "- [ ] what (area, YYYY-MM-DD)"
  Short term.md  "- [ ] YYYY-MM-DD added | what | area"

Short term lines not ticked roll over, shown "from yesterday" (or "from Dec 18").
A reminder dated today shows even when a morning recap ticked it. Ticking one of
those only hides it for today, in reminders_hidden.json.

Writes change one line only. The file is read again right before writing, the
full line must match, and every other byte of the file stays as it was.
"""
from __future__ import annotations

import os
import re
import time
from datetime import date, timedelta
from pathlib import Path

import areas as area_cfg
from conf import DONE_SCRIPT, REMINDERS, SHORT, TASKS, WINDOWS

AHEAD = 7            # days in Coming up

REM_RE = re.compile(r"^- \[( |x|X)\] (\d{4}-\d{2}-\d{2}) \| ([^|]*?)\s*(?:\||$)")
# "- [ ] what (2026-12-06)", the plain form
PLAIN_RE = re.compile(r"^- \[( |x|X)\] (.+?) \((?:[^()]*,\s*)?(\d{4}-\d{2}-\d{2})\)\s*$")
DAY_RE = re.compile(r"(?<!\d)\d{4}-\d{2}-\d{2}(?!\d)")
TASK_RE = re.compile(r"^- \[ \] (.+)$")
MONTHS = {m: i for i, m in enumerate(
    ("jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"), 1)}
DUE_RE = re.compile(r"\bdue (?:(?:mon|tue|wed|thu|fri|sat|sun)[a-z]* )?"
                    r"(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]* (\d{1,2})\b", re.I)


# ---- reading ---------------------------------------------------------------
def tail_group(line: str) -> tuple[str, str]:
    """Split "what (area, due ...)" into what and the last bracket group."""
    s = line.rstrip()
    if not s.endswith(")"):
        return s, ""
    depth = 0
    for i in range(len(s) - 1, -1, -1):
        depth += {")": 1, "(": -1}.get(s[i], 0)
        if depth == 0:
            return s[:i].rstrip(), s[i + 1:-1]
    return s, ""


def _day(s):
    try:
        return date.fromisoformat(s)
    except ValueError:
        return None


def dated(line: str):
    """(done, date, what, context) of either form, None for any other line."""
    m = REM_RE.match(line)
    if m:
        d, what, ctx = _day(m.group(2)), m.group(3).strip(), (line.split("|", 2) + ["", ""])[2].strip()
    else:
        m = PLAIN_RE.match(line)
        if not m:
            return None
        d, what, ctx = _day(m.group(3)), m.group(2).strip(), ""
    return (m.group(1) != " ", d, what, ctx) if d and what else None


def due_date(group: str, today: date) -> date | None:
    """First "due Mon Dec 6" in the bracket group. The year is whichever puts it
    closest to today, so a December list can hold January dates. Without one, the first 2026-12-06."""
    m = DUE_RE.search(group)
    if not m:
        m = DAY_RE.search(group)
        return _day(m.group()) if m else None
    mon, day = MONTHS[m.group(1).lower()], int(m.group(2))
    best = None
    for y in (today.year - 1, today.year, today.year + 1):
        try:
            d = date(y, mon, day)
        except ValueError:
            continue
        if best is None or abs((d - today).days) < abs((best - today).days):
            best = d
    return best


def parse_reminders(text: str, today: date, hidden: set[str] = frozenset()) -> dict:
    out = {"today": [], "past": [], "coming": []}
    for line in text.splitlines():
        found = dated(line)
        if not found:
            continue
        done, d, what, ctx = found
        item = {"kind": "rem", "line": line, "date": d.isoformat(), "what": what, "ctx": ctx,
                "done": done, "file": "reminders"}
        if d == today:
            if line not in hidden:                 # shown ticked or not, the recap ticks them
                out["today"].append(item)
        elif d < today and not done:
            out["past"].append(item)
        elif today < d <= today + timedelta(days=AHEAD) and not done:
            out["coming"].append(item)
    for k in out:
        out[k].sort(key=lambda i: i["date"])
    return out


def parse_tasks(text: str, today: date) -> list[dict]:
    """Open tasks with a due date of today or earlier, soonest first."""
    items = []
    for line in text.splitlines():
        m = TASK_RE.match(line)
        if not m:
            continue
        what, group = tail_group(m.group(1))
        d = due_date(group, today)
        if not d or d > today:
            continue
        area = group.split(",")[0].strip().lower() if group else ""
        items.append({"kind": "task", "line": line, "date": d.isoformat(), "what": what,
                      "area": area, "ctx": group, "done": False, "file": "tasks"})
    items.sort(key=lambda i: i["date"])
    return items


def since(d: date, today: date) -> str:
    """Roll over tag for a Short term line, "" when added today."""
    if d >= today:
        return ""
    return "from yesterday" if d == today - timedelta(days=1) else f"from {d:%b} {d.day}"


def parse_short(text: str, today: date) -> list[dict]:
    """Open Short term lines, oldest first, so roll overs sit on top."""
    items = []
    for line in text.splitlines():
        found = dated(line)
        if not found or found[0]:
            continue
        _, d, what, area = found
        items.append({"kind": "now", "line": line, "date": d.isoformat(), "what": what, "area": area.lower(),
                      "ctx": "", "since": since(d, today), "done": False, "file": "now"})
    items.sort(key=lambda i: i["date"])
    return items


def collect(rem_text: str, task_text: str, today: date, hidden: set[str] = frozenset(),
            short_text: str = "") -> dict:
    r = parse_reminders(rem_text, today, hidden)
    r["tasks"] = parse_tasks(task_text, today)
    r["now"] = parse_short(short_text, today)
    # badge, everything due today or past due that is not done yet
    r["count"] = (sum(1 for i in r["today"] if not i["done"]) + len(r["past"]) + len(r["tasks"])
                  + len(r["now"]))
    return r


# ---- Start, a chat that does the reminder ------------------------------------


def item_area(item: dict, cfg: dict) -> str:
    """The task's own area when it names one, else a guess from its words."""
    keys = {a.key for a in area_cfg.from_config(cfg)}
    if item.get("area") in keys:
        return item["area"]
    return area_cfg.guess_area(f'{item.get("what", "")} {item.get("ctx", "")}', cfg)


def starter_prompt(item: dict, area: str) -> str:
    """A prompt a fresh chat can act on. The reminder stays open until it is
    ticked, or until the chat sees proof and closes it."""
    src = {"reminders": REMINDERS.name, "now": SHORT.name}.get(item.get("file"), TASKS.name)
    head = (f"{area.upper() if len(area) <= 3 else area_cfg.default_name(area)} area. Load it like /start {area}, "
            f"skip the brief and go straight to this.") if area else "No area matched, pick the right one from the Brain."
    lines = [
        head,
        "",
        "Help me get this reminder from my notch done.",
        f"Reminder, {item.get('what', '')}",
        f"Due {item.get('date', '')}",
    ]
    if item.get("ctx"):
        lines.append(f"Context, {item['ctx']}")
    lines += [
        f"Brain line in 01 Brain/{src}",
        item.get("line", ""),
        "",
        "Do the work, or draft what I need to send (I send it myself). Ask only what you must.",
        "Leave the reminder open. It stays in the notch until I tick it there, or until I show you",
        "a screenshot that it is done. Then " + ("close it with" if DONE_SCRIPT.exists() else "tick that one line in the file."),
    ]
    if DONE_SCRIPT.exists():
        short = item.get("what", "").replace('"', "")[:80]
        lines.append(f'{"python" if WINDOWS else "python3"} -I "{DONE_SCRIPT.as_posix()}" "{short}"')
    return "\n".join(lines)


# ---- writing, one line only --------------------------------------------------
class LineChanged(Exception):
    """The line is not in the file any more (something else changed it)."""


def swap_line(path: Path, old: str, new: str) -> None:
    """Replace one exact line. Reads the file fresh, keeps line endings and every
    other line as they are, writes through a temp file."""
    raw = path.read_bytes()
    text = raw.decode("utf-8")
    nl = "\r\n" if "\r\n" in text else "\n"
    lines = text.split(nl)
    try:
        i = lines.index(old)
    except ValueError:
        raise LineChanged(old) from None
    lines[i] = new
    tmp = path.with_suffix(path.suffix + ".notch-tmp")
    tmp.write_bytes(nl.join(lines).encode("utf-8"))
    # Windows refuses to replace a file another thread has open (the background
    # refresh reads these files), so retry briefly instead of failing the action.
    for attempt in range(20):
        try:
            os.replace(tmp, path)
            return
        except PermissionError:
            if attempt == 19:
                raise
            time.sleep(0.05)


def ticked(line: str) -> str:
    return line.replace("- [ ]", "- [x]", 1)


def _last_day(line: str, today: date) -> str:
    """Swaps the last 2026-12-06 in a line for tomorrow."""
    hits = list(DAY_RE.finditer(line))
    if not hits:
        return line
    return line[:hits[-1].start()] + (today + timedelta(days=1)).isoformat() + line[hits[-1].end():]


def snoozed(line: str, today: date) -> str:
    """Open again, dated tomorrow. Reopens a line a recap already ticked."""
    if REM_RE.match(line):
        return f"- [ ] {(today + timedelta(days=1)).isoformat()}{line[16:]}"
    return "- [ ]" + _last_day(line, today)[5:] if dated(line) else line


def snoozed_task(line: str, today: date) -> str:
    """Task due tomorrow. Swaps the last "due Sun Dec 6" in the line (the one in
    the bracket at the end) for tomorrow's date, same style, else the last 2026-12-06."""
    hits = list(DUE_RE.finditer(line))
    if not hits:
        return _last_day(line, today)
    t = today + timedelta(days=1)
    m = hits[-1]
    return line[:m.start()] + f"due {t:%a %b} {t.day}" + line[m.end():]
