import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const SLIDE_OFFSET = 480;
const SHOW_TIME = 380;
const HIDE_TIME = 260;

// Stacking: when a new banner arrives, the old one is pushed down below it,
// lingers briefly, then slides away.
const STACK_GAP = 8;
const STACK_TIME = 320;
const LINGER_TIME = 1400;
const MAX_GHOSTS = 2;

const State = {HIDDEN: 0, SHOWING: 1, SHOWN: 2, HIDING: 3};
const URGENCY_CRITICAL = 3;

export default class SlideNotifications extends Extension {
    enable() {
        const tray = Main.messageTray;
        const bin = tray._bannerBin;
        this._tray = tray;
        this._orig = {
            update: tray._updateShowingNotification,
            hide: tray._hideNotification,
            align: tray.bannerAlignment,
        };

        tray.bannerAlignment = Clutter.ActorAlign.END;
        bin.margin_right = 14;
        bin.margin_top = 10;

        // Old banners live here, outside the tray, so hiding the tray doesn't hide them.
        const layer = new Clutter.Actor({reactive: false});
        tray.get_parent().insert_child_below(layer, tray);
        this._layer = layer;
        const ghosts = [];
        this._ghosts = ghosts;

        const dropGhost = ghost => {
            const i = ghosts.indexOf(ghost);
            if (i !== -1)
                ghosts.splice(i, 1);
            if (ghost._lingerId) {
                GLib.source_remove(ghost._lingerId);
                ghost._lingerId = 0;
            }
            ghost.remove_all_transitions();
            ghost.ease({
                translation_x: SLIDE_OFFSET,
                opacity: 0,
                duration: HIDE_TIME,
                mode: Clutter.AnimationMode.EASE_IN_CUBIC,
                onStopped: () => ghost.destroy(),
            });
        };

        const makeGhost = banner => {
            const [bx, by] = banner.get_transformed_position();
            const node = banner.get_theme_node();
            const ml = node.get_margin(St.Side.LEFT);
            const mt = node.get_margin(St.Side.TOP);

            // Same name as the tray's bin so the stylesheet still matches.
            const ghost = new St.Widget({
                name: 'notification-container',
                style: 'padding: 0; margin: 0;',
                layout_manager: new Clutter.BinLayout(),
                reactive: false,
            });
            banner.get_parent().remove_child(banner);
            banner.reactive = false;
            ghost.add_child(banner);
            layer.add_child(ghost);
            ghost.set_position(Math.round(bx - ml), Math.round(by - mt));
            ghost.set_pivot_point(0.5, 0);
            ghost._stackY = 0;

            ghosts.unshift(ghost);
            while (ghosts.length > MAX_GHOSTS)
                dropGhost(ghosts[ghosts.length - 1]);

            ghost._lingerId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, LINGER_TIME, () => {
                ghost._lingerId = 0;
                dropGhost(ghost);
                return GLib.SOURCE_REMOVE;
            });
        };

        // Push every lingering banner down to make room for one of `height`.
        const shiftGhosts = height => {
            ghosts.forEach((ghost, i) => {
                ghost._stackY += height + STACK_GAP;
                ghost.ease({
                    translation_y: ghost._stackY,
                    scale_x: 1 - 0.04 * (i + 1),
                    scale_y: 1 - 0.04 * (i + 1),
                    opacity: i === 0 ? 210 : 140,
                    duration: STACK_TIME,
                    mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
                });
            });
        };

        // The stock tray holds new notifications in the queue until the current
        // banner times out. When one is queued while a banner is up, retire the
        // current banner into the stack so the new one comes in right away.
        let queueLength = tray._notificationQueue.length;
        tray.connectObject('queue-changed', () => {
            const grew = tray._notificationQueue.length > queueLength;
            queueLength = tray._notificationQueue.length;
            if (!grew || tray._updatingState || tray._stackNext)
                return;
            const visible = tray._notificationState === State.SHOWN ||
                            tray._notificationState === State.SHOWING;
            if (!visible || !tray._notification || tray._notificationQueue.length === 0)
                return;
            if (bin.hover || tray._notification.urgency === URGENCY_CRITICAL)
                return;
            tray._stackNext = true;
            tray._expireNotification();
        }, this);

        tray._updateShowingNotification = function () {
            const fresh = this._notificationState === State.HIDDEN;
            // Let the stock code do sound, expansion and state, then swap its animation.
            this.constructor.prototype._updateShowingNotification.call(this);
            bin.remove_all_transitions();
            bin.y = 0;
            bin.scale_x = bin.scale_y = 1;
            if (fresh) {
                bin.translation_x = SLIDE_OFFSET;
                bin.opacity = 0;
                if (ghosts.length)
                    shiftGhosts(this._banner.height);
            }
            // A banner that's already up and just got updated eases from where it is
            // instead of sliding in again.
            bin.ease({
                translation_x: 0,
                opacity: 255,
                duration: SHOW_TIME,
                mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
                onComplete: () => {
                    this._notificationState = State.SHOWN;
                    this._showNotificationCompleted();
                    this._updateState();
                },
            });
        };

        tray._hideNotification = function (animate) {
            this._notificationFocusGrabber.ungrabFocus();
            this._banner.disconnectObject(this);
            this._resetNotificationLeftTimeout();
            bin.remove_all_transitions();

            if (this._stackNext) {
                this._stackNext = false;
                makeGhost(this._banner);
                // Stock teardown destroys this._banner; hand it a stand-in.
                this._banner = new St.Widget();
                bin.translation_x = 0;
                bin.opacity = 0;
                this._notificationState = State.HIDDEN;
                this._hideNotificationCompleted();
                // We're inside _updateState, which ignores re-entry; show the next one right after.
                GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
                    this._updateState();
                    return GLib.SOURCE_REMOVE;
                });
                return;
            }

            const duration = animate ? HIDE_TIME : 0;
            this._notificationState = State.HIDING;
            bin.ease({
                translation_x: SLIDE_OFFSET,
                opacity: 0,
                duration,
                mode: Clutter.AnimationMode.EASE_IN_CUBIC,
                onStopped: () => {
                    this._notificationState = State.HIDDEN;
                    this._hideNotificationCompleted();
                    this._updateState();
                },
            });
        };
    }

    disable() {
        const tray = this._tray;
        if (!tray)
            return;
        const bin = tray._bannerBin;
        tray.disconnectObject(this);
        tray._updateShowingNotification = this._orig.update;
        tray._hideNotification = this._orig.hide;
        tray.bannerAlignment = this._orig.align;
        tray._stackNext = false;
        bin.remove_all_transitions();
        bin.translation_x = 0;
        bin.margin_right = 0;
        bin.margin_top = 0;
        for (const ghost of this._ghosts) {
            if (ghost._lingerId)
                GLib.source_remove(ghost._lingerId);
        }
        this._layer.destroy();
        this._layer = null;
        this._ghosts = null;
        this._tray = null;
        this._orig = null;
    }
}
