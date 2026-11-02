STEP_DESC="Make GDM the login screen (SDDM disabled, Hyprland stays installed); optional autologin"
step_run() {
    pkg_installed gdm || [[ $DRY == 1 ]] || die "gdm is not installed: run the 'packages' step first"

    if systemctl is-enabled -q sddm.service 2>/dev/null; then
        run sudo systemctl disable sddm.service
    else
        ok "sddm already disabled"
    fi
    # --force replaces the display-manager.service symlink SDDM owned.
    if [[ $(systemctl is-enabled gdm.service 2>/dev/null || true) == enabled ]] \
        && [[ $(readlink -f /etc/systemd/system/display-manager.service) == */gdm.service ]]; then
        ok "gdm already enabled"
    else
        run sudo systemctl enable --force gdm.service
    fi
    info "GDM is not started now; it takes over at the next boot."

    if ask "Log in automatically as $USER (GDM autologin)?" n; then
        local conf=/etc/gdm/custom.conf tmp
        tmp=$(mktemp)
        # Set AutomaticLoginEnable/AutomaticLogin in [daemon], keeping the rest.
        python3 -I - "$conf" "$USER" >"$tmp" <<'PY'
import sys, os
path, user = sys.argv[1:3]
lines = open(path).read().splitlines() if os.path.exists(path) else []
out, in_daemon, seen = [], False, set()
def flush():
    for k, v in (("AutomaticLoginEnable", "True"), ("AutomaticLogin", user)):
        if k not in seen:
            out.append(f"{k}={v}")
for l in lines:
    s = l.strip()
    if s.startswith("["):
        if in_daemon: flush()
        in_daemon = s == "[daemon]"
        if in_daemon: seen = set()
    elif in_daemon:
        k = s.lstrip("#; ").split("=")[0].strip()
        if k in ("AutomaticLoginEnable", "AutomaticLogin") and not s.startswith(("#", ";")):
            l = f"{k}={'True' if k == 'AutomaticLoginEnable' else user}"; seen.add(k)
    out.append(l)
if in_daemon: flush()
if not any(l.strip() == "[daemon]" for l in lines):
    out += ["[daemon]", "AutomaticLoginEnable=True", f"AutomaticLogin={user}"]
print("\n".join(out))
PY
        if [[ -f $conf ]] && cmp -s "$tmp" "$conf"; then
            ok "autologin already configured"
        else
            run sudo install -Dm644 "$tmp" "$conf"
        fi
        rm -f "$tmp"
        # GDM autologin uses the session remembered by AccountsService; without
        # this it may pick Hyprland. Failure is not fatal: choose GNOME once at the login screen.
        try sudo busctl call org.freedesktop.Accounts "/org/freedesktop/Accounts/User$UID" \
            org.freedesktop.Accounts.User SetSession s gnome
    else
        info "no autologin"
    fi
}
