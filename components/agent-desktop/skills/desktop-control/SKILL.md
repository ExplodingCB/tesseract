---
name: desktop-control
description: "See and use desktop apps on this GNOME machine without taking the user's mouse, keyboard or focus (they keep working while you do), plus background terminals, a private browser, and root commands. Use when asked to look at the screen or a window, click/type/do something in a desktop app, take a screenshot, run a long-lived process or REPL, browse a website, or run anything that needs sudo/root. Works from any agent: MCP server `desktop` or the `claude-cu` CLI."
---

# Desktop control on this machine

GNOME (Wayland) on Arch/Omarchy, one shared mouse and keyboard. **Rule: never take
the user's pointer, keyboard or focus.** They keep working while you work.

On GNOME, any click or keystroke that reaches a window focuses it. So:

| Situation | Tool |
|---|---|
| App the user already has open, with an accessibility tree (GTK, Qt, LibreOffice…) | `ui_tree` + `act` on its `u<N>` window: no focus change |
| Need free-form clicking, typing, shortcuts, drag, hover, or the app has no tree | `open_app` → your own `a<N>` window, driven with `act` |
| Website: the user's Firefox | Firefox tabs `t<N>`: `browser` + `ui_tree` + `act`, all in background tabs |
| Website that needs isolation from the user's logins | `claude-browser` |
| Terminal work, REPLs, servers | `claude-term` |
| root | `claude-sudo` |

## desktop MCP server (`mcp__desktop__*`) / `claude-cu` CLI

Works the same for every agent on this machine. The MCP server `desktop` is
registered for:
- Claude Code: `claude mcp`, user scope
- Codex: `~/.codex/config.toml`
- Pi: `~/.pi/agent/mcp.json`, via `pi mcp add`
- Antigravity: `~/.gemini/config/mcp_config.json`, checked with `agy mcp list`

Tool names differ by agent (e.g. `mcp__desktop__act`). Any agent with only a shell
can use the CLI instead: `claude-cu` (despite the name it isn't Claude-specific;
run it without arguments for usage).

**The simple loop works for any model:**
1. `windows`: find the id (`u<N>` your app, `t<N>` Firefox tab, `a<N>` your own window).
2. `view(window)`: screenshot with a numbered badge on every button and field,
   plus the same numbered list.
3. Act by number:
   - `click(window, ref=N)`
   - `type(window, ref=N, text, submit?)`
   - `select(window, ref=N, option)`
   - `press(window, key)`

   Each returns what changed. Numbers are stable: an element keeps its number for
   as long as it's on the page.
   Content inside iframes, cross-origin ones included, is part of the same list,
   with numbers like `100012` and a `--- inside frame: ... ---` header.

**Escape hatches for smart models**, when something doesn't behave:
- `act` batches steps.
- `ui_tree` gives the list without a picture.
- `browser eval` runs JS in the top page only (not inside iframes) and returns
  the value of the last expression or `return x`. Don't use it to read or click
  things inside an assignment/player frame: the element list already covers them.
- `[x, y]` coordinates are the last resort, in pixels of the last screenshot
  image (not CSS px).
