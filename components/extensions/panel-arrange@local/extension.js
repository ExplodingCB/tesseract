import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const BOX_NAMES = ['left', 'center', 'right'];

const HOLD_MS = 300;          // press-and-hold time to pick an item up
const HOLD_SLOP = 8;          // px the pointer may wander during the hold
const SUPER_SLOP = 4;         // px of movement that starts a Super+drag
const APPLY_DELAY_MS = 150;   // debounce for re-applying the saved order
const SHIFT_MS = 160;         // neighbours sliding to make room
const DROP_MS = 160;          // dropped item settling into its slot
const LIFT_SCALE = 1.06;
const LIFT_OPACITY = 225;

export default class PanelArrange extends Extension {
    enable() {
        this._settings = this.getSettings();
        this._boxes = {
            left: Main.panel._leftBox,
            center: Main.panel._centerBox,
            right: Main.panel._rightBox,
        };
        this._boxSet = new Set(Object.values(this._boxes));
        this._applying = false;
        this._applyId = 0;
        this._pending = null;
        this._drag = null;
        this._swallowRelease = false;

        for (const box of this._boxSet) {
            box.connectObject(
                'child-added', () => this._queueApply(),
                'child-removed', () => this._queueApply(),
                this);
        }
        global.stage.connectObject(
            'captured-event', (_stage, event) => this._onCapturedEvent(event),
            this);

        // Items from extensions that were enabled before us are already
        // here; later ones arrive through child-added.
        this._applyLayout();
    }

    disable() {
        this._cancelPending();
        if (this._drag)
            this._endDrag(false, true);
        if (this._applyId) {
            GLib.source_remove(this._applyId);
            this._applyId = 0;
        }
        global.stage.disconnectObject(this);
        for (const box of this._boxSet ?? [])
            box.disconnectObject(this);

        this._boxes = null;
        this._boxSet = null;
        this._settings = null;
    }

    // ---- keys ------------------------------------------------------------

    // Current panel contents: per box, an ordered list of {key, actor}.
    // Keys are statusArea role names; role-less children fall back to
    // constructor name + accessible name. Duplicates get a #n suffix.
    _collect() {
        const roleOf = new Map();
        for (const [role, indicator] of Object.entries(Main.panel.statusArea)) {
            if (indicator?.container)
                roleOf.set(indicator.container, role);
        }

        const seen = new Map();
        const result = {};
        for (const name of BOX_NAMES) {
            result[name] = this._boxes[name].get_children().map(actor => {
                let key = roleOf.get(actor);
                if (!key) {
                    const label = actor.accessible_name ||
                        actor.get_first_child?.()?.accessible_name || '';
                    key = `anon:${actor.constructor.name}:${label}`;
                }
                const n = seen.get(key) ?? 0;
                seen.set(key, n + 1);
                if (n > 0)
                    key = `${key}#${n}`;
                return {key, actor};
            });
        }
        return result;
    }

    // ---- persistence -----------------------------------------------------

    _load() {
        let data;
        try {
            data = JSON.parse(this._settings.get_string('layout'));
        } catch (e) {
            return null;
        }
        if (!data || typeof data !== 'object')
            return null;
        const layout = {};
        for (const name of BOX_NAMES) {
            layout[name] = Array.isArray(data[name])
                ? data[name].filter(k => typeof k === 'string') : [];
        }
        return layout;
    }

    // Save the current panel order. Keys that are saved but not on the bar
    // right now (extension disabled) are kept, anchored after the neighbour
    // they followed, so toggling an extension doesn't lose its slot.
    _save() {
        const current = this._collect();
        const layout = {};
        for (const name of BOX_NAMES)
            layout[name] = current[name].map(e => e.key);
        const present = new Set(BOX_NAMES.flatMap(n => layout[n]));

        const old = this._load();
        if (old) {
            for (const name of BOX_NAMES) {
                let last = null;
                for (const key of old[name]) {
                    if (present.has(key)) {
                        last = key;
                        continue;
                    }
                    if (BOX_NAMES.some(n => layout[n].includes(key)))
                        continue; // already re-inserted
                    const anchorBox = last
                        ? BOX_NAMES.find(n => layout[n].includes(last)) : null;
                    if (anchorBox)
                        layout[anchorBox].splice(layout[anchorBox].indexOf(last) + 1, 0, key);
                    else
                        layout[name].unshift(key);
                    last = key;
                }
            }
        }

        const json = JSON.stringify(layout);
        if (json !== this._settings.get_string('layout'))
            this._settings.set_string('layout', json);
    }

    // ---- applying the saved order ---------------------------------------

