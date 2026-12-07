# Undoing Tesseract

Each installer step can be undone on its own. Nothing here needs the repo;
these are plain commands. Where a step touches the boot, do it from a working
system and keep a second way in (a TTY, or the Limine snapshot menu).

## Back to Hyprland and SDDM (step `gnome-session`)

```bash
sudo systemctl disable gdm
sudo systemctl enable --force sddm
```

Reboot. If you enabled GDM autologin, remove it first (or edit it out later
from a TTY): set `AutomaticLoginEnable=False` in `/etc/gdm/custom.conf`.
SDDM's own settings (`/etc/sddm.conf.d`) were never touched. Hyprland stays
installed by design, so there is nothing to reinstall.

## Input method (step `input-method`)

```bash
sudo pacman -S fcitx5 fcitx5-gtk fcitx5-qt
systemctl --user enable omarchy-fcitx5.service
rm ~/.config/environment.d/90-gnome-ibus.conf
```

Log out and back in. (Omarchy's `10-omarchy-fcitx.conf` takes over again.)

## Debloat

- `debloat-apps`: reinstall what you want back, e.g.
  `sudo pacman -S epiphany gnome-maps gnome-software gnome-user-docs yelp gnome-logs decibels showtime snapshot gnome-remote-desktop`
- `debloat-units`:
  `systemctl --user enable bt-agent.service omarchy-sleep-lock.service omarchy-recover-internal-monitor.service`
- `debloat-gsd`:
  `systemctl --user unmask org.gnome.SettingsDaemon.Wwan.service org.gnome.SettingsDaemon.Smartcard.service`

## `autostart-fix`

The repaired files are `~/.config/autostart/limine-snapper-notify.desktop`,
`print-applet.desktop` and `org.fcitx.Fcitx5.desktop`. Omarchy's original is
the two-line stub `[Desktop Entry]` / `Hidden=true`. Delete the files to let
Omarchy's defaults apply again, or write that stub back.

## `desktop-dir`

```bash
xdg-user-dirs-update --set DESKTOP "$HOME"
```

(`~/Desktop` is left in place; remove it if it is empty and unwanted.)

## Icons (step `icons`)

```bash
rm -rf ~/.local/share/icons/Yaru-tiles12
gsettings set org.gnome.desktop.interface icon-theme Yaru-blue
```

## Widgets (step `widgets`)

```bash
gnome-extensions disable widgets@local
rm -rf ~/.local/share/gnome-shell/extensions/widgets@local
rm -f ~/.local/share/applications/org.local.Widgets.desktop \
      ~/.local/share/icons/hicolor/scalable/apps/org.local.Widgets.svg
```

`~/.config/widgets/layout.json` is your layout and is kept; delete it for a
fresh start. To get Desktop Icons NG back: `gnome-extensions enable ding@rastersoft.com`.

## Extensions (steps `shell-extensions`, `ego-extensions`, `aur-extensions`)

```bash
for u in panel-arrange@local slide-notifications@local \
         just-perfection-desktop@just-perfection \
         compiz-alike-magic-lamp-effect@hermes83.github.com \
         tilingshell@ferrarodomenico.com; do
    gnome-extensions disable "$u"
    rm -rf ~/.local/share/gnome-shell/extensions/"$u"
done
yay -Rns gnome-shell-extension-dash-to-dock
```

Panel Arrange's saved order: `dconf reset -f /org/gnome/shell/extensions/panel-arrange/`.

## PC Clean (step `pc-clean`)

```bash
rm -f ~/.local/bin/pc-clean ~/.local/bin/pc-clean-app \
      ~/.local/share/applications/pc-clean.desktop \
      ~/.local/share/icons/hicolor/256x256/apps/pc-clean.png
rm -rf ~/.config/pc-clean
```

## Boot splash (step `splash`)

Pick another theme (Omarchy's default is `omarchy`), rebuild, delete the copy:

```bash
sudo plymouth-set-default-theme omarchy
sudo limine-mkinitcpio
sudo rm -rf /usr/share/plymouth/themes/tesseract
```

(`plymouth-set-default-theme` without arguments lists the installed themes.)
If a boot ever fails, pick a snapshot from the Limine menu.

## GNOME settings (step `gnome-settings`)

Reset any key the step set, for example:

```bash
dconf reset /org/gnome/desktop/wm/preferences/button-layout
dconf reset /org/gnome/desktop/interface/icon-theme
dconf reset /org/gnome/shell/keybindings/toggle-overview
dconf reset /org/gnome/desktop/wm/keybindings/switch-input-source
dconf reset /org/gnome/desktop/wm/keybindings/switch-input-source-backward
dconf reset -f /org/gnome/shell/extensions/dash-to-dock/
dconf reset -f /org/gnome/shell/extensions/just-perfection/
dconf reset /org/gnome/shell/enabled-extensions
```

The full list of keys is `config/gnome/settings.conf`.

## Branding (step `branding`)

```bash
cp /usr/share/omarchy/icon.txt ~/.config/omarchy/branding/about.txt
rm -f ~/.config/fastfetch/config.jsonc ~/.local/bin/neofetch
```

## Optional: Omawrite fix (step `omawrite-fix`)

```bash
rm ~/.local/bin/omawrite ~/.local/share/applications/omawrite.desktop
```

`/usr/bin/omawrite` was never touched, so it takes over again.

## AI agent desktop control (step `claude-extras`)

```bash
systemctl --user disable --now ydotool.service     # if you enabled it
for u in claude-usage@local claude-launcher@local claude-eyes@local; do
    gnome-extensions disable "$u"; rm -rf ~/.local/share/gnome-shell/extensions/"$u"
done
rm -f ~/.local/bin/claude-{cu,eyes,term,browser,sudo,sudo-askpass}
rm -f ~/.mozilla/native-messaging-hosts/claude_cu.json
rm -rf ~/.local/share/tesseract/claude-cu ~/.agents/skills/desktop-control ~/.claude/skills/desktop-control
rm -rf ~/.local/share/claude-browser ~/.cache/claude-sudo.log
```

(If you want to remove the `desktop` MCP server registration, edit `~/.gemini/config/mcp_config.json`, `~/.pi/agent/mcp.json`, and `~/.codex/config.toml`.)

## Packages

`packages/gnome.txt` lists what was installed. Remove what you do not want
with `sudo pacman -Rns`, but not `gdm` until you have switched back to SDDM,
and keep `gnome-keyring`, `nautilus`, `evince` and `yaru-icon-theme` if
Omarchy's own tools need them.
