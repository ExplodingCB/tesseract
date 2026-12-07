"""The user's real GNOME desktop, through the claude-eyes shell extension
(D-Bus org.claude.Eyes). Read-only by default: listing windows and capturing
them. Input here would use the user's real pointer, so it is opt-in (borrow)."""
import json
import os
import subprocess
import time

from gi.repository import Gio, GLib

WAYLAND_DISPLAY = os.environ.get("WAYLAND_DISPLAY") or "wayland-0"

_bus = None


def _call(method, args=None, sig=None):
    global _bus
    if _bus is None:
        _bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    v = _bus.call_sync("org.claude.Eyes", "/org/claude/Eyes", "org.claude.Eyes", method,
                       GLib.Variant(sig, args) if sig else None, None,
                       Gio.DBusCallFlags.NONE, 10000, None)
    return v.unpack()[0] if v and v.n_children() else None


def available():
    try:
        _call("Monitors")
        return True
    except GLib.Error:
        return False


def version():
    try:
        return _call("Version")
    except GLib.Error:
        return 1


def desktop_screenshot(scale=1.0):
    from io import BytesIO
    from PIL import Image
    with Image.open(_call("Screenshot")) as img:
        if scale != 1.0:
            img = img.resize((round(img.width * scale), round(img.height * scale)), Image.LANCZOS)
        buf = BytesIO()
        img.save(buf, "PNG", compress_level=3)
    return buf.getvalue()


def desktop_size():
    mons = json.loads(_call("Monitors"))
    return (max(m["x"] + m["width"] for m in mons) - min(m["x"] for m in mons),
            max(m["y"] + m["height"] for m in mons) - min(m["y"] for m in mons))


def windows():
    try:
        return json.loads(_call("ListWindows"))
    except GLib.Error:
        return []


def focused_window_id():
    for w in windows():
        if w["focused"]:
            return w["id"]
    return None


def focus(wid):
    return _call("FocusWindow", (int(wid),), "(t)")


def window(wid):
    for w in windows():
        if w["id"] == str(wid):
            return w
    raise LookupError(f"no desktop window u{wid}")


def pointer():
    return json.loads(_call("PointerPosition"))


def screenshot(wid, scale=1.0, fmt="png"):
    """One window's pixels. With extension v2 the window's own contents are
    captured even when covered; v1 falls back to cropping a desktop capture."""
    from io import BytesIO
    from PIL import Image
    w = window(wid)
    if version() >= 2:
        path = _call("CaptureWindow", (int(wid), float(scale)), "(td)")
        with open(path, "rb") as f:
            data = f.read()
        if fmt == "png":
            return data, (w["width"], w["height"])
        with Image.open(BytesIO(data)) as img:
            buf = BytesIO()
            img.convert("RGB").save(buf, "JPEG", quality=85)
            return buf.getvalue(), (w["width"], w["height"])
    path = _call("Screenshot")
    mons = json.loads(_call("Monitors"))
    ox = min(m["x"] for m in mons)
    oy = min(m["y"] for m in mons)
    with Image.open(path) as img:
        box = (w["x"] - ox, w["y"] - oy, w["x"] - ox + w["width"], w["y"] - oy + w["height"])
        crop = img.crop(box)
    if scale != 1.0:
        crop = crop.resize((max(1, round(crop.width * scale)), max(1, round(crop.height * scale))),
                           Image.LANCZOS)
    buf = BytesIO()
    if fmt == "jpeg":
        crop.convert("RGB").save(buf, "JPEG", quality=85)
    else:
        crop.save(buf, "PNG", optimize=False, compress_level=3)
    return buf.getvalue(), (w["width"], w["height"])


# --- borrowed input (uses the user's REAL pointer and keyboard) -------------

YDOTOOL_ENV = dict(os.environ, YDOTOOL_SOCKET=f"/run/user/{os.getuid()}/.ydotool_socket")


def _ydotool(*args):
    subprocess.run(["ydotool", *args], env=YDOTOOL_ENV, check=True, capture_output=True, timeout=30)


class Borrow:
    """Context manager: focus the target, act, then put the user's pointer and
    focus back where they were. Keeps the takeover as short as possible."""

    def __init__(self, wid):
        self.wid = wid

    def __enter__(self):
        self.prev_focus = focused_window_id()
        self.prev_ptr = pointer()
        if self.prev_focus != str(self.wid):
            focus(self.wid)
            time.sleep(0.08)
        return self

    def __exit__(self, *exc):
        _call("MovePointer", (self.prev_ptr["x"], self.prev_ptr["y"]), "(ii)")
        if self.prev_focus and self.prev_focus != str(self.wid):
            focus(self.prev_focus)
        return False

    def click(self, x, y, button="left", count=1):
        w = window(self.wid)
        _call("MovePointer", (int(w["x"] + x), int(w["y"] + y)), "(ii)")
        time.sleep(0.03)
        code = {"left": "0xC0", "right": "0xC1", "middle": "0xC2"}[button]
        for _ in range(count):
            _ydotool("click", code)

    def type(self, text):
        _ydotool("type", "--key-delay", "8", "--", text)

    def key(self, combo):
        codes = []
        for part in combo.split("+"):
            c = KEYCODES.get(part.lower())
            if c is None:
                raise ValueError(f"unknown key for borrowed input: {part}")
            codes.append(c)
        _ydotool("key", *[f"{c}:1" for c in codes], *[f"{c}:0" for c in reversed(codes)])


KEYCODES = {
    "ctrl": 29, "control": 29, "shift": 42, "alt": 56, "super": 125, "meta": 125,
    "enter": 28, "return": 28, "esc": 1, "escape": 1, "tab": 15, "backspace": 14,
    "delete": 111, "del": 111, "space": 57, "up": 103, "down": 108, "left": 105,
    "right": 106, "home": 102, "end": 107, "pageup": 104, "pagedown": 109,
    **{f"f{i}": c for i, c in zip(range(1, 11), range(59, 69))}, "f11": 87, "f12": 88,
    **dict(zip("1234567890", range(2, 12))),
    **dict(zip("qwertyuiop", range(16, 26))), **dict(zip("asdfghjkl", range(30, 39))),
    **dict(zip("zxcvbnm", range(44, 51))),
}
