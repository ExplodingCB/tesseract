#!/usr/bin/env bash
# Runs inside the Docker ISO builder during build-root-image.sh to bake
# Tesseract assets, binaries, extensions, Plymouth theme, and system defaults
# directly into the root filesystem image.
set -euo pipefail

root=${1:?usage: rootfs-customize.sh <root>}
TESS=/tesseract

echo "== Tesseract: customizing rootfs at $root"

# 1. Ship Tesseract configs, packages list, and hooks under /usr/share/tesseract
install -d "$root/usr/share/tesseract/iso/hooks"
cp -a "$TESS/config" "$root/usr/share/tesseract/"
cp -a "$TESS/packages" "$root/usr/share/tesseract/"
cp -a "$TESS/iso/hooks/." "$root/usr/share/tesseract/iso/hooks/"
chmod 0755 "$root/usr/share/tesseract/iso/hooks/dconf-defaults.sh"

# 2. Build widgets-host offline inside the target rootfs
# Note: use /var/tmp (not /tmp), because arch-chroot mounts a fresh tmpfs on /tmp.
echo "== Tesseract: building widgets-host inside target chroot"
rm -rf "$root/var/tmp/widgets-build" "$root/var/tmp/cargo-cache"
cp -a "$TESS/components/widgets" "$root/var/tmp/widgets-build"
rm -rf "$root/var/tmp/widgets-build/target"
cp -a /cargo-cache "$root/var/tmp/cargo-cache"
arch-chroot "$root" env CARGO_HOME=/var/tmp/cargo-cache \
    cargo build --release --offline --manifest-path /var/tmp/widgets-build/Cargo.toml

w_dest="$root/usr/share/tesseract/extensions/widgets@local"
install -d "$w_dest/target/release"
cp -a "$TESS/components/widgets/extension.js" \
      "$TESS/components/widgets/metadata.json" \
      "$TESS/components/widgets/host" \
      "$TESS/components/widgets/assets" \
      "$w_dest/"
install -m0755 "$root/var/tmp/widgets-build/target/release/widgets-host" "$w_dest/target/release/widgets-host"
rm -rf "$root/var/tmp/widgets-build" "$root/var/tmp/cargo-cache"

install -Dm0644 "$TESS/components/widgets/data/org.local.Widgets.desktop" \
    "$root/usr/share/applications/org.local.Widgets.desktop"
install -Dm0644 "$TESS/components/widgets/data/org.local.Widgets.svg" \
    "$root/usr/share/icons/hicolor/scalable/apps/org.local.Widgets.svg"

# 3. Install claude-cu + compile helper/desk-input inside the target chroot
cu_dest="$root/usr/share/tesseract/claude-cu"
install -d "$cu_dest"
cp -a "$TESS/components/agent-desktop/cu" \
      "$TESS/components/agent-desktop/helper" \
      "$TESS/components/agent-desktop/firefox-dist" \
      "$cu_dest/"
install -m0755 "$TESS/components/agent-desktop/firefox-host" "$cu_dest/firefox-host"
install -m0644 "$TESS/components/agent-desktop/README.md" "$cu_dest/README.md"
install -Dm0644 "$TESS/components/agent-desktop/skills/desktop-control/SKILL.md" \
    "$root/usr/share/tesseract/skills/desktop-control/SKILL.md"

echo "== Tesseract: compiling desk-input inside target chroot"
arch-chroot "$root" /bin/bash -c \
    'gcc -O2 -o /usr/share/tesseract/claude-cu/helper/desk-input /usr/share/tesseract/claude-cu/helper/desk-input.c /usr/share/tesseract/claude-cu/helper/*-v1.c $(pkg-config --cflags --libs wayland-client xkbcommon) -lm'

# 4. System-wide executables in /usr/local/bin
install -d "$root/usr/local/bin"
install -m0755 "$TESS/components/agent-desktop/claude-cu" "$root/usr/local/bin/claude-cu"
for b in claude-eyes claude-term claude-browser claude-sudo claude-sudo-askpass; do
    install -m0755 "$TESS/components/claude-extras/bin/$b" "$root/usr/local/bin/$b"
