"""Claude Code hook for the notch. Writes one small file per terminal so the
notch can show working, done or needs you, plus the session limit %.

Called as:  python3 -I notch_hook.py <event>
Events: start, prompt, tool, needs, stop, end, statusline, ask, fail, pause
fail = StopFailure, the turn ended on an error. pause = Interrupt, he stopped it.
ask = PermissionRequest. Waits for Allow or Deny from the notch. Falls through
to the normal VS Code prompt if the notch is not running, you pick
"VS Code", or 9 minutes pass. One ask file and one answer file per chat,
overwritten each time, never removed.
Never blocks Claude Code: any error is swallowed and it exits 0 fast."""
import json
import os
import re
import sys
import time
from pathlib import Path

MAC = Path.home() / "Library" / "Application Support" / "Notch"
WIN = Path(os.environ.get("LOCALAPPDATA", str(Path.home()))) / "notch"
DIR = Path(os.environ.get("NOTCH_HOOK_DATA") or (MAC if sys.platform == "darwin" else WIN))
TERMS = DIR / "terminals"
ASKS, ANSWERS = DIR / "asks", DIR / "answers"
QUESTION = "AskUserQuestion"   # its box and the notch card are up at the same time, the first answer wins
SKIP_ASK = {"ExitPlanMode"}    # plans stay in VS Code
WAIT = 540            # seconds, under the 600 s hook timeout
ROOT = Path(__file__).resolve().parent.parent
# what the notch needs to judge "Always allow", nothing else of the input is passed on
JUDGE = ("command", "file_path", "pattern", "path", "dangerouslyDisableSandbox", "run_in_background")
SHOWN = 240           # characters of a command the card shows, it says how many more there are
UNSEEN = re.compile("[\x00-\x1f\x7f-\x9f\xad\u061c\u200b-\u200f\u2028-\u202e\u2060-\u206f\ufeff]")
LONG = 400            # a longer value is never covered, so it is not passed on either
FAILS = {"rate_limit": "Hit the usage limit", "billing_error": "Billing problem",
         "authentication_failed": "Login failed", "cloud_credential_error": "Login failed",
         "oauth_org_not_allowed": "Login not allowed", "account_on_hold": "Account on hold",
         "server_error": "Claude had a server error", "model_not_found": "Model not found",
         "max_output_tokens": "The answer got too long", "invalid_request": "Claude could not read the request"}


def area_names():
    """{key: name} for your areas, from capture_config.json. Reads the
    file the same way notch/areas.py does, in show order, {} when there is none."""
    p = os.environ.get("NOTCH_CAPTURE_CONFIG") or ROOT / "capture_config.json"
    try:
        cfg = json.loads(Path(p).read_text("utf-8"))
        raw = {str(k).lower(): (v if isinstance(v, dict) else {}) for k, v in (cfg.get("areas") or {}).items()}
    except Exception:
        return {}
    order = [k for k in (cfg.get("area_order") or []) if k in raw] + list(raw)
    out = {}
    for k in order:
        if k not in out:
            out[k] = raw[k].get("name") or (k.upper() if len(k) <= 2 else k.title())
    return out


def read_input():
    try:
        return json.loads(sys.stdin.buffer.read().decode("utf-8", "replace") or "{}")
    except Exception:
        return {}


def find_area(text, names=None):
    """Area name from "/start <area>", else the first area name in the prompt."""
    names = area_names() if names is None else names
    m = re.match(r"\s*/start\s+(\w+)", text or "", re.I)
    if m:
        w = m.group(1)
        return names.get(w.lower()) or w.capitalize()
    for a in names.values():
        if re.search(r"\b" + re.escape(a) + r"\b", text or "", re.I):
            return a
    return None


INJECTED = r"browser_instruction|system-reminder|ide_selection|ide_opened_file|command-\w+|local-command-\w+"


def short(text, n=90):
    # drop blocks the app injects before his words (Chrome rules, IDE selection)
    t = re.sub(r"<(" + INJECTED + r")\b[^>]*>.*?</\1>", " ", text or "", flags=re.S)
    t = re.sub(r"\s+", " ", t).strip()
    t = re.sub(r"<[^>]+>", "", t).strip()
    t = re.sub(r"^/start\s+\w+[\s,.:-]*", "", t, flags=re.I).strip()
    return t[:n]


