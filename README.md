<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-white.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-black.svg">
    <img alt="Tesseract" src="assets/logo-white.svg" width="128">
  </picture>
</p>

# Tesseract

Tesseract is a GNOME layer for [Omarchy](https://omarchy.org). It takes a
fresh Omarchy install (Arch, Hyprland, Limine, LUKS, Plymouth, SDDM) and turns
it into a GNOME 51 desktop with a small set of extras:

- GNOME Shell on GDM instead of Hyprland on SDDM (Hyprland stays installed).
- Desktop widgets: a native Rust/GTK4 host that draws frosted-glass widgets
  and the desktop icons on one grid (clock, weather, calendar, now playing,
  system, network, storage, ...).
- Panel Arrange: drag the top bar items to reorder them.
- Slide Notifications: translucent banners that slide in from the right.
- PC Clean: a GTK4/libadwaita app that frees disk space and reviews what
  starts automatically.
- A boot splash (`tesseract`, a Plymouth theme).
- Tesseract terminal branding (`fastfetch` / `neofetch` with the custom Tesseract icon and `Tesseract (Omarchy ...)` OS label).
- An optional rounded-tile icon theme (Yaru-tiles12).
- A curated set of GNOME settings and the extensions that go with them.
- **AI agent desktop control (default on)**: `claude-cu` (`desktop` MCP server for Antigravity, Claude Code, Codex, and Pi), isolated nested Sway agent windows (`desk-input`), signed Firefox **Agent Desktop Bridge** + native host, `desktop-control` skill, `claude-eyes`, `claude-term`, `claude-browser`, `claude-sudo`, plus top-bar `claude-usage` and `claude-launcher`.
- Optional: a fix for mouse-wheel scrolling in Omawrite.

It is opinionated: it removes GNOME filler apps and some Omarchy units. Every
change is a separate step you can skip, and `uninstall.md` shows how to undo
each one.

## Screenshots

_Placeholder: desktop with widgets, top bar being reordered, PC Clean, boot splash._

## Requirements

- An Omarchy install (checked: `/usr/share/omarchy`, `pacman`, `limine`). Written
  against Omarchy 4.0.x and GNOME 51 on one machine; not yet tried on a fresh
  install, so use `--dry-run` first. `--force` skips the check at your own risk.
- A normal user with `sudo`, and network access (packages, crates, AUR,
  extensions.gnome.org).
- `yay` for the AUR step (Omarchy ships it).
- Bring the system up to date first: `sudo pacman -Syu`.

## Bootable ISO

Want to flash a USB stick and install Tesseract directly onto another machine? See [`iso/README.md`](iso/README.md) (download split `.iso` releases from GitHub Releases or build from source with `./iso/build.sh`).

## Install

```bash
git clone https://github.com/ExplodingCB/tesseract.git ~/tesseract
cd ~/tesseract
./install.sh --dry-run      # prints what it would do, changes nothing
./install.sh                # run everything, with prompts
```

Then reboot (or log out), and choose GNOME at the GDM login screen if it asks.
The extensions and the input method only load at login.

```text
./install.sh --list          list the steps
./install.sh packages widgets   run only these steps (optional steps run when named)
./install.sh --yes           take every default; optional steps stay off
./install.sh --skip splash,debloat-apps
./install.sh --dry-run ...   works with all of the above
```

The installer is idempotent: running it again skips what is already in place.
Your own `~/.config/widgets/layout.json` is never overwritten.
`TESSERACT_LINK=1 ./install.sh widgets` links the widgets extension to
`components/widgets` instead of copying it (handy for hacking on it).

## Steps

| Step | Default | What it does |
|------|---------|--------------|
| `packages` | on | GNOME session and apps from the official repos (`packages/gnome.txt`) |
| `aur-extensions` | on | Dash to Dock from the AUR, with `yay` |
| `gnome-session` | on | Enable GDM, disable SDDM. Asks about autologin (default no) |
| `input-method` | on | Remove Omarchy's fcitx5 (it hijacks IBus under GNOME), disable `omarchy-fcitx5.service`, add `~/.config/environment.d/90-gnome-ibus.conf` |
| `debloat-apps` | on | Remove epiphany, gnome-maps, gnome-software, gnome-user-docs, yelp, gnome-logs, decibels, showtime, snapshot, gnome-remote-desktop (asks) |
| `debloat-units` | on | Disable `bt-agent`, `omarchy-sleep-lock`, `omarchy-recover-internal-monitor` user units |
| `debloat-gsd` | on | Asks "no modem / no smart card reader?" and, if yes, masks the gsd Wwan and Smartcard units. UsbProtection and Sharing are never touched |
| `autostart-fix` | on | Rewrites Omarchy's 28-byte `Hidden=true` stubs in `~/.config/autostart` into complete desktop entries |
| `desktop-dir` | on | `XDG_DESKTOP_DIR` = `~/Desktop` (Omarchy sets it to `$HOME`) |
| `icons` | on (asks) | Yaru-tiles12 icon theme. See the notice below |
| `widgets` | on | `cargo build --release` the widgets host, install `widgets@local`, a neutral default layout (Trash plus four widgets) |
| `shell-extensions` | on | `panel-arrange@local`, `slide-notifications@local` |
| `ego-extensions` | on | Just Perfection, Magic Lamp, Tiling Shell from extensions.gnome.org by UUID, for your Shell version |
| `pc-clean` | on | PC Clean engine, app and launcher in `~/.local` |
| `splash` | on (asks) | Install the `tesseract` Plymouth theme, make it the default, run `limine-mkinitcpio` (no `-R`: Omarchy's Limine setup builds UKIs and has no mkinitcpio presets) |
| `gnome-settings` | on | Apply `config/gnome/settings.conf` and enable the installed extensions |
| `branding` | on | Custom Tesseract icon in `~/.config/omarchy/branding/about.txt`, `~/.config/fastfetch/config.jsonc`, and `~/.local/bin/neofetch` wrapper |
| `omawrite-fix` | off | Build Omawrite with the wheel-scroll fix (below) |
| `claude-extras` | on | AI agent desktop control (`claude-cu`, `desktop` MCP, Firefox bridge, `claude-eyes/term/browser/sudo`, top-bar extras) |

Extensions: `appindicatorsupport` and `caffeine` come from pacman (caffeine is
installed but left disabled), `dash-to-dock` from the AUR, the rest from
extensions.gnome.org or this repo. Desktop Icons NG is dropped from the
enabled list because the widgets host draws the icons.

## GNOME settings

`config/gnome/settings.conf` is a short, commented list of `dconf` keys: dock
at the bottom with intellihide and 56 px icons, Just Perfection (animation 4,
banners top right), Adwaita cursor, minimize/maximize buttons, Super+Space
opening the overview search (input-source switching moves to `XF86Keyboard`),
and the xkb option. The icon theme and the enabled-extension list are computed
by the installer. Edit the file before running if you disagree with something.

## Omawrite wheel fix (optional)

On GNOME Wayland, Qt also reports a `pixelDelta` for mouse wheel notches
(mutter: 10 px per notch). Omawrite treats any `pixelDelta` as a touchpad and
scrolls 1:1, so one wheel notch moves 10 px. The patch in
`components/omawrite/wheel-fix.patch` adds `isFingerScroll()`, which also
requires `wheel.phase !== Qt.NoScrollPhase` (finger scrolling has a phase,
wheel notches never do), and uses it for scrolling and for Ctrl+wheel zoom.
The step clones upstream at the version you have installed, applies the patch,
builds, and puts the result in `~/.local/bin/omawrite`, which shadows the
packaged binary (and so hides future pacman updates of it).

## AI agent desktop control (`claude-extras`, default on)

- `claude-cu` + `desktop` MCP server (`components/agent-desktop/`): gives AI agents (`Antigravity`, `Claude Code`, `Codex`, `Pi`) isolated nested Sway windows (`a<N>` with `desk-input`), accessibility-tree control (`u<N>`), and background Firefox tab automation (`t<N>` via the signed Agent Desktop Bridge `.xpi`) without stealing your mouse or keyboard focus, plus the `desktop-control` skill.
- `claude-usage@local`: top-bar meter for Claude Code session/weekly limits (uses Omarchy's `omarchy-agent-usage-claude`).
- `claude-launcher@local`: top-bar button that opens Claude Code in a terminal.
- `claude-eyes@local` and the helpers `claude-eyes`, `claude-term`, `claude-browser`, `claude-sudo`, `claude-sudo-askpass`.

**Warning.** These exist so an AI agent can see and operate your computer:
screenshots, window list, moving the pointer, clicking and typing (ydotool),
a private browser, and root commands after a password dialog. The
`claude-eyes` extension lets *any local process* ask for a screenshot of your
desktop over D-Bus. Inspect `components/claude-extras/` and
`components/agent-desktop/` before enabling if you don't want local agent
access, or skip with `--skip claude-extras`. `claude-sudo` asks for your
password in a dialog the agent cannot read and logs every request to
`~/.cache/claude-sudo.log`.

## Updating the repo from a live system

`tools/sync-from-system.sh` copies the current versions of the shipped files
from the machine they were made on back into the repo, re-applies the
redaction patches in `tools/patches/`, and runs `tools/scan.sh` (a scan for
personal data, secrets, IP addresses and tailnet names). It never copies a
widgets layout, build output or backups. The paths it reads are variables at
the top of the script.

## Not included (machine-specific)

OBS and the NVIDIA Maxine virtual camera, the nct6687 driver, CoolerControl
and fan tuning, Steam configuration, credentialsd and Firefox passkeys, the
MT7922 Wi-Fi workarounds, the hostname, `~/.XCompose`, Tailscale, PIA and
Sunshine, anything Cloudflare, and the author's own widget layout. Vitals,
wack-lockscreen-clock (broken on GNOME 51) and status-tray are not included
either, and Desktop Icons NG is replaced by the widgets host.

## NOTICE: brand icons

`components/icons/Yaru-tiles12` contains application icons that show the logos
of Discord, Firefox, OBS Studio, Steam and TIDAL, drawn on rounded tiles. Those
logos are trademarks of their respective owners and are used only to identify
the applications. The icon step is optional. The Trash icons are a
Blender-rendered model by the author. `clawd.svg` / `clawd.png` (Claude Code
extras and the Claude widget) depict Anthropic's Claude Code mascot.

## Credits and licenses

Original code in this repository is MIT licensed (see `LICENSE`, author
ExplodingCB). Third-party material keeps its own license:

- [Omarchy](https://github.com/basecamp/omarchy), MIT, by David Heinemeier
  Hansson and contributors. Tesseract builds on it; the splash theme script is
  derived from Omarchy's (`components/plymouth/NOTICE`). Omawrite (patched by
  the optional step) is MIT as well.
- [Yaru](https://github.com/ubuntu/yaru) icon theme, GPL-3.0 and CC-BY-SA; Yaru-tiles12 inherits from it and adds its own tiles.
- [Meteocons](https://github.com/basmilius/weather-icons) by Bas Milius, MIT (`components/widgets/assets/weather/LICENSE`).
- [Open-Meteo](https://open-meteo.com) is used by the weather, air quality and sun widgets.
- Extensions installed from outside this repo: [Dash to Dock](https://micheleg.github.io/dash-to-dock/) (GPL-2.0+),
  [AppIndicator](https://github.com/ubuntu/gnome-shell-extension-appindicator) (GPL-2.0+),
  [Caffeine](https://github.com/eonpatapon/gnome-shell-extension-caffeine) (GPL-3.0+),
  [Just Perfection](https://gitlab.gnome.org/jrahmatzadeh/just-perfection) by JustPerfection,
  [Compiz alike magic lamp effect](https://github.com/hermes83/compiz-alike-magic-lamp-effect) by hermes83,
  [Tiling Shell](https://github.com/domferr/tilingshell) by domferr. They are downloaded or installed
  by the steps, not shipped here, and are under their authors' licenses.
- The Rust crates the widgets host depends on (gtk4-rs and others) are under their own licenses; see `components/widgets/Cargo.lock`.
