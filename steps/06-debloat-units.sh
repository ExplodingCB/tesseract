STEP_DESC="Disable Omarchy/Hyprland-only user units (bt-agent, sleep-lock, recover-internal-monitor)"
step_run() {
    # bt-agent duplicates GNOME's own Bluetooth agent; the other two only make
    # sense inside the Hyprland session.
    local u
    for u in bt-agent.service omarchy-sleep-lock.service omarchy-recover-internal-monitor.service; do
        user_unit_disable "$u"
    done
}
