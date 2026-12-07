"""Tool implementations shared by the MCP server and the CLI.

Window ids:
  a<N>  an agent window on Claude's desk (own pointer + keyboard, visible to the user)
  u<N>  one of the user's own windows (see; operate through accessibility only)
  t<N>  a Firefox tab (through the Claude Desktop Bridge extension; background-safe)
Every tool returns a list of ("text", str) / ("image", bytes, mime) items.
"""
import json
import os
import re
import time

from . import a11y, desk, firefox, host

MAX_SIZE = 1280
STATE = os.path.join(desk.RUN, "scales.json")
_refs = {}  # window id -> {ref number: accessible} from the latest listing
_ids = {}   # window id -> {"next": n, "by_path": {a11y object path: ref number}}


def _ref_of_factory(wid):
    """Stable numbers: an element keeps its [N] for as long as it exists."""
    reg = _ids.setdefault(wid, {"next": 0, "by_path": {}})

    def ref_of(el):
        try:
            key = el.path
        except Exception:
            key = id(el)
        if key not in reg["by_path"]:
            reg["by_path"][key] = reg["next"]
            reg["next"] += 1
        return reg["by_path"][key]
    return ref_of


def _a11y_listing(kind, n, wid, max_lines=10**6, actions=False):
    text, pairs = a11y.snapshot(_root(kind, n), 1.0, max_lines, actions, _ref_of_factory(wid))
    _refs[wid] = dict(pairs)
    return text, _refs[wid]


class ToolError(Exception):
    pass


AGENT = os.environ.get("CU_AGENT", "Agent")  # shown on the user's screen (e.g. tab group)
# Whether results include images by default. Clients that are often run with
# text-only models (Pi) get text unless they ask for an image.
IMAGES = os.environ.get("CU_IMAGES", "1") != "0"


def set_client(name):
    """Name the agent after the MCP client, for labels the user sees."""
    global AGENT, IMAGES
    n = (name or "").lower()
    if n.startswith("pi") and os.environ.get("CU_IMAGES") is None:
        IMAGES = False
    for key, label in (("claude", "Claude"), ("codex", "Codex"), ("pi", "Pi"),
                       ("antigravity", "Antigravity"), ("gemini", "Gemini"), ("cursor", "Cursor")):
        if key in n:
            AGENT = label
            return
    if name:
        AGENT = name[:20]


def parse_id(w):
    w = str(w).strip()
    if w[:1] in "aA":
        return "a", int(w[1:])
    if w[:1] in "uU":
        return "u", int(w[1:])
    if w[:1] in "tT":
        return "t", int(w[1:])
    if w.isdigit():
        return ("a", int(w)) if int(w) < 10**6 else ("u", int(w))
    raise ToolError(f"bad window id {w!r}: use a<N> (agent window) or u<N> (your window)")


def _scales():
    try:
        with open(STATE) as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


def _set_scale(wid, s):
    d = _scales()
    d[wid] = s
    os.makedirs(desk.RUN, mode=0o700, exist_ok=True)
    with open(STATE, "w") as f:
        json.dump(d, f)


def _scale_for(wid, size):
    s = _scales().get(wid)
    if s is None:
        s = min(1.0, MAX_SIZE / max(1, *size))   # 0x0: minimized window / locked screen
    return s


def _win_size(kind, n):
    if kind == "t":
        v = firefox.page(n, "viewport")
        return v["width"], v["height"]
    if kind == "a":
        r = desk.window(n)["rect"]
        return r["width"], r["height"]
    w = host.window(n)
    return w["width"], w["height"]


# --- tools -------------------------------------------------------------------

def windows():
    lines = []
    dw = desk.windows()
    if dw:
        lines.append("Agent windows (yours to drive: own pointer + keyboard, user can watch):")
        for w in dw:
            r = w["rect"]
            lines.append(f"  a{w['id']}  {w['app']} — {w['title']}  {r['width']}x{r['height']}")
    else:
        lines.append("Agent windows: none (open_app starts one)")
    uw = [w for w in host.windows() if w["app"] != "wlroots"]
    if uw:
        lines.append("User windows (see with screenshot/ui_tree; act through accessibility, no focus taken):")
        for w in uw:
            flag = " [focused]" if w["focused"] else ""
            flag += " [minimized]" if w.get("minimized") else ""
            lines.append(f"  u{w['id']}  {w['app']} — {w['title'][:70]}  "
                         f"{w['width']}x{w['height']}{flag}")
    if firefox.available():
        tabs = firefox.call("tabs")
        lines.append(f"Firefox tabs ({len(tabs)}; ui_tree / browser text to read, act to operate; "
                     "background tabs work, no focus taken):")
        for t in tabs[:60]:
            flag = " [visible]" if t["active"] else ""
            lines.append(f"  t{t['id']}  {t['title'][:60]} — {t['url'][:70]}{flag}")
    return [("text", "\n".join(lines))]


def open_app(command, isolate=True, width=None, height=None):
    size = (width, height) if width and height else None
    try:
        w = desk.open_app(command, isolate=isolate, size=size)
    except desk.DeskError as e:
        raise ToolError(str(e))
    out = [("text", f"Opened a{w['id']}: {w['app']} — {w['title']} "
                    f"({w['rect']['width']}x{w['rect']['height']}). It is on the user's screen "
                    f"as its own window; use ui_tree + act.")]
    return out + screenshot(f"a{w['id']}")


