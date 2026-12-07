"""Claude's desk: a nested sway compositor whose outputs are ordinary windows
on the user's GNOME desktop. Each agent app gets its own output, so each app
appears as its own window the user can watch, move, resize or click into.

The desk has two seats:
  seat0  -- the user's own pointer/keyboard when they reach into a desk window
  agent  -- Claude's private virtual pointer + keyboard (helper/desk-input)
so Claude never moves the user's cursor or takes their keyboard focus.
"""
import json
import os
import shlex
import socket
import subprocess
import time

from . import host

UID = os.getuid()
RUN = f"/run/user/{UID}/claude-cu"
SWAYSOCK = f"{RUN}/sway.sock"
INPUT_SOCK = f"{RUN}/input.sock"
CONFIG = f"{RUN}/sway.config"
DISPLAY_FILE = f"{RUN}/display"
LOG = f"{RUN}/sway.log"
HERE = os.path.dirname(os.path.abspath(__file__))
HELPER = os.path.join(HERE, "..", "helper", "desk-input")
A11Y_BUS = f"unix:path=/run/user/{UID}/at-spi/bus"

SWAY_CONFIG = f"""
default_border none
default_floating_border none
for_window [all] border none
font pango:sans 0.001
focus_follows_mouse yes
mouse_warping none
focus_on_window_activation focus
xwayland enable
swaybg_command -
swaynag_command -
output * bg #1e1e1e solid_color
seat seat0 fallback true
seat seat0 xcursor_theme Adwaita 24
seat agent fallback false
seat agent xcursor_theme claude-cursor 32
exec {HELPER} agent {INPUT_SOCK}
exec printf %s "$WAYLAND_DISPLAY" > {DISPLAY_FILE}
"""

# Environment for apps started on the desk: Wayland-native, accessible.
APP_ENV = {
    "AT_SPI_BUS_ADDRESS": A11Y_BUS,
    "GNOME_ACCESSIBILITY": "1",
    "QT_LINUX_ACCESSIBILITY_ALWAYS_ON": "1",
    "QT_QPA_PLATFORM": "wayland;xcb",
    "MOZ_ENABLE_WAYLAND": "1",
    "ELECTRON_OZONE_PLATFORM_HINT": "wayland",
    "GDK_BACKEND": "wayland,x11",
}


class DeskError(Exception):
    pass


def _env():
    e = dict(os.environ)
    e["SWAYSOCK"] = SWAYSOCK
    return e


def swaymsg(*args, kind=None):
    cmd = ["swaymsg", "-s", SWAYSOCK, "-r"]
    if kind:
        cmd += ["-t", kind]
    cmd += list(args)
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
    if p.returncode != 0 and not p.stdout:
        raise DeskError(p.stderr.strip() or "swaymsg failed")
    out = json.loads(p.stdout) if p.stdout.strip() else None
    if kind is None and isinstance(out, list):
        bad = [r.get("error") for r in out if not r.get("success")]
        if bad:
            raise DeskError("; ".join(str(b) for b in bad))
    return out


def running():
    if not os.path.exists(SWAYSOCK):
        return False
    try:
        swaymsg(kind="get_version")
        return True
    except Exception:
        return False


def nested_display():
    with open(DISPLAY_FILE) as f:
        return f.read().strip()


def _wait(pred, timeout, step=0.05):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        r = pred()
        if r:
            return r
        time.sleep(step)
    return None


def _guard_focus(action):
    """Run action (which makes a new desk window appear on the host), then hand
    keyboard focus straight back to whatever the user had focused."""
    prev = host.focused_window_id()
    before = {w["id"] for w in host.windows() if w["app"] == "wlroots"}
    result = action()
    new = _wait(lambda: [w for w in host.windows()
                         if w["app"] == "wlroots" and w["id"] not in before], 5)
    if prev and new and host.focused_window_id() != prev:
        host.focus(prev)
    return result


def start():
    if running():
        return
    os.makedirs(RUN, mode=0o700, exist_ok=True)
    _install_cursor_theme()
    with open(CONFIG, "w") as f:
        f.write(SWAY_CONFIG)
    for p in (DISPLAY_FILE, INPUT_SOCK):
        try:
            os.unlink(p)
        except FileNotFoundError:
            pass
    env = _env()
    env.update(WLR_BACKENDS="wayland", WLR_NO_HARDWARE_CURSORS="1",
               WAYLAND_DISPLAY=host.WAYLAND_DISPLAY)
    env.pop("DISPLAY", None)

    def launch():
        log = open(LOG, "w")
        subprocess.Popen(["sway", "--unsupported-gpu", "-c", CONFIG], env=env,
                         stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                         start_new_session=True)
        if not _wait(running, 8):
            raise DeskError(f"sway did not start; see {LOG}")
    _guard_focus(launch)
    if not _wait(lambda: os.path.exists(INPUT_SOCK) and os.path.exists(DISPLAY_FILE), 5):
        raise DeskError(f"desk input helper did not start; see {LOG}")


