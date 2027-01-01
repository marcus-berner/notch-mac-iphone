"""How busy this computer is, processor, memory and disk. The same numbers as the notch. Windows and Mac."""
import ctypes
import re
import shutil
import subprocess
import sys
import threading
import time

_lock = threading.Lock()
_was, _when, _cpu = None, 0, None


def vm_used(text):
    """Bytes in use, from what the Mac's vm_stat prints. Apps, locked and squeezed memory, as Activity Monitor counts it."""
    size = int(re.search(r"page size of (\d+)", text).group(1))
    pages = {k.strip(' "'): int(v) for k, v in re.findall(r'^(.+?):\s+(\d+)\.?\s*$', text, re.M)}
    apps = pages.get("Anonymous pages", pages.get("Pages active", 0)) - pages.get("Pages purgeable", 0)
    return size * (max(0, apps) + pages.get("Pages wired down", 0) + pages.get("Pages occupied by compressor", 0))


if sys.platform == "win32":
    from ctypes import wintypes
    DISK = "C:\\"

    class _Memory(ctypes.Structure):
        _fields_ = [("size", wintypes.DWORD), ("load", wintypes.DWORD)] + [
            (n, ctypes.c_ulonglong) for n in ("total", "free", "page", "page_free", "virtual", "virtual_free", "more")]

    def _ticks():
        idle, kernel, user = wintypes.FILETIME(), wintypes.FILETIME(), wintypes.FILETIME()
        ctypes.windll.kernel32.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user))
        i, k, u = ((t.dwHighDateTime << 32) + t.dwLowDateTime for t in (idle, kernel, user))
        return i, k + u                         # the kernel time has the idle time in it

    def _memory():
        m = _Memory()
        m.size = ctypes.sizeof(m)
        ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m))
        return m.total - m.free, m.total
else:
    DISK = "/"
    _mac = {}

    def _ticks():
        if not _mac:
            lib = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
            lib.mach_host_self.restype = ctypes.c_uint
            lib.host_statistics.argtypes = (ctypes.c_uint, ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p)
            _mac.update(lib=lib, host=lib.mach_host_self())
        t, n = (ctypes.c_uint * 4)(), ctypes.c_uint(4)
        if _mac["lib"].host_statistics(_mac["host"], 3, ctypes.byref(t), ctypes.byref(n)):      # 3, processor time
            raise OSError("host_statistics")
        return t[2], sum(t)                     # user, system, idle, nice

    def _memory():
        def ask(*cmd):
            return subprocess.run(cmd, stdout=subprocess.PIPE, timeout=5, check=True).stdout.decode("ascii", "replace")
        if "total" not in _mac:
            _mac["total"] = int(ask("/usr/sbin/sysctl", "-n", "hw.memsize"))
        return min(_mac["total"], vm_used(ask("/usr/bin/vm_stat"))), _mac["total"]


def cpu():
    """Percent between this look and the last one. After a break it takes two looks of its own."""
    global _was, _when, _cpu
    with _lock:
        if _was is None or time.monotonic() - _when > 30:
            _was, _when = _ticks(), time.monotonic()
            time.sleep(0.3)
        elif time.monotonic() - _when < 1:  # two phones at once share one number
            return _cpu
        now = _ticks()
        if now[1] > _was[1]:
            _cpu = round(min(1, max(0, 1 - (now[0] - _was[0]) / (now[1] - _was[1]))) * 100)
        _was, _when = now, time.monotonic()
        return _cpu


def busy():
    """None when the computer does not say, so the rest of the page still loads."""
    def gb(pair):
        return [round(n / 2 ** 30) for n in pair]
    try:
        disk = shutil.disk_usage(DISK)
        return {"cpu": cpu() or 0, "memory": gb(_memory()), "disk": gb((disk.total - disk.free, disk.total))}
    except (OSError, ValueError, AttributeError, subprocess.SubprocessError):
        return None