def screenshot(window, max_size=None, fmt="png"):
    if not IMAGES:
        return _screenshot_text(window, max_size)
    if str(window) == "desktop":
        size = host.desktop_size()
        scale = min(1.0, (max_size or 1600) / max(size))
        _set_scale("desktop", scale)
        return [("text", f"whole desktop {size[0]}x{size[1]} shown at {scale:.3g}x (look only)"),
                ("image", host.desktop_screenshot(scale), "image/png")]
    kind, n = parse_id(window)
    wid = f"{kind}{n}"
    if kind == "t":
        try:
            data, scale, size = firefox.shot(n, max_size or MAX_SIZE)
        except firefox.FirefoxError as e:
            raise ToolError(str(e))
        _set_scale(wid, scale)
        note = f"{wid} viewport {size[0]}x{size[1]} CSS px"
        if scale != 1.0:
            note += f", shown at {scale:.3g}x"
        return [("text", note), ("image", data, "image/png")]
    size = _win_size(kind, n)
    scale = min(1.0, (max_size or MAX_SIZE) / max(1, *size))
    _set_scale(wid, scale)
    if kind == "a":
        data, _ = desk.screenshot(n, scale, fmt)
    else:
        data, _ = host.screenshot(n, scale, fmt)
    note = f"{wid} {size[0]}x{size[1]}"
    if scale != 1.0:
        note += f", shown at {scale:.3g}x"
    if kind == "u" and host.version() < 2:
        note += " (desktop capture: parts covered by other windows show what covers them)"
    return [("text", note), ("image", data, "image/png" if fmt == "png" else "image/jpeg")]


def _screenshot_text(window, max_size=None):
    """Text-only clients (e.g. Pi on mercury-3) can't see images, and a base64
    PNG in a text result costs ~40k tokens. Save the picture to a file and
    return the window's element list (with visible text) instead."""
    global IMAGES
    IMAGES = True
    try:
        items = screenshot(window, max_size)
    finally:
        IMAGES = False
    note = items[0][1]
    path = None
    for it in items:
        if it[0] == "image":
            os.makedirs(os.path.join(desk.RUN, "shots"), exist_ok=True)
            path = os.path.join(desk.RUN, "shots", f"{window}.png")
            with open(path, "wb") as f:
                f.write(it[1])
    head = (f"{note}. This client is text-only, so the image is not sent"
            + (f" (saved to {path})" if path else "") + ".")
    if str(window) == "desktop":
        return [("text", head + " Call windows, then ui_tree on a window to read it.")]
    try:
        listing = ui_tree(window, 200, text=True)[0][1]
    except ToolError as e:
        listing = f"(no element list: {e})"
    # OCR finds what has no element: text drawn on a <canvas> (chart labels and
    # hover tooltips), inside images, or in apps without accessibility.
    ocr = ""
    try:
        from . import ocr as _ocr
        png, factor = next(it[1] for it in items if it[0] == "image"), 1.0
        kind, n = parse_id(window)
        if kind == "t":
            # OCR a full-size capture (small UI text is unreadable at the reduced
            # scale), then report positions in the reduced screenshot's pixels.
            small = _scales().get(f"t{n}", 1.0)
            big, big_scale, _ = firefox.shot(n, 4000)
            png, factor = big, small / big_scale
        found = [(t, round(x * factor), round(y * factor)) for t, x, y in _ocr.lines(png)]
        if found:
            ocr = ("\n\nOCR of the screenshot (text as drawn, with its center in screenshot pixels; "
                   "use [x, y] with hover/click for things that have no element, like chart bars):\n"
                   + "\n".join(f"  \"{t}\" @ [{x}, {y}]" for t, x, y in found[:150]))
    except Exception:
        pass
    return [("text", head + " What the window shows, as text:\n" + listing + ocr)]


def _xy(p, scale):
    if not (isinstance(p, (list, tuple)) and len(p) == 2):
        raise ToolError(f"expected [x, y], got {p!r}")
    return p[0] / scale, p[1] / scale


def _is_xy(t):
    return isinstance(t, (list, tuple)) and len(t) == 2 and all(isinstance(v, (int, float)) for v in t)


# --- acting -------------------------------------------------------------------
#
# Steps name their target instead of giving coordinates. A target is
#   12            a [ref] from the latest ui_tree of that window
#   "Save"        visible text / accessible name (best match, buttons etc. first)
#   "button:Save" the same, restricted to a role
#   [x, y]        screenshot pixels: last resort, for things with no name
# The tool finds the element and puts the cursor there itself.

STEP_KEYS = ("click", "type", "set", "select", "key", "scroll", "drag", "hover", "move",
             "focus", "action", "wait", "select_text")


def _tab_state(n):
    try:
        snap = firefox.call("snap", {"tab": int(n), "max_lines": 400, "text": True})
    except firefox.FirefoxError:
        return None
    head, _, body = snap.partition("\n")
    return head, [l for l in body.split("\n")[1:] if l.startswith("[")]