def detail(tool, inp):
    """What he says yes to, as it is. Nothing is dropped without a word: a line break and a
    character he could not see are written out, and a cut says how much is behind it."""
    inp = inp or {}
    if tool in ("Bash", "PowerShell"):
        t = str(inp.get("command", ""))
    else:
        parts = [str(inp[k]) for k in ("file_path", "notebook_path", "url", "path", "pattern", "query") if inp.get(k)]
        t = " ".join([tool if parts else tool.replace("mcp__", "").replace("__", " "), *parts])
    t = t.strip().replace("\r\n", "\n").replace("\n", " \u21b5 ").replace("\t", " ")
    t = UNSEEN.sub(lambda m: f"\\u{ord(m[0]):04x}", t)
    more = len(t) - SHOWN
    return t if more <= 0 else f"{t[:SHOWN]} \u2026 CUT, {more} more characters not shown"


def chat_title(path):
    """The chat title VS Code shows. Claude writes it into the chat history as
    ai-title lines (custom-title when renamed). Reads only the end of the file."""
    try:
        with open(path, "rb") as fh:
            fh.seek(0, 2)
            fh.seek(max(0, fh.tell() - 400_000))
            lines = fh.read().decode("utf-8", "replace").splitlines()
    except Exception:
        return None
    ai = None
    for line in reversed(lines):
        if '"custom-title"' in line or '"ai-title"' in line:
            try:
                d = json.loads(line)
            except Exception:
                continue
            if d.get("type") == "custom-title" and d.get("customTitle"):
                return d["customTitle"]
            if d.get("type") == "ai-title" and d.get("aiTitle") and ai is None:
                ai = d["aiTitle"]
    return ai


def chat_tokens(path):
    """Chat size, the last main reply's input + cache read + cache write tokens."""
    try:
        with open(path, "rb") as fh:
            fh.seek(0, 2)
            fh.seek(max(0, fh.tell() - 2_000_000))
            lines = fh.read().decode("utf-8", "replace").splitlines()
    except Exception:
        return None
    for line in reversed(lines):
        if '"usage"' not in line:
            continue
        try:
            row = json.loads(line)
        except Exception:
            continue
        if row.get("type") != "assistant" or row.get("isSidechain"):
            continue
        u = (row.get("message") or {}).get("usage") or {}
        if u:
            return (u.get("input_tokens", 0) + u.get("cache_read_input_tokens", 0)
                    + u.get("cache_creation_input_tokens", 0))
    return None


def t3_thread(sid):
    """The T3 Code thread of this chat, for the notch's link. T3 names it in the
    environment, else its own database has it (read only). None when neither knows."""
    if os.environ.get("T3CODE_THREAD_ID"):
        return os.environ["T3CODE_THREAD_ID"]
    db = Path(os.environ.get("T3CODE_HOME") or Path.home() / ".t3") / "userdata" / "statev2.sqlite"
    try:
        import sqlite3
        con = sqlite3.connect(db.as_uri() + "?mode=ro", uri=True, timeout=0.3)
        try:
            row = con.execute("select thread_id from orchestration_v2_projection_provider_threads "
                              "where json_extract(payload_json, '$.nativeThreadRef.nativeId') = ?", (sid,)).fetchone()
        finally:
            con.close()
        return row[0] if row else None
    except Exception:
        return None


def put(f, d):
    tmp = f.with_suffix(f".{os.getpid()}.tmp")        # its own, two hooks may write at once
    tmp.write_text(json.dumps(d), "utf-8")
    for n in range(10):
        try:
            return os.replace(tmp, f)
        except PermissionError:                       # the notch or another hook has it open right now
            if n == 9:
                raise
            time.sleep(0.02)


def save(f, cur, opened=False):
    """Only a chat that opens sets `began`. Any other event may have read the file before
    that, so it takes the one that is there now."""
    if not opened:
        try:
            cur["began"] = json.loads(f.read_text("utf-8")).get("began", 0)
        except Exception:
            pass
    cur["t"] = time.time()
    put(f, cur)


def working(f, began):
    """After an answer. Not when the chat was closed or opened again while the hook waited."""
    try:
        cur = json.loads(f.read_text("utf-8"))
    except Exception:
        return
    if cur.get("began", 0) == began:
        cur["status"] = "working"
        save(f, cur)


