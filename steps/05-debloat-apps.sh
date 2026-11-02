STEP_DESC="Remove GNOME filler apps (Web, Maps, Software, Help, Logs, Decibels, Showtime, Snapshot, remote desktop)"
step_run() {
    mapfile -t apps < <(pkg_list debloat-remove.txt)
    local -a present=()
    local p
    for p in "${apps[@]}"; do pkg_installed "$p" && present+=("$p"); done
    if ((${#present[@]} == 0)); then ok "none of them are installed"; return 0; fi
    info "would remove: ${present[*]}"
    if ask "Remove these ${#present[@]} packages?" y; then
        pkg_remove "${present[@]}"
    else
        info "skipped"
    fi
}
