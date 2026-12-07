STEP_DESC="AI agent desktop control (claude-cu, desktop MCP, Firefox bridge, claude-eyes/term/browser/sudo, top-bar extras)"
STEP_DEFAULT=on

_register_mcp_json() {
    local file=$1 cmd=$2
    ((DRY)) && { info "would register 'desktop' MCP server in ${file/#$HOME/\~}"; return 0; }
    mkdir -p "$(dirname "$file")"
    python3 -I - "$file" "$cmd" <<'PY'
import json, pathlib, sys
p = pathlib.Path(sys.argv[1])
cmd = sys.argv[2]
data = {}
if p.exists():
    try:
        data = json.loads(p.read_text(encoding="utf-8"))
    except Exception:
        data = {}
servers = data.setdefault("mcpServers", {})
if "desktop" not in servers:
    servers["desktop"] = {"command": cmd, "args": ["mcp"]}
    p.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PY
}

_register_mcp_toml() {
    local file=$1 cmd=$2
    ((DRY)) && { info "would register 'desktop' MCP server in ${file/#$HOME/\~}"; return 0; }
    mkdir -p "$(dirname "$file")"
    if [[ ! -f $file ]] || ! grep -q '^\[mcp_servers\.desktop\]' "$file"; then
        {
            [[ -s $file ]] && printf '\n'
            printf '[mcp_servers.desktop]\ncommand = "%s"\nargs = ["mcp"]\n' "$cmd"
        } >> "$file"
    fi
}

step_run() {
    local d=$ROOT/components/claude-extras cu=$ROOT/components/agent-desktop
    local cu_dest=$HOME/.local/share/tesseract/claude-cu u b

    pkg_install_file claude-extras.txt
    have node || warn "node not found: claude-browser needs Node 22+ (Omarchy installs it with mise)"

    for u in claude-usage@local claude-launcher@local claude-eyes@local; do
        put_tree "$d/extensions/$u" "$EXT_USER_DIR/$u"
        ext_wanted "$u"
    done
    for b in claude-eyes claude-term claude-browser claude-sudo claude-sudo-askpass; do
        put_file "$d/bin/$b" "$HOME/.local/bin/$b" 755
    done

    # claude-cu: non-focus-stealing desktop control (nested sway + a11y + Firefox bridge)
    put_tree "$cu/cu" "$cu_dest/cu"
    put_tree "$cu/helper" "$cu_dest/helper"
    put_tree "$cu/firefox-dist" "$cu_dest/firefox-dist"
    put_file "$cu/firefox-host" "$cu_dest/firefox-host" 755
    put_file "$cu/README.md" "$cu_dest/README.md" 644
    put_file "$cu/claude-cu" "$HOME/.local/bin/claude-cu" 755

    if have gcc && have pkg-config; then
        if ((DRY)); then
            info "would compile $cu_dest/helper/desk-input"
        else
            # shellcheck disable=SC2046
            gcc -O2 -o "$cu_dest/helper/desk-input" \
                "$cu_dest/helper/desk-input.c" "$cu_dest"/helper/*-v1.c \
                $(pkg-config --cflags --libs wayland-client xkbcommon) -lm \
                || die "failed to compile helper/desk-input"
        fi
    else
        warn "gcc or pkg-config missing; skipping helper/desk-input build"
    fi

    # Firefox native messaging host for Agent Desktop Bridge
    put_text "$HOME/.mozilla/native-messaging-hosts/claude_cu.json" 644 <<JSON
{
  "name": "claude_cu",
  "description": "Claude Desktop Bridge relay (claude-cu)",
  "path": "$cu_dest/firefox-host",
  "type": "stdio",
  "allowed_extensions": ["claude-desktop@explodingcb.com"]
}
JSON

    # desktop-control skill
    put_file "$cu/skills/desktop-control/SKILL.md" "$HOME/.agents/skills/desktop-control/SKILL.md" 644
    if (( ! DRY )); then
        mkdir -p "$HOME/.claude/skills"
        [[ -e $HOME/.claude/skills/desktop-control || -L $HOME/.claude/skills/desktop-control ]] \
            || ln -s "$HOME/.agents/skills/desktop-control" "$HOME/.claude/skills/desktop-control"
        if [[ ! -L $HOME/.gemini/config/skills ]]; then
            mkdir -p "$HOME/.gemini/config/skills"
            [[ -e $HOME/.gemini/config/skills/desktop-control || -L $HOME/.gemini/config/skills/desktop-control ]] \
                || ln -s "$HOME/.agents/skills/desktop-control" "$HOME/.gemini/config/skills/desktop-control"
        fi
    fi

    # Register desktop MCP server for Antigravity, Pi, and Codex
    _register_mcp_json "$HOME/.gemini/config/mcp_config.json" "$HOME/.local/bin/claude-cu"
    _register_mcp_json "$HOME/.pi/agent/mcp.json" "$HOME/.local/bin/claude-cu"
    _register_mcp_toml "$HOME/.codex/config.toml" "$HOME/.local/bin/claude-cu"

    user_unit_enable_now ydotool.service
}
