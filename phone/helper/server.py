"""Notch on the phone. A small web helper that reads the same files as the notch. Made by Marcus Berner.

    python3 helper/server.py        then open http://127.0.0.1:8770      (on Windows, pythonw)

It listens on this computer only. The phone reaches it through Tailscale, which
only your own devices can use. Where things are stands in phone_config.json,
see conf.py. Standard library only, Python 3.9 or newer, Mac and Windows.

GET  /api/state   everything the page shows
GET  /api/clip/ID one copied text or picture
GET  /api/file/ID one file that is on the shelf now, no other file can be asked for
POST /api/do      {"what": "tick" | "snooze" | "take" | "unshelf" | "unclip", "id": ...}
POST /api/undo    {"token": ...}
"""
import glob
import hashlib
import json
import logging
import mimetypes
import os
import re
import secrets
import sys
import threading
import time
from collections import OrderedDict
from datetime import date, datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import quote, urlsplit

import agenda
import areas
import clips as clipboard
import conf
import handoffs
import pace
import pc
import reminders as rem
import shelf
import stats
from conf import read_json

WEB = conf.ROOT / "web"
STORE = conf.STORE
T3_LIMIT = 8000                     # longest prompt T3 takes from a link
STALE_CHAT, STALE_USAGE, OLD_USAGE = 8 * 3600, 6 * 3600, 900
QUIET = 15 * 60                     # a working chat that writes nothing for this long may be stuck
BIGGEST = 200 << 20                 # a shelf file the phone holds in memory before it is saved
CLIPS = clipboard.Clips()

log = logging.getLogger("notch-phone")
FILES = {"reminders": conf.REMINDERS, "tasks": conf.TASKS, "now": conf.SHORT}
LOCK = threading.Lock()
UNDO = OrderedDict()                # token -> how to put it back, newest 50


class Refused(Exception):
    """Cannot be done now. The text is shown on the phone."""


# ---- reading ---------------------------------------------------------------
def read_text(path):
    """A missing file is empty. A locked one is an error, never an empty list."""
    for attempt in range(5):
        try:
            return path.read_text("utf-8", errors="replace")
        except FileNotFoundError:
            return ""
        except PermissionError:
            if attempt == 4:
                raise
            time.sleep(0.05)


def item_id(item):
    return hashlib.sha256(f'{item["file"]}\n{item["line"]}'.encode("utf-8")).hexdigest()[:20]


def lists():
    today = date.today()
    hidden = {k for k, v in read_json(conf.HIDDEN).items() if v == today.isoformat()}
    return rem.collect(read_text(conf.REMINDERS), read_text(conf.TASKS), today, hidden, read_text(conf.SHORT))


def new_chat(prompt):
    repo = "&repo=" + quote(conf.T3_REPO, safe="") if conf.T3_REPO else ""
    return "t3code://new?prompt=" + quote(prompt, safe="") + repo


def day_label(iso, today):
    d = date.fromisoformat(iso)
    n = (d - today).days
    return {0: "Today", 1: "Tomorrow", -1: "Yesterday"}.get(n) or f"{d:%a %b} {d.day}"


def epoch(v):
    """A reset time as seconds. It comes as seconds, milliseconds or ISO text."""
    if isinstance(v, str):
        try:
            return datetime.fromisoformat(re.sub(r"\.\d+", "", v.replace("Z", "+00:00"))).timestamp()
        except ValueError:
            return 0
    if not isinstance(v, (int, float)):
        return 0
    return v / 1000 if v > 1e11 else v


LINES = (("#2563eb", "pace.json"), ("#eb2525", "pace2.json"))       # colour and readings, as on the notch


def paced(one, now, place):
    """`place` is 0 for the first account and 1 for the second. Adds the week as a line, how far off an even pace it is and when it runs out."""
    color, file = LINES[min(place, 1)]
    d = read_json(STORE / file) if place < 2 else {}
    week, reset = pace.track(d.get("week")), one.get("week_reset")
    line = pace.line(week if d.get("line") is None else pace.track(d["line"]), reset)
    one.update(color=color, line=line, over=None, ahead=None, out=None, week_out=None)
    if one["old"]:                          # an old reading says nothing about now
        return one
    left = {"out": pace.lasts(pace.SESSION, pace.track(d.get("session")), now) if "pct" in one else None,
            "week_out": pace.lasts(pace.WEEK, week, now) if reset else None}
    one.update({k: v for k, v in left.items() if v != pace.WHOLE})
    if reset:
        one["over"] = pace.over(one["week"], reset, now)
        one["ahead"] = pace.ahead(reset, left["week_out"], line[-1]) if line else None
    return one


