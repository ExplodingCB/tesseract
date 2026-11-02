STEP_DESC="Install the 'tesseract' Plymouth boot splash (rebuilds the boot image; asks first)"
step_run() {
    local src=$ROOT/components/plymouth/tesseract dest=/usr/share/plymouth/themes/tesseract
    have plymouth-set-default-theme || die "plymouth is not installed"
    have limine-mkinitcpio || die "limine-mkinitcpio not found (Omarchy's Limine setup)"
    local cur changed=0
    cur=$(plymouth-set-default-theme 2>/dev/null || true)

    if same_tree "$src" "$dest" && [[ $cur == tesseract ]]; then
        ok "theme already installed and active"
        return 0
    fi
    info "This copies the theme to $dest, makes it the default and rebuilds the"
    info "boot image with limine-mkinitcpio. Omarchy's Limine setup builds UKIs and has no"
    info "mkinitcpio presets, so plymouth-set-default-theme is run without -R."
    ask "Install the splash and rebuild the boot image now?" y || { info "skipped"; return 0; }

    if ! same_tree "$src" "$dest"; then
        run sudo rm -rf "$dest"
        run sudo cp -a "$src" "$dest"
        run sudo chmod -R u=rwX,go=rX "$dest"
        changed=1
    fi
    if [[ $cur != tesseract ]]; then
        run sudo plymouth-set-default-theme tesseract
        changed=1
    fi
    ((changed)) && run sudo limine-mkinitcpio
    info "Takes effect at the next boot."
}
