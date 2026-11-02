STEP_DESC="Repair Omarchy's broken Hidden=true autostart overrides in ~/.config/autostart"
step_run() {
    # Omarchy writes these as just "[Desktop Entry]\nHidden=true" (28 bytes). A
    # desktop entry needs Type/Name/Exec, so GNOME's autostart handler ignores
    # the override and the app still starts (or logs errors). Rewrite any such
    # stub from config/autostart/. Files that are already complete are kept.
    local f name dest
    for f in "$ROOT"/config/autostart/*.desktop; do
        name=$(basename "$f")
        dest=$HOME/.config/autostart/$name
        if [[ ! -f $dest ]]; then
            ok "$name: not present, nothing to fix"
        elif grep -q '^Exec=' "$dest" && grep -q '^Type=' "$dest"; then
            ok "$name: already complete"
        else
            put_file "$f" "$dest"
        fi
    done
}