def _settled_state(n, before, quiet=0.35, min_wait=1.2, cap=3.0):
    """The page after an action has finished reacting. Graded answers, saves and
    searches come back from a server a moment later, so wait for the page to stop
    changing (and at least min_wait for a first change) before reporting."""
    t0 = time.time()
    time.sleep(0.15)
    last = _tab_state(n)
    while time.time() - t0 < cap:
        time.sleep(quiet)
        cur = _tab_state(n)
        changed = before is None or cur is None or cur != before
        if cur == last and (changed or time.time() - t0 >= min_wait):
            return cur
        last = cur
    return last


def _tab_diff(before, after):
    """What an action changed on the page, as text (cheaper than a screenshot)."""
    if after is None:
        return "page state unavailable"
    strip = lambda l: re.sub(r"^\[\d+\] ", "", l)
    if before is None or before[0] != after[0]:
        lines = after[1][:60]
        more = f"\n... {len(after[1]) - 60} more (ui_tree for all)" if len(after[1]) > 60 else ""
        return f"now on: {after[0]}\n" + "\n".join(lines) + more
    old = {strip(l) for l in before[1]}
    new = [l for l in after[1] if strip(l) not in old]
    gone = len(old - {strip(l) for l in after[1]})
    if not new and not gone:
        if [strip(l) for l in before[1]] != [strip(l) for l in after[1]]:
            # Same elements, new order (a drag, a sort): show the new order of what moved.
            b = [strip(l) for l in before[1]]
            moved = [l for i, l in enumerate(after[1]) if i >= len(b) or strip(l) != b[i]]
            return "order changed, now:\n" + "\n".join(moved[:40])
        return "no change in the page's elements"
    shown = new[:40]
    out = f"page changed: {len(new)} new/updated, {gone} gone" + ("\n" + "\n".join(shown) if shown else "")
    if len(new) > 40:
        out += f"\n... {len(new) - 40} more (ui_tree for all)"
    return out


def act(window, steps, screenshot_after=None, borrow=False):
    kind, n = parse_id(window)
    wid = f"{kind}{n}"
    if isinstance(steps, dict):
        steps = [steps]
    if screenshot_after is None:
        # Tabs: a text diff of the page is faster for the model than an image.
        screenshot_after = kind != "t" and IMAGES
    before = _tab_state(n) if kind == "t" and not screenshot_after else None
    # Text-only clients pointing at spots with no element (canvas charts, maps):
    # OCR whatever changed on screen, e.g. the tooltip a hover just drew.
    pixel_before = None
    if kind == "t" and not IMAGES and any(isinstance(st, dict) and any(_is_xy(st.get(k)) for k in ("hover", "move", "click"))
                                          for st in (steps if isinstance(steps, list) else [steps])):
        try:
            pixel_before = firefox.shot(n, 4000)
        except firefox.FirefoxError:
            pixel_before = None
    scale = _scale_for(wid, _win_size(kind, n))
    notes = []
    for i, st in enumerate(steps):
        if not isinstance(st, dict) or not any(k in st for k in STEP_KEYS):
            raise ToolError(f"step {i + 1}: expected one of {', '.join(STEP_KEYS)}, got {st!r}")
        try:
            if "wait" in st and not any(k in st for k in STEP_KEYS if k != "wait"):
                time.sleep(min(float(st["wait"]), 10))
                continue
            pause = st.get("wait")   # {"hover": [x, y], "wait": 0.5}: do the action, then wait
            st = {k: v for k, v in st.items() if k != "wait"}
            if kind == "t":
                r = _step_tab(n, st, scale)
            elif kind == "a":
                r = _step_desk(n, st, scale, wid)
            elif borrow:
                r = _step_borrowed(n, st, scale)
            else:
                r = _step_user(n, st, wid)
        except (desk.DeskError, firefox.FirefoxError, a11y.A11yError) as e:
            raise ToolError(f"step {i + 1} {_short(st)}: {e}")
        except ToolError as e:
            raise ToolError(f"step {i + 1} {_short(st)}: {e}")
        if pause:
            try:
                time.sleep(min(float(pause), 10))
            except (TypeError, ValueError):
                pass
        if r:
            notes.append(f"{i + 1}. {r}")
    out = [("text", f"{wid}: " + ("; ".join(notes) if notes else f"{len(steps)} step(s) done"))]
    if kind == "t" and not screenshot_after:
        out.append(("text", _tab_diff(before, _settled_state(n, before))))
        if pixel_before:
            seen = _changed_text(n, pixel_before, wid)
            if seen:
                out.append(("text", seen))
        return out
    if not screenshot_after and kind != "t":
        time.sleep(0.3)
        try:
            listing, _ = _a11y_listing(kind, n, wid, 120)
            out.append(("text", "now:\n" + listing))
        except Exception:
            pass
        return out
    if screenshot_after:
        # Desk windows pass through two compositors before a new frame shows.
        time.sleep(0.5 if kind == "a" else 0.25)
        out += screenshot(wid)
    return out


