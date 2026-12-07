"""Client for the Claude Desktop Bridge Firefox extension (via cu.ffhost)."""
import base64
import json
import os
import socket

SOCK = os.environ.get("CU_FIREFOX_SOCK") or f"/run/user/{os.getuid()}/claude-cu/firefox.sock"


class FirefoxError(Exception):
    pass


def available():
    if not os.path.exists(SOCK):
        return False
    try:
        call("ping", timeout=3)
        return True
    except FirefoxError:
        return False


def call(cmd, args=None, timeout=60):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout + 5)
    try:
        s.connect(SOCK)
    except OSError:
        raise FirefoxError("Firefox bridge not connected (is Firefox running with the "
                           "Claude Desktop Bridge extension?)")
    with s, s.makefile("rw", encoding="utf-8") as f:
        f.write(json.dumps({"cmd": cmd, "args": args or {}, "timeout": timeout}) + "\n")
        f.flush()
        line = f.readline()
    if not line:
        raise FirefoxError("Firefox bridge closed the connection")
    r = json.loads(line)
    if not r.get("ok"):
        raise FirefoxError(r.get("error") or "Firefox error")
    return r.get("result")


def page(tab, fn, **args):
    return call("page", {"tab": int(tab), "fn": fn, "args": args})


def shot(tab, max_size):
    r = call("shot", {"tab": int(tab), "max_size": max_size})
    return base64.b64decode(r["png"]), r["scale"], (r["width"], r["height"])
