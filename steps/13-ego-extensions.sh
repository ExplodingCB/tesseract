STEP_DESC="Install Just Perfection, Magic Lamp and Tiling Shell from extensions.gnome.org (by UUID)"

# ego_install UUID  Download the build that matches this GNOME Shell version.
ego_install() {
    local uuid=$1 major=$2 dir tmp meta url zip
    if [[ -f $EXT_USER_DIR/$uuid/metadata.json ]]; then
        ok "$uuid already installed"; ext_wanted "$uuid"; return 0
    fi
    if ((DRY)); then
        info "would query https://extensions.gnome.org/extension-info/?uuid=$uuid&shell_version=$major"
        info "would download the zip and run: gnome-extensions install --force <zip>"
        ext_wanted "$uuid"; return 0
    fi
    tmp=$(mktemp -d)   # downloaded files are untrusted: own empty directory
    meta=$(curl -fsSL "https://extensions.gnome.org/extension-info/?uuid=$uuid&shell_version=$major") \
        || { warn "$uuid: EGO lookup failed, skipping"; rm -rf "$tmp"; return 0; }
    url=$(printf "%s" "$meta" | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("download_url",""))') || url=''
    if [[ -z $url ]]; then
        warn "$uuid: no build for GNOME Shell $major on extensions.gnome.org, skipping"
        rm -rf "$tmp"; return 0
    fi
    zip=$tmp/ext.zip
    run curl -fsSL -o "$zip" "https://extensions.gnome.org$url"
    # Refuse a zip whose metadata.json names a different UUID.
    if ! unzip -p "$zip" metadata.json | python3 -I -c 'import json,sys; sys.exit(json.load(sys.stdin)["uuid"] != sys.argv[1])' "$uuid"; then
        warn "$uuid: zip contains a different extension, skipping"; rm -rf "$tmp"; return 0
    fi
    if ! gnome-extensions install --force "$zip" >/dev/null 2>&1; then
        info "gnome-extensions install did not work here; unpacking by hand"
        dir=$EXT_USER_DIR/$uuid
        mkdir -p "$dir"
        unzip -qo "$zip" -d "$dir"
    fi
    [[ -d $EXT_USER_DIR/$uuid/schemas ]] && glib-compile-schemas "$EXT_USER_DIR/$uuid/schemas" 2>/dev/null || true
    ok "installed $uuid"
    ext_wanted "$uuid"
    rm -rf "$tmp"
}

step_run() {
    local major u
    major=$(gnome-shell --version 2>/dev/null | grep -oE '[0-9]+' | head -1 || true)
    [[ -n $major ]] || { major=51; warn "could not read the GNOME Shell version, assuming $major"; }
    info "GNOME Shell $major"
    for u in just-perfection-desktop@just-perfection \
             compiz-alike-magic-lamp-effect@hermes83.github.com \
             tilingshell@ferrarodomenico.com; do
        ego_install "$u" "$major"
    done
    # appindicator and caffeine come from pacman (packages step); dash-to-dock from the AUR.
    ext_wanted appindicatorsupport@rgcjonas.gmail.com
}
