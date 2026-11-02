STEP_DESC="Optional: build Omawrite with the mouse-wheel scroll fix for GNOME Wayland (user override in ~/.local/bin)"
STEP_DEFAULT=off
step_run() {
    local ver tag tmp
    if ! pkg_installed omawrite; then info "omawrite is not installed; nothing to fix"; return 0; fi
    ver=$(pacman -Q omawrite | awk '{split($2, a, "-"); print a[1]}')
    tag=v$ver
    info "Installed omawrite $ver. Builds that version from upstream with components/omawrite/wheel-fix.patch."
    info "The result shadows /usr/bin/omawrite and hides future pacman updates of it; see uninstall.md."
    ask "Build and install the patched Omawrite?" y || { info "skipped"; return 0; }
    pkg_install_file omawrite-build.txt
    if ((DRY)); then
        info "would clone https://github.com/omacom/omawrite at $tag, apply the patch, run ./bin/build"
        info "would install ~/.local/bin/omawrite and ~/.local/share/applications/omawrite.desktop"
        return 0
    fi
    tmp=$(mktemp -d)
    git clone -q --depth 1 --branch "$tag" https://github.com/omacom/omawrite "$tmp/src" \
        || die "could not fetch omawrite $tag from GitHub"
    git -C "$tmp/src" apply "$ROOT/components/omawrite/wheel-fix.patch" \
        || die "the patch does not apply to omawrite $tag (upstream changed); see components/omawrite/wheel-fix.patch"
    (cd "$tmp/src" && ./bin/build) || die "omawrite build failed"
    put_file "$tmp/src/build/omawrite" "$HOME/.local/bin/omawrite" 755
    sed "s#@HOME@#$HOME#g" "$ROOT/components/omawrite/omawrite.desktop" | put_text "$HOME/.local/share/applications/omawrite.desktop" 644
    rm -rf "$tmp"
}
