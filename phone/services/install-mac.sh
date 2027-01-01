#!/bin/bash
# Keeps the phone notch helper running on a Mac, from login on, and starts it again if it stops.
# Run:       bash services/install-mac.sh
# Turn off:  launchctl bootout gui/$(id -u)/com.notch.phone
set -euo pipefail
folder="$(cd "$(dirname "$0")/.." && pwd)"
python="${1:-$(command -v python3 || true)}"
if [ -z "$python" ] || ! "$python" -c 'import sys; sys.exit(sys.version_info < (3, 9))'; then
  echo "Python 3.9 or newer is needed. Run: xcode-select --install"; exit 1
fi
if [ ! -f "$folder/helper/phone_config.json" ]; then
  echo "helper/phone_config.json is missing. Copy phone_config.example.json to that name and fill in home."; exit 1
fi
agent="$HOME/Library/LaunchAgents/com.notch.phone.plist"
mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"
# Python fills in the words, so a space or an & in a folder name cannot break the file
"$python" - "$folder" "$python" "$HOME/Library/Logs" "$agent" <<'PY'
import sys
from pathlib import Path
from xml.sax.saxutils import escape
folder, python, logs, agent = sys.argv[1:]
t = Path(folder, "services", "com.notch.phone.plist").read_text("utf-8")
t = t[:t.index("<!-- ")] + t[t.index("-->") + 4:]
for word, value in (("@PYTHON@", python), ("@FOLDER@", folder), ("@LOGS@", logs)):
    t = t.replace(word, escape(value))
Path(agent).write_text(t, "utf-8")
PY
launchctl bootout "gui/$(id -u)/com.notch.phone" 2>/dev/null || true
for _ in 1 2 3 4 5; do        # the old one needs a moment to stop
  sleep 1
  launchctl bootstrap "gui/$(id -u)" "$agent" 2>/dev/null && ok=1 && break
done
[ "${ok:-}" ] || { echo "launchd did not take it. Log out and in, then run this again."; exit 1; }
port="$(cd "$folder/helper" && "$python" -c 'import conf; print(conf.PORT)')"
echo "Helper on. Open http://127.0.0.1:$port in a browser on this Mac."
