"""Minimal MCP stdio server (JSON-RPC 2.0, newline-delimited) exposing tools.py."""
import base64
import json
import sys
import traceback

from . import tools

INSTRUCTIONS = """\
Computer use for this GNOME desktop that never takes the user's mouse, keyboard or
focus. They keep working while you work.

Simple loop (works for any model):
  1. windows -> find the window/tab id (u<N> user app, t<N> Firefox tab, a<N> yours)
  2. view(window) -> screenshot with a numbered badge on every button/field + the list
  3. click(window, ref=N) / type(window, ref=N, text=..., submit=true) /
     select(window, ref=N, option=...) / press(window, key=...)
     Each returns what changed (tabs: text). Call view again only when you need a
     fresh picture. Never compute coordinates and don't write JavaScript.

Faster (smart models): act(window, steps=[...]) does several steps in one call;
ui_tree is the list without the picture; browser open/goto/back/text for navigation.

Windows: u<N> = the user's apps (operated through accessibility, no focus taken);
t<N> = the user's Firefox tabs (background tabs work; tabs you open go into an
orange tab group); a<N> = your own windows from open_app (your own pointer and
keyboard, for shortcuts/drag/apps without accessibility). close_app yours when done.
"""

WIN = {"type": "string", "description": "a<N> (your window), u<N> (user window) or t<N> (Firefox tab)"}
XY = {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}

REF = {"type": "integer", "description": "Element number from view (or ui_tree)."}