    _queueApply() {
        if (this._applying || this._drag || this._applyId)
            return;
        this._applyId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, APPLY_DELAY_MS, () => {
            this._applyId = 0;
            this._applyLayout();
            return GLib.SOURCE_REMOVE;
        });
    }

    _applyLayout() {
        const saved = this._load();
        if (!saved || this._drag)
            return;

        const current = this._collect();
        const byKey = new Map();
        for (const name of BOX_NAMES)
            current[name].forEach(e => byKey.set(e.key, e.actor));

        // Known items go where the saved layout says (each key once)...
        const placed = new Set();
        const desired = {};
        for (const name of BOX_NAMES) {
            desired[name] = [];
            for (const key of saved[name]) {
                if (byKey.has(key) && !placed.has(key)) {
                    placed.add(key);
                    desired[name].push(byKey.get(key));
                }
            }
        }
        // ...unknown items stay in their box, near the index they landed at.
        for (const name of BOX_NAMES) {
            current[name].forEach((e, index) => {
                if (placed.has(e.key))
                    return;
                desired[name].splice(Math.min(index, desired[name].length), 0, e.actor);
            });
        }

        this._applying = true;
        try {
            for (const name of BOX_NAMES) {
                const box = this._boxes[name];
                desired[name].forEach((actor, i) => {
                    if (box.get_child_at_index(i) === actor)
                        return;
                    if (actor.get_parent() === box) {
                        box.set_child_at_index(actor, i);
                    } else {
                        actor.get_parent()?.remove_child(actor);
                        box.insert_child_at_index(actor, i);
                    }
                });
            }
        } finally {
            this._applying = false;
        }
    }

    // ---- input -----------------------------------------------------------

    _itemAt(actor) {
        for (let a = actor; a; a = a.get_parent()) {
            const parent = a.get_parent();
            if (parent && this._boxSet.has(parent))
                return a;
        }
        return null;
    }

    _onCapturedEvent(event) {
        if (this._drag)
            return this._onDragEvent(event);

        const type = event.type();
        if (type === Clutter.EventType.BUTTON_PRESS && event.get_button() === Clutter.BUTTON_PRIMARY) {
            const item = this._itemAt(global.stage.get_event_actor(event));
            if (!item)
                return Clutter.EVENT_PROPAGATE;
            const [x, y] = event.get_coords();
            const superHeld = (event.get_state() & Clutter.ModifierType.SUPER_MASK) !== 0;
            this._cancelPending();
            this._pending = {item, x, y, superHeld, timeoutId: 0};
            if (superHeld) {
                // No click should reach the item: we own this press.
                this._swallowRelease = true;
                return Clutter.EVENT_STOP;
            }
            this._pending.timeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HOLD_MS, () => {
                const p = this._pending;
                this._pending = null;
                if (!p)
                    return GLib.SOURCE_REMOVE;
                p.timeoutId = 0;
                // Most panel buttons open their menu on press, and the menu's
                // grab hides the release from us. So don't trust what we saw:
                // ask the seat whether the button is really still held.
                const [px, py, mods] = global.get_pointer();
                const held = (mods & Clutter.ModifierType.BUTTON1_MASK) !== 0;
                if (held && Math.hypot(px - p.x, py - p.y) <= HOLD_SLOP)
                    this._startDrag(p.item, p.x, p.y);
                return GLib.SOURCE_REMOVE;
            });
            // Short clicks must behave as always, so let the press through.
            return Clutter.EVENT_PROPAGATE;
        }

        if (type === Clutter.EventType.MOTION && this._pending) {
            const [x, y] = event.get_coords();
            const dist = Math.hypot(x - this._pending.x, y - this._pending.y);
            if (this._pending.superHeld) {
                if (dist > SUPER_SLOP) {
                    const p = this._pending;
                    this._pending = null;
                    this._startDrag(p.item, p.x, p.y);
                    this._dragMove(x);
                }
                return Clutter.EVENT_STOP;
            }
            if (dist > HOLD_SLOP)
                this._cancelPending();
            return Clutter.EVENT_PROPAGATE;
        }

        if (type === Clutter.EventType.BUTTON_RELEASE && event.get_button() === Clutter.BUTTON_PRIMARY) {
            this._cancelPending();
            if (this._swallowRelease) {
                this._swallowRelease = false;
                return Clutter.EVENT_STOP;
            }
        }
        return Clutter.EVENT_PROPAGATE;
    }

    _cancelPending() {
        if (this._pending?.timeoutId)
            GLib.source_remove(this._pending.timeoutId);
        this._pending = null;
    }

    _onDragEvent(event) {
        switch (event.type()) {
        case Clutter.EventType.MOTION:
            this._dragMove(event.get_coords()[0]);
            break;
        case Clutter.EventType.BUTTON_RELEASE:
            if (event.get_button() === Clutter.BUTTON_PRIMARY)
                this._endDrag(true);
            break;
        case Clutter.EventType.KEY_PRESS:
            if (event.get_key_symbol() === Clutter.KEY_Escape)
                this._endDrag(false);
            break;
        default:
            break;
        }
        // Nothing else should see input while an item is in the air.
        return Clutter.EVENT_STOP;
    }

    // ---- dragging --------------------------------------------------------

    _boxName(box) {
        return BOX_NAMES.find(n => this._boxes[n] === box);
    }

    // Stage x of an actor's layout slot, ignoring any translation.
    _slotX(actor) {
        const parent = actor.get_parent();
        return parent.get_transformed_position()[0] + actor.get_allocation_box().x1;
    }

    // Allocation is normally lazy; we need real slot positions right away.
    _relayout() {
        Main.panel.allocate(Main.panel.get_allocation_box());
    }

    _startDrag(item, px, _py) {
        if (!item.get_parent() || !this._boxSet.has(item.get_parent()))
            return;

        // Close whatever menu the initial press opened.
        Main.panel.menuManager.activeMenu?.close({animate: false});

        const box = item.get_parent();
        const ext = b => {
            const [x] = b.get_transformed_position();
            return [x, x + b.width];
        };
        const [, leftEnd] = ext(this._boxes.left);
        const [centerStart, centerEnd] = ext(this._boxes.center);
        const [rightStart] = ext(this._boxes.right);
        const leftBound = (leftEnd + centerStart) / 2;
        const rightBound = Math.max(leftBound, (centerEnd + rightStart) / 2);

        const grabActor = new St.Widget({reactive: true});
        Main.uiGroup.add_child(grabActor);
        const grab = Main.pushModal(grabActor);
        // While our grab is active Clutter may deliver events only to the
        // grab actor (not the stage's captured-event), so listen here too.
        // Whichever sees an event first stops it, so nothing runs twice.
        grabActor.connect('captured-event', (_a, ev) => this._onDragEvent(ev));

        const panelOrder = Main.panel.get_children();
        const drag = {
            item,
            grabActor,
            grab,
            panelOrder,
            origBox: box,
            origIndex: box.get_children().indexOf(item),
            offset: px - this._slotX(item),
            leftBound,
            rightBound,
            width: item.width,
        };
        this._drag = drag;
        item.connectObject('destroy', () => this._endDrag(false, true, true), this);

        Main.panel.set_child_above_sibling(box, null);
        item.set_pivot_point(0.5, 0.5);
        item.ease({
            scale_x: LIFT_SCALE,
            scale_y: LIFT_SCALE,
            opacity: LIFT_OPACITY,
            duration: 120,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
        });
    }

    _dragMove(x) {
        const drag = this._drag;
        if (!drag)
            return;
        const {item} = drag;

        // Where the dragged item's left edge wants to be.
        const stageWidth = global.stage.width;
        const left = Math.min(Math.max(x - drag.offset, 0), stageWidth - drag.width);
        const center = left + drag.width / 2;

        const zone = x < drag.leftBound ? 'left' : x > drag.rightBound ? 'right' : 'center';
        const box = this._boxes[zone];

        // Slot = number of siblings (in this box) whose centre is left of ours.
        const others = box.get_children().filter(c => c !== item);
        const boxX = box.get_transformed_position()[0];
        let index = 0;
        others.forEach((c, i) => {
            if (!c.visible)
                return;
            const a = c.get_allocation_box();
            if (boxX + (a.x1 + a.x2) / 2 < center)
                index = i + 1;
        });

        const currentIndex = item.get_parent() === box
            ? box.get_children().indexOf(item) : -1;
        if (currentIndex !== index)
            this._moveItem(box, index);

        item.translation_x = left - this._slotX(item);
    }

    // Put the dragged item into (box, index) and slide the other items from
    // where they were to where they now belong.
    _moveItem(box, index) {
        const {item} = this._drag;
        const before = new Map();
        for (const b of this._boxSet) {
            for (const c of b.get_children()) {
                if (c !== item)
                    before.set(c, this._slotX(c) + c.translation_x);
            }
        }

        this._applying = true;
        try {
            if (item.get_parent() === box) {
                box.set_child_at_index(item, index);
            } else {
                item.get_parent().remove_child(item);
                box.insert_child_at_index(item, index);
                Main.panel.set_child_above_sibling(box, null);
            }
        } finally {
            this._applying = false;
        }

        this._relayout();

        for (const [c, oldX] of before) {
            const delta = oldX - this._slotX(c);
            if (Math.abs(delta) < 0.5)
                continue;
            c.remove_all_transitions();
            c.translation_x = delta;
            c.ease({
                translation_x: 0,
                duration: SHIFT_MS,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            });
        }
    }

    _endDrag(commit, immediate = false, gone = false) {
        const drag = this._drag;
        if (!drag)
            return;
        const {item} = drag;
        this._drag = null;
        item.disconnectObject(this);

        const alive = !gone && !!item.get_parent();
        if (alive && !commit) {
            this._drag = drag; // _moveItem reads it
            try {
                this._moveItem(drag.origBox, drag.origIndex);
            } finally {
                this._drag = null;
            }
        }

        if (alive) {
            const reset = () => {
                item.translation_x = 0;
                item.scale_x = item.scale_y = 1;
                item.opacity = 255;
            };
            if (immediate) {
                item.remove_all_transitions();
                reset();
            } else {
                item.ease({
                    translation_x: 0,
                    scale_x: 1,
                    scale_y: 1,
                    opacity: 255,
                    duration: DROP_MS,
                    mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                });
            }
        }

        Main.popModal(drag.grab);
        drag.grabActor.destroy();

        // Restore the panel's own child order (we only raised boxes).
        drag.panelOrder.forEach((c, i) => {
            if (c.get_parent() === Main.panel)
                Main.panel.set_child_at_index(c, i);
        });

        if (commit && alive)
            this._save();
        this._swallowRelease = false;
    }
}
