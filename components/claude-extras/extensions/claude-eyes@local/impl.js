// claude-eyes implementation. Loaded by extension.js with a cache-busting
// query, so `Reload` picks up edits to this file without logging out.
//
// Everything here only *looks* at windows or draws on top of them: it never
// moves the user's pointer or takes their keyboard focus (except FocusWindow /
// MovePointer, the legacy explicit calls).
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Graphene from 'gi://Graphene';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

export const IMPL_VERSION = 3;

const OUT_DIR = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'claude-eyes']);
const OUT_PATH = GLib.build_filenamev([OUT_DIR, 'screen.png']);
const CURSOR_SIZE = 50;
const CURSOR_HOT = 11;
const HIDE_AFTER_MS = 2500;
const DESK_APP = 'wlroots'; // Claude's desk (nested sway) windows

const sleep = ms => new Promise(r => GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
    r();
    return GLib.SOURCE_REMOVE;
}));

function withTimeout(promise, ms, what) {
    let id = 0;
    const timer = new Promise((_, reject) => {
        id = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            id = 0;
            reject(new Error(`${what} timed out`));
            return GLib.SOURCE_REMOVE;
        });
    });
    return Promise.race([promise, timer]).finally(() => {
        if (id)
            GLib.source_remove(id);
    });
}

function compositeToStream(texture, x, y, w, h, scale, stream) {
    return new Promise((resolve, reject) => {
        Shell.Screenshot.composite_to_stream(texture, x, y, w, h, scale, null, 0, 0, 1, stream,
            (_o, res) => {
                try {
                    resolve(Shell.Screenshot.composite_to_stream_finish(res));
                } catch (e) {
                    reject(e);
                }
            });
    });
}

export class Impl {
    constructor(ext) {
        this._ext = ext;
        this._clones = new Map(); // desk window -> keep-alive clone
        this._signals = [];

        // Desk windows: never take the user's focus when they open, and keep
        // receiving frames even when covered (see _keepAlive).
        this._connect(global.display, 'window-created', (_d, w) => this._onWindowCreated(w));
        for (const a of global.get_window_actors())
            if (a.meta_window?.get_wm_class() === DESK_APP)
                this._keepAlive(a.meta_window);
    }

    destroy() {
        for (const [obj, id] of this._signals) {
            try {
                obj.disconnect(id);
            } catch {}
        }
        this._signals = [];
        for (const c of this._clones.values())
            c.destroy();
        this._clones.clear();
        if (this._hideId)
            GLib.source_remove(this._hideId);
        this._hideId = 0;
        this._cursor?.destroy();
        this._cursor = null;
    }

    _connect(obj, sig, fn) {
        this._signals.push([obj, obj.connect(sig, fn)]);
    }

    _findWindow(id) {
        return global.display.list_all_windows().find(w => BigInt(w.get_id()) === BigInt(id));
    }

    // --- desk windows ----------------------------------------------------------

