// claude-eyes: lets local agent tools (any agent, via claude-cu) see windows
// and show a glowing agent cursor, without ever taking the user's pointer or
// keyboard focus. Also keeps the agent desk's windows from stealing focus and
// rendering while covered.
//
// This file is a thin, stable D-Bus shell. All behaviour lives in impl.js,
// which `Reload` re-imports (cache-busted), so changing it needs no logout.
// Only edit this file if the D-Bus interface itself must change.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'org.claude.Eyes';
const OBJECT_PATH = '/org/claude/Eyes';
const SHELL_VERSION = 3;

// method -> [in signature, out signature]
const METHODS = {
    Screenshot: ['', 's'],
    CaptureWindow: ['td', 's'],
    ListWindows: ['', 's'],
    FocusWindow: ['t', 'b'],
    WindowAt: ['ii', 's'],
    Monitors: ['', 's'],
    MovePointer: ['ii', 'b'],
    PointerPosition: ['', 's'],
    AgentCursor: ['iib', 'b'],
    Call: ['ss', 's'],
};

function ifaceXml() {
    let xml = `<node><interface name="${BUS_NAME}">`;
    for (const [name, [ins, out]] of Object.entries(METHODS)) {
        xml += `<method name="${name}">`;
        for (const [i, c] of [...ins].entries())
            xml += `<arg type="${c}" direction="in" name="a${i}"/>`;
        xml += `<arg type="${out}" direction="out" name="result"/></method>`;
    }
    xml += '<method name="Version"><arg type="u" direction="out" name="version"/></method>';
    xml += '<method name="Reload"><arg type="s" direction="out" name="status"/></method>';
    return `${xml}</interface></node>`;
}

export default class ClaudeEyes extends Extension {
    enable() {
        this._impl = null;
        this._loading = this._load().catch(e => logError(e, 'claude-eyes: impl failed to load'));
        this._dbus = Gio.DBusExportedObject.wrapJSObject(ifaceXml(), this);
        for (const [name, [, out]] of Object.entries(METHODS)) {
            this[`${name}Async`] = (params, invocation) => {
                this._run(name, params)
                    .then(v => invocation.return_value(new GLib.Variant(`(${out})`, [v])))
                    .catch(e => invocation.return_dbus_error(`${BUS_NAME}.Error`, String(e?.message ?? e)));
            };
        }
        this._dbus.export(Gio.DBus.session, OBJECT_PATH);
        this._nameId = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        if (this._nameId)
            Gio.bus_unown_name(this._nameId);
        this._nameId = 0;
        this._dbus?.unexport();
        this._dbus = null;
        this._impl?.destroy();
        this._impl = null;
    }

    async _load() {
        const url = `${GLib.filename_to_uri(GLib.build_filenamev([this.path, 'impl.js']), null)}?t=${Date.now()}`;
        const mod = await import(url);
        const next = new mod.Impl(this);
        this._impl?.destroy();
        this._impl = next;
        return mod.IMPL_VERSION;
    }

    async _run(name, params) {
        await this._loading;
        if (!this._impl)
            throw new Error('implementation failed to load; call Reload');
        if (name === 'Call')
            return this._impl.Call(params[0], JSON.parse(params[1] || '[]'));
        return await this._impl[name](...params);
    }

    Version() {
        return 2; // API level the clients check (2 = CaptureWindow/AgentCursor)
    }

    ReloadAsync(_params, invocation) {
        this._loading = this._load();
        this._loading
            .then(v => invocation.return_value(new GLib.Variant('(s)', [`impl ${v}, shell ${SHELL_VERSION}`])))
            .catch(e => {
                logError(e, 'claude-eyes: impl reload failed');
                invocation.return_dbus_error(`${BUS_NAME}.Error`, String(e?.message ?? e));
            });
    }
}