TOOLS = [
    {
        "name": "windows",
        "description": "List agent windows (a<N>, yours to drive) and the user's windows (u<N>).",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "view",
        "description": "See a window: screenshot with a numbered badge on every button, link and "
                       "field, plus the same numbered list (and visible text). Then use click / "
                       "type / select / press with ref=N.",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN,
            "image": {"type": "boolean", "description": "Include the marked screenshot (default: "
                                                        "yes, except for text-only clients)."},
        }, "required": ["window"]},
    },
    {
        "name": "click",
        "description": "Click an element by its number from view (ref) or by its visible label (text).",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN, "ref": REF,
            "text": {"type": "string", "description": "Visible label, if you don't have a ref."},
            "button": {"type": "string", "enum": ["left", "right"], "default": "left"},
            "count": {"type": "integer", "default": 1, "description": "2 = double-click"},
        }, "required": ["window"]},
    },
    {
        "name": "type",
        "description": "Type text into a field (ref from view, or its label as into). Works for "
                       "normal fields and math answer boxes (use LaTeX like \\frac{1}{2} there). "
                       "submit=true presses Enter after; replace=true clears the field first.",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN, "text": {"type": "string"}, "ref": REF,
            "into": {"type": "string", "description": "Field label, if you don't have a ref."},
            "submit": {"type": "boolean", "default": False},
            "replace": {"type": "boolean", "default": False},
        }, "required": ["window", "text"]},
    },
    {
        "name": "select",
        "description": "Choose an option in a dropdown (ref from view, or its label as text).",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN, "option": {"type": "string"}, "ref": REF,
            "text": {"type": "string"},
        }, "required": ["window", "option"]},
    },
    {
        "name": "press",
        "description": "Press a key or shortcut where the focus is: Enter, Tab, Escape, ctrl+a, "
                       "PageDown... (your windows and tabs).",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN, "key": {"type": "string"},
        }, "required": ["window", "key"]},
    },
    {
        "name": "open_app",
        "description": "Launch a desktop app as an agent window: a real window on the user's screen "
                       "that you control with your own pointer and keyboard. Returns its id and a "
                       "screenshot. A fresh instance is started (isolated D-Bus session by default, so "
                       "single-instance apps don't merge into the user's copy).",
        "inputSchema": {"type": "object", "properties": {
            "command": {"type": "string", "description": "Shell command, e.g. 'gnome-calculator', "
                                                         "'libreoffice --calc ~/file.ods', 'gimp img.png'"},
            "isolate": {"type": "boolean", "default": True,
                        "description": "Private D-Bus session. Set false if the app needs the "
                                       "keyring/portals (it may then reuse an existing instance)."},
            "width": {"type": "integer"}, "height": {"type": "integer"},
        }, "required": ["command"]},
    },
    {
        "name": "screenshot",
        "description": "Screenshot one window (scaled so the long side is <= max_size).",
        "inputSchema": {"type": "object", "properties": {
            "window": {"type": "string", "description": "a<N>, u<N>, or 'desktop' (whole screen)"},
            "max_size": {"type": "integer", "default": 1280},
        }, "required": ["window"]},
    },
    {
        "name": "act",
        "description": "Do a batch of steps in a window, then report what changed (tabs: text diff "
                       "of the page; windows: screenshot). Put every step you already know into ONE "
                       "call. Targets (T) are a "
                       "[ref] from ui_tree, visible text (\"Save\"), or role:text (\"button:Save\"); "
                       "the tool finds the element and moves the cursor itself. Steps: "
                       "{click:T, button?:'right', count?:2} | {type:'text', into?:T} (\\n at the end "
                       "submits/Enter; without into it types where the focus is) | {set:T, text:'...'} "
                       "(replace a field) | {select:T, option:'Large'} | {key:'ctrl+s'} | "
                       "{scroll:T or null, dy?:3} | {hover:T} | {drag:[T,T]} | {focus:T} | "
                       "{action:'name', on:T} | {select_text:'net 30', in?:T, nth?:2} or {select_text:'Brand audit', through:'Migration runbook'} (a range) "
                       "(select words, then click a toolbar button like Bold, type to replace, or key Backspace) | {wait:0.5}. key/hover/drag/select_text "
                       "only work in your own windows and in tabs; drag also works on canvas-free "
                       "drag-and-drop boards and sortable lists. A target can also be [x, y] in the pixels of the last "
                       "screenshot image (not CSS px), but only as a last resort: refs and text "
                       "also reach elements inside frames.",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN,
            "steps": {"type": "array", "items": {"type": "object"}},
            "screenshot": {"type": "boolean",
                           "description": "Default: tabs return a text diff of what changed on the "
                                          "page (fast); windows return a screenshot. Set true only "
                                          "when you need to see layout/images."},
            "borrow": {"type": "boolean", "default": False,
                       "description": "User windows only, and only if the user explicitly asks "
                                      "you to use their real cursor/keyboard."},
        }, "required": ["window", "steps"]},
    },
    {
        "name": "ui_tree",
        "description": "The window's elements as [ref] role \"name\" (accessibility tree, or the page "
                       "for t<N>). Cheaper and more exact than a screenshot; use the refs or names "
                       "as act targets.",
        "inputSchema": {"type": "object", "properties": {
            "window": WIN, "max_lines": {"type": "integer", "default": 300},
            "actions": {"type": "boolean", "default": False,
                        "description": "Also list each element's accessible action names."},
            "text": {"type": "boolean", "default": True,
                     "description": "Tabs: include visible paragraph text (default true, so one "
                                    "call reads the page and its controls)."},
        }, "required": ["window"]},
    },
    {
        "name": "browser",
        "description": "Firefox, in the background: open (new background tab in your orange tab "
                       "group), goto, back, forward, reload, close, text (page text including frames, "
                       "cheap way to read), eval (JS in the top page, not inside frames; returns the "
                       "value of the expression or of `return x`. LAST RESORT: never use it to click, "
                       "type or read, the element tools do that faster, see inside frames and handle "
                       "math boxes and styled radio buttons). Navigation returns the page's element "
                       "list with [refs].",
        "inputSchema": {"type": "object", "properties": {
            "action": {"type": "string",
                       "enum": ["open", "goto", "back", "forward", "reload", "close", "text", "eval"]},
            "tab": {"type": "string", "description": "t<N> (not needed for open)"},
            "url": {"type": "string"}, "code": {"type": "string"},
            "frame": {"type": "integer", "description": "eval only: run in frame N (from '(frame N)' in ui_tree) instead of the top page."},
        }, "required": ["action"]},
    },
    {
        "name": "close_app",
        "description": "Close an agent window (a<N>), or 'all'.",
        "inputSchema": {"type": "object", "properties": {"window": {"type": "string"}},
                        "required": ["window"]},
    },
]


