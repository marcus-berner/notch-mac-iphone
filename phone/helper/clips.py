"""The last things copied on this computer, newest first. Windows and Mac. Same rules as the notch.

Memory only. Nothing here is written to a file or a log, and it is gone when the helper restarts.
What a password manager marks as private is never read.
"""
import ctypes
import secrets
import struct
import sys
import threading
import time
import zlib

if sys.platform == "win32":
    from ctypes import wintypes as w

MOST, ROOM, TEXT = 30, 48 << 20, 1 << 20
CF_DIB, CF_UNICODETEXT = 8, 13
PNG = b"\x89PNG\r\n\x1a\n"


def dib_size(b):
    """Width, height, bits, where the pixels start and whether the top line is first. None for a kind it cannot turn into a PNG."""
    if len(b) < 40:
        return None
    head, wide, high, _, bits, packed = struct.unpack_from("<IiiHHI", b)
    used, = struct.unpack_from("<I", b, 32)
    if not 40 <= head <= 124 or wide <= 0 or high == 0 or bits not in (24, 32) or packed not in (0, 3) or used > 256:
        return None
    if packed == 3 and (bits != 32 or struct.unpack_from("<III", b, 40) != (0xFF0000, 0xFF00, 0xFF)):
        return None
    start = head + used * 4 + (12 if packed == 3 and head == 40 else 0)
    if len(b) < start + (wide * bits + 31) // 32 * 4 * abs(high):
        return None
    return wide, abs(high), bits, start, high < 0


def size(b):
    """Width and height of a picture, None for a kind the phone cannot show. A Mac hands over a PNG."""
    if b[:8] != PNG:
        found = dib_size(b)
        return found and found[:2]
    if len(b) < 45 or b[12:16] != b"IHDR":
        return None
    wide, high = struct.unpack_from(">II", b, 16)
    return (wide, high) if wide and high else None