def _changed_text(n, before, wid):
    """OCR the part of the tab that changed since `before` (a full-size capture)."""
    import io, subprocess
    from PIL import Image, ImageChops
    try:
        time.sleep(0.2)
        after = firefox.shot(n, 4000)
        a = Image.open(io.BytesIO(before[0])).convert("L")
        b = Image.open(io.BytesIO(after[0])).convert("L")
        if a.size != b.size:
            return ""
        box = ImageChops.difference(a, b).point(lambda v: 255 if v > 24 else 0).getbbox()
        if not box:
            return "Nothing changed on screen."
        x0, y0, x1, y1 = box
        if (x1 - x0) * (y1 - y0) > 0.5 * a.size[0] * a.size[1]:
            return ""          # a big repaint: the element list above says what changed
        crop = b.crop((max(0, x0 - 6), max(0, y0 - 6), min(b.width, x1 + 6), min(b.height, y1 + 6)))
        crop = crop.resize((crop.width * 3, crop.height * 3), Image.LANCZOS)
        buf = io.BytesIO(); crop.save(buf, "PNG")
        p = subprocess.run(["tesseract", "stdin", "stdout", "--psm", "6"], input=buf.getvalue(),
                           capture_output=True, timeout=30)
        text = " / ".join(l.strip() for l in p.stdout.decode(errors="replace").splitlines() if l.strip())
        f = _scales().get(wid, 1.0) / after[1]
        where = f"[{round((x0 + x1) / 2 * f)}, {round((y0 + y1) / 2 * f)}]"
        return f"Appeared on screen near {where} (OCR): {text}" if text else ""
    except Exception:
        return ""


def _short(st):
    s = json.dumps(st, ensure_ascii=False)
    return s if len(s) < 70 else s[:67] + "..."


# a11y windows (a<N>, u<N>) ------------------------------------------------------

def _ref_of(t):
    """JSON numbers (and "#12" / "[12]" / {"ref": 12}) are refs; any other string is text."""
    if isinstance(t, dict) and "ref" in t:
        t = t["ref"]
    if isinstance(t, int) and not isinstance(t, bool):
        return t
    if isinstance(t, str):
        m = t.strip()
        if (m.startswith("#") and m[1:].isdigit()) or (m.startswith("[") and m.endswith("]") and m[1:-1].isdigit()):
            return int(m.strip("#[]"))
    return None


def _find(kind, n, wid, target):
    """Resolve a target to an accessible element."""
    if isinstance(target, bool) or target is None:
        raise ToolError("missing target")
    if _ref_of(target) is not None:
        i = _ref_of(target)
        el = (_refs.get(wid) or {}).get(i)
        if el is not None:
            try:
                el.get_role_name()  # still alive?
            except Exception:
                el = None
        if el is None:
            _, refs = _a11y_listing(kind, n, wid)
            el = refs.get(i)
        if el is None:
            raise ToolError(f"[{i}] is gone; call view or ui_tree again")
        return el
    el = a11y.find(_root(kind, n), str(target))
    if el is None:
        raise ToolError(f"nothing named {target!r} in the accessibility tree")
    return el


def _point(kind, n, wid, target, scale):
    """Window-local point for a target in an agent window (a11y, then OCR)."""
    if _is_xy(target):
        return _xy(target, scale), None
    try:
        el = _find(kind, n, wid, target)
        return a11y.center(el), el
    except (ToolError, a11y.A11yError):
        if isinstance(target, str) and _ref_of(target) is None:
            from . import ocr
            png, _ = desk.screenshot(n, 1.0, "png")
            p = ocr.find(png, target.split(":", 1)[-1] if ":" in target[:15] else target)
            if p:
                return p, None
        raise


def _step_desk(n, st, scale, wid):
    if "click" in st:
        (x, y), el = _point("a", n, wid, st["click"], scale)
        btn, count = st.get("button", "left"), int(st.get("count", 1))
        if el is not None and btn == "left" and count == 1:
            desk.send([desk.move_cmd(n, x, y)])
            name = a11y.do_click(el)
            if name:
                return f"clicked {a11y.label(el)}"
        desk.send([desk.move_cmd(n, x, y), f"click {btn} {count}"])
        return f"clicked {a11y.label(el) if el is not None else st['click']}"
    if "hover" in st or "move" in st:
        (x, y), _ = _point("a", n, wid, st.get("hover", st.get("move")), scale)
        desk.send([desk.move_cmd(n, x, y)])
        return None
    if "type" in st:
        if st.get("into") is not None:
            (x, y), el = _point("a", n, wid, st["into"], scale)
            desk.send([desk.move_cmd(n, x, y), "click left 1"])
        desk.ensure_keyboard_focus(n)
        desk.send([f"type {st['type']}"])
        return None
    if "set" in st:
        (x, y), el = _point("a", n, wid, st["set"], scale)
        if el is not None:
            try:
                a11y.set_text(el, str(st.get("text", "")))
                desk.send([desk.move_cmd(n, x, y)])
                return f"set {a11y.label(el)}"
            except a11y.A11yError:
                pass
        desk.send([desk.move_cmd(n, x, y), "click left 1"])
        desk.ensure_keyboard_focus(n)
        desk.send(["key ctrl+a", f"type {st.get('text', '')}"])
        return None
    if "key" in st:
        keys = st["key"] if isinstance(st["key"], list) else [st["key"]]
        desk.ensure_keyboard_focus(n)
        desk.send([f"key {k}" for k in keys])
        return None
    if "scroll" in st:
        t = st["scroll"]
        if t is None or t is True:
            w = desk.window(n)["rect"]
            x, y = w["width"] / 2, w["height"] / 2
        else:
            (x, y), _ = _point("a", n, wid, t, scale)
        desk.send([desk.move_cmd(n, x, y), f"scroll {int(st.get('dx', 0))} {int(st.get('dy', 3))}"])
        return None
    if "drag" in st:
        (x0, y0), _ = _point("a", n, wid, st["drag"][0], scale)
        (x1, y1), _ = _point("a", n, wid, st["drag"][1], scale)
        cmds = [desk.move_cmd(n, x0, y0), "down left"]
        for i in range(1, 21):
            cmds += [desk.move_cmd(n, x0 + (x1 - x0) * i / 20, y0 + (y1 - y0) * i / 20, glide=False),
                     "wait 12"]
        desk.send(cmds + ["up left"])
        return None
    if "select" in st:
        (x, y), _ = _point("a", n, wid, st["select"], scale)
        desk.send([desk.move_cmd(n, x, y), "click left 1"])
        time.sleep(0.3)
        (x, y), _ = _point("a", n, wid, str(st.get("option", "")), scale)
        desk.send([desk.move_cmd(n, x, y), "click left 1"])
        return None
    return _step_a11y("a", n, st, wid)


