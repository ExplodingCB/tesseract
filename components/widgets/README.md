# Widgets

macOS-style desktop for GNOME Shell (50/51, Wayland), drawn natively in Rust
with GTK 4 and Cairo: desktop icons and widgets on one shared grid.

Widgets are frosted-glass cards that blur the wallpaper behind them, and they
go monochrome while an app has focus, like Sonoma. Desktop icons (the files in
`~/Desktop` plus the Trash) live on the same grid: an icon takes one cell, a
small widget 2×2, and dropping a widget on icons pushes them down their
column, as on macOS. This replaces Desktop Icons NG (disable it).

## Using it

- **Move**: drag a widget or an icon. Both snap to the grid.
- **Right-click a widget** to resize it (Small / Medium / Large), move it to
  another display, edit its settings, or remove it.
- **Icons**: double-click (or Enter) opens; drag onto the Trash (or press
  Delete) trashes; right-click for Open, Rename, Show in Files, Move to
  Trash. Files dropped from Files land where you drop them.
- **Right-click the desktop** for Edit Widgets…, New Folder, Open Desktop in
  Files, Open in Terminal, Change Background… and Display Settings.
- **Edit Widgets…** (desktop menu, widget menu, or the **Widgets** app in
  Activities search) opens the gallery. App windows fade out while you edit.
  Click a preview to add it; the (−) badge removes a widget. Click **Done**,
  empty desktop, or press Esc to finish.

The layout and icon positions live in `~/.config/widgets/layout.json`.

## Built-in widgets

| Widget      | Sizes   | Data |
|-------------|---------|------|
| Air Quality | S       | Open-Meteo air quality: US AQI, UV, PM2.5 |
| Calendar    | S, M, L | the month; clicking opens Google Calendar (changeable) |
| Claude      | S, M    | plan usage via Omarchy's `omarchy-agent-usage-claude` |
| Clean       | S       | space `pc-clean` can free and new startup items; clicking opens PC Clean |
| Clock       | S, M    | local time; medium shows four cities (pick them in its settings) |
| CPU Clock   | S       | switch that caps the CPU boost clock (4.0 / 4.4 / 4.8 GHz, pick in settings) so it runs cooler; needs `cpu-cap-apply` + its polkit rule |
| Countdown   | S       | days until an event you set (Christmas by default) |
| GitHub      | S, M    | contribution graph and streak via the `gh` CLI |
| Moon        | S       | phase, illumination, next full moon (computed, no network) |
| Network     | S, M    | download/upload speed and history |
| Now Playing | S, M    | any MPRIS player (TIDAL, Spotify, Firefox, mpv…) with controls |
| Recorder    | S       | click to record computer audio + microphone mixed into one `.m4a` in `~/Music/Recordings` (ffmpeg); choose both, computer only or mic only |
| Storage     | S, M    | how full each drive is |
| Sun         | S, M    | sunrise, sunset, the sun's position (Open-Meteo) |
| System      | S, M    | CPU, GPU (NVML), memory, temperatures |
| Tailscale   | S, M    | which of your devices are online |
| Timer       | S       | countdown ring; click to start/pause, notifies when done |
| Weather     | S, M, L | [Open-Meteo](https://open-meteo.com); location from your IP unless you set a city |

Weather icons are [Meteocons](https://github.com/basmilius/weather-icons) by
Bas Milius (MIT), pre-rendered to `assets/weather/`.

## CPU use

Data is only sampled for widgets that are on the desktop, and everything
slows down while an app window has focus (the clock drops its second hand
and ticks once a minute, stats refresh every 10 s instead of 2 s). GPU stats
come straight from the NVIDIA driver library (NVML), never `nvidia-smi`.
Measured: about 0.3–0.4% of one core and ~85 MB.

## Making your own widget

A widget is a Rust module with a `draw` function that paints into a Cairo
context.

1. Add a variant to `Kind` in `src/widgets/mod.rs`, add it to `ALL`, and give
   it a `meta()` entry (name, description, sizes, settings).
2. Create `src/widgets/<name>.rs` with `pub fn draw(cr: &cairo::Context, c: &Ctx)`
   and wire it into `draw()` (and `click()`, `background()` or `tick()` if it
   needs them).
3. Rebuild and restart: `cargo build --release && pkill -f widgets-host`. The
   extension relaunches the host within a second.

`Ctx` gives you the card size (`c.w`, `c.h`, `c.size`), the palette (`c.pal`:
`fg`, `fg2`, `fill`, `red`, `blue`… which turn neutral in monochrome mode),
the widget's settings (`c.item.setting("key")`) and live data (`c.hub`).
`src/draw.rs` has the helpers: `t("text", size).w(600).c(color).at(cr, x, y)`
for text, `rounded`, `circle`, `fill_rounded`, `paint_cover`. New live data
goes in `src/data.rs`: sample it on a timer (slow work in
`gio::spawn_blocking`) and call `changed(Topic::…)` to redraw.

## How it works

- `extension.js` (GNOME Shell) launches `target/release/widgets-host` as a
  trusted Wayland client, turns its windows into desktop-type windows and
  pins each to its monitor's work area. It reports monitors and whether the desktop has focus, and fades
  app windows out during edit mode.
- `src/desk.rs` opens one transparent window per monitor covering its work
  area: the grid, widget cards, icon tiles, menus and the gallery.
  `src/icons.rs` reads `~/Desktop` and the Trash (watched for changes).
- `src/material.rs` renders a blurred, slightly saturated copy of the
  wallpaper per monitor once; each card paints its slice of it under a tint.
- `host/main.js` is a small bridge for a session whose extension was loaded
  before the native host existed (it launched GJS); it hands the Wayland
  socket to the binary. After the next login the extension runs the binary
  directly.

Logs: `journalctl -b /usr/bin/gnome-shell | grep Widgets`.