def png(b):
    if b[:8] == PNG:
        return b
    wide, high, bits, start, down = dib_size(b)
    step, line = bits // 8, (wide * bits + 31) // 32 * 4
    out = zlib.compressobj(3)
    parts = []
    for y in range(high):
        at = start + (y if down else high - 1 - y) * line
        src, rgb = b[at:at + wide * step], bytearray(wide * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = src[2::step], src[1::step], src[0::step]
        parts.append(out.compress(b"\0" + rgb))
    parts.append(out.flush())

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return (PNG + chunk(b"IHDR", struct.pack(">IIBBBBB", wide, high, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", b"".join(parts)) + chunk(b"IEND", b""))


class Clips:
    def __init__(self):
        self.lock, self.items = threading.Lock(), []

    def add(self, what, now=None):
        """Text as str, a picture as the bytes the computer had. The same thing again moves up."""
        if isinstance(what, str):
            much = len(what.encode("utf-8", "replace"))
            if much > TEXT or not what.strip():
                return
        else:
            much = len(what)
            if much > ROOM or not size(what):
                return
        with self.lock:
            old = next((c for c in self.items if c["what"] == what), None)
            if old:
                self.items.remove(old)
            clip = {"id": old["id"] if old else secrets.token_hex(8), "what": what, "size": much}
            self.items.insert(0, dict(clip, t=now or time.time()))
            while len(self.items) > MOST:
                self.items.pop()
            while sum(c["size"] for c in self.items) > ROOM:    # room comes from the oldest picture first
                self.items.remove(next((c for c in reversed(self.items) if isinstance(c["what"], bytes)), self.items[-1]))

    def get(self, i):
        with self.lock:
            return next((c for c in self.items if c["id"] == i), None)

    def take(self, i):
        """Off the list. Gives it and where it was, for undo."""
        with self.lock:
            for n, c in enumerate(self.items):
                if c["id"] == i:
                    return n, self.items.pop(n)
        return None

    def back(self, n, clip):
        with self.lock:
            if not any(c["what"] == clip["what"] for c in self.items):
                self.items.insert(n, clip)

    def show(self):
        with self.lock:
            items = list(self.items)
        out = []
        for c in items:
            what, one = c["what"], {"id": c["id"], "t": c["t"]}
            if isinstance(what, str):
                one["line"] = " ".join(what.lstrip()[:200].split())
                one["long"] = len(what)
                if len(what) <= 1000:           # small enough to be on the phone already, so the copy is instant
                    one["text"] = what
                else:
                    one["start"] = what[:1000]
            else:
                wide, high = size(what)
                one.update(line=f"Picture {wide} x {high}", picture=True)
            out.append(one)
        return out


def _api():
    u, k = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)
    for f, res, args in (
            (u.CreateWindowExW, w.HWND, (w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, *[ctypes.c_int] * 4, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID)),
            (u.AddClipboardFormatListener, w.BOOL, (w.HWND,)), (u.GetMessageW, ctypes.c_int, (ctypes.POINTER(w.MSG), w.HWND, w.UINT, w.UINT)),
            (u.DispatchMessageW, ctypes.c_ssize_t, (ctypes.POINTER(w.MSG),)), (u.OpenClipboard, w.BOOL, (w.HWND,)), (u.CloseClipboard, w.BOOL, ()),
            (u.IsClipboardFormatAvailable, w.BOOL, (w.UINT,)), (u.RegisterClipboardFormatW, w.UINT, (w.LPCWSTR,)),
            (u.GetClipboardData, w.HANDLE, (w.UINT,)), (k.GlobalLock, w.LPVOID, (w.HGLOBAL,)), (k.GlobalUnlock, w.BOOL, (w.HGLOBAL,)),
            (k.GlobalSize, ctypes.c_size_t, (w.HGLOBAL,))):
        f.restype, f.argtypes = res, args
    return u, k


def listen(clips, on):
    """Runs on its own thread. `on` is the clipboard switch in the notch's settings."""
    (listen_mac if sys.platform == "darwin" else listen_windows)(clips, on)


def listen_windows(clips, on, ready=lambda: None):
    """Sleeps until Windows says something was copied."""
    u, k = _api()
    never = [u.RegisterClipboardFormatW(n) for n in ("ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore")]
    history = u.RegisterClipboardFormatW("CanIncludeInClipboardHistory")

    def held(kind, most):
        h = u.GetClipboardData(kind) if u.IsClipboardFormatAvailable(kind) else None
        size = k.GlobalSize(h) if h else 0
        if not 0 < size <= most:
            return None
        p = k.GlobalLock(h)
        if not p:
            return None
        try:
            return ctypes.string_at(p, size)
        finally:
            k.GlobalUnlock(h)

    def read(me):
        for _ in range(10):
            if u.OpenClipboard(me):
                break
            time.sleep(.05)                     # another program has it open
        else:
            return None
        try:
            if any(u.IsClipboardFormatAvailable(n) for n in never):
                return None
            if u.IsClipboardFormatAvailable(history):
                b = held(history, 1 << 20)
                if not b or len(b) < 4 or not int.from_bytes(b[:4], "little"):      # unreadable counts as no
                    return None
            if u.IsClipboardFormatAvailable(CF_UNICODETEXT):
                b = held(CF_UNICODETEXT, 2 * TEXT + 1024)
                return b and b[:len(b) // 2 * 2].decode("utf-16-le", "replace").split("\0", 1)[0]
            return held(CF_DIB, ROOM + 4096)
        finally:
            u.CloseClipboard()

    me = u.CreateWindowExW(0, "STATIC", None, 0, 0, 0, 0, 0, w.HWND(-3), None, None, None)      # -3, a window nobody sees
    if not me or not u.AddClipboardFormatListener(me):
        raise ctypes.WinError(ctypes.get_last_error())
    ready()
    msg = w.MSG()
    while u.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
        if msg.message == 0x031D and on():      # WM_CLIPBOARDUPDATE
            what = read(me)
            if what:
                clips.add(what)
        u.DispatchMessageW(ctypes.byref(msg))


# ---- Mac ---------------------------------------------------------------------
# What password managers put next to a secret. nspasteboard.org
NEVER = {"org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType", "org.nspasteboard.AutoGeneratedType",
         "com.agilebits.onepassword", "de.petermaurer.TransientPasteboardType", "com.typeit4me.clipping"}
TEXT_TYPE, FILE_TYPE = "public.utf8-plain-text", "public.file-url"


def pick(types, data):
    """What to keep of a copy. `types` are its kinds, `data(kind)` gives the bytes. A secret is never asked for."""
    if NEVER & set(types) or FILE_TYPE in types:        # a copied file is for the shelf, not for this list
        return None
    if TEXT_TYPE in types:
        b = data(TEXT_TYPE)
        return b.decode("utf-8", "replace") if b and len(b) <= TEXT else None
    for kind in ("public.png", "public.tiff"):
        if kind in types:
            b = data(kind)
            return b if b and len(b) <= ROOM else None
    return None


class Pasteboard:
    """The Mac clipboard through the system's own library, so nothing has to be installed."""

    def __init__(self):
        ctypes.CDLL("/System/Library/Frameworks/AppKit.framework/AppKit")
        self.o = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
        for name in ("objc_getClass", "sel_registerName"):
            f = getattr(self.o, name)
            f.restype, f.argtypes = ctypes.c_void_p, [ctypes.c_char_p]

    def say(self, to, what, *args, kinds=(), gives=ctypes.c_void_p):
        f = ctypes.CFUNCTYPE(gives, ctypes.c_void_p, ctypes.c_void_p, *kinds)(("objc_msgSend", self.o))
        return f(to, self.o.sel_registerName(what.encode()), *args)

    def cls(self, name):
        return self.o.objc_getClass(name.encode())

    def text(self, s):
        return self.say(self.cls("NSString"), "stringWithUTF8String:", s.encode(), kinds=(ctypes.c_char_p,))

    def pooled(self, job):
        """Everything asked for is let go again afterwards."""
        pool = self.say(self.say(self.cls("NSAutoreleasePool"), "alloc"), "init")
        try:
            return job(self.say(self.cls("NSPasteboard"), "generalPasteboard"))
        finally:
            self.say(pool, "drain", gives=None)

    def count(self):
        """A number that goes up with every copy. Reading it does not read the clipboard."""
        return self.pooled(lambda board: self.say(board, "changeCount", gives=ctypes.c_long))

    def bytes(self, d):
        n = self.say(d, "length", gives=ctypes.c_ulong) if d else 0
        return ctypes.string_at(self.say(d, "bytes"), n) if 0 < n <= ROOM * 2 else None

    def types(self, board):
        a = self.say(board, "types")
        n = self.say(a, "count", gives=ctypes.c_ulong) if a else 0
        names = (self.say(self.say(a, "objectAtIndex:", i, kinds=(ctypes.c_ulong,)), "UTF8String", gives=ctypes.c_char_p)
                 for i in range(n))
        return [x.decode("utf-8", "replace") for x in names if x]

    def data(self, board, kind):
        d = self.say(board, "dataForType:", self.text(kind), kinds=(ctypes.c_void_p,))
        if d and kind == "public.tiff":                 # the phone wants a PNG, 4 is that kind
            rep = self.say(self.cls("NSBitmapImageRep"), "imageRepWithData:", d, kinds=(ctypes.c_void_p,))
            d = rep and self.say(rep, "representationUsingType:properties:", 4, self.say(self.cls("NSDictionary"), "dictionary"),
                                 kinds=(ctypes.c_ulong, ctypes.c_void_p))
        return self.bytes(d)

    def read(self):
        return self.pooled(lambda board: pick(self.types(board), lambda kind: self.data(board, kind)))


def listen_mac(clips, on, board=None, every=1.0, rounds=None):
    """A Mac does not tell when something is copied, so this looks at the count every second."""
    board = board or Pasteboard()
    last = board.count()                                # what was there before the start stays out, as on Windows
    while rounds is None or rounds > 0:
        time.sleep(every)
        rounds = rounds and rounds - 1
        now = board.count()
        if now != last:
            last = now
            what = board.read() if on() else None
            if what:
                clips.add(what)
