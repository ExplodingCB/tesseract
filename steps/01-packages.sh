STEP_DESC="Install the GNOME package set (official repos, packages/gnome.txt)"
step_run() {
    info "Tip: bring the system up to date first (sudo pacman -Syu); this step does not do a partial upgrade."
    pkg_install_file gnome.txt
}
