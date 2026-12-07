"""Native messaging host for the Claude Desktop Bridge Firefox extension.

Firefox starts this when the extension connects. It relays newline-delimited
JSON requests from local clients on a user-only unix socket to the extension,
and the extension's replies back.
"""
import itertools
import json
import os
import socket
import struct
import sys
import threading

RUN = f"/run/user/{os.getuid()}/claude-cu"
SOCK = os.environ.get("CU_FIREFOX_SOCK") or f"{RUN}/firefox.sock"

_out = sys.stdout.buffer
_out_lock = threading.Lock()
_waiting = {}
_ids = itertools.count(1)


PAGE_JS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "firefox", "page.js")
_page_v = None
_page_lock = threading.Lock()


def push_page_script():
    """Send page.js to the extension whenever it changed on disk (ordered
    before the next command on the same port)."""
    global _page_v
    try:
        v = os.path.getmtime(PAGE_JS)
    except OSError:
        return
    with _page_lock:
        if v == _page_v:
            return
        with open(PAGE_JS, encoding="utf-8") as f:
            code = f.read()
        send({"page_script": code, "v": v})
        _page_v = v


def send(msg):
    data = json.dumps(msg).encode()
    with _out_lock:
        _out.write(struct.pack("<I", len(data)) + data)
        _out.flush()


def reader():
    inp = sys.stdin.buffer
    while True:
        head = inp.read(4)
        if len(head) < 4:
            os._exit(0)  # Firefox closed the port
        msg = json.loads(inp.read(struct.unpack("<I", head)[0]))
        slot = _waiting.pop(msg.get("id"), None)
        if slot:
            slot[1] = msg
            slot[0].set()


def serve_client(conn):
    with conn, conn.makefile("rw", encoding="utf-8") as f:
        for line in f:
            try:
                req = json.loads(line)
            except ValueError:
                continue
            rid = next(_ids)
            slot = [threading.Event(), None]
            _waiting[rid] = slot
            push_page_script()
            send({"id": rid, "cmd": req.get("cmd"), "args": req.get("args") or {}})
            if not slot[0].wait(req.get("timeout", 60)):
                _waiting.pop(rid, None)
                slot[1] = {"ok": False, "error": "Firefox did not answer in time"}
            f.write(json.dumps(slot[1]) + "\n")
            f.flush()


def main():
    os.makedirs(RUN, mode=0o700, exist_ok=True)
    try:
        os.unlink(SOCK)
    except FileNotFoundError:
        pass
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    old = os.umask(0o177)
    srv.bind(SOCK)
    os.umask(old)
    srv.listen(8)
    threading.Thread(target=reader, daemon=True).start()
    while True:
        conn, _ = srv.accept()
        threading.Thread(target=serve_client, args=(conn,), daemon=True).start()


if __name__ == "__main__":
    main()
