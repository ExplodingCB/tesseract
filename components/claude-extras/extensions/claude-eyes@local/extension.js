import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

Gio._promisify(Shell.Screenshot.prototype, 'screenshot', 'screenshot_finish');

const BUS_NAME = 'org.claude.Eyes';
const OBJECT_PATH = '/org/claude/Eyes';
const IFACE = `
<node>
  <interface name="${BUS_NAME}">
    <method name="Screenshot">
      <arg type="s" direction="out" name="path"/>
    </method>
    <method name="ListWindows">
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="FocusWindow">
      <arg type="t" direction="in" name="id"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="WindowAt">
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="Monitors">
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="MovePointer">
      <arg type="i" direction="in" name="x"/>
      <arg type="i" direction="in" name="y"/>
      <arg type="b" direction="out" name="ok"/>
    </method>
    <method name="PointerPosition">
      <arg type="s" direction="out" name="json"/>
    </method>
  </interface>
</node>`;

// The screenshot path is fixed so a caller can never choose where the shell
// writes; it always lands in the user's runtime dir.
const OUT_DIR = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'claude-eyes']);
const OUT_PATH = GLib.build_filenamev([OUT_DIR, 'screen.png']);

export default class ClaudeEyes extends Extension {
    enable() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, OBJECT_PATH);
        this._nameId = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        if (this._nameId) {
            Gio.bus_unown_name(this._nameId);
            this._nameId = 0;
        }
        this._dbus?.unexport();
        this._dbus = null;
    }

    async _capture() {
        GLib.mkdir_with_parents(OUT_DIR, 0o700);
        const file = Gio.File.new_for_path(OUT_PATH);
        const stream = file.replace(null, false, Gio.FileCreateFlags.NONE, null);
        try {
            await new Shell.Screenshot().screenshot(false, stream);
        } finally {
            stream.close(null);
        }
        return OUT_PATH;
    }

    _seat() {
        const ctx = global.stage.context ?? global.context;
        return ctx.get_backend().get_default_seat();
    }

    _findWindow(id) {
        return global.display.list_all_windows().find(w => BigInt(w.get_id()) === BigInt(id));
    }

    ScreenshotAsync(_params, invocation) {
        this._capture()
            .then(path => invocation.return_value(new GLib.Variant('(s)', [path])))
            .catch(e => invocation.return_dbus_error(`${BUS_NAME}.Error`, String(e)));
    }

    ListWindows() {
        const focus = global.display.get_focus_window();
        const wins = global.display.list_all_windows()
            .filter(w => w.get_window_type() === Meta.WindowType.NORMAL)
            .map(w => {
                const r = w.get_frame_rect();
                return {
                    id: String(w.get_id()),
                    title: w.get_title(),
                    app: w.get_wm_class(),
                    x: r.x, y: r.y, width: r.width, height: r.height,
                    monitor: w.get_monitor(),
                    minimized: w.minimized,
                    focused: focus !== null && w === focus,
                };
            });
        return JSON.stringify(wins);
    }

    FocusWindow(id) {
        const w = this._findWindow(id);
        if (!w)
            return false;
        if (w.minimized)
            w.unminimize();
        // Main.activateWindow goes through the shell's own path, which is not
        // subject to focus-stealing prevention the way a bare activate() is.
        Main.activateWindow(w);
        return true;
    }

    // Topmost normal window containing the desktop point, or null.
    WindowAt(x, y) {
        const actors = global.get_window_actors();
        for (let i = actors.length - 1; i >= 0; i--) {
            const w = actors[i].meta_window;
            if (w.minimized || w.get_window_type() !== Meta.WindowType.NORMAL)
                continue;
            const r = w.get_frame_rect();
            if (x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height) {
                return JSON.stringify({
                    id: String(w.get_id()), title: w.get_title(), app: w.get_wm_class(),
                });
            }
        }
        return 'null';
    }

    Monitors() {
        const d = global.display;
        const out = [];
        for (let i = 0; i < d.get_n_monitors(); i++) {
            const g = d.get_monitor_geometry(i);
            out.push({
                index: i,
                x: g.x, y: g.y, width: g.width, height: g.height,
                scale: d.get_monitor_scale(i),
                primary: i === d.get_primary_monitor(),
            });
        }
        return JSON.stringify(out);
    }

    MovePointer(x, y) {
        this._seat().warp_pointer(x, y);
        return true;
    }

    PointerPosition() {
        const [x, y] = global.get_pointer();
        return JSON.stringify({x, y});
    }
}
