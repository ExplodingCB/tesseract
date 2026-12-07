# claude-cu: computer use without taking the user's mouse

`desktop` MCP server and `claude-cu` CLI for this GNOME (Wayland) machine.

- **Agent windows (`a<N>`)**: `open_app` runs an app inside a nested sway (wayland
  backend). Each app gets its own sway output, which shows up as a normal window on
  the user's desktop. A second seat (`agent`, driven by `helper/desk-input`) gives the
  agent its own pointer (a glowing orange cursor that glides between points) and its
  own keyboard focus.
- **User windows (`u<N>`)**: screenshots come from the claude-eyes extension v2
  (works on covered windows). Control goes through accessibility only (`ui_tree`,
  `ui_act`): no focus change, and an overlay cursor shows what was touched. Raw
  input is impossible here without stealing focus, because mutter focuses a window
  on any press or touch begin (`src/core/events.c`, `window.c`).

Layout: `cu/` (Python, stdlib + gi + Pillow), `helper/` (C: `make` is the gcc line
below), `extension/` (claude-eyes@local v2; `extension-v1-backup/` is the old one).

    gcc -O2 -o helper/desk-input helper/desk-input.c helper/*-v1.c \
        $(pkg-config --cflags --libs wayland-client xkbcommon) -lm
