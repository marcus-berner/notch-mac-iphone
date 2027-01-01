"""Your areas, read from the "areas" block of the notch's capture_config.json.

    "areas": {
      "work":  {"name": "Work", "color": "#0A84FF", "letter": "W",
                "words": ["client", "deck"], "section": "## Work"},
      "gym":   {"words": ["run", "lift"]}
    }

Only the key is needed. A missing name is the key in title case (two letter
keys in capitals, "ai" is AI), a missing section is "## <name>", a missing
colour comes from PALETTE, a missing letter is the first letter of the name
(two letters when another area starts the same way).

Optional top level key:
  "area_order"    keys in the order the cards show them, default is the order above
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field

from conf import CAPTURE, read_json

# Apple system colours, the ones the notch already uses, in a pleasant order
PALETTE = ("#0A84FF", "#30D158", "#FF9F0A", "#BF5AF2", "#FF375F", "#64D2FF",
           "#FFD60A", "#66D4CF", "#FF6482", "#AC8E68", "#5E5CE6", "#FF453A")
GREY = "#8E8E93"


@dataclass
class Area:
    key: str
    name: str
    color: str
    letter: str
    section: str
    words: list = field(default_factory=list)


def load_config() -> dict:
    """Read fresh each time, so a new area shows without a restart."""
    return read_json(CAPTURE)


def default_name(key: str) -> str:
    k = key.replace("_", " ").replace("-", " ").strip()
    return k.upper() if len(k) <= 2 else k.title()


def _letters(names: dict) -> dict:
    """One or two letters per area, two when the first letter is shared."""
    firsts = {}
    for k, n in names.items():
        firsts.setdefault((n[:1] or k[:1]).upper(), []).append(k)
    out = {}
    for k, n in names.items():
        n = n or k
        clash = len(firsts[(n[:1] or k[:1]).upper()]) > 1
        out[k] = (n[:1].upper() + n[1:2].lower()) if clash and len(n) > 1 else n[:1].upper()
    return out


def from_config(cfg: dict) -> list[Area]:
    """Areas in show order, every field filled in."""
    raw = cfg.get("areas") or {}
    if not isinstance(raw, dict):
        return []
    specs = {str(k).strip().lower(): (v if isinstance(v, dict) else {}) for k, v in raw.items() if str(k).strip()}
    order = [k for k in (cfg.get("area_order") or []) if k in specs]
    order += [k for k in specs if k not in order]
    names = {k: str(specs[k].get("name") or default_name(k)) for k in order}
    letters = _letters(names)
    taken = {str(s.get("color")).upper() for s in specs.values() if s.get("color")}
    free = [c for c in PALETTE if c.upper() not in taken] or list(PALETTE)
    out = []
    for i, k in enumerate(order):
        s = specs[k]
        color = s.get("color")
        if not color:
            color = free[0] if free else PALETTE[i % len(PALETTE)]
            if free:
                free.pop(0)
        words = [str(w).strip().lower() for w in (s.get("words") or []) if str(w).strip()]
        out.append(Area(k, names[k], str(color), str(s.get("letter") or letters[k]),
                        str(s.get("section") or f"## {names[k]}"), words))
    return out


def guess_area(text: str, cfg: dict) -> str:
    """Best area key for a line of text, "" when nothing matches. An area's key
    or name counts as one of its words, first match in config order wins."""
    low = (text or "").lower()
    for a in from_config(cfg):
        for w in [a.key, a.name.lower()] + a.words:
            if w and re.search(rf"\b{re.escape(w)}\b", low):
                return a.key
    return ""