def usage(now):
    """One entry per Claude account, or the one session when the notch has not read both."""
    try:
        both = json.loads((STORE / "accounts.json").read_text("utf-8"))
    except (OSError, ValueError):
        both = None
    found = [d for d in both if isinstance(d, dict) and d.get("name")] if isinstance(both, list) else []
    if not found:
        d = read_json(STORE / "session.json")
        if not d or now - epoch(d.get("t")) > STALE_USAGE:
            return None
        found = [dict(d, name="Session")]
    out = []
    for n, d in enumerate(found):
        t = epoch(d.get("t"))
        one = {"name": str(d["name"]), "t": t, "old": now - t >= OLD_USAGE}
        for key, reset, window in (("pct", "reset", 5 * 3600), ("week", "week_reset", 7 * 86400)):
            ends = epoch(d.get(reset))          # nothing used yet has no reset time
            if isinstance(d.get(key), (int, float)) and (ends > now if ends else now - t < window):
                one[key], one[reset] = d[key], ends
        out.append(paced(one, now, conf.ACCOUNTS.index(one["name"]) if one["name"] in conf.ACCOUNTS else n))
    return out


RANK = {"needs": 0, "failed": 1, "quiet": 2, "working": 2, "done": 3}


def heard(chat):
    """When a chat or one of its helpers last wrote in its log, 0 without a log."""
    times = []
    for log_file in (f for logs in conf.LOGS for f in logs.glob(f"*/{glob.escape(chat)}.jsonl")):
        for f in (log_file, *log_file.with_suffix("").glob("subagents/*")):
            try:
                times.append(f.stat().st_mtime)
            except OSError:
                pass
    return max(times, default=0)


def chats(now, look):
    try:
        env = conf.T3_ID.read_text("utf-8").strip()
    except OSError:
        env = ""
    out = []
    for f in (STORE / "terminals").glob("*.json"):
        d = read_json(f)
        t, status, task = epoch(d.get("t")), str(d.get("status") or ""), str(d.get("task") or "")
        if not d or now - t > STALE_CHAT or (status in ("", "idle") and not task):
            continue
        area = str(d.get("area") or "")
        if status == "working" and now - t > QUIET:
            last = heard(f.stem)
            still = now - max(last, t)
            if last and still > QUIET:
                status, task = "quiet", f"Nothing new for {int(still // 60)} min"
        size = d.get("tokens")
        name, color = look.get(area, (area.title(), areas.GREY))
        out.append({"size": size if isinstance(size, (int, float)) else 0, "name": d.get("title") or name or "Claude", "area": name, "color": color, "status": status, "t": t,
                    "task": (d.get("why") if status in ("needs", "failed") else "") or task,
                    "link": f't3code://threads/{quote(env, safe="")}/{quote(str(d["thread"]), safe="")}'
                            if env and d.get("app") == "t3" and d.get("thread") else ""})
    return sorted(out, key=lambda c: (RANK.get(c["status"], 4), -c["t"]))


def cards(look):
    out = []
    for d in handoffs.waiting():
        text, area = str(d.get("text") or ""), str(d.get("area") or "")
        name, color = look.get(area, (area.title(), areas.GREY))
        prompt = text
        if len(text) > T3_LIMIT:            # too long for a link, so the chat reads the file
            prompt = (f"/start {area}\nThis handoff card is too long for a link. Read it first, it is the text field in\n"
                      f'{(STORE / "handoffs" / (d["id"] + ".json")).as_posix()}\n'
                      f"If it is not there, look in the used folder next to it. Then do what the card says.")
        out.append({"id": d["id"], "title": d.get("title") or "Handoff", "area": name, "color": color,
                    "t": epoch(d.get("t")), "text": text, "link": new_chat(prompt)})
    return out


