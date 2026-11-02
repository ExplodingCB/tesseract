STEP_DESC="Build and install the desktop widgets (Rust host + widgets@local extension) with a neutral default layout"
step_run() {
    local src=$ROOT/components/widgets dest=$EXT_USER_DIR/widgets@local
    have cargo || [[ $DRY == 1 ]] || die "cargo not found (the 'packages' step installs rust)"

    info "building the host (cargo downloads crates the first time)"
    run_in "$src" cargo build --release

    if [[ ${TESSERACT_LINK:-0} == 1 ]]; then
        # Development mode: the extension runs straight out of this checkout.
        info "TESSERACT_LINK=1: linking the extension to $src"
        run mkdir -p "$EXT_USER_DIR"
        run ln -sfn "$src" "$dest"
    else
        # Copy only what runs: no sources, no build tree.
        local stage
        stage=$(mktemp -d)
        mkdir -p "$stage/target/release"
        cp -a "$src/extension.js" "$src/metadata.json" "$src/host" "$src/assets" "$stage/"
        [[ -x $src/target/release/widgets-host ]] && cp -a "$src/target/release/widgets-host" "$stage/target/release/"
        if ((DRY)); then
            info "would copy extension.js metadata.json host/ assets/ target/release/widgets-host to ${dest/#$HOME/\~}"
        else
            put_tree "$stage" "$dest"
        fi
        rm -rf "$stage"
    fi
    ext_wanted widgets@local

    put_file "$src/data/org.local.Widgets.desktop" "$HOME/.local/share/applications/org.local.Widgets.desktop"
    put_file "$src/data/org.local.Widgets.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/org.local.Widgets.svg"

    # The widgets host draws the desktop icons itself; Desktop Icons NG would
    # draw a second set. (gnome-settings also drops it from enabled-extensions.)
    if ls "$EXT_SYS_DIR"/ding@rastersoft.com >/dev/null 2>&1; then
        info "Desktop Icons NG is installed; gnome-settings will leave it disabled."
    fi

    # Never overwrite an existing layout: it is the user's.
    if [[ -f $HOME/.config/widgets/layout.json ]]; then
        ok "layout.json exists, left alone"
    else
        put_file "$ROOT/config/widgets/layout.json" "$HOME/.config/widgets/layout.json"
    fi
}
