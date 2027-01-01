"""Puts the notch on this Mac, and the phone page for your iPhone. Made by Marcus Berner.

    python3 install.py --check      only looks, changes nothing
    python3 install.py              the notch on this Mac, everything below
    python3 install.py --phone      the iPhone page, after the notch. Also works on a Windows PC that has the notch
    python3 install.py --settings   only the settings again (new area, new Claude account), no build
    python3 install.py --remove     takes the hooks out again and stops the phone page. Your files stay

What it does on a Mac, in order
1. Checks for Apple's command line tools. Installs Rust from rustup.rs if it is missing
2. Copies the code to ~/Library/Application Support/Notch/source and builds it there
3. Makes ~/Applications/Notch.app from it
4. Writes capture_config.json and config.json in ~/Library/Application Support/Notch, from your own home folder.
   Your own changes in them are kept
5. Adds the notch's hooks to the settings.json of each Claude account on this Mac, with a backup first.
   That is how the notch knows a chat is working, done or waiting for you
6. Adds an empty "Short term.md" to 01 Brain, and one line to your wrap skill so handoff cards show on the notch too
It does not start the notch and does not make it open with the Mac.
"""
import argparse
import json
import os
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
USER = Path.home()
MAC = sys.platform == "darwin"
APP = USER / "Library/Application Support/Notch" if MAC else USER / "Projects/notch"
BUNDLE = USER / "Applications/Notch.app"
TOOLCHAIN = "1.101.0"
MARK = "hooks/notch_hook.py"
WRAP = "6b. The notch, this computer only."


def stop(text):
    sys.exit("Stopped. " + text)


def read_json(p):
    return json.loads(p.read_text("utf-8-sig") or "{}")


def write_json(p, data):
    tmp = p.with_name(p.name + ".new")
    tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", "utf-8")
    os.replace(tmp, p)


# ---------- the build

def cargo_path():
    return os.pathsep.join([str(Path(os.environ.get("CARGO_HOME") or USER / ".cargo") / "bin"), os.environ.get("PATH", "")])


def missing():
    out = [] if subprocess.run(["xcode-select", "-p"], capture_output=True).returncode == 0 else ["Apple's command line tools"]
    return out + ([] if shutil.which("rustup", path=cargo_path()) else ["Rust"])


def get_tools():
    lack = missing()
    if "Apple's command line tools" in lack:
        subprocess.run(["xcode-select", "--install"])
        stop("A window asks to install Apple's command line tools. Press Install, wait until it is done, then run this again.")
    if "Rust" in lack:
        print("Installing Rust from https://rustup.rs. This can take a few minutes.", flush=True)
        with tempfile.TemporaryDirectory() as d:
            script = Path(d, "rustup.sh")
            if subprocess.run(["curl", "--proto", "=https", "--tlsv1.2", "-sSf", "-o", script, "https://sh.rustup.rs"]).returncode:
                stop("Rust could not be downloaded. Check the internet connection and run this again.")
            subprocess.run(["sh", script, "-y", "--profile", "minimal", "--default-toolchain", TOOLCHAIN])
        if "Rust" in missing():
            stop("Rust is still missing. Install it from https://rustup.rs, open a new Terminal and run this again.")


