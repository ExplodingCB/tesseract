STEP_DESC="Mask GNOME's Wwan (modem) and Smartcard services, after a prompt"
step_run() {
    # Only these two. UsbProtection, Sharing and the other gsd services are core
    # GNOME and are deliberately left alone.
    if ask "No mobile modem and no smart card reader? Mask GNOME's Wwan and Smartcard services?" n; then
        user_unit_mask org.gnome.SettingsDaemon.Wwan.service
        user_unit_mask org.gnome.SettingsDaemon.Smartcard.service
    else
        info "skipped"
    fi
}
