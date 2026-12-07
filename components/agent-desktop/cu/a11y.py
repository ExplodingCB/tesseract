"""Accessibility (AT-SPI) snapshots and actions: read and operate an app's UI
as a tree of named elements, without any pointer or keyboard at all."""
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

Atspi.set_timeout(1500, 4000)

S = Atspi.StateType
INTERACTIVE = {
    "push button", "toggle button", "check box", "radio button", "menu item", "check menu item",
    "radio menu item", "link", "entry", "text", "password text", "spin button", "slider",
    "combo box", "list item", "tree item", "page tab", "switch", "table cell", "menu",
    "tool bar", "scroll bar", "editbar", "button", "toggle", "terminal", "document web",
}
CONTROLS = {
    "push button", "toggle button", "check box", "radio button", "menu item", "check menu item",
    "radio menu item", "link", "entry", "password text", "spin button", "slider", "combo box",
    "list item", "tree item", "page tab", "switch", "button", "toggle", "text",
}
SKIP_ROLES = {"filler", "redundant object", "unknown", "panel", "section", "grouping",
              "layered pane", "scroll pane", "viewport", "split pane", "invalid"}
CLICK_ACTIONS = ("click", "press", "activate", "toggle", "jump", "open")


class A11yError(Exception):
    pass


def _apps():
    d = Atspi.get_desktop(0)
    for i in range(d.get_child_count()):
        a = d.get_child_at_index(i)
        if a is not None:
            yield a


def _frames(app):
    for i in range(app.get_child_count()):
        f = app.get_child_at_index(i)
        if f is not None:
            yield f


def find_root(pid=None, title=None, app_hint=None):
    """The accessible for a top-level window, by owning pid and/or title."""
    cands = []
    for app in _apps():
        try:
            if pid is not None and app.get_process_id() != pid:
                continue
            if pid is None and app_hint and app_hint.lower() not in (app.get_name() or "").lower():
                continue
            for f in _frames(app):
                cands.append(f)
        except Exception:
            continue
    if not cands:
        raise A11yError("this app exposes no accessibility tree (try screenshots + pointer)")
    if title:
        for f in cands:
            if (f.get_name() or "") == title:
                return f
        for f in cands:
            n = f.get_name() or ""
            if n and (n in title or title in n):
                return f
    for f in cands:
        try:
            if f.get_state_set().contains(S.ACTIVE):
                return f
        except Exception:
            pass
    return cands[0]


def _text_of(a):
    try:
        if a.get_text_iface():
            n = Atspi.Text.get_character_count(a)
            return Atspi.Text.get_text(a, 0, min(n, 200)) if n else ""
    except Exception:
        pass
    return None


def _value_of(a):
    try:
        if a.get_value_iface():
            return Atspi.Value.get_current_value(a)
    except Exception:
        pass
    return None


def _actions(a):
    try:
        if a.get_action_iface():
            return [Atspi.Action.get_action_name(a, i) for i in range(Atspi.Action.get_n_actions(a))]
    except Exception:
        pass
    return []


def walk(root, max_nodes=4000):
    """Flatten the visible tree to [(depth, accessible)] in a stable order."""
    out = []
    stack = [(0, root)]
    while stack and len(out) < max_nodes:
        depth, a = stack.pop()
        try:
            st = a.get_state_set()
            if depth and not st.contains(S.SHOWING):
                continue
            n = a.get_child_count()
        except Exception:
            continue
        out.append((depth, a))
        kids = []
        for i in range(min(n, 500)):
            try:
                c = a.get_child_at_index(i)
            except Exception:
                c = None
            if c is not None:
                kids.append((depth + 1, c))
        stack.extend(reversed(kids))
    return out


def snapshot(root, scale=1.0, max_lines=300, actions=False, ref_of=None):
    """Compact text tree. Returns (text, refs) where refs[i] is the element
    for [i]. Coordinates are element centers in screenshot pixels."""
    lines, refs = [], []
    t0 = time.monotonic()
    nodes = walk(root)
    shown_depth = {}
    for depth, a in nodes:
        try:
            role = a.get_role_name()
            name = (a.get_name() or "").strip()
            st = a.get_state_set()
        except Exception:
            continue
        text = _text_of(a) if role in ("entry", "text", "password text", "terminal", "spin button",
                                        "label", "static", "heading", "paragraph") else None
        value = _value_of(a) if role in ("slider", "spin button", "progress bar", "scroll bar") else None
        interactive = role in INTERACTIVE or st.contains(S.FOCUSABLE) or st.contains(S.EDITABLE)
        if role in SKIP_ROLES and not name:
            continue
        if not (name or text or interactive or role in ("frame", "dialog", "alert", "menu bar",
                                                        "tool bar", "list", "tree", "table",
                                                        "page tab list", "heading", "status bar")):
            continue
        if role in ("label", "static") and not (name or text):
            continue
        pos = ""
        flags = []
        if st.contains(S.FOCUSED):
            flags.append("focused")
        if st.contains(S.CHECKED) or st.contains(S.PRESSED):
            flags.append("on")
        if st.contains(S.SELECTED):
            flags.append("selected")
        if st.contains(S.EXPANDABLE):
            flags.append("expanded" if st.contains(S.EXPANDED) else "collapsed")
        if interactive and not st.contains(S.SENSITIVE) and not st.contains(S.ENABLED):
            flags.append("disabled")
        # Indent by depth among *shown* ancestors, so wrappers don't waste width.
        while shown_depth and max(shown_depth) >= depth:
            shown_depth.pop(max(shown_depth))
        indent = len(shown_depth)
        shown_depth[depth] = True
        ref = ref_of(a) if ref_of else len(refs)
        refs.append((ref, a))
        s = f"{'  ' * indent}[{ref}] {role}"
        if name:
            s += f' "{name[:80]}"'
        if text and text.strip() and text.strip() != name:
            s += f" text={text.strip()[:120]!r}"
        if value is not None:
            s += f" value={value:g}"
        s += pos
        if flags:
            s += " (" + ", ".join(flags) + ")"
        if actions:
            acts = [x for x in _actions(a) if "." not in x or x.startswith("default.")]
            if acts:
                s += " actions=" + ",".join(acts)
        lines.append(s)
        if len(lines) >= max_lines:
            lines.append(f"... truncated at {max_lines} lines")
            break
    lines.append(f"({len(nodes)} nodes, {1000 * (time.monotonic() - t0):.0f} ms)")
    return "\n".join(lines), refs