def judged(inp):
    """The parts of the input the notch may judge. One that is too long says so."""
    out = {}
    for k, v in (inp or {}).items():
        if k in JUDGE and (isinstance(v, bool) or isinstance(v, str) and len(v) <= LONG):
            out[k] = v
        else:
            out.setdefault("more", []).append(str(k)[:40])   # names only
    return out


def shut(sid, data=None):
    """Closes an ask that was answered in VS Code. Claude Code stops the waiting
    hook there, so it cannot do it itself. With data only when it is that same call."""
    f = ASKS / f"{sid}.json"
    try:
        a = json.loads(f.read_text("utf-8"))
    except Exception:
        return
    if not a.get("open"):
        return
    if data is not None:
        what = detail(data.get("tool_name", ""), data.get("tool_input"))
        if a.get("tool") != data.get("tool_name") or a.get("tool") != QUESTION and a.get("detail") != what:
            return                                   # another call that ran meanwhile
    a["open"] = False
    put(f, a)


def helper_asks(sid):
    """The open ask is from a helper in the background, it outlives the turn."""
    try:
        return bool(json.loads((ASKS / f"{sid}.json").read_text("utf-8")).get("helper"))
    except Exception:
        return False


def picked(questions, answers):
    """The answers in the shape Claude reads, None unless every question has one."""
    out = {}
    for q in questions:
        a = answers.get(q.get("question")) if isinstance(answers, dict) else None
        if not isinstance(a, str) or not a.strip():
            return None
        out[q["question"]] = a.strip()
    return out or None


def ask(data, f, cur):
    tool = data.get("tool_name", "")
    if tool in SKIP_ASK:
        return
    for again in (True, False):
        try:
            if time.time() - float((DIR / "notch.alive").read_text()) > 15:
                return                               # notch not running
            break
        except Exception:
            if not again:
                return
            time.sleep(0.05)                         # caught while the notch was writing it
    ASKS.mkdir(parents=True, exist_ok=True)
    ANSWERS.mkdir(parents=True, exist_ok=True)
    sid = data.get("session_id", "x")
    # the clock ticks every 15.6 ms, two asks at once must not share an answer
    rid = f"{sid}-{int(time.time() * 1000)}-{os.getpid()}-{os.urandom(4).hex()}"
    inp = data.get("tool_input") or {}
    questions = inp.get("questions") if tool == QUESTION else None
    if tool == QUESTION and not (isinstance(questions, list) and questions):
        return
    what = short(questions[0].get("question", ""), 160) if questions else detail(tool, inp)
    ask_f, ans_f = ASKS / f"{sid}.json", ANSWERS / f"{sid}.json"
    info = {"id": rid, "sid": sid, "area": cur.get("title") or cur.get("area") or "Claude", "task": cur.get("task", ""),
            "tool": tool, "detail": what, "t": time.time(), "open": True,
            "mode": data.get("permission_mode", ""), "helper": bool(data.get("agent_id")),
            "began": cur.get("began", 0), "cwd": data.get("cwd") or ""}
    if questions:
        info["questions"] = questions
    else:
        info["input"] = judged(inp)
    put(ask_f, info)
    cur["status"], cur["why"] = "needs", what
    save(f, cur)
    choice, answers = None, None
    end = time.time() + WAIT
    try:
        while time.time() < end:
            try:
                a = json.loads(ans_f.read_text("utf-8"))
                if a.get("id") == rid:
                    choice, answers = a.get("choice"), a.get("answers")
                    break
            except Exception:
                pass
            time.sleep(0.2)
    finally:
        try:
            if json.loads(ask_f.read_text("utf-8")).get("id") == rid:   # a newer one keeps its card
                info["open"] = False
                put(ask_f, info)
        except Exception:
            pass
    if questions:
        answers = picked(questions, answers) if choice == "answer" else None
        if answers:
            working(f, info["began"])
            sys.stdout.write(json.dumps({"hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": {"behavior": "allow", "updatedInput": {**inp, "answers": answers}}}}))
        return                                       # else his box in VS Code is still up
    if choice in ("allow", "deny"):
        working(f, info["began"])
        dec = {"behavior": choice}
        if choice == "deny":
            dec["message"] = "The answer from the notch was no."
        sys.stdout.write(json.dumps({"hookSpecificOutput": {
            "hookEventName": "PermissionRequest", "decision": dec}}))