def copy(what, to):
    """A rerun brings in the new files. Your settings are not among them, so they stay."""
    for f in sorted(what.rglob("*")):
        rel = f.relative_to(what)
        if f.is_dir() or rel.parts[0] in ("target", "data") or "__pycache__" in rel.parts:
            continue
        (to / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(f, to / rel)


def build():
    env = {**os.environ, "PATH": cargo_path(), "CARGO_TARGET_DIR": str(APP / "build")}
    rustup, cargo = shutil.which("rustup", path=env["PATH"]), shutil.which("cargo", path=env["PATH"])
    if subprocess.run([rustup, "toolchain", "install", TOOLCHAIN, "--profile", "minimal"], env=env).returncode:
        stop("Rust could not be set up. Check the internet connection and run this again.")
    print("Building the notch. This is the long part, leave it alone.", flush=True)
    t = time.time()
    if subprocess.run([cargo, f"+{TOOLCHAIN}", "build", "--release", "--locked"], cwd=APP / "source", env=env).returncode:
        stop("The build failed. No settings were changed. Show Claude the lines above.")
    print(f"Built in {round(time.time() - t)} seconds.")


def bundle():
    """Notch.app, made here, so macOS does not stop it as a download."""
    inside = BUNDLE / "Contents"
    for d in ("MacOS", "Resources/fonts"):
        (inside / d).mkdir(parents=True, exist_ok=True)
    new = inside / "MacOS/notch.new"
    shutil.copy2(APP / "build/release/notch-rs", new)
    os.replace(new, inside / "MacOS/notch")
    for f in (APP / "source/fonts").iterdir():
        shutil.copy2(f, inside / "Resources/fonts" / f.name)
    with open(inside / "Info.plist", "wb") as f:
        plistlib.dump({
            "CFBundleIdentifier": "com.notch.app", "CFBundleName": "Notch", "CFBundleExecutable": "notch",
            "CFBundlePackageType": "APPL", "CFBundleShortVersionString": "1.0", "CFBundleVersion": "1",
            "LSMinimumSystemVersion": "12.0", "LSUIElement": True, "NSHighResolutionCapable": True,
            "NSAppleEventsUsageDescription": "The notch shows the song Spotify plays and its buttons."}, f)
    if subprocess.run(["codesign", "--force", "--sign", "-", BUNDLE]).returncode:
        stop("The app could not be signed. Show Claude the lines above.")


# ---------- the settings

def find_home(given):
    if given:
        home = Path(given).expanduser().resolve()
        if not (home / "04 AI Stack/my-settings.json").exists():
            stop(f"{home} is not a folder that setup.py made.")
        return home
    found = [p.parents[1] for p in USER.glob("*/04 AI Stack/my-settings.json")]
    if len(found) != 1:
        stop("More than one home folder found. Name the right one with --home." if found
             else "No home folder found. Do step 4 of the guide first, or name it with --home.")
    return found[0]


def accounts():
    """The Claude logins on this computer, the main one first. The notch shows two at most."""
    out = [{"name": "Main", "folder": ".claude"}]
    for p in sorted(USER.glob(".claude[-_]*")):
        if (p / ".credentials.json").exists() or (p / "projects").is_dir():     # a Mac keeps the login in the Keychain
            out.append({"name": re.sub(r"[-_]+", " ", p.name[8:]).strip().title() or "Second", "folder": p.name})
    return out[:2]


def repo(home):
    got = subprocess.run(["git", "remote", "get-url", "origin"], cwd=home, capture_output=True, text=True).stdout.strip()
    m = re.search(r"github\.com[:/](.+?)(?:\.git)?/?$", got)
    return m.group(1) if m else ""


def area_block(names):
    out = {}
    for n in names:
        key = re.sub(r"[\W_]+", "", n.lower()) or f"area{len(out) + 1}"
        while key in out:
            key += "2"
        out[key] = {"name": n, "section": f"## {n}", "words": []}
    return out


def settings(app, home):
    """Writes the files once. Later it only brings the folders, accounts and new areas up to date."""
    brain = home / "01 Brain"
    mine = read_json(home / "04 AI Stack/my-settings.json")
    p = app / "capture_config.json"
    cfg = read_json(p) if p.exists() else {
        "hotkey": "alt+space", "source_tag": "via notch", "mouse": "", "dates": "iso",
        "files": {"tasks": "Tasks.md", "reminders": "Reminders.md", "daily_dir": "Daily",
                  "short_term": "Short term.md", "when_free": "When free.md"},
        "search_skip": ["Transcripts", "Archive"]}
    cfg.update({"brain_dir": brain.as_posix(), "journal_dir": (brain / "Daily").as_posix(),
                "work_dir": (home / "02 Active").as_posix(), "calendar_file": (brain / "Calendar.md").as_posix(),
                "accounts": accounts(), "t3_repo": repo(home)})
    areas = cfg.setdefault("areas", {})
    names = {v.get("name") for v in areas.values()}
    for k, v in area_block(mine.get("areas") or ["Life"]).items():
        if v["name"] not in names:
            areas[k] = v
    if cfg.get("default_area") not in areas:
        cfg["default_area"] = "life" if "life" in areas else next(iter(areas))
    write_json(p, cfg)
    p = app / "config.json"
    if not p.exists():
        write_json(p, {"theme": "dark", "hide_after": 10, "auto_hide": True, "screen": "main", "alert_buzz": True,
                       "alert_sound": False, "t3_default": True,
                       "cities": [["Toronto", 43.7, -79.42], ["New York", 40.71, -74.01]]})
    short = brain / "Short term.md"
    if not short.exists():
        short.write_text("# Short term\n\nThings for the next hour or so. The notch writes here and shows them on top.\n\n", "utf-8")


def claude_version():
    try:
        got = subprocess.run([shutil.which("claude") or "claude", "--version"], capture_output=True, text=True, timeout=30).stdout
        return tuple(int(x) for x in re.search(r"(\d+)\.(\d+)\.(\d+)", got).groups())
    except Exception:
        return (0, 0, 0)


def command(app, word):
    return f'"{Path(sys.executable).as_posix()}" -I "{app.as_posix()}/{MARK}" {word}'


def our_hooks(app):
    def one(word, wait=5, matcher=None):
        h = {"hooks": [{"type": "command", "command": command(app, word), "timeout": wait}]}
        return [{"matcher": matcher, **h} if matcher else h]
    out = {"SessionStart": one("start"), "UserPromptSubmit": one("prompt"), "Notification": one("needs", matcher="permission_prompt"),
           "PreToolUse": one("needs", matcher="AskUserQuestion"), "PostToolUse": one("tool"), "Stop": one("stop"),
           "StopFailure": one("fail"), "SessionEnd": one("end"), "PermissionRequest": one("ask", 600)}
    if claude_version() >= (2, 1, 335):              # older ones do not know this event
        out["Interrupt"] = one("pause")
    return out


def ours(cmd):
    return MARK in str(cmd).replace("\\", "/")


def without_ours(cfg):
    for event, groups in list((cfg.get("hooks") or {}).items()):
        kept = []
        for g in groups:
            rest = [h for h in g.get("hooks", []) if not ours(h.get("command", ""))]
            if rest:
                kept.append({**g, "hooks": rest})
        if kept:
            cfg["hooks"][event] = kept
        else:
            del cfg["hooks"][event]
    if ours((cfg.get("statusLine") or {}).get("command", "")):
        del cfg["statusLine"]
    if not cfg.get("hooks"):
        cfg.pop("hooks", None)
    return cfg


def hook_up(app, folders, on=True):
    """Adds the hooks, or takes them out. Every other line in the file stays, and a backup is made first."""
    todo = []
    for name in folders:                             # read all of them first, a broken one stops before any change
        p = USER / name / "settings.json"
        try:
            todo.append((p, read_json(p) if p.exists() else {}))
        except ValueError:
            stop(f"{p} is not valid JSON. No Claude settings were changed. Ask Claude to fix that file first.")
    for p, cfg in todo:
        before = json.dumps(cfg, sort_keys=True)
        cfg = without_ours(cfg)
        if on:
            hooks = cfg.setdefault("hooks", {})
            for event, groups in our_hooks(app).items():
                hooks.setdefault(event, []).extend(groups)
            if "statusLine" in cfg:
                print(f"{p.parent.name} has its own status line, so that one is kept.")
            else:
                cfg["statusLine"] = {"type": "command", "command": command(app, "statusline")}
        if json.dumps(cfg, sort_keys=True) == before:
            continue
        p.parent.mkdir(parents=True, exist_ok=True)
        if p.exists():
            shutil.copy2(p, p.with_name(f"settings.before-notch-{time.strftime('%Y%m%d-%H%M%S')}.json"))
        write_json(p, cfg)
        print(f"Hooks {'on' if on else 'off'} in {p}")


def wrap_line(app, home, on=True):
    p = home / ".claude/skills/wrap/SKILL.md"
    if not p.exists():
        return
    lines = [x for x in p.read_text("utf-8").splitlines() if not x.startswith(WRAP)]
    at = next((i for i, x in enumerate(lines) if x.startswith("7. ")), None)
    if on and at is not None:
        lines.insert(at, f'{WRAP} If {app.as_posix()}/hooks/handoff.py exists, also send the same card to it. '
                         f'python3 -I "{app.as_posix()}/hooks/handoff.py" <area as one lowercase word> "<2 to 4 word title>", the card on stdin.')
    with open(p, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")


# ---------- the phone page

def phone(home):
    to = APP / "phone" if MAC else USER / "Projects/notch-phone"
    if to != HERE / "phone":
        copy(HERE / "phone", to)
    p = to / "helper/phone_config.json"
    cfg = read_json(p) if p.exists() else read_json(to / "helper/phone_config.example.json")
    mine = read_json(APP / "capture_config.json")
    cfg.update({"home": home.as_posix(), "app": APP.as_posix(), "t3_repo": mine.get("t3_repo", ""),
                "accounts": [a["name"] for a in mine.get("accounts") or accounts()]})
    write_json(p, cfg)
    go = (["bash", to / "services/install-mac.sh", sys.executable] if MAC else
          ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", to / "services/install-task.ps1"])
    if subprocess.run(go).returncode:
        stop("The phone page did not start. Show Claude the lines above.")
    print("\nNow go on with PHONE STEPS.md, from the part Let the phone in.")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for flag in ("--check", "--phone", "--settings", "--remove"):
        a.add_argument(flag, action="store_true")
    a.add_argument("--home", help="your home folder, if it is not found by itself")
    o = a.parse_args()
    if not MAC and (sys.platform != "win32" or not o.phone):
        stop("This one is for a Mac. On a Windows PC only --phone works, after the Windows notch.")
    home = find_home(o.home)
    who = [x["folder"] for x in accounts()]
    if o.check:
        lack = missing() if MAC else []
        print(f"Your folder      {home}\nThe notch goes   {BUNDLE if MAC else APP}\nSettings         {APP}"
              f"\nBuild tools      {'missing, ' + ' and '.join(lack) if lack else 'ready'}"
              f"\nClaude accounts  {', '.join(who)}\nNothing was changed.")
        return
    if o.remove:
        if not MAC:
            stop("On Windows, follow How to undo in PHONE STEPS.md.")
        hook_up(APP, who, on=False)
        wrap_line(APP, home, on=False)
        subprocess.run(["launchctl", "bootout", f"gui/{os.getuid()}/com.notch.phone"], capture_output=True)
        agent = USER / "Library/LaunchAgents/com.notch.phone.plist"
        if agent.exists():
            os.replace(agent, APP / "com.notch.phone.plist.off")
        print(f"The hooks are out and the phone page is off. Quit the notch from its menu bar icon. Its files are still in {APP}.")
        return
    if o.phone:
        if not (APP / "capture_config.json").exists():
            stop("Set up the notch on this computer first, then run this again.")
        phone(home)
        return
    if o.settings:
        if not (BUNDLE / "Contents/MacOS/notch").exists():
            stop("The notch is not built yet. Run install.py without --settings first.")
    else:
        get_tools()
        copy(HERE / "mac", APP / "source")
        build()
        bundle()
    copy(HERE / "mac/hooks", APP / "hooks")
    settings(APP, home)
    hook_up(APP, who)
    wrap_line(APP, home)
    print('\nDone. Start it with this line.\nopen ~/Applications/Notch.app\n'
          "Chats that are open now show up after their next message. New chats show by themselves.")


if __name__ == "__main__":
    main()