def stop():
    if running():
        try:
            swaymsg("exit")
        except Exception:
            pass
    _wait(lambda: not running(), 3)


def _write_xcursor(path, images):
    """Minimal Xcursor writer: one static image per nominal size."""
    import struct
    IMG = 0xFFFD0002
    header = struct.pack("<4sIII", b"Xcur", 16, 0x10000, len(images))
    pos = 16 + 12 * len(images)
    toc, chunks = b"", b""
    for size, hot, img in images:
        px = bytearray()
        for r, g, b, a in img.getdata():
            px += struct.pack("<I", (a << 24) | (r * a // 255 << 16) | (g * a // 255 << 8) | (b * a // 255))
        chunk = struct.pack("<IIIIIIIII", 36, IMG, size, 1, img.width, img.height, hot, hot, 0) + bytes(px)
        toc += struct.pack("<III", IMG, size, pos)
        pos += len(chunk)
        chunks += chunk
    with open(path, "wb") as f:
        f.write(header + toc + chunks)


CURSOR_VERSION = "2"


def _install_cursor_theme():
    """A glowing orange cursor so the user can tell Claude's pointer from theirs."""
    root = os.path.expanduser("~/.local/share/icons/claude-cursor")
    base = os.path.join(root, "cursors")
    stamp = os.path.join(root, "version")
    try:
        if open(stamp).read().strip() == CURSOR_VERSION:
            return
    except OSError:
        pass
    try:
        from PIL import Image, ImageDraw, ImageFilter
    except ImportError:
        return
    os.makedirs(base, exist_ok=True)
    images = []
    for size in (24, 32, 48, 64):
        k = size / 32
        pad = round(9 * k)
        dim = size + 2 * pad
        pts = [(2, 2), (2, 25), (8, 19.5), (12, 28), (16, 26.5), (12.2, 18), (20, 18)]
        pts = [(pad + x * k, pad + y * k) for x, y in pts]
        glow = Image.new("RGBA", (dim, dim), (0, 0, 0, 0))
        ImageDraw.Draw(glow).polygon(pts, fill=(255, 140, 70, 230))
        glow = glow.filter(ImageFilter.GaussianBlur(4.5 * k))
        img = Image.alpha_composite(Image.new("RGBA", (dim, dim), (0, 0, 0, 0)), glow)
        img = Image.alpha_composite(img, glow)  # stronger halo
        d = ImageDraw.Draw(img)
        d.polygon(pts, fill=(222, 115, 76, 255), outline=(255, 246, 238, 255),
                  width=max(1, round(1.6 * k)))
        images.append((size, pad + round(2 * k), img))
    _write_xcursor(os.path.join(base, "default"), images)
    for name in ("left_ptr", "arrow", "pointer", "hand1", "hand2", "text", "xterm", "grabbing",
                 "grab", "move", "all-scroll", "crosshair", "col-resize", "row-resize", "ibeam"):
        try:
            os.symlink("default", os.path.join(base, name))
        except FileExistsError:
            pass
    with open(os.path.join(root, "index.theme"), "w") as f:
        f.write("[Icon Theme]\nName=claude-cursor\nComment=Claude's desk pointer\n")
    with open(stamp, "w") as f:
        f.write(CURSOR_VERSION)


# --- windows and outputs ---------------------------------------------------

def _walk(node, out, output=None):
    if node.get("type") == "output":
        output = node["name"]
    if node.get("pid") and node.get("type") in ("con", "floating_con"):
        out.append({
            "id": node["id"], "pid": node["pid"],
            "app": node.get("app_id") or (node.get("window_properties") or {}).get("class") or "",
            "title": node.get("name") or "", "rect": node["rect"], "output": output,
            "focused": node.get("focused", False),
        })
    for c in node.get("nodes", []) + node.get("floating_nodes", []):
        _walk(c, out, output)
    return out


def windows():
    if not running():
        return []
    return _walk(swaymsg(kind="get_tree"), [])


def window(con_id):
    for w in windows():
        if w["id"] == int(con_id):
            return w
    raise DeskError(f"no desk window a{con_id} (it may have closed)")


def outputs():
    return [o for o in swaymsg(kind="get_outputs") if o.get("active")]


def _free_output():
    used = {w["output"] for w in windows()}
    for o in outputs():
        if o["name"] not in used:
            return o["name"]
    return None


def _new_output():
    names = {o["name"] for o in outputs()}
    _guard_focus(lambda: swaymsg("create_output"))
    new = _wait(lambda: [o["name"] for o in outputs() if o["name"] not in names], 5)
    if not new:
        raise DeskError("could not create a desk window")
    return new[0]


def open_app(command, isolate=True, size=None, timeout=20):
    start()
    out = _free_output() or _new_output()
    if size:
        w, h = size
        try:
            swaymsg(f"output {out} mode --custom {int(w)}x{int(h)}")
        except DeskError:
            pass
    before = {w["id"] for w in windows()}
    # Sway splits commands on ',' and ';', so every value is single-quoted.
    envs = " ".join(f"{k}='{v}'" for k, v in APP_ENV.items())
    inner = f"dbus-run-session -- {command}" if isolate else command
    swaymsg(f"focus output {out}; exec env {envs} {inner}")
    new = _wait(lambda: [w for w in windows() if w["id"] not in before], timeout, 0.1)
    if not new:
        raise DeskError(f"no window appeared within {timeout}s for: {command}")
    win = new[0]
    if win["output"] != out:
        # Apps that open several windows or reuse a pid may land elsewhere.
        swaymsg(f"[con_id={win['id']}] move container to output {out}")
    _wait(lambda: window(win["id"])["rect"]["width"] > 1, 2)
    time.sleep(0.4)  # first frame
    return window(win["id"])


def close(con_id):
    w = window(con_id)
    swaymsg(f"[con_id={w['id']}] kill")
    _wait(lambda: all(x["id"] != w["id"] for x in windows()), 5)
    tidy()


def tidy():
    """Remove empty desk windows; stop the desk when nothing is left."""
    if not running():
        return
    wins = windows()
    if not wins:
        stop()
        return
    used = {w["output"] for w in wins}
    for o in outputs():
        if o["name"] not in used:
            try:
                swaymsg(f"output {o['name']} unplug")
            except DeskError:
                pass


# --- capture ---------------------------------------------------------------

def screenshot(con_id, scale=1.0, fmt="png"):
    w = window(con_id)
    r = w["rect"]
    cmd = ["grim", "-g", f"{r['x']},{r['y']} {r['width']}x{r['height']}", "-t", fmt]
    if scale != 1.0:
        cmd += ["-s", f"{scale:.4f}"]
    if fmt == "jpeg":
        cmd += ["-q", "85"]
    cmd.append("-")
    env = dict(os.environ, WAYLAND_DISPLAY=nested_display())
    try:
        p = subprocess.run(cmd, capture_output=True, env=env, timeout=6)
    except subprocess.TimeoutExpired:
        raise DeskError("the desk window isn't rendering (covered or minimized and the "
                        "claude-eyes keep-alive isn't active; log out/in once after updating it)")
    if p.returncode != 0:
        raise DeskError(p.stderr.decode().strip() or "grim failed")
    return p.stdout, (r["width"], r["height"])


# --- input -----------------------------------------------------------------

def _layout_box():
    os_ = outputs()
    x0 = min(o["rect"]["x"] for o in os_)
    y0 = min(o["rect"]["y"] for o in os_)
    x1 = max(o["rect"]["x"] + o["rect"]["width"] for o in os_)
    y1 = max(o["rect"]["y"] + o["rect"]["height"] for o in os_)
    return x0, y0, x1 - x0, y1 - y0


def send(lines):
    """Send commands to the agent seat's input helper."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(30)
    try:
        s.connect(INPUT_SOCK)
    except OSError as e:
        raise DeskError(f"desk input helper not reachable: {e}")
    f = s.makefile("rw", encoding="utf-8", newline="\n")
    for line in lines:
        if line.startswith("type "):
            line = "type " + (line[5:].replace("\\", "\\\\")
                              .replace("\n", "\\n").replace("\t", "\\t"))
        f.write(line + "\n")
        f.flush()
        resp = f.readline().strip()
        if resp != "ok":
            s.close()
            raise DeskError(f"input command failed: {line[:60]!r}")
    s.close()


def move_cmd(con_id, x, y, glide=True):
    """Command moving the agent pointer to window-local point x,y (gliding
    there smoothly so the user can follow it)."""
    w = window(con_id)
    r = w["rect"]
    x = max(0, min(r["width"] - 1, x))
    y = max(0, min(r["height"] - 1, y))
    bx, by, bw, bh = _layout_box()
    verb = "glide" if glide else "move"
    return f"{verb} {int(r['x'] + x - bx)} {int(r['y'] + y - by)} {bw} {bh}"


def agent_focus():
    for s in swaymsg(kind="get_seats"):
        if s["name"] == "agent":
            return s.get("focus")
    return None


def ensure_keyboard_focus(con_id, hint=None):
    """Give the agent seat keyboard focus on this window (focus follows the
    agent's pointer, so move it inside if it is elsewhere)."""
    if agent_focus() == int(con_id):
        return
    w = window(con_id)
    x, y = hint or (w["rect"]["width"] // 2, w["rect"]["height"] - 3)
    send([move_cmd(con_id, x, y)])
    _wait(lambda: agent_focus() == int(con_id), 1)
