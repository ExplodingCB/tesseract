STEP_DESC="Install AUR packages with yay (Dash to Dock)"
step_run() {
    local -a want missing flags
    mapfile -t want < <(pkg_list aur.txt)
    mapfile -t missing < <(pkg_missing "${want[@]}")
    if ((${#missing[@]} == 0)); then ok "AUR packages already installed"; ext_wanted dash-to-dock@micxgx.gmail.com; return 0; fi
    have yay || die "yay not found (Omarchy normally ships it). Install it, then re-run: ./install.sh aur-extensions"
    ((YES)) && flags=(--noconfirm) || flags=()
    info "building from the AUR: ${missing[*]}"
    run yay -S --needed "${flags[@]}" "${missing[@]}"
    ext_wanted dash-to-dock@micxgx.gmail.com
}