def actionable(a):
    """Something a user would click or type into (badge-worthy)."""
    try:
        role = a.get_role_name()
        st = a.get_state_set()
        if st.contains(S.EDITABLE):
            return True
        if role in ("label", "static", "list", "panel", "filler", "frame", "section", "text",
                    "heading", "paragraph", "image", "icon", "separator", "tool bar", "menu bar",
                    "scroll pane", "viewport", "page tab list", "table", "tree", "status bar"):
            return False
        if role in CONTROLS:
            return True
        return any(x in CLICK_ACTIONS or x.split(".")[-1] in CLICK_ACTIONS for x in _actions(a))
    except Exception:
        return False


def rect(a):
    e = a.get_extents(Atspi.CoordType.WINDOW)
    return (e.x, e.y, e.width, e.height) if e.width > 1 and e.height > 1 else None


def center(a):
    e = a.get_extents(Atspi.CoordType.WINDOW)
    if e.width <= 0 or e.height <= 0:
        raise A11yError("element has no on-screen area")
    return e.x + e.width / 2, e.y + e.height / 2


def do_click(a):
    """Invoke the element's primary action. Returns the action name, or None
    if it has none (then the caller can fall back to a pointer click)."""
    names = _actions(a)
    for want in CLICK_ACTIONS:
        for i, n in enumerate(names):
            if n == want or n.endswith("." + want):
                Atspi.Action.do_action(a, i)
                return n
    return None


def do_named(a, name):
    for i, n in enumerate(_actions(a)):
        if n == name:
            return Atspi.Action.do_action(a, i)
    return False


def insert_text(a, text):
    """Type text at the element's caret, without keyboard focus."""
    if not a.get_editable_text_iface():
        raise A11yError("element is not editable text (use set_text on an entry, or your own window)")
    pos = Atspi.Text.get_caret_offset(a)
    if pos < 0:
        pos = Atspi.Text.get_character_count(a)
    if not Atspi.EditableText.insert_text(a, pos, text, len(text.encode("utf-8"))):
        raise A11yError("app refused the text")


def set_text(a, text):
    if not a.get_editable_text_iface():
        raise A11yError("element is not editable text")
    if not Atspi.EditableText.set_text_contents(a, text):
        raise A11yError("app refused set_text")


def focus(a):
    if not a.get_component_iface() or not Atspi.Component.grab_focus(a):
        raise A11yError("element would not take focus")


def scroll_to(a):
    if not a.get_component_iface() or not Atspi.Component.scroll_to(a, Atspi.ScrollType.ANYWHERE):
        raise A11yError("could not scroll element into view")


def label(a):
    try:
        n = (a.get_name() or "").strip()
        return f'{a.get_role_name()} "{n[:40]}"' if n else a.get_role_name()
    except Exception:
        return "element"


def _name_of(a):
    n = (a.get_name() or "").strip()
    if not n and a.get_role_name() in ("label", "static", "text", "heading", "paragraph"):
        n = (_text_of(a) or "").strip()
    return n


def find(root, query):
    """Best element for a text query like "Save" or "button:Save"."""
    role = None
    if ":" in query[:20]:
        r, q = query.split(":", 1)
        if r.strip() and " " not in r.strip():
            role, query = r.strip().lower(), q.strip()
    q = query.strip().lower()
    if not q and not role:
        return None
    best, best_score = None, 0.0
    for _, a in walk(root):
        try:
            r = a.get_role_name()
            if role and role not in r:
                continue
            name = _name_of(a).lower()
            if not name:
                continue
            if name == q:
                score = 3
            elif name.startswith(q):
                score = 2
            elif q in name:
                score = 1
            else:
                continue
            st = a.get_state_set()
            if r in CONTROLS:
                score += 1
            if any(x in CLICK_ACTIONS or x.split(".")[-1] in CLICK_ACTIONS for x in _actions(a)):
                score += 0.5
            if st.contains(S.FOCUSABLE):
                score += 0.2
            if not (st.contains(S.SENSITIVE) or st.contains(S.ENABLED)):
                score -= 0.5
            if score > best_score:
                best, best_score = a, score
        except Exception:
            continue
    # A label inside a button: act on the button.
    if best is not None and best.get_role_name() in ("label", "static") and not _actions(best):
        p = best.get_parent()
        if p is not None and _actions(p):
            return p
    return best


def focused(root):
    for _, a in walk(root):
        try:
            if a.get_state_set().contains(S.FOCUSED) and a.get_editable_text_iface():
                return a
        except Exception:
            pass
    return None


def select_option(a, option):
    """Pick an option in a combo/list by its text."""
    want = option.strip().lower()
    for _, c in walk(a):
        if c is a:
            continue
        n = _name_of(c).lower()
        if n == want or (want and want in n):
            if do_click(c) or do_named(c, "select"):
                return
            if a.get_selection_iface():
                p = c.get_parent()
                idx = c.get_index_in_parent()
                if p is not None and Atspi.Selection.select_child(p, idx):
                    return
    raise A11yError(f"no option {option!r} (the list may need to be opened with click first)")