def _step_user(n, st, wid):
    """User windows: accessibility only, so the user's focus is never touched."""
    for k in ("key", "drag", "hover", "move"):
        if k in st:
            raise ToolError(
                f"'{k}' needs real input, which on GNOME would focus the user's window. Use "
                "click/type/set/select/scroll/focus/action (accessibility), or open_app to do "
                "it in your own window. (borrow=true only if the user explicitly asks.)")
    if any(_is_xy(st.get(k)) for k in ("click", "set", "into", "scroll", "focus")):
        raise ToolError("coordinates can't be used in the user's windows; name the element")
    return _step_a11y("u", n, st, wid)


def _step_a11y(kind, n, st, wid):
    if "click" in st:
        el = _find(kind, n, wid, st["click"])
        _show_agent_at(kind, n, el)
        name = a11y.do_click(el)
        if not name:
            raise ToolError(f"{a11y.label(el)} has no accessible click action; try its parent or "
                            "child, ui_tree(actions=true), or open_app")
        return f"clicked {a11y.label(el)}"
    if "type" in st:
        el = _find(kind, n, wid, st["into"]) if st.get("into") is not None else a11y.focused(_root(kind, n))
        if el is None:
            raise ToolError("no focused text field: give into=<target>")
        _show_agent_at(kind, n, el, ripple=False)
        text = str(st["type"])
        submit = text.endswith("\n")
        a11y.insert_text(el, text.rstrip("\n") if submit else text)
        if submit:
            a11y.do_named(el, "activate") or a11y.do_click(el)
        return f"typed into {a11y.label(el)}"
    if "set" in st:
        el = _find(kind, n, wid, st["set"])
        _show_agent_at(kind, n, el, ripple=False)
        a11y.set_text(el, str(st.get("text", "")))
        return f"set {a11y.label(el)}"
    if "select" in st:
        el = _find(kind, n, wid, st["select"])
        _show_agent_at(kind, n, el)
        a11y.select_option(el, str(st.get("option", "")))
        return f"selected {st.get('option')!r} in {a11y.label(el)}"
    if "focus" in st:
        el = _find(kind, n, wid, st["focus"])
        a11y.focus(el)
        return None
    if "scroll" in st:
        if st["scroll"] in (None, True):
            raise ToolError("in this window, scroll to an element: {scroll: <target>}")
        el = _find(kind, n, wid, st["scroll"])
        a11y.scroll_to(el)
        return None
    if "action" in st:
        el = _find(kind, n, wid, st.get("on"))
        _show_agent_at(kind, n, el)
        if not a11y.do_named(el, st["action"]):
            raise ToolError(f"{a11y.label(el)} has no action {st['action']!r}")
        return None
    raise ToolError("unsupported here")


def _step_borrowed(n, st, scale):
    with host.Borrow(n) as b:
        if "click" in st and _is_xy(st["click"]):
            x, y = _xy(st["click"], scale)
            b.click(x, y, st.get("button", "left"), int(st.get("count", 1)))
        elif "type" in st:
            b.type(st["type"])
        elif "key" in st:
            for k in (st["key"] if isinstance(st["key"], list) else [st["key"]]):
                b.key(k)
        else:
            raise ToolError("borrow supports click [x,y], type and key only")


# Firefox tabs ------------------------------------------------------------------

def _tab_target(t, scale):
    if isinstance(t, dict) and "ref" not in t:   # {"text": "Save"} / {"x":..,"y":..}
        if "x" in t and "y" in t:
            t = [t["x"], t["y"]]
        else:
            t = t.get("text") or t.get("target") or t.get("name")
    if _is_xy(t):
        return {"x": t[0], "y": t[1], "scale": scale}
    if _ref_of(t) is not None:
        return {"ref": _ref_of(t)}
    if t is None or t is True:
        return {}
    return {"target": str(t)}


