STEP_DESC="Install the Yaru-tiles12 icon theme (dark rounded app tiles; contains brand logos, see README NOTICE)"
step_run() {
    pkg_installed yaru-icon-theme || [[ $DRY == 1 ]] || warn "yaru-icon-theme is missing (packages step); Yaru-tiles12 inherits from it"
    info "NOTICE: the icons include brand logos that are trademarks of their owners (see README)."
    ask "Install Yaru-tiles12?" y || { info "skipped (gnome-settings will use Yaru-blue)"; return 0; }
    put_tree "$ROOT/components/icons/Yaru-tiles12" "$HOME/.local/share/icons/Yaru-tiles12"
    ICONS_INSTALLED=1
}