# Live reload: when the package's files change, re-import them before the next
# call, so running agents get fixes without restarting their MCP server.
import importlib
import os as _os
import sys as _sys

_PKG = _os.path.dirname(_os.path.abspath(__file__))
_client = ""


def _mtimes():
    return {f: _os.path.getmtime(_os.path.join(_PKG, f)) for f in _os.listdir(_PKG) if f.endswith(".py")}


_seen = _mtimes()


def _maybe_reload():
    global _seen, tools
    now = _mtimes()
    if now == _seen:
        return
    _seen = now
    for mod in ("a11y", "desk", "host", "firefox", "ocr", "marks", "tools"):
        full = f"cu.{mod}"
        if full in _sys.modules:
            importlib.reload(_sys.modules[full])
    tools = _sys.modules["cu.tools"]
    tools.set_client(_client)


def call(name, a):
    _maybe_reload()
    name = {"snapshot": "view", "look": "view", "see": "view", "list_windows": "windows",
            "tabs": "windows", "list_tabs": "windows", "fill": "type", "input": "type",
            "key": "press", "keypress": "press", "tree": "ui_tree"}.get(name, name)
    if name == "windows":
        return tools.windows()
    if name == "open_app":
        return tools.open_app(a["command"], a.get("isolate", True), a.get("width"), a.get("height"))
    if name == "screenshot":
        return tools.screenshot(a["window"], a.get("max_size"))
    if name == "act":
        return tools.act(a["window"], a["steps"], a.get("screenshot"), a.get("borrow", False))
    if name == "ui_tree":
        return tools.ui_tree(a["window"], a.get("max_lines", 300), a.get("actions", False),
                             a.get("text", True))
    if name == "view":
        return tools.view(a["window"], image=a.get("image"))
    if name == "click":
        return tools.click(a["window"], a.get("ref"), a.get("text"), a.get("button", "left"),
                           int(a.get("count", 1)))
    if name == "type":
        return tools.type_text(a["window"], a["text"], a.get("ref"), a.get("into"),
                               bool(a.get("submit")), bool(a.get("replace")))
    if name == "select":
        return tools.select(a["window"], a["option"], a.get("ref"), a.get("text"))
    if name == "press":
        return tools.press(a["window"], a["key"])
    if name == "browser":
        return tools.browser(a["action"], a.get("tab"), a.get("url"), a.get("code"), frame=a.get("frame"))
    if name == "close_app":
        return tools.close_app(a["window"])
    raise tools.ToolError(f"unknown tool {name}")


def _content(items):
    out = []
    for it in items:
        if it[0] == "text":
            out.append({"type": "text", "text": it[1]})
        else:
            out.append({"type": "image", "data": base64.b64encode(it[1]).decode(), "mimeType": it[2]})
    return out


def serve():
    def reply(id_, result=None, error=None):
        msg = {"jsonrpc": "2.0", "id": id_}
        if error:
            msg["error"] = error
        else:
            msg["result"] = result
        sys.stdout.write(json.dumps(msg) + "\n")
        sys.stdout.flush()

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        method, id_ = req.get("method"), req.get("id")
        if id_ is None:
            continue  # notification
        if method == "initialize":
            global _client
            _client = (req.get("params") or {}).get("clientInfo", {}).get("name", "")
            tools.set_client(_client)
            reply(id_, {
                "protocolVersion": req.get("params", {}).get("protocolVersion", "2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "computer", "version": "1.0"},
                "instructions": INSTRUCTIONS,
            })
        elif method == "tools/list":
            reply(id_, {"tools": TOOLS})
        elif method == "tools/call":
            p = req.get("params", {})
            try:
                items = call(p.get("name"), p.get("arguments") or {})
                reply(id_, {"content": _content(items)})
            except tools.ToolError as e:
                reply(id_, {"content": [{"type": "text", "text": str(e)}], "isError": True})
            except Exception as e:
                tb = traceback.format_exc(limit=3)
                reply(id_, {"content": [{"type": "text", "text": f"{type(e).__name__}: {e}\n{tb}"}],
                            "isError": True})
        elif method == "ping":
            reply(id_, {})
        else:
            reply(id_, error={"code": -32601, "message": f"unknown method {method}"})