    _onWindowCreated(w) {
        const prev = global.display.get_focus_window();
        // The Wayland app id can arrive after window-created: check on first focus.
        const focusId = w.connect('focus', () => {
            w.disconnect(focusId);
            if (w.get_wm_class() !== DESK_APP)
                return;
            if (prev && prev !== w && !prev.unmanaging)
                prev.focus(global.get_current_time());
        });
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, 3000, () => {
            try {
                w.disconnect(focusId);
            } catch {}
            return GLib.SOURCE_REMOVE;
        });
        const shownId = w.connect('shown', () => {
            w.disconnect(shownId);
            if (w.get_wm_class() === DESK_APP)
                this._keepAlive(w);
        });
    }

    // Mutter stops sending frame callbacks to a fully covered surface unless
    // the actor has a mapped clone. A 1 px, nearly transparent clone keeps the
    // nested compositor (and the apps inside it) rendering while covered, so
    // the agent can keep working in a window the user isn't looking at.
    _keepAlive(w) {
        if (this._clones.has(w))
            return;
        const actor = w.get_compositor_private();
        if (!actor)
            return;
        const clone = new Clutter.Clone({
            source: actor, reactive: false, width: 1, height: 1, x: 0, y: 0, opacity: 1,
        });
        Main.layoutManager.uiGroup.add_child(clone);
        this._clones.set(w, clone);
        const id = w.connect('unmanaged', () => {
            w.disconnect(id);
            this._clones.get(w)?.destroy();
            this._clones.delete(w);
        });
    }

    // --- the agent cursor -------------------------------------------------------

    _ensureCursor() {
        if (this._cursor)
            return this._cursor;
        const file = Gio.File.new_for_path(GLib.build_filenamev([this._ext.path, 'cursor.png']));
        this._cursor = new St.Icon({
            gicon: new Gio.FileIcon({file}), icon_size: CURSOR_SIZE, reactive: false, opacity: 0,
        });
        Main.layoutManager.uiGroup.add_child(this._cursor);
        return this._cursor;
    }

    _scheduleHide() {
        if (this._hideId)
            GLib.source_remove(this._hideId);
        this._hideId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HIDE_AFTER_MS, () => {
            this._hideId = 0;
            this._cursor?.ease({opacity: 0, duration: 400});
            return GLib.SOURCE_REMOVE;
        });
    }

    _glide(x, y) {
        const c = this._ensureCursor();
        Main.layoutManager.uiGroup.set_child_above_sibling(c, null);
        this._scheduleHide();
        const tx = x - CURSOR_HOT, ty = y - CURSOR_HOT;
        if (c.opacity === 0) {
            c.remove_all_transitions();
            c.set_position(tx, ty);
            c.ease({opacity: 255, duration: 120});
            return sleep(120);
        }
        const dist = Math.hypot(tx - c.x, ty - c.y);
        if (dist < 2)
            return Promise.resolve();
        const duration = Math.round(Math.min(420, 140 + dist * 0.22));
        return new Promise(resolve => c.ease({
            x: tx, y: ty, duration, mode: Clutter.AnimationMode.EASE_IN_OUT_CUBIC,
            onStopped: () => resolve(),
        }));
    }

    _ripple(x, y) {
        const r = new St.Widget({
            reactive: false,
            style: 'border-radius: 22px; border: 3px solid rgba(255,150,90,0.95);' +
                   'background-color: rgba(255,140,70,0.18);',
            width: 44, height: 44, x: x - 22, y: y - 22,
            pivot_point: new Graphene.Point({x: 0.5, y: 0.5}),
            scale_x: 0.3, scale_y: 0.3,
        });
        Main.layoutManager.uiGroup.add_child(r);
        r.ease({
            scale_x: 1.25, scale_y: 1.25, opacity: 0, duration: 380,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD, onStopped: () => r.destroy(),
        });
    }

    async AgentCursor(x, y, ripple) {
        await this._glide(x, y);
        if (ripple)
            this._ripple(x, y);
        return true;
    }

    // --- capture ----------------------------------------------------------------

    async Screenshot() {
        GLib.mkdir_with_parents(OUT_DIR, 0o700);
        const stream = Gio.File.new_for_path(OUT_PATH).replace(null, false, Gio.FileCreateFlags.NONE, null);
        try {
            await withTimeout(new Promise((resolve, reject) => {
                new Shell.Screenshot().screenshot(false, stream, (o, res) => {
                    try {
                        resolve(o.screenshot_finish(res));
                    } catch (e) {
                        reject(e);
                    }
                });
            }), 8000, 'screenshot');
        } finally {
            stream.close(null);
        }
        return OUT_PATH;
    }

    async CaptureWindow(id, scale) {
        const w = this._findWindow(id);
        if (!w)
            throw new Error(`no window ${id}`);
        const actor = w.get_compositor_private();
        if (!actor)
            throw new Error('window has no actor (closing?)');
        const texture = actor.paint_to_content(null)?.get_texture();
        if (!texture)
            throw new Error('window has no contents yet');
        // The texture covers the buffer; the frame rect can extend past it
        // (client-side titlebars in subsurfaces), so clamp to the texture.
        const fr = w.get_frame_rect();
        const br = w.get_buffer_rect();
        const k = texture.get_width() / Math.max(1, br.width);
        const tw = texture.get_width(), th = texture.get_height();
        const x0 = Math.max(0, Math.round((fr.x - br.x) * k));
        const y0 = Math.max(0, Math.round((fr.y - br.y) * k));
        const x1 = Math.min(tw, Math.round((fr.x + fr.width - br.x) * k));
        const y1 = Math.min(th, Math.round((fr.y + fr.height - br.y) * k));
        if (x1 - x0 < 1 || y1 - y0 < 1)
            throw new Error('window has no visible area');
        GLib.mkdir_with_parents(OUT_DIR, 0o700);
        const path = GLib.build_filenamev([OUT_DIR, `window-${id}.png`]);
        const stream = Gio.File.new_for_path(path).replace(null, false, Gio.FileCreateFlags.NONE, null);
        try {
            await withTimeout(compositeToStream(texture, x0, y0, x1 - x0, y1 - y0,
                (scale > 0 ? scale : 1) / k, stream), 5000, 'window capture');
        } finally {
            stream.close(null);
        }
        return path;
    }

    // --- windows ----------------------------------------------------------------

    ListWindows() {
        const focus = global.display.get_focus_window();
        return JSON.stringify(global.display.list_all_windows()
            .filter(w => w.get_window_type() === Meta.WindowType.NORMAL)
            .map(w => {
                const r = w.get_frame_rect();
                return {
                    id: String(w.get_id()), title: w.get_title(), app: w.get_wm_class(),
                    pid: w.get_pid(), x: r.x, y: r.y, width: r.width, height: r.height,
                    monitor: w.get_monitor(), minimized: w.minimized,
                    focused: focus !== null && w === focus,
                };
            }));
    }

    FocusWindow(id) {
        const w = this._findWindow(id);
        if (!w)
            return false;
        if (w.minimized)
            w.unminimize();
        Main.activateWindow(w);
        return true;
    }

    WindowAt(x, y) {
        const actors = global.get_window_actors();
        for (let i = actors.length - 1; i >= 0; i--) {
            const w = actors[i].meta_window;
            if (w.minimized || w.get_window_type() !== Meta.WindowType.NORMAL)
                continue;
            const r = w.get_frame_rect();
            if (x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
                return JSON.stringify({id: String(w.get_id()), title: w.get_title(), app: w.get_wm_class()});
        }
        return 'null';
    }

    Monitors() {
        const d = global.display;
        const out = [];
        for (let i = 0; i < d.get_n_monitors(); i++) {
            const g = d.get_monitor_geometry(i);
            out.push({
                index: i, x: g.x, y: g.y, width: g.width, height: g.height,
                scale: d.get_monitor_scale(i), primary: i === d.get_primary_monitor(),
            });
        }
        return JSON.stringify(out);
    }

    MovePointer(x, y) {
        const ctx = global.stage.context ?? global.context;
        ctx.get_backend().get_default_seat().warp_pointer(x, y);
        return true;
    }

    PointerPosition() {
        const [x, y] = global.get_pointer();
        return JSON.stringify({x, y});
    }

    // Generic entry point for methods added after the D-Bus interface was fixed.
    async Call(name, args) {
        const fn = this[name];
        if (typeof fn !== 'function' || name.startsWith('_') || name === 'Call')
            throw new Error(`no method ${name}`);
        return JSON.stringify(await fn.apply(this, args) ?? null);
    }

    Status() {
        return {impl: IMPL_VERSION, keepAlive: this._clones.size};
    }
}
