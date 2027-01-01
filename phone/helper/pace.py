"""How long the session and the week last, and the week as a line. The same sums as the
notch, from the readings it keeps."""
import math

H = 3600
WEEK_LEN = 168 * H
WHOLE = "whole"                             # lasts to the reset
# length, the shortest time that says something, the time is told to this
SESSION, WEEK = (5 * H, 0.25 * H, 300), (WEEK_LEN, 6 * H, H)
RISE, JUMP = 2, 3                           # less is nothing, one step with most of the rise is no pace


def track(d):
    """A list of readings from the file, empty when anything in it is odd."""
    d = d if isinstance(d, dict) else {}
    try:
        v = [(float(x[0]), float(x[1])) for x in d.get("v") or []]
    except (TypeError, ValueError, IndexError, KeyError):
        v = []
    good = all(math.isfinite(n) for x in v for n in x) and all(a[0] < b[0] for a, b in zip(v, v[1:]))
    reset = d.get("reset")
    return {"reset": reset if isinstance(reset, (int, float)) else None, "v": v if good else []}


def lasts(kind, t, now):
    """When it is used up in Unix seconds, WHOLE, or None when there is too little to go on."""
    (length, least, step), v = kind, t["v"]
    if not v:
        return None
    a, b = v[0], v[-1]
    time, rise, left = b[0] - a[0], b[1] - a[1], 100 - b[1]
    end = b[0] + length if t["reset"] is None else t["reset"]
    if time < least or left <= 0 or end <= now:
        return None
    if rise < RISE:
        return WHOLE if RISE / time * (end - b[0]) < left else None
    most = max(y[1] - x[1] for x, y in zip(v, v[1:]))
    if most > JUMP and most > rise * 2 / 3:
        return None
    until = b[0] + left * time / rise
    if until >= end:
        return WHOLE
    told = until // step * step
    return (told if told > now else until) if until > now else None


def line(t, reset):
    """The readings of the week that runs now, as how far into the week (0 to 1) and percent."""
    at = [((x - reset) / WEEK_LEN + 1, p) for x, p in t["v"]] if reset else []
    return [(x, p) for x, p in at if 0 <= x <= 1]


def over(week, reset, now):
    """Percent of the week used over an even pace, less than 0 is under."""
    return round(week - min(1, max(0, 1 - (reset - now) / WEEK_LEN)) * 100)


def ahead(reset, left, last):
    """Where the line is going from its last point. The first day says nothing."""
    x, pct = last
    if x < 1 / 7 or pct <= 0 or pct >= 100:
        return None
    if isinstance(left, (int, float)):
        to = ((left - reset) / WEEK_LEN + 1, 100)
    elif left is None and 100 * x / pct < 1:
        to = (100 * x / pct, 100)
    else:
        to = (1, min(100, pct / x))
    return to if to[0] > x else None