def _step_tab(n, st, scale):
    if "click" in st:
        t = st["click"]
        if _is_xy(t):
            ref = _frame_ref_at(n, t[0] / scale, t[1] / scale)
            if ref is not None:
                t = ref
        r = str(firefox.page(n, "click", button=st.get("button", "left"),
                             count=int(st.get("count", 1)), **_tab_target(t, scale)))
        if r in ("iframe", "frame"):
            r += (" (only the frame's box, nothing inside it: click elements inside frames by "
                  "their ref from view/ui_tree, or by their text)")
        return "clicked " + r
    if "type" in st or "set" in st:
        text = str(st["type"] if "type" in st else st.get("text", ""))
        submit = text.endswith("\n")
        tgt = _tab_target(st.get("into") if "type" in st else st["set"], scale)
        return str(firefox.page(n, "type", text=text.rstrip("\n") if submit else text,
                                clear="set" in st, submit=submit, **tgt))
    if "select" in st:
        return str(firefox.page(n, "select", text=st.get("option", ""), **_tab_target(st["select"], scale)))
    if "key" in st:
        firefox.page(n, "press", key=st["key"])
        return None
    if "scroll" in st:
        amounts = {k: st[k] for k in ("dy", "dx") if k in st}   # none: bring the target into view
        return str(firefox.page(n, "scroll", **amounts,
                                **_tab_target(st["scroll"], scale)))
    if "focus" in st:
        firefox.page(n, "focus", **_tab_target(st["focus"], scale))
        return None
    if "drag" in st:
        pair = st["drag"]
        if not (isinstance(pair, (list, tuple)) and len(pair) == 2) or _is_xy(pair):
            raise ToolError("drag takes [from, to]: each a ref, text, or [x, y]")
        src, dst = _tab_target(pair[0], scale), _tab_target(pair[1], scale)
        if "ref" in dst and dst["ref"] >= SLOT:
            if "ref" in src and src["ref"] // SLOT != dst["ref"] // SLOT:
                raise ToolError("can't drag between two different frames")
            dst["ref"] %= SLOT
        return str(firefox.page(n, "drag", to=dst, **src))
    if "select_text" in st:
        tgt = _tab_target(st["in"], scale) if st.get("in") is not None else {}
        return str(firefox.page(n, "selectText", text=str(st["select_text"]), nth=int(st.get("nth", 1)),
                                through=st.get("through"), **tgt))
    if "hover" in st or "move" in st:
        firefox.page(n, "hover", **_tab_target(st.get("hover", st.get("move")), scale))
        return None
    raise ToolError("not supported in a Firefox tab")


def _root(kind, n):
    if kind == "a":
        w = desk.window(n)
        return a11y.find_root(pid=w["pid"], title=w["title"])
    w = host.window(n)
    return a11y.find_root(pid=w.get("pid"), title=w["title"], app_hint=w["app"])


def ui_tree(window, max_lines=300, actions=False, text=False):
    kind, n = parse_id(window)
    wid = f"{kind}{n}"
    if kind == "t":
        try:
            if "Missing host permission" in _probe(n):
                return [("text", _pdf_or(n, "Missing host permission for the tab"))]
            snap = firefox.call("snap", {"tab": int(n), "max_lines": max_lines, "text": text})
        except firefox.FirefoxError as e:
            return [("text", _pdf_or(n, e))]
        return [("text", f"{wid} page elements. Target them in act by [ref] or by text.\n{snap}")]
    try:
        out, refs = _a11y_listing(kind, n, wid, max_lines, actions)
    except a11y.A11yError as e:
        raise ToolError(str(e))
    return [("text", f"{wid} UI elements. Target them in act by [ref] or by name.\n{out}")]


def view(window, max_lines=200, image=None):
    """Screenshot with a numbered badge on every element, plus the matching
    list. Then act by number: click(ref=12), type(ref=4, text=...)."""
    from . import marks
    kind, n = parse_id(window)
    wid = f"{kind}{n}"
    if kind == "t":
        try:
            if "Missing host permission" in str(_probe(n)):
                return [("text", _pdf_or(n, "Missing host permission for the tab"))]
            snap = firefox.call("snap", {"tab": int(n), "max_lines": max_lines, "text": True})
            boxes = [(m["i"], m["x"], m["y"], m["w"], m["h"])
                     for m in firefox.call("marks", {"tab": int(n)})]
            png, scale, size = firefox.shot(n, MAX_SIZE)
        except firefox.FirefoxError as e:
            raise ToolError(str(e))
        _set_scale(wid, scale)
        listing = snap
    else:
        try:
            listing, refs = _a11y_listing(kind, n, wid, max_lines)
        except a11y.A11yError as e:
            raise ToolError(str(e))
        boxes = []
        for i, el in refs.items():
            try:
                r = a11y.rect(el) if a11y.actionable(el) else None
            except Exception:
                r = None
            if r:
                boxes.append((i, *r))
        size = _win_size(kind, n)
        scale = min(1.0, MAX_SIZE / max(1, *size))
        _set_scale(wid, scale)
        png = (desk.screenshot(n, scale, "png") if kind == "a" else host.screenshot(n, scale, "png"))[0]
    if image is None:
        image = IMAGES
    if not image:
        return [("text", f"{wid}: numbered elements (pass image=true to also get the marked "
                         f"screenshot). Act with click(ref=N), type(ref=N, text=...).\n" + listing)]
    img = marks.draw(png, boxes, scale)
    head = (f"{wid}: the image shows a numbered badge on each element; the list below has the "
            f"same numbers. Act with click(ref=N), type(ref=N, text=...), select(ref=N, option=...), "
            f"press(key=...).\n")
    return [("text", head + listing), ("image", img, "image/png")]


