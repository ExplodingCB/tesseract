// Shell side of Widgets.
//
// The widgets themselves are drawn by a separate native process (src/, built
// to target/release/widgets-host): one transparent window, on the primary
// monitor only. Widgets and icons never live on other monitors, and the host
// keeps their saved cells when a monitor goes away or changes size.
// Wayland gives a normal client no way to say "I am the desktop", so this
// extension launches the host as a trusted
// Wayland client and, for each of its windows:
//   - turns it into a DESKTOP-type window (sticky, no taskbar/overview/alt-tab),
//   - pins it to the primary monitor's work area (and puts it back there when
//     monitors are plugged, unplugged, rearranged or change resolution),
//   - keeps it stacked just above Desktop Icons NG's window, so icons sit
//     underneath the widgets and everything else sits on top.
// It also tells the host which monitors exist and whether the desktop has
// focus, which drives the macOS-style dimming when an app is in front.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const OBJECT_PATH = '/org/local/Widgets';
const IFACE = `
<node>
  <interface name="org.local.Widgets">
    <method name="GetState">
      <arg type="s" direction="out" name="json"/>
    </method>
    <method name="SetEditing">
      <arg type="b" direction="in" name="editing"/>
    </method>
    <signal name="StateChanged">
      <arg type="s" name="json"/>
    </signal>
  </interface>
</node>`;

// The host's desk windows are titled "Widgets <n>"; all of them belong on the
// primary monitor (n is only the index it was built for, which can be stale
// for a moment after the monitors change).
const TITLE_PREFIX = 'Widgets ';

export default class WidgetsExtension extends Extension {
    enable() {
        this._windows = new Set();
        this._owned = new Set();
        this._editing = false;
        this._faded = [];
        this._client = null;
        this._proc = null;
        this._cancel = null;
        this._crashes = [];

        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, OBJECT_PATH);