- Tabs also support (via `act`): `{drag:[from, to]}` (sortable lists, kanban boards;
  a drag from an item's text grabs its `drag-handle`), `{select_text:"net 30", in:T,
  nth:2, through:"end words"}` then click a toolbar button (Bold, Bulleted list) or
  type to replace / key Backspace, `{scroll:T, dy:50}` scrolls the box T is in (terms
  boxes, chat panes). Disabled controls refuse clicks: do what enables them first.
- Blank controls are named by their CSS text and position: `clickable (blank ▾, after
  "f(x) =")` is an in-sentence dropdown; click it, then click an option.
- PDF tabs: `browser text` / `ui_tree` return the PDF's text.
- Text-only models: `screenshot` returns the element list plus OCR lines with
  `[x, y]` positions, so canvas charts work: hover `[x, y]` over a bar, screenshot
  again, read the tooltip.
- Styled radio buttons/checkboxes are listed as `radio "A. option text"`: click
  that number. Never click the `iframe` itself; a click result of "clicked
  iframe" means you missed.
- Targets can also be visible text (`"Save"`, `"button:Save"`) instead of a number.

Window ids:

| Id | What | How |
|---|---|---|
| `u<N>` | the user's open apps | Accessibility only (GTK, Qt, LibreOffice…), so the user's focus is never taken. Screenshots work even when the window is covered. |
| `t<N>` | the user's Firefox tabs | Through the Agent Desktop Bridge extension. Background tabs work. Tabs you open go into an orange tab group named after the calling agent (Claude/Codex/Pi/Antigravity, from the MCP client name; set `CU_AGENT` for the CLI). |
| `a<N>` | your own windows | `open_app` runs the app inside the agent desk (nested sway). Its outputs are real windows on the user's screen, with your own seat: a glowing orange gliding cursor and your own keyboard. New desk windows never take the user's focus. Text targets fall back to OCR when there's no accessibility tree. |

Tools:
- `windows`: lists all three kinds.
- `open_app(command)`: starts a fresh instance in a private D-Bus session.
  `isolate=false` gives keyring and portals, but a single-instance app may then
  merge into the user's copy.
- `ui_tree(window)`: `[ref] role "name"` with values and states. Cheap (about
  80 ms), so prefer it to screenshots for reading.
- `act(window, steps)`: a batch of steps, then one screenshot (`screenshot=false`
  skips it). Steps:
  - `{click:T, button?, count?}`
  - `{type:"text", into?:T}`: a trailing `\n` submits.
  - `{set:T, text}`
  - `{select:T, option}`
  - `{key:"ctrl+s"}`
  - `{scroll:T|null, dy}`
  - `{hover:T}`
  - `{drag:[T,T]}`
  - `{focus:T}`
  - `{action:"name", on:T}`
  - `{wait:s}`

  `key`, `hover` and `drag` only work on `a<N>` windows and tabs.
- `browser(action, tab, url|code)`: `open`, `goto`, `back`, `forward`, `reload`
  and `close`. `text` reads the page cheaply (frames included), `eval` runs JS
  in the top page. Navigation returns
  the element list.
- `screenshot(window)`: one window, scaled to 1280 px or less.
  `window="desktop"` gives the whole screen; use it only when you need the
  overview.
- `close_app(a<N>|all)`: close your windows when done.

**Limits:**
- Chromium and Electron windows the user has open expose no accessibility tree
  (`toolkit-accessibility` is off on purpose, for performance). For those, open
  your own copy with `open_app`.
- Tab events are synthetic, so file pickers, clipboard and fullscreen won't work
  through a tab.
- Math answer boxes in tabs (MathQuill, MathLive, and editors with a hidden
  focus input, e.g. Pearson) appear as `math` elements in `ui_tree`.
  `{type:"\\frac{1}{2}", into:<math>}` writes LaTeX through the editor's API,
  or falls back to keystrokes.
- `borrow=true` takes the user's real cursor. Use it only if they explicitly ask.

Pieces: installed under `~/.local/share/tesseract/claude-cu` (or `/usr/share/tesseract/claude-cu`):
- `cu/` is Python. `cu/ocr.py` uses tesseract.
- `helper/desk-input` is the C seat helper.
- `extension/` is claude-eyes. `extension.js` is a thin, fixed D-Bus shell and
  all behaviour lives in `impl.js`. To apply edits, copy `impl.js` to
  `~/.local/share/gnome-shell/extensions/claude-eyes@local/` and run
  `gdbus call --session --dest org.claude.Eyes --object-path /org/claude/Eyes --method org.claude.Eyes.Reload`.
  No logout needed. New methods go through `Call(name, json_args)`. Only a change
  to `extension.js` (the interface) needs a logout.
- `firefox/` is the Firefox extension. **`page.js` hot-loads**: the native host
  pushes it to the extension when the file changes, so page-script edits apply on
  the next call with no re-signing. Only `background.js` or `manifest.json`
  changes need a signed release. The native host is `cu/ffhost.py`. Test with
  `npx web-ext run --source-dir firefox --arg=--headless --no-reload` against an
  `http://` page (`file://` tabs are refused).

**Speed.** The tools take about 50 ms; the model's round trips are the real cost.
- Put every known step into one `act` call, e.g. fill all fields and then click
  Submit.
- On tabs, `act` returns a text diff of what changed (new or updated elements, or
  the new page after a navigation). Don't follow it with `ui_tree` or a
  screenshot.
- Ask for `screenshot:true` only when layout or images matter.

## claude-eyes (older CLI, same extension)

`claude-eyes shot | shot-window <id> | windows | focus <id> | monitors | at x y |
pointer | move x y | click | type`. `move`/`click`/`type` use the user's **real**
cursor and keyboard, so use them only when the user asks for exactly that.

## claude-term: persistent background terminals

```
claude-term new <name> [dir] | run <name> <cmd> | keys <name> <keys..>
claude-term read <name> [lines] | list | kill <name> | watch <name>
```

## claude-browser: private headless Chromium

```
claude-browser start [--show] | stop | status | tabs | open <url> | goto <id> <url>
claude-browser text <id> | shot <id> [file] | eval <id> <js>
claude-browser click <id> <sel> | type <id> <sel> <text> | key <id> <key> | close <id>
```

It isn't signed in to the user's accounts (`start --show` once for a login). Hand
pages to the user with `firefox --new-tab <url>`. **Always run `claude-browser
stop` when finished.**

## claude-sudo: root commands

`claude-sudo "<reason>" <command...>` shows the user a password dialog; you never
see the password. Run root commands yourself this way. **Never tell the user to
type `sudo`.** If they cancel, don't retry: ask. For AUR builds:
`SUDO_ASKPASS=~/.local/bin/claude-sudo-askpass yay --sudoflags=-A ...`. Still ask
before anything destructive.

## Etiquette

- Before opening a new app, look at what's already open (`windows`). Use the open
  app through `act` when it has a tree.
- Be honest about guesses and failures. Verify with the screenshot that `act`
  returns.
