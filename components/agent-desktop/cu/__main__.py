"""claude-cu: computer use on this GNOME desktop that never takes the user's mouse/focus.

  claude-cu windows                     agent windows a<N>, user windows u<N>, Firefox tabs t<N>
  claude-cu open <command...>           open an app as your own window (on the user's screen)
  claude-cu tree <win>                  elements as [ref] role "name"
  claude-cu click <win> <target>        target = ref number, "text", or role:text (#9 = ref, "button:9" = text)
  claude-cu type <win> <text> [into]    \\n at the end submits
  claude-cu set <win> <target> <text>   replace a field's contents
  claude-cu key <win> <combo...>        ctrl+s, Return, ... (your windows and tabs)
  claude-cu act <win> '<json steps>'    batch, same steps as the MCP act tool
  claude-cu shot <win|desktop> [file]   screenshot, prints the PNG path
  claude-cu browser <open|goto|back|forward|reload|close|text|eval> [tab] [url|code]
  claude-cu close <win|all>
  claude-cu mcp                         run as the MCP stdio server
"""
import json
import os
import sys

from . import tools


def emit(items, shot_path=None):
    for it in items:
        if it[0] == "text":
            print(it[1])
        else:
            path = shot_path or os.path.join(tools.desk.RUN, "shot.png")
            os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
            with open(path, "wb") as f:
                f.write(it[1])
            print(path)


def main(argv):
    if not argv or argv[0] in ("-h", "--help", "help"):
        print(__doc__.strip())
        return 0
    cmd, a = argv[0], argv[1:]
    if cmd == "mcp":
        from . import mcp
        mcp.serve()
        return 0
    if cmd == "tools-json":  # tool definitions, for agents without MCP (Pi extension)
        from . import mcp
        print(json.dumps({"instructions": mcp.INSTRUCTIONS, "tools": mcp.TOOLS}))
        return 0
    try:
        if cmd == "windows":
            emit(tools.windows())
        elif cmd == "open":
            emit(tools.open_app(" ".join(a)))
        elif cmd == "shot":
            emit(tools.screenshot(a[0]), a[1] if len(a) > 1 else None)
        elif cmd == "click":
            t = " ".join(a[1:])
            emit(tools.act(a[0], [{"click": "#" + t if t.isdigit() else t}], screenshot_after=False))
        elif cmd == "type":
            st = {"type": a[1].replace("\\n", "\n")}
            if len(a) > 2:
                st["into"] = "#" + a[2] if a[2].isdigit() else " ".join(a[2:])
            emit(tools.act(a[0], [st], screenshot_after=False))
        elif cmd == "set":
            emit(tools.act(a[0], [{"set": "#" + a[1] if a[1].isdigit() else a[1],
                                   "text": " ".join(a[2:])}], screenshot_after=False))
        elif cmd == "key":
            emit(tools.act(a[0], [{"key": a[1:]}], screenshot_after=False))
        elif cmd == "act":
            emit(tools.act(a[0], json.loads(a[1])))
        elif cmd == "tree":
            emit(tools.ui_tree(a[0]))
        elif cmd == "browser":
            act_ = a[0]
            if act_ == "open":
                emit(tools.browser("open", url=a[1]))
            elif act_ == "goto":
                emit(tools.browser("goto", a[1], url=a[2]))
            elif act_ == "eval":
                emit(tools.browser("eval", a[1], code=" ".join(a[2:])))
            else:
                emit(tools.browser(act_, a[1] if len(a) > 1 else None))
        elif cmd == "close":
            emit(tools.close_app(a[0]))
        else:
            print(__doc__.strip(), file=sys.stderr)
            return 2
    except (tools.ToolError, IndexError, ValueError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
