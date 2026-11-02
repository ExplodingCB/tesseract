import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

export default class ClaudeLauncher extends Extension {
    enable() {
        this._button = new PanelMenu.Button(0.0, 'Claude Launcher', true);
        this._button.add_child(new St.Label({
            text: '✻ Claude',
            y_align: 2, // Clutter.ActorAlign.CENTER
            style_class: 'panel-button',
        }));
        this._button.connect('button-press-event', () => {
            // Launch via the desktop entry so the window gets app-id claude-code
            // and shows up as "Claude Code" with its own icon (if you made that file).
            const app = Gio.DesktopAppInfo.new('claude-code.desktop');
            if (app) {
                app.launch([], global.create_app_launch_context(0, -1));
            } else {
                // No claude-code.desktop installed: open Claude Code in the
                // default terminal, in the home directory.
                GLib.spawn_async(GLib.get_home_dir(), [
                    'xdg-terminal-exec', 'claude',
                ], null, GLib.SpawnFlags.SEARCH_PATH, null);
            }
            return true;
        });
        Main.panel.addToStatusArea('claude-launcher', this._button, 0, 'left');
    }

    disable() {
        this._button?.destroy();
        this._button = null;
    }
}
