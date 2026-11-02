import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

Gio._promisify(Gio.Subprocess.prototype, 'communicate_utf8_async');

// Omarchy's collector: prints one JSON record with the OAuth rate limits.
const COLLECTOR = '/usr/share/omarchy/bin/omarchy-agent-usage-claude';
const REFRESH_SECONDS = 120;
const BAR_WIDTH = 240;

// Claude orange for normal usage; yellow and red as it climbs.
const COLOR_OK = '#d97757';
const COLOR_WARN = '#f0c674';
const COLOR_HOT = '#f7768e';

function colorFor(p) {
    if (p >= 0.9)
        return COLOR_HOT;
    if (p >= 0.75)
        return COLOR_WARN;
    return COLOR_OK;
}

function pct(p) {
    return `${Math.round(p * 100)}%`;
}

function countdown(iso) {
    const ms = Date.parse(iso) - Date.now();
    if (Number.isNaN(ms))
        return '';
    if (ms <= 0)
        return 'Reset';
    const mins = Math.round(ms / 60000);
    const d = Math.floor(mins / 1440), h = Math.floor(mins % 1440 / 60), m = mins % 60;
    if (d > 0)
        return `Resets in ${d}d ${h}h`;
    if (h > 0)
        return `Resets in ${h}h ${m}m`;
    return `Resets in ${m}m`;
}

// A limit window expired since the last fetch counts as unused, like Omarchy's panel.
function effectivePercent(limit) {
    const reset = Date.parse(limit.resetsAt);
    if (!Number.isNaN(reset) && reset <= Date.now())
        return 0;
    return Math.max(0, Number(limit.percent) || 0);
}

const LimitItem = GObject.registerClass(
class LimitItem extends PopupMenu.PopupBaseMenuItem {
    _init(limit) {
        super._init({reactive: false, can_focus: false});
        const p = effectivePercent(limit);
        const box = new St.BoxLayout({orientation: Clutter.Orientation.VERTICAL, x_expand: true, style: 'spacing: 4px;'});

        const row = new St.BoxLayout({x_expand: true});
        row.add_child(new St.Label({text: limit.title || limit.label, x_expand: true}));
        row.add_child(new St.Label({text: pct(p), style: `font-weight: bold; color: ${colorFor(p)};`}));
        box.add_child(row);

        const track = new St.Widget({
            width: BAR_WIDTH, height: 6,
            style: 'background-color: rgba(255,255,255,0.12); border-radius: 3px;',
        });
        track.add_child(new St.Widget({
            width: Math.max(p > 0 ? 6 : 0, Math.round(BAR_WIDTH * Math.min(p, 1))), height: 6,
            style: `background-color: ${colorFor(p)}; border-radius: 3px;`,
        }));
        box.add_child(track);

        box.add_child(new St.Label({text: countdown(limit.resetsAt), style: 'font-size: smaller; color: #9aa5ce;'}));
        this.add_child(box);
    }
});

const UsageIndicator = GObject.registerClass(
class UsageIndicator extends PanelMenu.Button {
    _init(path) {
        super._init(0.5, 'Claude Usage');
        const box = new St.BoxLayout({y_align: Clutter.ActorAlign.CENTER, style: 'spacing: 6px;'});
        box.add_child(new St.Icon({
            gicon: Gio.FileIcon.new(Gio.File.new_for_path(`${path}/clawd.svg`)),
            icon_size: 18,
            y_align: Clutter.ActorAlign.CENTER,
        }));
        this._label = new St.Label({text: '…', y_align: Clutter.ActorAlign.CENTER});
        box.add_child(this._label);
        this.add_child(box);
        this._data = null;
        this._error = null;
        this._busy = false;
        this._lastFetch = 0;

        this.menu.connect('open-state-changed', (_m, open) => {
            if (open && Date.now() - this._lastFetch > 30000)
                this._refresh();
        });
        this._rebuildMenu();
        this._refresh();
        this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, REFRESH_SECONDS, () => {
            this._refresh();
            return GLib.SOURCE_CONTINUE;
        });
    }

    async _refresh() {
        if (this._busy)
            return;
        this._busy = true;
        try {
            const proc = Gio.Subprocess.new([COLLECTOR, '--limits-only'],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE);
            const [stdout] = await proc.communicate_utf8_async(null, null);
            const data = JSON.parse(stdout);
            if (!Array.isArray(data.limits) || data.limits.length === 0)
                throw new Error(data.authHelpText || 'No limit data');
            this._data = data;
            this._error = null;
        } catch (e) {
            this._error = e.message;
        } finally {
            this._busy = false;
            this._lastFetch = Date.now();
        }
        try {
            if (this._label)
                this._update();
        } catch (e) {
            console.error(`claude-usage: ${e}\n${e.stack}`);
        }
    }

    _limit(prefix) {
        return this._data?.limits.find(l => l.label.startsWith(prefix));
    }

    _update() {
        const session = this._limit('Session');
        const weekly = this._limit('Weekly');
        if (!session && !weekly) {
            this._label.text = '–';
            this._label.style = '';
        } else {
            const parts = [session, weekly].filter(Boolean).map(effectivePercent);
            this._label.text = parts.map(pct).join(' · ');
            this._label.style = `color: ${colorFor(Math.max(...parts))};`;
        }
        this._rebuildMenu();
    }

    _rebuildMenu() {
        this.menu.removeAll();
        const tier = this._data?.tierLabel ? ` · ${this._data.tierLabel}` : '';
        const header = new PopupMenu.PopupMenuItem(`Claude usage${tier}`, {reactive: false});
        header.label.style = 'font-weight: bold;';
        this.menu.addMenuItem(header);

        if (this._error && !this._data)
            this.menu.addMenuItem(new PopupMenu.PopupMenuItem(this._error, {reactive: false}));
        for (const limit of this._data?.limits ?? [])
            this.menu.addMenuItem(new LimitItem(limit));

        this.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        if (this._data?.todayPrompts !== undefined) {
            this.menu.addMenuItem(new PopupMenu.PopupMenuItem(
                `Today: ${this._data.todayPrompts} prompts · ${this._data.todaySessions} sessions`,
                {reactive: false}));
        }
        const refresh = new PopupMenu.PopupMenuItem(this._busy ? 'Refreshing…' : 'Refresh now');
        refresh.connect('activate', () => this._refresh());
        this.menu.addMenuItem(refresh);
    }

    destroy() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = null;
        this._label = null;
        super.destroy();
    }
});

export default class ClaudeUsage extends Extension {
    enable() {
        this._indicator = new UsageIndicator(this.path);
        Main.panel.addToStatusArea(this.uuid, this._indicator, 0, 'right');
        // Sit right after the Vitals readouts, ahead of the tray icons.
        this._idle = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._idle = 0;
            const vitals = Main.panel.statusArea['vitalsMenu']?.container;
            const box = Main.panel._rightBox;
            if (vitals && this._indicator && vitals.get_parent() === box)
                box.set_child_above_sibling(this._indicator.container, vitals);
            return GLib.SOURCE_REMOVE;
        });
    }

    disable() {
        if (this._idle)
            GLib.source_remove(this._idle);
        this._idle = 0;
        this._indicator?.destroy();
        this._indicator = null;
    }
}