def _simple(window, step):
    return act(window, [step])


def click(window, ref=None, text=None, button="left", count=1):
    target = ref if ref is not None else text
    if target is None:
        raise ToolError("give ref (number from view/ui_tree) or text (the label you see)")
    if isinstance(target, str) and target.strip().isdigit() and ref is not None:
        target = int(target)
    st = {"click": target}
    if button != "left":
        st["button"] = button
    if count != 1:
        st["count"] = count
    return _simple(window, st)


def type_text(window, text, ref=None, into=None, submit=False, replace=False):
    target = ref if ref is not None else into
    if isinstance(target, str) and target.strip().isdigit() and ref is not None:
        target = int(target)
    t = text + ("\n" if submit and not text.endswith("\n") else "")
    if replace and target is not None:
        return _simple(window, {"set": target, "text": t})
    st = {"type": t}
    if target is not None:
        st["into"] = target
    return _simple(window, st)


def select(window, option, ref=None, text=None):
    target = ref if ref is not None else text
    if target is None:
        raise ToolError("give ref or text for the dropdown")
    return _simple(window, {"select": target, "option": option})


def press(window, key):
    return _simple(window, {"key": key})


BROWSER_ALIASES = {
    "tabs": "list", "list_tabs": "list", "list": "list", "windows": "list",
    "navigate": "goto", "go": "goto", "visit": "goto", "load": "goto", "url": "goto",
    "new": "open", "new_tab": "open", "newtab": "open", "open_tab": "open",
    "read": "text", "content": "text", "get_text": "text", "innertext": "text", "page_text": "text",
    "refresh": "reload", "back_page": "back", "go_back": "back", "go_forward": "forward",
    "close_tab": "close", "js": "eval", "execute": "eval", "run": "eval", "script": "eval",
    "view": "view", "look": "view", "snapshot": "view", "screenshot": "view",
}


SLOT = 100000  # refs inside frames are slot*SLOT + n (see firefox/background.js)


def _frame_slots(n):
    """Slots of the tab's child frames that show something (from a 1-line snap)."""
    snap = firefox.call("snap", {"tab": n, "max_lines": 1, "text": True})
    return [(int(m.group(2)), m.group(1)) for m in
            re.finditer(r"^--- inside frame: (.*) \(frame (\d+)\) ---$", snap, re.M)]


