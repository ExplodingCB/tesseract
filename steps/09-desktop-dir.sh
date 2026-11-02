STEP_DESC="Point XDG_DESKTOP_DIR at ~/Desktop (Omarchy sets it to \$HOME)"
step_run() {
    local cur
    cur=$(xdg-user-dir DESKTOP 2>/dev/null || true)
    if [[ $cur == "$HOME/Desktop" ]]; then
        ok "already ~/Desktop"
    else
        info "currently: ${cur:-unset}"
        run xdg-user-dirs-update --set DESKTOP "$HOME/Desktop"
    fi
    [[ -d $HOME/Desktop ]] && ok "~/Desktop exists" || run mkdir -p "$HOME/Desktop"
}
