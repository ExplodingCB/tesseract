# Panel Arrange

Reorder top-bar items by dragging them.

- **Press and hold** an item (~0.3 s), then drag left/right. Drop it anywhere on the bar,
  including into the left/center/right groups. Short clicks still open menus as usual.
- **Super + drag** starts a drag immediately.
- **Esc** while dragging puts it back.

The order is saved per item (by its panel role) and re-applied when extensions load later.

Reset: `gsettings --schemadir ~/.local/share/gnome-shell/extensions/panel-arrange@local/schemas reset org.gnome.shell.extensions.panel-arrange layout`, then log out and in.

Tested headless (GNOME 51) with a virtual pointer: click opens menus, hold-drag moves and saves,
Esc cancels, no stuck grab, order restored after restart.