def main():
    event = sys.argv[1] if len(sys.argv) > 1 else ""
    data = read_input()
    TERMS.mkdir(parents=True, exist_ok=True)

    if event == "statusline":
        rl = data.get("rate_limits") or {}
        fh, wk = rl.get("five_hour") or {}, rl.get("seven_day") or {}
        five = fh.get("used_percentage")
        if five is not None:     # reset and week too, the notch's Claude Code card shows them
            (DIR / "session.json").write_text(json.dumps({
                "pct": five, "reset": fh.get("resets_at"), "week": wk.get("used_percentage"),
                "t": time.time()}), "utf-8")
            sys.stdout.write(f"Session {round(five)}%")
        return

    sid = data.get("session_id") or "unknown"
    f = TERMS / f"{sid}.json"
    if os.environ.get("CLAUDE_CODE_ENTRYPOINT", "").startswith("sdk"):
        # Background runs (claude -p, scheduled jobs) have no VS Code
        # tab, so a row for them could never open on click
        if f.exists():
            f.unlink()
        return
    if event == "end":
        shut(sid)
        if f.exists():
            f.unlink()
        return

    try:
        cur = json.loads(f.read_text("utf-8"))
    except Exception:
        cur = {"area": None, "task": "", "status": "idle"}
    cur["cwd"] = data.get("cwd", cur.get("cwd", ""))
    if os.environ.get("CLAUDE_CODE_ENTRYPOINT") == "t3-code":    # the notch opens it there
        cur["app"] = "t3"
        if not cur.get("thread"):
            thread = t3_thread(sid)
            if thread:
                cur["thread"] = thread
    elif event in ("start", "prompt"):
        cur.pop("app", None)                         # opened in VS Code now
        cur.pop("thread", None)

    if data.get("transcript_path") and event in ("prompt", "stop", "needs", "ask"):
        t = chat_title(data["transcript_path"])
        if t:
            cur["title"] = t
    if data.get("transcript_path") and event in ("prompt", "stop"):
        n = chat_tokens(data["transcript_path"])
        if n is not None:
            cur["tokens"] = n
    if event == "ask":
        ask(data, f, cur)
        return
    if event == "tool":
        shut(sid, data)
    elif event in ("prompt", "stop", "fail", "pause") and not data.get("agent_id") and not helper_asks(sid):
        shut(sid)
    if event == "start":
        cur["status"] = "idle"
        if data.get("source") != "compact" or not cur.get("began"):
            cur["began"] = time.time()               # "Always allow" ends when a chat is opened again
    elif event == "prompt":
        prompt = data.get("prompt", "")
        if cur.get("area_auto") or not cur.get("area"):
            found = find_area(prompt)
            if found:
                cur["area"], cur["area_auto"] = found, False
        old = cur.get("task", "")
        if old.startswith("# Claude in Chrome") or old.startswith("<"):
            cur["task"] = ""                     # label from before the Dec 4 fix
        if len(short(prompt)) >= 12 and not cur.get("task"):
            cur["task"] = short(prompt)
        cur["status"] = "working"
    elif event == "tool":
        if cur.get("status") == "needs":
            cur["status"] = "working"
        else:
            return  # nothing changed, skip the write
    elif event == "needs":
        cur["status"] = "needs"
        cur["why"] = short(data.get("message", ""), 60)
    elif event == "stop":
        cur["status"] = "done"
    elif event in ("fail", "pause"):
        if data.get("agent_id"):
            return                                   # a helper of the chat, not the chat
        cur["status"] = "failed" if event == "fail" else "idle"
        if event == "fail":
            cur["why"] = FAILS.get(data.get("error"), "Stopped on an error")

    if not cur.get("area"):
        name = Path(cur.get("cwd") or ".").name
        cur["area"] = (name[:1].upper() + name[1:]) if name else "Claude"
        cur["area_auto"] = True
    save(f, cur, event == "start")


if __name__ == "__main__":
    try:
        main()
    except Exception:
        pass
    sys.exit(0)
