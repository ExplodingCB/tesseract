STEP_DESC="Replace Omarchy's fcitx5 with GNOME's IBus (remove fcitx5, disable its unit, set IM environment)"
step_run() {
    mapfile -t fcitx < <(pkg_list fcitx5.txt)
    pkg_remove "${fcitx[@]}"
    user_unit_disable omarchy-fcitx5.service
    put_file "$ROOT/config/environment.d/90-gnome-ibus.conf" "$HOME/.config/environment.d/90-gnome-ibus.conf"
    info "Takes effect at the next login. Delete that file if you go back to the Hyprland session."
}
