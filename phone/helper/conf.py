"""Where everything is. Read once at the start, from phone_config.json beside this file.

    home       the folder that holds 01 Brain
    notch      the folder where the notch keeps its numbers (pace.json, accounts.json, session.json, terminals, handoffs)
    app        the folder of the notch program, for its capture_config.json and config.json (areas, file names, clipboard switch)
    accounts   the names of the Claude accounts, the first is blue and the second is red, as on the notch
    t3_repo    "owner/name" on GitHub that a new T3 chat opens, empty for none
    port       where the helper listens on this computer, 8770

Every key is optional. An empty one takes the usual place.
"""
import json
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
WINDOWS, MAC = sys.platform == "win32", sys.platform == "darwin"
WORD = "Mac" if MAC else "PC"           # what the page calls this computer


def read_json(path):
    """A dict, {} for a file that is missing or broken."""
    try:
        d = json.loads(Path(path).read_text("utf-8-sig"))
    except (OSError, ValueError):
        return {}
    return d if isinstance(d, dict) else {}


def place(v):
    return Path(os.path.expandvars(os.path.expanduser(str(v))))


def usual_store():
    if MAC:
        return Path.home() / "Library" / "Application Support" / "Notch"
    return Path(os.environ.get("LOCALAPPDATA") or Path.home()) / "notch"


OWN = Path(os.environ.get("NOTCH_PHONE_CONFIG") or HERE / "phone_config.json")
_own = read_json(OWN)
STORE = place(_own["notch"]) if _own.get("notch") else usual_store()
# on a Mac the notch program sits with its numbers, on Windows it has a folder of its own
APP = place(_own["app"]) if _own.get("app") else STORE if (STORE / "capture_config.json").exists() else Path.home() / "Projects" / "notch"
CAPTURE = Path(os.environ.get("NOTCH_CAPTURE_CONFIG") or APP / "capture_config.json")
SETTINGS = Path(os.environ.get("NOTCH_PHONE_SETTINGS") or APP / "config.json")
DONE_SCRIPT = APP / "hooks" / "reminder_done.py"
_cap = read_json(CAPTURE)


def _brain():
    if _own.get("home"):
        return place(_own["home"]) / "01 Brain"
    return place(_cap["brain_dir"]) if _cap.get("brain_dir") else None


BRAIN = _brain()                        # None until home is filled in
_files = _cap.get("files") if isinstance(_cap.get("files"), dict) else {}


def _note(kind, name):
    return (BRAIN or Path()) / str(_files.get(kind) or name)


REMINDERS = _note("reminders", "Reminders.md")
TASKS = _note("tasks", "Tasks.md")
SHORT = _note("short_term", "Short term.md")
CALENDAR = place(_cap["calendar_file"]) if _cap.get("calendar_file") else (BRAIN or Path()) / "Calendar.md"
HIDDEN = STORE / "reminders_hidden.json"


def _names(v):
    found = [x.get("name") if isinstance(x, dict) else x for x in v] if isinstance(v, list) else []
    return [str(x) for x in found if x]


ACCOUNTS = _names(_own.get("accounts")) or _names(_cap.get("accounts"))
T3_REPO = str(_own.get("t3_repo") or _cap.get("t3_repo") or "")
PORT = int(os.environ.get("NOTCH_PHONE_PORT") or _own.get("port") or 8770)
LOG = Path(os.environ.get("NOTCH_PHONE_LOG") or ROOT / "data" / "helper.log")
T3_ID = Path(os.environ.get("NOTCH_PHONE_T3_ID") or Path.home() / ".t3" / "userdata" / "environment-id")
# the chat logs of every Claude account on this computer
LOGS = ([Path(os.environ["NOTCH_PHONE_LOGS"])] if os.environ.get("NOTCH_PHONE_LOGS")
        else [p / "projects" for p in sorted(Path.home().glob(".claude*")) if p.is_dir()])
