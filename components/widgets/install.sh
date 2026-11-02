#!/bin/bash
# Installs Widgets for the current user: links the extension, adds the
# "Widgets" launcher, and enables the extension. Log out and back in once
# afterwards (GNOME on Wayland only discovers new extensions at login).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

(cd "$here" && cargo build --release)

ln -sfn "$here" ~/.local/share/gnome-shell/extensions/widgets@local
install -Dm644 "$here/data/org.local.Widgets.desktop" ~/.local/share/applications/org.local.Widgets.desktop
install -Dm644 "$here/data/org.local.Widgets.svg" ~/.local/share/icons/hicolor/scalable/apps/org.local.Widgets.svg

# The icons are part of Widgets now; Desktop Icons NG would draw a second set.
gnome-extensions disable ding@rastersoft.com 2>/dev/null || true

gnome-extensions enable widgets@local 2>/dev/null || {
    # Not discovered yet (first install): add it to the list directly.
    current=$(gsettings get org.gnome.shell enabled-extensions)
    case $current in
        *"'widgets@local'"*) ;;
        "@as []") gsettings set org.gnome.shell enabled-extensions "['widgets@local']" ;;
        *) gsettings set org.gnome.shell enabled-extensions "${current%]}, 'widgets@local']" ;;
    esac
}
echo "Installed. Log out and back in to start Widgets."
