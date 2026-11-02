STEP_DESC="Apply the curated GNOME settings (config/gnome/settings.conf) and enable the installed extensions"

dc() { # dc PATH VALUE
    printf '  %s+ dconf write %s %s%s\n' "$C_D" "$1" "$2" "$C_0"
    ((DRY)) || dconf_cmd write "$1" "$2" || die "dconf write failed: $1"
}

step_run() {
    have dconf || die "dconf not found"
    local line path value theme exts u
    local -a wanted

    while IFS= read -r line; do
        [[ -z ${line//[[:space:]]/} || $line == \#* ]] && continue
        path=${line%%[[:space:]]*}
        value=${line#"$path"}
        value=${value#"${value%%[![:space:]]*}"}
        dc "$path" "$value"
    done <"$ROOT/config/gnome/settings.conf"

    # Icon theme: Yaru-tiles12 only if it is (or was just) installed.
    if [[ -f $HOME/.local/share/icons/Yaru-tiles12/index.theme || ${ICONS_INSTALLED:-0} == 1 ]]; then
        theme=Yaru-tiles12
    else
        theme=Yaru-blue
    fi
    dc /org/gnome/desktop/interface/icon-theme "'$theme'"

    # enabled-extensions: keep what is already enabled, add what Tesseract
    # installed, drop Desktop Icons NG (the widgets host replaces it).
    wanted=()
    for u in "${KNOWN_EXTENSIONS[@]}"; do
        ext_present "$u" && wanted+=("$u")
    done
    # Optional Claude extras only when they are actually installed.
    exts=$(python3 -I - "$(dconf_cmd read /org/gnome/shell/enabled-extensions 2>/dev/null || true)" "${wanted[@]}" <<'PY'
import ast, sys
cur = sys.argv[1].strip()
cur = cur[3:].strip() if cur.startswith("@as") else cur
try:
    have = list(ast.literal_eval(cur)) if cur else []
except Exception:
    have = []
drop = {"ding@rastersoft.com"}
out = [e for e in have if e not in drop]
for e in sys.argv[2:]:
    if e not in out:
        out.append(e)
print("[" + ", ".join(repr(e) for e in out) + "]")
PY
)
    dc /org/gnome/shell/enabled-extensions "$exts"
    info "Extensions load at the next login (GNOME on Wayland only discovers new ones then)."
}
