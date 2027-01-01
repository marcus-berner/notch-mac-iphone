"""Token and screen time numbers for the phone. Same sums as the notch."""
import json
from datetime import date, timedelta

COLS, AHEAD = 22, 4                 # weeks on the map, and weeks kept free after today once it rolls
NAMES = {"comms": ("Email", "#8E8E93"), "other": ("Other", "#48484A"), "break": ("Breaks", "#5E5CE6")}
_kept = {}                          # the ledger is over 1 MB, so it is read again only when it changed


def _num(v):
    return v if isinstance(v, (int, float)) and not isinstance(v, bool) else 0


def _json(path):
    try:
        d = json.loads(path.read_text("utf-8"))
    except (OSError, ValueError):
        return None
    return d if isinstance(d, dict) else None


def monday(d):
    return d - timedelta(days=d.weekday())


def _days(path):
    """Tokens, cost and written of each day. A file caught half written keeps the last good numbers."""
    try:
        s = path.stat()
    except OSError:
        return {}
    stamp = (str(path), s.st_mtime_ns, s.st_size)
    if _kept.get("stamp") != stamp:
        raw = (_json(path) or {}).get("days")
        if not isinstance(raw, dict):
            return _kept.get("days", {})
        days = {}
        for k, v in raw.items():
            try:
                days[date.fromisoformat(k)] = tuple(_num(v.get(x)) for x in "tco")
            except (ValueError, AttributeError):
                continue
        _kept.update(stamp=stamp, days=days)
    return _kept["days"]


def tokens(path, today):
    days = {d: v for d, v in _days(path).items() if v[0] > 0}
    if not days:
        return None
    daily = {d: v[0] for d, v in days.items()}

    def total(a, b):
        return sum(n for d, n in daily.items() if a <= d <= b)
    week, first = monday(today), min(daily)
    before, long = total(first, today - timedelta(days=1)), (today - first).days
    streak, d = 0, today if today in daily else today - timedelta(days=1)
    while d in daily:
        streak, d = streak + 1, d - timedelta(days=1)

    start = max(monday(first), week - timedelta(weeks=COLS - 1 - AHEAD))
    busy = sorted(daily.values())
    cuts = [busy[int(len(busy) * q)] for q in (.25, .5, .75)]
    cells, months, month = [], [], 0
    cramped = (start + timedelta(days=6)).month != (start + timedelta(days=13)).month
    for col in range(COLS):
        end = start + timedelta(days=col * 7 + 6)
        if end.month != month and not (col == 0 and cramped):       # a week is named after the month that starts in it
            months.append([col, f"{end:%b}" + (f" {end.year}" if end.month == 1 else "")])
        month = end.month
        for row in range(7):
            day = start + timedelta(days=col * 7 + row)
            n = daily.get(day, 0) if day <= today else 0
            cells.append([n, 1 + sum(n > c for c in cuts) if n else 0])
    best = max(sorted(daily), key=daily.get)                        # the first of equal days wins
    return {"all": sum(daily.values()), "written": sum(v[2] for v in days.values()), "cost": sum(v[1] for v in days.values()),
            "today": daily.get(today, 0), "week": total(week, today), "last": total(week - timedelta(days=7), today - timedelta(days=7)),
            "month": total(today.replace(day=1), today), "average": before // long if long else 0, "streak": streak,
            "start": start.isoformat(), "at": (today - start).days, "cells": cells, "months": months,
            "best": [best.isoformat(), daily[best]]}


def week(folder, today, look):
    """Seconds per area for Monday to Sunday, the week's biggest area first."""
    def areas(d):
        a = (_json(folder / f"{d.isoformat()}.json") or {}).get("areas")
        return {k: _num(v) for k, v in a.items()} if isinstance(a, dict) else {}
    start = monday(today)
    days = [areas(d) if d <= today else {} for d in (start + timedelta(days=i) for i in range(7))]
    total = {}
    for day in days:
        for k, v in day.items():
            total[k] = total.get(k, 0) + v
    keys = sorted(total, key=lambda k: (-total[k], k))
    named = {**look, **NAMES}
    return {"total": sum(total.values()), "own": sum(v for k, v in total.items() if k not in ("break", "other")),
            "last": sum(sum(areas(start - timedelta(days=i)).values()) for i in range(1, 8)), "at": today.weekday(),
            "areas": [[*named.get(k, (k.title(), "#8E8E93")), total[k]] for k in keys],
            "days": [[day.get(k, 0) for k in keys] for day in days]}