done
install -m0755 "$TESS/components/pc-clean/pc-clean" "$root/usr/local/bin/pc-clean"
install -m0755 "$TESS/components/pc-clean/pc-clean-app" "$root/usr/local/bin/pc-clean-app"
install -m0755 "$TESS/components/branding/neofetch" "$root/usr/local/bin/neofetch"

install -Dm0644 "$TESS/components/pc-clean/pc-clean.png" \
    "$root/usr/share/icons/hicolor/256x256/apps/pc-clean.png"
sed 's#@HOME@/.local/bin/#/usr/local/bin/#g' "$TESS/components/pc-clean/pc-clean.desktop" \
    > "$root/usr/share/applications/pc-clean.desktop"
chmod 0644 "$root/usr/share/applications/pc-clean.desktop"

# 5. Stage all GNOME Shell extensions under /usr/share/tesseract/extensions/
ext_dest="$root/usr/share/tesseract/extensions"
install -d "$ext_dest"
for u in panel-arrange@local slide-notifications@local; do
    cp -a "$TESS/components/extensions/$u" "$ext_dest/"
done
for u in claude-usage@local claude-launcher@local claude-eyes@local; do
    cp -a "$TESS/components/claude-extras/extensions/$u" "$ext_dest/"
done
if [[ -d /tesseract-ext ]]; then
    for d in /tesseract-ext/*/; do
        [[ -d $d ]] || continue
        cp -a "$d" "$ext_dest/"
    done
fi
for ext in "$ext_dest"/*/; do
    if compgen -G "${ext}schemas/*.gschema.xml" >/dev/null; then
        arch-chroot "$root" glib-compile-schemas "/usr/share/tesseract/extensions/$(basename "$ext")/schemas" || true
    fi
done

# 6. Install Yaru-tiles12 icon theme + Tesseract Plymouth boot splash
rm -rf "$root/usr/share/icons/Yaru-tiles12"
cp -a "$TESS/components/icons/Yaru-tiles12" "$root/usr/share/icons/Yaru-tiles12"
chmod -R u=rwX,go=rX "$root/usr/share/icons/Yaru-tiles12"

rm -rf "$root/usr/share/plymouth/themes/tesseract"
cp -a "$TESS/components/plymouth/tesseract" "$root/usr/share/plymouth/themes/tesseract"
chmod -R u=rwX,go=rX "$root/usr/share/plymouth/themes/tesseract"
arch-chroot "$root" plymouth-set-default-theme tesseract

# 7. Firefox system policy + native messaging host
install -Dm0644 "$TESS/iso/hooks/firefox-policies.json" \
    "$root/etc/firefox/policies/policies.json"
install -d "$root/usr/lib/mozilla/native-messaging-hosts"
cat > "$root/usr/lib/mozilla/native-messaging-hosts/claude_cu.json" <<'JSON'
{
  "name": "claude_cu",
  "description": "Claude Desktop Bridge relay (claude-cu)",
  "path": "/usr/share/tesseract/claude-cu/firefox-host",
  "type": "stdio",
  "allowed_extensions": ["claude-desktop@explodingcb.com"]
}
JSON
chmod 0644 "$root/usr/lib/mozilla/native-messaging-hosts/claude_cu.json"

# 8. System-wide dconf defaults
arch-chroot "$root" /bin/bash /usr/share/tesseract/iso/hooks/dconf-defaults.sh

# 9. Seed /etc/skel for any future users
skel="$root/etc/skel"
install -Dm0644 "$TESS/config/branding/about.txt" "$skel/.config/omarchy/branding/about.txt"
install -Dm0644 "$TESS/config/fastfetch/config.jsonc" "$skel/.config/fastfetch/config.jsonc"
install -Dm0644 "$TESS/config/widgets/layout.json" "$skel/.config/widgets/layout.json"
install -Dm0644 "$TESS/config/environment.d/90-gnome-ibus.conf" "$skel/.config/environment.d/90-gnome-ibus.conf"
for f in "$TESS"/config/autostart/*.desktop; do
    install -Dm0644 "$f" "$skel/.config/autostart/$(basename "$f")"
done
install -Dm0644 "$TESS/components/agent-desktop/skills/desktop-control/SKILL.md" \
    "$skel/.agents/skills/desktop-control/SKILL.md"
install -d "$skel/Desktop" "$skel/.local/share/gnome-shell/extensions"
cp -a "$ext_dest/." "$skel/.local/share/gnome-shell/extensions/"
