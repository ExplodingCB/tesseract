#!/usr/bin/env bash
# Runs inside the installed target chroot during Omarchy ISO installation
# (after configure_login, before validate_boot and create_factory_snapshot).
set -euo pipefail

TESS=/usr/share/tesseract

echo "== Tesseract: configuring installed system"

# 1. Remove fcitx5 (conflicts with GNOME IBus) and any GNOME filler apps
mapfile -t remove_pkgs < <(
    {
        pacman -Qq | grep -E '^fcitx5' || true
        if [[ -f $TESS/packages/debloat-remove.txt ]]; then
            sed -e 's/#.*//' -e 's/[[:space:]]*$//' -e '/^$/d' "$TESS/packages/debloat-remove.txt"
        fi
    } | sort -u
)
present_remove=()
for p in "${remove_pkgs[@]}"; do
    pacman -Qq "$p" >/dev/null 2>&1 && present_remove+=("$p")
done
if (( ${#present_remove[@]} > 0 )); then
    pacman -Rns --noconfirm "${present_remove[@]}"
fi

# 2. Switch display manager from SDDM/greetd to GDM, and socket-activate CUPS
systemctl disable sddm.service 2>/dev/null || true
systemctl disable greetd.service 2>/dev/null || true
rm -f /etc/sddm.conf.d/autologin.conf
systemctl enable --force gdm.service
systemctl disable cups.service 2>/dev/null || true

# 3. Configure every real user account created during install
while IFS=: read -r user _ uid _ _ home _; do
    (( uid >= 1000 && uid < 65000 )) || continue
    [[ -d $home ]] || continue

    # Default session -> GNOME in AccountsService
    install -d /var/lib/AccountsService/users
    cat > "/var/lib/AccountsService/users/$user" <<EOF
[User]
Session=gnome
SystemAccount=false
EOF

    # Tesseract branding + fastfetch + widgets + IBus + autostart
    install -Dm0644 "$TESS/config/branding/about.txt" "$home/.config/omarchy/branding/about.txt"
    install -Dm0644 "$TESS/config/fastfetch/config.jsonc" "$home/.config/fastfetch/config.jsonc"
    if [[ ! -f $home/.config/widgets/layout.json ]]; then
        install -Dm0644 "$TESS/config/widgets/layout.json" "$home/.config/widgets/layout.json"
    fi
    install -Dm0644 "$TESS/config/environment.d/90-gnome-ibus.conf" "$home/.config/environment.d/90-gnome-ibus.conf"
    for f in "$TESS"/config/autostart/*.desktop; do
        install -Dm0644 "$f" "$home/.config/autostart/$(basename "$f")"
    done

    # Desktop directory
    install -d "$home/Desktop" "$home/.config"
    if [[ -f $home/.config/user-dirs.dirs ]]; then
        sed -i 's|^XDG_DESKTOP_DIR=.*|XDG_DESKTOP_DIR="$HOME/Desktop"|' "$home/.config/user-dirs.dirs"
    else
        printf 'XDG_DESKTOP_DIR="$HOME/Desktop"\n' > "$home/.config/user-dirs.dirs"
    fi

    # GNOME Shell extensions
    install -d "$home/.local/share/gnome-shell/extensions"
    for ext in "$TESS/extensions"/*/; do
        [[ -d $ext ]] || continue
        name=$(basename "$ext")
        rm -rf "$home/.local/share/gnome-shell/extensions/$name"
        cp -a "$ext" "$home/.local/share/gnome-shell/extensions/$name"
    done

    # Skills + MCP registrations for AI agents
    install -Dm0644 "$TESS/skills/desktop-control/SKILL.md" "$home/.agents/skills/desktop-control/SKILL.md"
    install -d "$home/.claude/skills" "$home/.gemini/config"
    ln -sfn "$home/.agents/skills/desktop-control" "$home/.claude/skills/desktop-control"
    if [[ ! -L $home/.gemini/config/skills ]]; then
        install -d "$home/.gemini/config/skills"
        ln -sfn "$home/.agents/skills/desktop-control" "$home/.gemini/config/skills/desktop-control"
    fi

    python3 - "$home" <<'PY'
import json, pathlib, sys
home = pathlib.Path(sys.argv[1])
cmd = "/usr/local/bin/claude-cu"

for rel in [".gemini/config/mcp_config.json", ".pi/agent/mcp.json", ".claude.json"]:
    p = home / rel
    p.parent.mkdir(parents=True, exist_ok=True)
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

codex = home / ".codex" / "config.toml"
codex.parent.mkdir(parents=True, exist_ok=True)
existing = codex.read_text(encoding="utf-8") if codex.exists() else ""
if "[mcp_servers.desktop]" not in existing:
    sep = "\n" if existing and not existing.endswith("\n") else ""
    codex.write_text(
        existing + sep + f'[mcp_servers.desktop]\ncommand = "{cmd}"\nargs = ["mcp"]\n',
        encoding="utf-8",
    )
PY

    # Disable Hyprland/Omarchy user units that conflict with GNOME, mask Wwan/Smartcard, enable ydotool
    user_sd="$home/.config/systemd/user"
    install -d "$user_sd/default.target.wants"
    for u in bt-agent.service omarchy-sleep-lock.service omarchy-recover-internal-monitor.service omarchy-fcitx5.service; do
        find "$user_sd" -path '*.wants/*' -name "$u" -delete 2>/dev/null || true
    done
    ln -sf /dev/null "$user_sd/org.gnome.SettingsDaemon.Wwan.service"
    ln -sf /dev/null "$user_sd/org.gnome.SettingsDaemon.Smartcard.service"
    if [[ -f /usr/lib/systemd/user/ydotool.service ]]; then
        ln -sf /usr/lib/systemd/user/ydotool.service "$user_sd/default.target.wants/ydotool.service"
    fi

    chown -R "$user:$user" "$home"
done < /etc/passwd

echo "== Tesseract: system configuration complete"