def shelf_id(item):
    return hashlib.sha256(os.path.normcase(item["path"]).encode("utf-8", "replace")).hexdigest()[:20]


def on_shelf():
    return shelf.load(STORE / "shelf.json")


def shelved():
    out = []
    for i in shelf.with_status(on_shelf()):
        try:
            size = 0 if i["missing"] or i["folder"] else os.path.getsize(i["path"])
        except OSError:
            size = 0
        out.append({"id": shelf_id(i), "name": i["name"], "missing": i["missing"], "folder": i["folder"], "size": size,
                    "big": size > BIGGEST, "kind": mimetypes.guess_type(i["name"])[0] or "application/octet-stream"})
    return out


def clips_on():
    return read_json(conf.SETTINGS).get("clips") is not False


def state():
    now, today, cfg = time.time(), date.today(), areas.load_config()
    look = {a.key: (a.name, a.color) for a in areas.from_config(cfg)}
    found = lists()
    out = {"now_s": now, "count": found["count"], "usage": usage(now), "pc": pc.busy(), "chats": chats(now, look), "handoffs": cards(look)}
    for key in ("past", "today", "coming", "tasks", "now"):
        rows = []
        for i in found[key]:
            area = rem.item_area(i, cfg)
            name, color = look.get(area, ("", areas.GREY))
            rows.append({"id": item_id(i), "what": i["what"], "ctx": i["ctx"], "area": name, "color": color,
                         "done": i["done"], "late": i["date"] < today.isoformat() and key != "now",
                         "when": i.get("since", "") if key == "now" else day_label(i["date"], today),
                         "link": new_chat(rem.starter_prompt(i, area))})
        out[key] = rows
    ev = agenda.next_event(agenda.parse(read_text(conf.CALENDAR)))
    out["event"] = {"title": ev.title, "when": agenda.when(ev)} if ev else None
    out["tokens"], out["week"] = stats.tokens(STORE / "tokens2.json", today), stats.week(STORE / "week", today, look)
    out["shelf"], out["clips"] = shelved(), CLIPS.show() if clips_on() else None
    return out


# ---- writing ---------------------------------------------------------------
def remember(*how):
    token = secrets.token_urlsafe(12)
    UNDO[token] = how
    while len(UNDO) > 50:
        UNDO.popitem(last=False)
    return token


def swap(file, old, new):
    try:
        rem.swap_line(FILES[file], old, new)
    except (rem.LineChanged, FileNotFoundError):
        raise Refused(f"That line changed on the {conf.WORD}, nothing was touched") from None


def do(what, i):
    if what == "take":
        if i not in {d["id"] for d in handoffs.waiting()} or not handoffs.retire(i, "phone"):
            raise Refused("That handoff is already gone")
        return {"msg": "Handoff used", "undo": remember("take", i)}
    if what == "unclip":
        got = CLIPS.take(i)
        if not got:
            raise Refused("That one is already gone")
        return {"msg": "Off the phone list", "undo": remember("clip", *got)}
    if what == "unshelf":
        items = on_shelf()
        n = next((n for n, x in enumerate(items) if shelf_id(x) == i), None)
        if n is None:
            raise Refused("That one is already off the shelf")
        gone = items.pop(n)
        shelf.save(items, STORE / "shelf.json")
        return {"msg": "Off the shelf, the file stays", "undo": remember("shelf", n, gone)}
    item = next((x for k in ("past", "today", "coming", "tasks", "now") for x in lists()[k] if item_id(x) == i), None)
    if not item:
        raise Refused("That one changed or is already done")
    file, line = item["file"], item["line"]
    if what == "tick" and item["done"]:         # the recap ticked it, so this only hides it, as on the notch
        hide(line)
        return {"msg": "Cleared", "undo": remember("hide", line)}
    if what == "tick":
        new, msg = rem.ticked(line), "Done"
    else:
        new, msg = (rem.snoozed_task if file == "tasks" else rem.snoozed)(line, date.today()), "Moved to tomorrow"
        if new == line:
            return {"msg": "Already set for tomorrow", "undo": None}
    swap(file, line, new)
    return {"msg": msg, "undo": remember("swap", file, new, line)}