        if (Main.layoutManager._startingUp)
            Main.layoutManager.connectObject('startup-complete', () => this._start(), this);
        else
            this._start();
    }

    disable() {
        // First, so the timers it queues are cleared below.
        this.SetEditing(false);
        Main.layoutManager.disconnectObject(this);
        Main.overview.disconnectObject(this);
        global.display.disconnectObject(this);
        for (const id of [this._relaunchId, this._restackId, this._stateId, this._placeId]) {
            if (id)
                GLib.source_remove(id);
        }
        this._relaunchId = this._restackId = this._stateId = this._placeId = 0;

        this._stopHost();
        for (const win of this._owned)
            win.disconnectObject(this);
        this._owned.clear();
        this._windows.clear();

        this._dbus?.unexport();
        this._dbus = null;
    }

    _start() {
        Main.layoutManager.disconnectObject(this);
        // GNOME opens the overview at login when nothing else claims the
        // desktop; we are the desktop now.
        Main.overview.hide();
        global.display.connectObject(
            'window-created', (_d, win) => this._maybeManage(win),
            'restacked', () => this._queueRestack(),
            'notify::focus-window', () => this._focusChanged(),
            'workareas-changed', () => this._layoutChanged(),
            this);
        Main.layoutManager.connectObject('monitors-changed', () => this._layoutChanged(), this);
        Main.overview.connectObject('showing', () => this.SetEditing(false), this);
        this._launchHost();
    }

    // D-Bus ------------------------------------------------------------------

    GetState() {
        return JSON.stringify(this._state());
    }

    _state() {
        const ws = global.workspace_manager.get_active_workspace();
        const monitors = Main.layoutManager.monitors.map((m, index) => {
            const area = ws.get_work_area_for_monitor(index);
            return {
                index,
                x: area.x, y: area.y, width: area.width, height: area.height,
                geometry: {x: m.x, y: m.y, width: m.width, height: m.height},
                scale: m.geometry_scale,
                primary: index === Main.layoutManager.primaryIndex,
            };
        });
        const focus = global.display.focus_window;
        const desktopActive = !focus || this._windows.has(focus) ||
            focus.get_window_type() === Meta.WindowType.DESKTOP;
        return {monitors, desktopActive, editing: this._editing};
    }

    // Edit mode: like macOS, app windows get out of the way while widgets are
    // being arranged. The desk windows move up to the dock layer (above apps,
    // still out of the taskbar) and every visible app window fades out.
    SetEditing(editing) {
        if (editing === this._editing)
            return;
        this._editing = editing;
        if (editing) {
            this._editingSince = GLib.get_monotonic_time();
            for (const actor of global.get_window_actors()) {
                const w = actor.meta_window;
                if (this._windows.has(w) || !actor.visible || w.minimized ||
                    w.get_window_type() === Meta.WindowType.DESKTOP)
                    continue;
                this._faded.push(actor);
                // A window closed mid-edit must not be touched afterwards.
                actor.connectObject('destroy', () => {
                    this._faded = this._faded.filter(a => a !== actor);
                }, this);
                actor.ease({opacity: 0, duration: 220, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            }
            for (const win of this._windows) {
                win.set_type(Meta.WindowType.DOCK);
                win.raise();
            }
            const primary = [...this._windows].find(w => w.get_monitor() === Main.layoutManager.primaryIndex);
            primary?.activate(global.get_current_time());
        } else {
            for (const win of this._windows)
                win.set_type(Meta.WindowType.DESKTOP);
            for (const actor of this._faded) {
                actor.disconnectObject(this);
                actor.ease({opacity: 255, duration: 220, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            }
            this._faded = [];
            this._queueRestack();
        }
        this._queueState();
    }

    _focusChanged() {
        // Switching to an app (alt-tab, a new window) leaves edit mode. Ignore
        // the focus shuffle right after entering it.
        const focus = global.display.focus_window;
        if (this._editing && focus && !this._windows.has(focus) &&
            focus.get_window_type() !== Meta.WindowType.DESKTOP &&
            GLib.get_monotonic_time() - this._editingSince > 600e3)
            this.SetEditing(false);
        this._queueState();
    }

    _queueState() {
        // Focus flips through null while switching windows; coalesce so the
        // widgets don't flash between dimmed and lit.
        if (this._stateId)
            GLib.source_remove(this._stateId);
        this._stateId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 120, () => {
            this._stateId = 0;
            const json = JSON.stringify(this._state());
            if (json !== this._lastState) {
                this._lastState = json;
                this._dbus?.emit_signal('StateChanged', new GLib.Variant('(s)', [json]));
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    // Monitors flicker while being plugged, unplugged or rearranged, so both
    // the state signal and the placement trail the last event.
    _layoutChanged() {
        this._queueState();
        this._queuePlace(400);
        // Mutter may have shuffled the desk window while a monitor went away.
        this._queueRestack();
    }

    // Host process -----------------------------------------------------------

    _launchHost() {
        this._relaunchId = 0;
        const launcher = new Gio.SubprocessLauncher({
            flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_MERGE,
        });
        launcher.set_cwd(GLib.get_home_dir());
        // The host refuses to start without this, so launching it from a
        // terminal can't create stray unmanaged windows.
        launcher.setenv('WIDGETS_MANAGED', '1', true);
        const argv = [GLib.build_filenamev([this.path, 'target', 'release', 'widgets-host'])];
        try {
            this._client = Meta.WaylandClient.new_subprocess(global.context, launcher, argv);
            this._proc = this._client.get_subprocess();
        } catch (e) {
            console.error(`Widgets: failed to launch host: ${e.message}`);
            this._scheduleRelaunch(5000);
            return;
        } finally {
            launcher.close();
        }

        this._cancel = new Gio.Cancellable();
        this._pipeOutput(Gio.DataInputStream.new(this._proc.get_stdout_pipe()), this._cancel);
        const proc = this._proc;
        const started = GLib.get_monotonic_time();
        proc.wait_async(null, () => {
            if (proc !== this._proc)
                return;
            this.SetEditing(false);
            this._proc = this._client = null;
            // Back off if the host keeps dying right after launch.
            const now = GLib.get_monotonic_time();
            this._crashes = this._crashes.filter(t => now - t < 60e6);
            if (now - started < 10e6)
                this._crashes.push(now);
            if (this._crashes.length >= 5) {
                console.error('Widgets: host crashed 5 times in a minute; giving up until re-enabled');
                return;
            }
            this._scheduleRelaunch(this._crashes.length ? 2000 * this._crashes.length : 200);
        });
    }

    _scheduleRelaunch(ms) {
        this._relaunchId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._launchHost();
            return GLib.SOURCE_REMOVE;
        });
    }

    _pipeOutput(stream, cancel) {
        stream.read_line_async(GLib.PRIORITY_LOW, cancel, (s, res) => {
            try {
                const [line] = s.read_line_finish_utf8(res);
                if (line === null)
                    return;
                console.log(`Widgets host: ${line}`);
            } catch {
                return;
            }
            this._pipeOutput(stream, cancel);
        });
    }

    _stopHost() {
        this._cancel?.cancel();
        this._cancel = null;
        const proc = this._proc;
        this._proc = this._client = null;
        proc?.send_signal(15);
    }

    // Window management ------------------------------------------------------

    _maybeManage(win) {
        if (!this._client)
            return;
        try {
            if (!this._client.owns_window(win))
                return;
        } catch {
            return;
        }
        // Only the per-monitor desk windows become part of the desktop; anything
        // else the host opens (the web inspector while debugging) stays normal.
        this._owned.add(win);
        const adopt = () => {
            if (this._windows.has(win) || !win.get_title()?.startsWith(TITLE_PREFIX))
                return;
            this._windows.add(win);
            win.set_type(this._editing ? Meta.WindowType.DOCK : Meta.WindowType.DESKTOP);
            this._queuePlace();
            this._queueRestack();
        };
        win.connectObject(
            'notify::title', adopt,
            'unmanaged', () => {
                win.disconnectObject(this);
                this._owned.delete(win);
                this._windows.delete(win);
            },
            this);
        adopt();
    }

    _queuePlace(delay = 250) {
        if (this._placeId) {
            if (delay <= 250)
                return;
            GLib.source_remove(this._placeId);
        }
        // A freshly mapped Wayland window ignores moves until its first
        // configure round-trip, hence the short delay (DING does the same).
        this._placeId = GLib.timeout_add(GLib.PRIORITY_LOW, delay, () => {
            this._placeId = 0;
            const {monitors} = this._state();
            const m = monitors.find(mon => mon.primary) ?? monitors[0];
            if (!m)
                return GLib.SOURCE_REMOVE;
            for (const win of this._windows) {
                // Re-apply the type: it can be lost if Mutter re-created the
                // window's state while the monitors were changing.
                const type = this._editing ? Meta.WindowType.DOCK : Meta.WindowType.DESKTOP;
                if (win.get_window_type() !== type)
                    win.set_type(type);
                win.move_frame(true, m.x, m.y);
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    _queueRestack() {
        if (this._restackId || !this._windows.size)
            return;
        this._restackId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._restackId = 0;
            // Keep every widget window above every other desktop window
            // (Desktop Icons NG). Clicking the icons' window raises it within
            // the desktop layer; this puts us back on top of it.
            const desktops = global.get_window_actors()
                .map(a => a.meta_window)
                .filter(w => w.get_window_type() === Meta.WindowType.DESKTOP);
            const lowestOurs = desktops.findIndex(w => this._windows.has(w));
            const highestOther = desktops.findLastIndex(w => !this._windows.has(w));
            if (lowestOurs !== -1 && highestOther > lowestOurs) {
                for (const win of desktops.filter(w => this._windows.has(w)))
                    win.raise();
            }
            return GLib.SOURCE_REMOVE;
        });
    }
}
