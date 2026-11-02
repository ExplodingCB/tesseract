STEP_DESC="Optional Claude Code extras: top-bar usage + launcher, and desktop control for AI agents (claude-eyes/term/browser/sudo)"
STEP_DEFAULT=off
step_run() {
    local d=$ROOT/components/claude-extras u b
    cat <<'WARN'
  This installs tools that let an AI agent see and drive your desktop:
    claude-eyes    screenshots, window list, pointer, clicks and typing (D-Bus + ydotool)
    claude-term    background terminals on a private tmux socket
    claude-browser a private headless Chromium driven over a local debug port
    claude-sudo    runs a command as root after you type your password in a dialog
  The claude-eyes shell extension lets ANY local process request a screenshot.
  Only install this if you want that. Plus: claude-usage and claude-launcher
  (top-bar indicator for Claude Code limits, and a launcher button).
WARN
    ask "Install the Claude Code extras?" n || { info "skipped"; return 0; }

    pkg_install_file claude-extras.txt
    have node || warn "node not found: claude-browser needs Node 22+ (Omarchy installs it with mise)"

    for u in claude-usage@local claude-launcher@local claude-eyes@local; do
        put_tree "$d/extensions/$u" "$EXT_USER_DIR/$u"
        ext_wanted "$u"
    done
    for b in claude-eyes claude-term claude-browser claude-sudo claude-sudo-askpass; do
        put_file "$d/bin/$b" "$HOME/.local/bin/$b" 755
    done

    info "claude-eyes click/type needs the ydotool daemon (injects input as you)."
    if ask "Enable the ydotool user service now?" n; then
        user_unit_enable_now ydotool.service
    fi
    info "Re-run './install.sh gnome-settings' to enable the new extensions."
}