def _pdf_text(n):
    """Text of a PDF open in tab n, or None. Firefox's PDF viewer is off limits to
    extensions ("Missing host permission"), so fetch the same URL and extract it."""
    import subprocess, urllib.request
    try:
        url = firefox.call("info", {"tab": int(n)})["url"]
    except firefox.FirefoxError:
        return None
    if not url.startswith(("http://", "https://")):
        return None
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"}), timeout=20) as r:
            ctype, data = r.headers.get("Content-Type", ""), r.read(30_000_000)
    except Exception:
        return None
    if "pdf" not in ctype and not data.startswith(b"%PDF"):
        return None
    try:
        p = subprocess.run(["pdftotext", "-layout", "-", "-"], input=data, capture_output=True, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return None
    text = p.stdout.decode(errors="replace").strip()
    return f"PDF — {url}\n(read from the file: the PDF viewer can't be operated with element tools)\n\n{text}"


def _probe(n):
    try:
        firefox.page(n, "viewport")
        return ""
    except firefox.FirefoxError as e:
        return str(e)


def _pdf_or(n, err):
    t = _pdf_text(n)
    if t is None:
        raise ToolError(str(err))
    return t


def _tab_text(n):
    """Page text, including what is inside frames (e.g. an assignment player)."""
    try:
        first = firefox.page(n, "text")
    except firefox.FirefoxError as e:
        return _pdf_or(n, e)
    parts = [first]
    try:
        slots = _frame_slots(n)
    except firefox.FirefoxError:
        slots = []
    for slot, _title in slots:
        try:
            t = firefox.page(n, "frameText", ref=slot * SLOT)
        except firefox.FirefoxError:
            continue
        if t and t.split("\n\n", 1)[-1].strip():
            parts.append("--- inside frame: " + t)
    return _compact("\n\n".join(parts))


def _compact(text, short=24):
    """Join runs of short lines (nav lists, math read out token by token: "1",
    "4.9.4", "Question", "1/1 pt", ...) into one line each. Blank lines stay."""
    out, run = [], []
    for line in text.split("\n"):
        s = line.strip()
        if s and len(s) <= short:
            run.append(s)
            continue
        if run:
            out.append(" ".join(run))
            run = []
        out.append(line)
    if run:
        out.append(" ".join(run))
    return "\n".join(out)


_PARSE_JS = r"""
const AF = Object.getPrototypeOf(async function () {}).constructor;
const forms = JSON.parse(require('fs').readFileSync(0, 'utf8'));
let i = forms.findIndex(f => { try { new AF(f); return true; } catch { return false; } });
process.stdout.write(String(i < 0 ? forms.length - 1 : i));
"""


def _first_parsing(forms):
    """The first form that parses as an async function body (parse only, via
    node: nothing runs). Firefox's syntax errors can't be told apart from
    runtime ones by message, and retrying after a runtime error would run the
    code twice."""
    import subprocess
    try:
        p = subprocess.run(["node", "-e", _PARSE_JS], input=json.dumps(forms),
                           capture_output=True, text=True, timeout=10)
        return forms[int(p.stdout.strip())]
    except (OSError, ValueError, IndexError, subprocess.SubprocessError):
        return forms[-1]


def _tab_eval(n, code, frame=None):
    if os.environ.get("CU_NO_EVAL"):
        raise ToolError("browser eval is turned off in this session. Use the element tools: "
                        "ui_tree / view to read (frames included), click / type / select / press / "
                        "act (hover, scroll, drag) to operate, browser text for page text.")
    """Run JS in the tab's top page. Models often write a bare expression
    ("document.title", "1+1") or end with one; return its value instead of
    null. The code runs once, in the first of these forms that parses."""
    body = code.strip().rstrip(";").strip()
    forms = [f"return ({body}\n);"]
    cut = max(body.rfind(";"), body.rfind("\n"))
    if cut > 0 and body[cut + 1:].strip():
        forms.append(f"{body[:cut + 1]}\nreturn ({body[cut + 1:].strip()}\n);")
    forms.append(code)
    try:
        args = {"code": _first_parsing(forms)}
        if frame:
            args["frame"] = int(str(frame).strip("()frame "))
        r = firefox.page(n, "eval", **args)
    except firefox.FirefoxError as e:
        raise ToolError(f"eval: {e}")
    out = json.dumps(r, indent=1, ensure_ascii=False)[:20000]
    if r is None and not frame:
        out += ("\n(no value. eval ran in the top page; for a frame pass frame=N, the number in the "
                "element list's '--- inside frame: ... (frame N) ---' header.)")
    return out


def _frame_ref_at(n, x, y):
    """A ref inside a child frame under CSS point (x, y) of the tab, if any:
    elementFromPoint in the top page only ever sees the <iframe> element."""
    firefox.call("snap", {"tab": n, "max_lines": 600, "text": False})
    hits = [m for m in firefox.call("marks", {"tab": n})
            if m["x"] <= x <= m["x"] + m["w"] and m["y"] <= y <= m["y"] + m["h"]]
    if not hits:
        return None
    best = min(hits, key=lambda m: m["w"] * m["h"])
    return best["i"] if best["i"] >= SLOT else None


def browser(action, tab=None, url=None, code=None, max_lines=150, frame=None):
    """Tab-level browser actions; navigation returns the new page's snapshot."""
    action = BROWSER_ALIASES.get(str(action).lower().strip(), str(action).lower().strip())
    if action == "list":
        return windows()
    if action == "view":
        if not tab:
            raise ToolError("view needs tab=t<N>; call windows to list tabs")
        return view(tab)
    if action == "goto" and not tab and url:
        action = "open"
    try:
        if action == "open":
            info = firefox.call("open", {"url": url, "group": AGENT})
            tab = info["id"]
        elif action in ("goto", "back", "forward", "reload"):
            info = firefox.call(action, {"tab": int(str(tab).lstrip("tT")), "url": url})
            tab = info["id"]
        elif action == "close":
            firefox.call("close", {"tab": int(str(tab).lstrip("tT"))})
            return [("text", f"closed t{str(tab).lstrip('tT')}")]
        elif action == "text":
            return [("text", _tab_text(int(str(tab).lstrip("tT"))))]
        elif action == "eval":
            return [("text", _tab_eval(int(str(tab).lstrip("tT")), code or "", frame))]
        else:
            raise ToolError(f"unknown browser action {action!r}. Actions: open, goto, back, forward, "
                            "reload, close, text, eval. To list tabs call the windows tool; to see a "
                            "tab with numbered elements call view(window=t<N>); to click/type use "
                            "click/type with ref=N.")
    except firefox.FirefoxError as e:
        raise ToolError(str(e))
    head = [("text", f"t{tab}: {info['title']} — {info['url']}" +
             (f" (opened in the background, in the orange {AGENT} tab group)" if action == "open" else ""))]
    return head + ui_tree(f"t{tab}", max_lines)


def _show_agent_at(kind, n, el, ripple=True):  # noqa: D401
    """Glide the visible agent cursor to the element (purely visual)."""
    try:
        x, y = a11y.center(el)
    except Exception:
        return
    try:
        if kind == "a":
            desk.send([desk.move_cmd(n, x, y)])
        elif host.version() >= 2:
            w = host.window(n)
            host._call("AgentCursor", (int(w["x"] + x), int(w["y"] + y), ripple), "(iib)")
    except Exception:
        pass


def close_app(window):
    if str(window) == "all":
        desk.stop()
        return [("text", "Closed every agent window.")]
    kind, n = parse_id(window)
    if kind != "a":
        raise ToolError("close_app only closes agent windows (a<N>)")
    try:
        desk.close(n)
    except desk.DeskError as e:
        raise ToolError(str(e))
    return [("text", f"Closed a{n}.")]