def save_hidden(h):
    conf.HIDDEN.parent.mkdir(parents=True, exist_ok=True)
    conf.HIDDEN.write_text(json.dumps(h), "utf-8")


def hide(line):
    """Hidden for today only, older ones drop off."""
    today = date.today().isoformat()
    save_hidden({**{k: v for k, v in read_json(conf.HIDDEN).items() if isinstance(v, str) and v >= today}, line: today})


def undo(token):
    how = UNDO.get(token)
    if not how:
        raise Refused("Too late to undo that")
    if how[0] == "swap":
        swap(*how[1:])
    elif how[0] == "hide":
        h = read_json(conf.HIDDEN)
        h.pop(how[1], None)
        save_hidden(h)
    elif how[0] == "clip":
        CLIPS.back(*how[1:])
    elif how[0] == "shelf":
        items, (n, gone) = on_shelf(), how[1:]
        if shelf_id(gone) not in {shelf_id(x) for x in items}:
            if len(items) >= shelf.MAX:
                raise Refused("The shelf is full now")
            items.insert(n, gone)
            shelf.save(items, STORE / "shelf.json")
    elif not handoffs.restore(how[1]):
        raise Refused(f"That handoff moved on the {conf.WORD}")
    UNDO.pop(token, None)
    return {"msg": "Undone"}


# ---- web -------------------------------------------------------------------
PAGES = {"/": "index.html", "/app.css": None, "/apple-ui.css": None, "/app.js": None, "/sw.js": None,
         "/manifest.webmanifest": None, "/icon-180.png": None, "/icon-512.png": None}
KIND = {".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8", ".js": "text/javascript; charset=utf-8",
        ".webmanifest": "application/manifest+json", ".png": "image/png"}


def page(path):
    """One page file. The script says Mac or PC, whichever this is."""
    body = (WEB / (PAGES[path] or path[1:])).read_bytes()
    return body.replace(b"{{PC}}", conf.WORD.encode()) if path == "/app.js" else body


def version():
    """Changes when any page file changes, so the phone knows to fetch the whole set again."""
    return hashlib.sha256(b"".join(page(p) for p in PAGES)).hexdigest()[:12]


