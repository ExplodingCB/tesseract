STEP_DESC="Install PC Clean (disk cleanup + startup review: engine, GTK4 app, launcher)"
step_run() {
    local d=$ROOT/components/pc-clean
    for p in python3 pkexec; do have "$p" || warn "$p not found; PC Clean needs it"; done
    put_file "$d/pc-clean" "$HOME/.local/bin/pc-clean" 755
    put_file "$d/pc-clean-app" "$HOME/.local/bin/pc-clean-app" 755
    # Fallback icon in hicolor, so the launcher has an icon without Yaru-tiles12.
    put_file "$d/pc-clean.png" "$HOME/.local/share/icons/hicolor/256x256/apps/pc-clean.png"
    sed "s#@HOME@#$HOME#g" "$d/pc-clean.desktop" | put_text "$HOME/.local/share/applications/pc-clean.desktop" 644
    try update-desktop-database "$HOME/.local/share/applications"
    case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) warn "~/.local/bin is not in PATH" ;; esac
}