class Handler(BaseHTTPRequestHandler):
    server_version, sys_version = "notch", ""
    timeout = 20

    def reply(self, code, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body, ensure_ascii=False).encode("utf-8", "replace")
        self.head(code, kind, len(data))
        self.wfile.write(data)

    def head(self, code, kind, size, *more):
        self.send_response(code)
        for k, v in (("Content-Type", kind), ("Content-Length", str(size)), ("Cache-Control", "no-store"), *more,
                     ("Cross-Origin-Resource-Policy", "same-origin"),
                     ("X-Content-Type-Options", "nosniff"), ("Referrer-Policy", "no-referrer"),
                     ("Content-Security-Policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; "
                                                 "frame-ancestors 'none'; base-uri 'none'; form-action 'none'")):
            self.send_header(k, v)
        self.end_headers()

    def clip(self, i):
        c = CLIPS.get(i) if clips_on() else None
        if not c:
            return self.reply(409, {"error": "That one is gone from the list"})
        if isinstance(c["what"], str):
            return self.reply(200, c["what"].encode("utf-8", "replace"), "text/plain; charset=utf-8")
        self.reply(200, clipboard.png(c["what"]), "image/png")

    def file(self, i):
        """Only what is on the shelf at this moment, found by its id, so a path never comes from outside."""
        item = next((x for x in on_shelf() if shelf_id(x) == i), None)
        if not item:
            return self.reply(409, {"error": "That one is off the shelf now"})
        try:
            f = open(item["path"], "rb")
        except FileNotFoundError:
            return self.reply(409, {"error": "The file moved or is gone"})
        except OSError:
            return self.reply(409, {"error": f"The {conf.WORD} could not open it, it is a folder or in use"})
        with f:
            left = os.fstat(f.fileno()).st_size
            if left > BIGGEST:
                return self.reply(409, {"error": "Too big for the phone, over 200 MB"})
            self.head(200, "application/octet-stream", left,
                      ("Content-Disposition", "attachment; filename*=UTF-8''" + quote(item["name"], safe="")))
            while left > 0:
                part = f.read(min(left, 1 << 18))
                if not part:
                    self.close_connection = True        # it got shorter meanwhile, the phone sees the end missing
                    return
                self.wfile.write(part)
                left -= len(part)

    def allowed(self):
        """Only this computer or its own Tailscale name, never the public Funnel."""
        host = (self.headers.get("Host") or "").rsplit(":", 1)[0].lower()
        ok = host in ("127.0.0.1", "localhost") or host.endswith(".ts.net")
        return ok and not self.headers.get("Tailscale-Funnel-Request")

    def do_GET(self):
        if not self.allowed():
            return self.reply(403, {"error": "Not allowed"})
        path = self.path.split("?", 1)[0]
        if path == "/api/state":
            return self.run(state)
        for start, give in (("/api/clip/", self.clip), ("/api/file/", self.file)):
            if path.startswith(start):
                try:
                    return give(path[len(start):])
                except OSError:                         # the phone went away halfway
                    self.close_connection = True
                    return
        if path not in PAGES:
            return self.reply(404, {"error": "Not here"})
        try:
            body = page(path)
            if path == "/sw.js":
                body = body.replace(b"notch-VERSION", b"notch-" + version().encode())
            self.reply(200, body, KIND[Path(PAGES[path] or path).suffix])
        except FileNotFoundError:
            self.reply(404, {"error": "Not here"})

    def do_POST(self):
        origin = self.headers.get("Origin")
        if (not self.allowed() or self.headers.get("X-Notch") != "1"
                or (origin and urlsplit(origin).netloc.lower() != (self.headers.get("Host") or "").lower())):
            return self.reply(403, {"error": "Not allowed"})
        try:
            n = int(self.headers.get("Content-Length") or 0)
            body = json.loads(self.rfile.read(n)) if 0 < n <= 4000 else None
        except ValueError:
            body = None
        body = body if isinstance(body, dict) else {}
        what, i, token = body.get("what"), body.get("id"), body.get("token")
        if self.path == "/api/do" and what in ("tick", "snooze", "take", "unshelf", "unclip") and isinstance(i, str):
            return self.run(lambda: do(what, i), True)
        if self.path == "/api/undo" and isinstance(token, str):
            return self.run(lambda: undo(token), True)
        self.reply(400, {"error": "Not understood"})

    def run(self, job, write=False):
        try:
            if write:
                with LOCK:
                    out = job()
            else:
                out = job()
        except Refused as e:
            return self.reply(409, {"error": str(e)})
        except Exception as e:
            log.error("%s %s", self.path, type(e).__name__)     # the kind only, never the notes
            return self.reply(503, {"error": f"The {conf.WORD} could not read or save its files, try again"})
        self.reply(200, out)

    def log_message(self, *a):
        pass


class Server(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = not conf.WINDOWS      # on Windows, reuse would let two helpers share the port


def hear():
    try:
        clipboard.listen(CLIPS, clips_on)
    except Exception as e:
        log.error("clipboard %s", type(e).__name__)


def main():
    conf.LOG.parent.mkdir(parents=True, exist_ok=True)
    logging.basicConfig(filename=conf.LOG, level=logging.INFO, format="%(asctime)s %(message)s", encoding="utf-8")
    if not conf.BRAIN:
        why = "Fill in home in phone_config.json first. It is the folder that holds 01 Brain."
        if conf.OWN.exists() and not read_json(conf.OWN):
            why = "phone_config.json cannot be read. Use straight quotes, and / in every path."
        log.error(why)
        print(why, file=sys.stderr)
        return 2
    try:
        srv = Server(("127.0.0.1", conf.PORT), Handler)
    except OSError:
        log.error("port %d is taken, the helper is probably already running", conf.PORT)
        return 1
    log.info("started on %d", conf.PORT)
    seed = os.environ.get("NOTCH_PHONE_CLIPS")          # the tests hand in a list, the real clipboard stays out of them
    if seed is None:
        threading.Thread(target=hear, daemon=True).start()
    else:
        for x in json.loads(seed):
            CLIPS.add(bytes.fromhex(x["dib"]) if isinstance(x, dict) else x)
    srv.serve_forever()


if __name__ == "__main__":
    sys.exit(main())
