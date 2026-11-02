// One window per monitor: the whole desktop surface for that monitor. Widget
// cards and desktop icons live on one shared grid (an icon is one unit, a
// small widget 2x2), so they keep the same spacing and make room for each
// other.

use crate::draw::{circle, fill_rounded, hex, rounded, set, t};
use crate::host::{Host, MonitorInfo};
use crate::icons::{self, ItemKind, TRASH};
use crate::layout::{IconPos, Item};
use crate::material::DOWNSCALE;
use crate::widgets::{self, Ctx, Kind, Setting, Size, GAP, RADIUS, UNIT};
use gtk::{cairo, gdk, gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const MARGIN_X: f64 = 28.0;
const MARGIN_Y: f64 = 24.0;
/// Room around each card's drawing area for its shadow and the remove badge.
const M: f64 = 20.0;
const PREVIEW: f64 = 0.62;

struct Card {
    id: String,
    area: gtk::DrawingArea,
}

struct IconTile {
    key: String,
    area: gtk::DrawingArea,
}

/// Icon tiles are one grid unit, drawn a little wider so labels can use the gap.
const ICON_PAD: f64 = 8.0;

/// Grid columns and rows for a work area of this size.
pub fn grid_cols(width: i32) -> i32 {
    (((width as f64 - 2.0 * MARGIN_X + GAP) / UNIT).floor() as i32).max(2)
}
pub fn grid_rows(height: i32) -> i32 {
    (((height as f64 - 2.0 * MARGIN_Y + GAP) / UNIT).floor() as i32).max(2)
}

pub struct Desk {
    host: Weak<Host>,
    pub mon: MonitorInfo,
    pub window: gtk::Window,
    fixed: gtk::Fixed,
    overlay: gtk::Overlay,
    drop: gtk::DrawingArea,
    drop_at: Cell<Option<(i32, i32, (i32, i32))>>,
    cards: RefCell<Vec<Card>>,
    icon_tiles: RefCell<Vec<IconTile>>,
    selected: RefCell<Option<String>>,
    gallery: RefCell<Option<gtk::Box>>,
    dragging: Cell<bool>,
}

impl Desk {
    pub fn new(host: &Rc<Host>, mon: MonitorInfo) -> Rc<Desk> {
        let window = gtk::Window::builder()
            .application(&host.app)
            .title(format!("Widgets {}", mon.index))
            .decorated(false)
            .resizable(false)
            .default_width(mon.width)
            .default_height(mon.height)
            .build();
        window.add_css_class("widgets-desk");
        let fixed = gtk::Fixed::new();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&fixed));
        window.set_child(Some(&overlay));
        let drop = gtk::DrawingArea::new();
        drop.set_visible(false);
        fixed.put(&drop, 0.0, 0.0);

        let desk = Rc::new(Desk {
            host: Rc::downgrade(host),
            mon,
            window,
            fixed,
            overlay,
            drop,
            drop_at: Cell::new(None),
            cards: RefCell::new(Vec::new()),
            icon_tiles: RefCell::new(Vec::new()),
            selected: RefCell::new(None),
            gallery: RefCell::new(None),
            dragging: Cell::new(false),
        });

        desk.drop.set_draw_func(|_, cr, w, h| {
            fill_rounded(cr, 1.0, 1.0, w as f64 - 2.0, h as f64 - 2.0, RADIUS, hex(0xffffff, 0.1));
            rounded(cr, 1.0, 1.0, w as f64 - 2.0, h as f64 - 2.0, RADIUS);
            set(cr, hex(0xffffff, 0.3));
            cr.set_line_width(1.5);
            let _ = cr.stroke();
        });

        let weak = Rc::downgrade(&desk);
        desk.window.connect_realize(move |_| {
            if let Some(d) = weak.upgrade() {
                d.update_input();
            }
        });

        // Keyboard: Esc ends edit mode / clears the selection; Enter opens and
        // Delete trashes the selected icon.
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(&desk);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(d) = weak.upgrade() else { return glib::Propagation::Proceed };
            let host = d.host();
            let sel = d.selected.borrow().clone();
            match key {
                gdk::Key::Escape => {
                    host.set_editing(false, None, false);
                    d.select(None);
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    if let Some(k) = sel {
                        host.open_icon(&k);
                    }
                }
                gdk::Key::Delete | gdk::Key::KP_Delete => {
                    if let Some(k) = sel.filter(|k| k != TRASH) {
                        host.trash_icon(&k);
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        desk.window.add_controller(keys);

        // Clicks on empty desktop: clear the selection, leave edit mode, or
        // (right button) the desktop menu.
        let click = gtk::GestureClick::new();
        click.set_button(0);
        let weak = Rc::downgrade(&desk);
        click.connect_released(move |g, _, x, y| {
            let Some(d) = weak.upgrade() else { return };
            let on_empty = g.widget().and_then(|w| w.pick(x, y, gtk::PickFlags::DEFAULT)).is_some_and(|w| w == d.fixed.clone().upcast::<gtk::Widget>());
            if !on_empty {
                return;
            }
            d.select(None);
            if g.current_button() == 3 {
                d.desktop_menu(x, y);
            } else if let Some(h) = d.host.upgrade() {
                h.set_editing(false, None, false);
            }
        });
        desk.fixed.add_controller(click);

        // Files dropped from Files (or other apps): onto the Trash icon trashes
        // them, anywhere else moves them to the Desktop at that spot.
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY | gdk::DragAction::MOVE);
        let weak = Rc::downgrade(&desk);
        drop.connect_drop(move |_, value, x, y| {
            let (Some(d), Ok(list)) = (weak.upgrade(), value.get::<gdk::FileList>()) else { return false };
            let paths: Vec<std::path::PathBuf> = list.files().iter().filter_map(|f| f.path()).collect();
            let host = d.host();
            if d.icon_at(x, y).as_deref() == Some(TRASH) {
                for p in paths {
                    let _ = gio::File::for_path(&p).trash(gio::Cancellable::NONE);
                }
            } else {
                let (col, row) = d.cell_at(x, y);
                host.import_files(paths, col, row);
            }
            true
        });
        desk.window.add_controller(drop);

        desk.render();
        desk.window.present();
        desk
    }

    fn host(&self) -> Rc<Host> {
        self.host.upgrade().expect("host")
    }

    // Geometry ---------------------------------------------------------------

    fn cols(&self) -> i32 {
        grid_cols(self.mon.width)
    }
    fn rows(&self) -> i32 {
        grid_rows(self.mon.height)
    }
    /// The grid starts just under the top bar and is centred horizontally,
    /// so icons on the right and widgets on the left sit the same distance
    /// from the screen edges.
    fn origin(&self) -> (f64, f64) {
        let used = self.cols() as f64 * UNIT - GAP;
        ((self.mon.width as f64 - used) / 2.0, MARGIN_Y)
    }
    fn cell_pos(&self, col: i32, row: i32) -> (f64, f64) {
        let (ox, oy) = self.origin();
        (ox + col as f64 * UNIT, oy + row as f64 * UNIT)
    }
    fn cell_at(&self, x: f64, y: f64) -> (i32, i32) {
        let (ox, oy) = self.origin();
        (((x - ox + GAP / 2.0) / UNIT).floor() as i32, ((y - oy + GAP / 2.0) / UNIT).floor() as i32)
    }

    /// Fits the layout to this display's grid (see `Layout::reflow`).
    fn reflow(&self) {
        let host = self.host();
        let shown: Vec<String> = host.items.borrow().iter().map(|i| i.key.clone()).collect();
        host.layout.borrow_mut().reflow(self.cols(), self.rows(), &shown);
    }

    /// Everything on this display's grid except `id`: (col, row, w, h).
    fn occupied(&self, id: &str) -> Vec<(i32, i32, i32, i32)> {
        let host = self.host();
        let layout = host.layout.borrow();
        let mut out: Vec<_> = layout
            .widgets
            .iter()
            .filter(|o| o.id != id)
            .map(|o| (o.col, o.row, o.size.span().0, o.size.span().1))
            .collect();
        let shown: Vec<String> = host.items.borrow().iter().map(|i| i.key.clone()).collect();
        out.extend(
            layout.icons.iter().filter(|(k, _)| *k != id && shown.contains(k)).map(|(_, p)| (p.col, p.row, 1, 1)),
        );
        out
    }

    fn can_place(&self, id: &str, col: i32, row: i32, span: (i32, i32)) -> bool {
        let (w, h) = span;
        if col < 0 || row < 0 || col + w > self.cols() || row + h > self.rows() {
            return false;
        }
        self.occupied(id).iter().all(|&(oc, or, ow, oh)| !(col < oc + ow && oc < col + w && row < or + oh && or < row + h))
    }

    fn nearest_free(&self, id: &str, x: f64, y: f64, span: (i32, i32)) -> Option<(i32, i32)> {
        let mut best = None;
        let mut dist = f64::MAX;
        for c in 0..self.cols() {
            for r in 0..self.rows() {
                if self.can_place(id, c, r, span) {
                    let (cx, cy) = self.cell_pos(c, r);
                    let d = (cx - x).hypot(cy - y);
                    if d < dist {
                        dist = d;
                        best = Some((c, r));
                    }
                }
            }
        }
        best
    }

    /// Widgets fill from the left, icons from the right (as on macOS).
    fn first_free(&self, span: (i32, i32), from_right: bool) -> Option<(i32, i32)> {
        let cols = self.cols();
        (0..cols)
            .map(|c| if from_right { cols - span.0 - c } else { c })
            .flat_map(|c| (0..self.rows()).map(move |r| (c, r)))
            .find(|&(c, r)| self.can_place("", c, r, span))
    }

    // Cards ------------------------------------------------------------------

    /// Brings the cards in line with the layout.
    pub fn render(self: &Rc<Self>) {
        let host = self.host();
        let mut changed = false;
        for item in host.layout.borrow_mut().widgets.iter_mut() {
            let meta = widgets::meta(item.widget);
            if !meta.sizes.contains(&item.size) {
                item.size = meta.default;
                changed = true;
            }
        }
        // Squeeze whatever no longer fits this display into free cells, in
        // memory only: the saved cells stay as they were.
        self.reflow();
        let mine: Vec<Item> = host.layout.borrow().widgets.clone();
        for item in &mine {
            if !self.cards.borrow().iter().any(|c| c.id == item.id) {
                self.add_card(&item);
            }
            self.place(&item);
        }
        let ids: Vec<String> = mine.iter().map(|i| i.id.clone()).collect();
        self.cards.borrow_mut().retain(|c| {
            if ids.contains(&c.id) {
                return true;
            }
            self.fixed.remove(&c.area);
            false
        });
        if changed {
            host.save();
        }
        self.render_icons();
        self.update_input();
    }

    fn place(&self, item: &Item) {
        let Some(area) = self.area(&item.id) else { return };
        let (w, h) = item.size.px();
        let (x, y) = self.cell_pos(item.col, item.row);
        area.set_content_width((w + 2.0 * M) as i32);
        area.set_content_height((h + 2.0 * M) as i32);
        self.fixed.move_(&area, x - M, y - M);
        area.queue_draw();
    }

    fn area(&self, id: &str) -> Option<gtk::DrawingArea> {
        self.cards.borrow().iter().find(|c| c.id == id).map(|c| c.area.clone())
    }

    pub fn redraw(&self, kind: Option<Kind>) {
        let host = self.host();
        let layout = host.layout.borrow();
        for c in self.cards.borrow().iter() {
            if kind.is_none() || layout.widgets.iter().any(|i| i.id == c.id && Some(i.widget) == kind) {
                c.area.queue_draw();
            }
        }
    }

    fn add_card(self: &Rc<Self>, item: &Item) {
        let area = gtk::DrawingArea::new();
        let id = item.id.clone();
        let weak = Rc::downgrade(self);
        let draw_id = id.clone();
        area.set_draw_func(move |area, cr, _, _| {
            if let Some(d) = weak.upgrade() {
                d.draw_card(&draw_id, area, cr);
            }
        });
        self.fixed.put(&area, 0.0, 0.0);
        self.cards.borrow_mut().push(Card { id: id.clone(), area: area.clone() });
        self.attach_gestures(&area, id);
    }

    fn draw_card(&self, id: &str, area: &gtk::DrawingArea, cr: &cairo::Context) {
        let host = self.host();
        let Some(item) = host.item(id) else { return };
        let (w, h) = item.size.px();
        let (ax, ay) = self.fixed.child_position(area);
        let (px, py) = (ax + M, ay + M);
        let pal = host.palette();
        cr.translate(M, M);

        // Soft shadow.
        for i in 0..8 {
            let s = i as f64 * 1.6;
            rounded(cr, -s, -s + 6.0, w + 2.0 * s, h + 2.0 * s, RADIUS + s);
            set(cr, hex(0x000000, 0.028));
            let _ = cr.fill();
        }

        cr.save().ok();
        rounded(cr, 0.0, 0.0, w, h, RADIUS);
        cr.clip();
        let ctx = Ctx { w, h, size: item.size, pal: &pal, item: &item, hub: &host.hub, assets: &host.assets };
        if !widgets::background(item.widget, cr, &ctx) {
            self.paint_material(cr, px, py, w, h, &host);
        }
        widgets::draw(item.widget, cr, &ctx);
        cr.restore().ok();

        rounded(cr, 0.25, 0.25, w - 0.5, h - 0.5, RADIUS);
        set(cr, if pal.dark { hex(0xffffff, 0.09) } else { hex(0x000000, 0.06) });
        cr.set_line_width(0.5);
        let _ = cr.stroke();

        if host.editing.get() {
            circle(cr, 4.0, 4.0, 11.5, hex(0x000000, 0.2));
            circle(cr, 4.0, 4.0, 11.0, hex(0x78787f, 0.95));
            fill_rounded(cr, -1.0, 3.0, 10.0, 2.0, 1.0, hex(0xffffff, 1.0));
        }
    }

    fn paint_material(&self, cr: &cairo::Context, px: f64, py: f64, w: f64, h: f64, host: &Rc<Host>) {
        let geo = &self.mon.geometry;
        let weak = self.host.clone();
        let mat = host.wallpaper.get(geo.width, geo.height, move || {
            if let Some(h) = weak.upgrade() {
                h.redraw(None);
            }
        });
        let pal_dark = host.wallpaper.dark();
        let mono = host.palette().mono;
        if let Some(mat) = mat {
            cr.save().ok();
            cr.translate(-(px + (self.mon.x - geo.x) as f64), -(py + (self.mon.y - geo.y) as f64));
            cr.scale(DOWNSCALE, DOWNSCALE);
            let _ = cr.set_source_surface(&mat, 0.0, 0.0);
            cr.source().set_filter(cairo::Filter::Good);
            let _ = cr.paint();
            cr.restore().ok();
        }
        let tint = match (pal_dark, mono) {
            (true, false) => hex(0x1a1a1c, 0.64),
            (true, true) => hex(0x1a1a1c, 0.3),
            (false, false) => hex(0xf6f6f8, 0.6),
            (false, true) => hex(0xf6f6f8, 0.3),
        };
        set(cr, tint);
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.fill();
    }

    fn attach_gestures(self: &Rc<Self>, area: &gtk::DrawingArea, id: String) {
        // Drag to move; snaps to the grid on release.
        let drag = gtk::GestureDrag::new();
        drag.set_button(1);
        // Positions come from the event in window coordinates: the gesture's own
        // offsets are relative to the card, which moves under the pointer.
        let origin = Rc::new(Cell::new((0.0, 0.0)));
        let start = Rc::new(Cell::new((0.0, 0.0)));
        let moved = Rc::new(Cell::new(false));
        let pointer = |g: &gtk::GestureDrag| g.current_event().and_then(|e| e.position());
        let (weak, i, o, st, mv) = (Rc::downgrade(self), id.clone(), origin.clone(), start.clone(), moved.clone());
        drag.connect_drag_begin(move |g, x, y| {
            let Some(d) = weak.upgrade() else { return };
            let Some(item) = d.host().item(&i) else { return };
            let (w, h) = item.size.px();
            let inside = x >= M - 8.0 && y >= M - 8.0 && x <= M + w && y <= M + h;
            let Some(p) = pointer(g).filter(|_| inside) else {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            };
            o.set(d.fixed.child_position(&g.widget().unwrap()));
            st.set(p);
            mv.set(false);
        });
        let (weak, i, o, st, mv) = (Rc::downgrade(self), id.clone(), origin.clone(), start.clone(), moved.clone());
        drag.connect_drag_update(move |g, _, _| {
            let Some(d) = weak.upgrade() else { return };
            let Some((px, py)) = pointer(g) else { return };
            let (sx, sy) = st.get();
            let (dx, dy) = (px - sx, py - sy);
            if !mv.get() {
                if dx.hypot(dy) < 6.0 {
                    return;
                }
                mv.set(true);
                d.dragging.set(true);
                d.update_input();
                // Draw the dragged card above the others.
                g.widget().unwrap().insert_before(&d.fixed, None::<&gtk::Widget>);
            }
            let Some(item) = d.host().item(&i) else { return };
            let (w, h) = item.size.px();
            let (ox, oy) = o.get();
            let x = (ox + dx).clamp(-M, d.mon.width as f64 - w - M);
            let y = (oy + dy).clamp(-M, d.mon.height as f64 - h - M);
            let area = g.widget().unwrap();
            d.fixed.move_(&area, x, y);
            area.queue_draw();
            let spot = d.nearest_widget_spot(&i, x + M, y + M, item.size);
            d.show_drop(spot.map(|(c, r)| (c, r, item.size.span())));
        });
        let (weak, i, mv) = (Rc::downgrade(self), id.clone(), moved.clone());
        drag.connect_drag_end(move |_, _, _| {
            let Some(d) = weak.upgrade() else { return };
            if !mv.get() {
                return;
            }
            d.dragging.set(false);
            if let Some((c, r, _)) = d.drop_at.get() {
                d.host().update_item(&i, |item| (item.col, item.row) = (c, r));
                d.make_room(&i);
                d.host().save();
            }
            d.show_drop(None);
            if let Some(item) = d.host().item(&i) {
                d.glide(&item);
            }
            d.render_icons();
            d.update_input();
        });
        area.add_controller(drag);

        // Clicks: left acts (open, play...), right opens the menu.
        let click = gtk::GestureClick::new();
        click.set_button(0);
        let (weak, i, mv) = (Rc::downgrade(self), id.clone(), moved.clone());
        click.connect_released(move |g, _, x, y| {
            let Some(d) = weak.upgrade() else { return };
            let host = d.host();
            let Some(item) = host.item(&i) else { return };
            let (cx, cy) = (x - M, y - M);
            if g.current_button() == 3 {
                d.open_menu(&g.widget().unwrap(), &item, x, y);
                return;
            }
            if mv.get() {
                return;
            }
            if host.editing.get() {
                if (cx - 4.0).hypot(cy - 4.0) <= 13.0 {
                    host.remove_item(&i);
                }
                return;
            }
            let (w, h) = item.size.px();
            if cx < 0.0 || cy < 0.0 || cx > w || cy > h {
                return;
            }
            let pal = host.palette();
            let ctx = Ctx { w, h, size: item.size, pal: &pal, item: &item, hub: &host.hub, assets: &host.assets };
            match widgets::click(item.widget, cx, cy, &ctx) {
                Some(widgets::Action::TimerToggle) => {
                    let label = item.setting("label").unwrap_or("Timer").to_string();
                    host.hub.timer_toggle(&item.id, widgets::timer_duration(&item), &label);
                }
                Some(widgets::Action::TimerReset) => host.hub.timer_reset(&item.id),
                Some(action) => host.run(action),
                None => {}
            }
        });
        area.add_controller(click);
    }

    /// Eases a dropped card into its grid cell, then settles it there.
    fn glide(self: &Rc<Self>, item: &Item) {
        let Some(area) = self.area(&item.id) else { return };
        let (from_x, from_y) = self.fixed.child_position(&area);
        let (tx, ty) = self.cell_pos(item.col, item.row);
        let (to_x, to_y) = (tx - M, ty - M);
        let started = std::time::Instant::now();
        let (weak, item) = (Rc::downgrade(self), item.clone());
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let Some(d) = weak.upgrade() else { return glib::ControlFlow::Break };
            let t = (started.elapsed().as_secs_f64() / 0.18).min(1.0);
            let e = 1.0 - (1.0 - t).powi(3);
            d.fixed.move_(&area, from_x + (to_x - from_x) * e, from_y + (to_y - from_y) * e);
            area.queue_draw();
            if t >= 1.0 {
                d.place(&item);
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    /// Where a dragged widget would land. Widgets may land on icons (the
    /// icons then move aside), but not on other widgets.
    fn nearest_widget_spot(&self, id: &str, x: f64, y: f64, size: Size) -> Option<(i32, i32)> {
        let host = self.host();
        let others: Vec<(i32, i32, i32, i32)> = host
            .layout
            .borrow()
            .widgets
            .iter()
            .filter(|o| o.id != id)
            .map(|o| (o.col, o.row, o.size.span().0, o.size.span().1))
            .collect();
        let (w, h) = size.span();
        let mut best = None;
        let mut dist = f64::MAX;
        for c in 0..=self.cols() - w {
            for r in 0..=self.rows() - h {
                if others.iter().any(|&(oc, or, ow, oh)| c < oc + ow && oc < c + w && r < or + oh && or < r + h) {
                    continue;
                }
                let (cx, cy) = self.cell_pos(c, r);
                let d = (cx - x).hypot(cy - y);
                if d < dist {
                    dist = d;
                    best = Some((c, r));
                }
            }
        }
        best
    }

    /// Moves icons out from under widget `id`. Each affected column of icons
    /// re-flows downward past the widget, keeping its order (as on macOS).
    fn make_room(&self, id: &str) {
        let host = self.host();
        let Some(item) = host.item(id) else { return };
        let (w, h) = item.size.span();
        let covered = |p: &IconPos| p.col >= item.col && p.col < item.col + w && p.row >= item.row && p.row < item.row + h;
        let cols: Vec<i32> = {
            let layout = host.layout.borrow();
            let mut c: Vec<i32> = layout.icons.values().filter(|p| covered(p)).map(|p| p.col).collect();
            c.sort();
            c.dedup();
            c
        };
        for col in cols {
            // This column's icons from the widget's top edge down, in order.
            let mut column: Vec<(String, i32)> = host
                .layout
                .borrow()
                .icons
                .iter()
                .filter(|(_, p)| p.col == col && p.row >= item.row)
                .map(|(k, p)| (k.clone(), p.row))
                .collect();
            column.sort_by_key(|c| c.1);
            for (k, _) in &column {
                host.layout.borrow_mut().icons.remove(k);
            }
            let (mut c, mut r) = (col, item.row);
            for (k, _) in column {
                loop {
                    if r >= self.rows() {
                        // Out of room in this column: continue in the next one left.
                        c -= 1;
                        r = 0;
                        if c < 0 {
                            break;
                        }
                    }
                    if self.can_place(&k, c, r, (1, 1)) {
                        break;
                    }
                    r += 1;
                }
                if c < 0 {
                    break;
                }
                host.layout.borrow_mut().icons.insert(k, IconPos { col: c, row: r });
                r += 1;
            }
        }
    }

    fn show_drop(&self, at: Option<(i32, i32, (i32, i32))>) {
        self.drop_at.set(at);
        match at {
            Some((c, r, span)) => {
                let (x, y) = self.cell_pos(c, r);
                let (w, h) = (span.0 as f64 * UNIT - GAP, span.1 as f64 * UNIT - GAP);
                self.drop.set_content_width(w as i32);
                self.drop.set_content_height(h as i32);
                self.fixed.move_(&self.drop, x, y);
                self.drop.set_visible(true);
            }
            None => self.drop.set_visible(false),
        }
    }

    // Input region -------------------------------------------------------------

    pub fn update_input(&self) {
        // The whole desktop surface takes input: icons, widgets and the
        // desktop menu are all ours.
        let Some(surface) = self.window.surface() else { return };
        let region = cairo::Region::create();
        let _ = region.union_rectangle(&cairo::RectangleInt::new(0, 0, self.mon.width, self.mon.height));
        surface.set_input_region(Some(&region));
    }

    // Menu and settings -----------------------------------------------------------

    fn open_menu(self: &Rc<Self>, area: &gtk::Widget, item: &Item, x: f64, y: f64) {
        let meta = widgets::meta(item.widget);
        let pop = gtk::Popover::new();
        pop.add_css_class("widget-menu");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let add = |label: &str, check: Option<bool>, destructive: bool, f: Box<dyn Fn()>| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            if let Some(on) = check {
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_opacity(if on { 1.0 } else { 0.0 });
                row.append(&mark);
            }
            row.append(&gtk::Label::builder().label(label).xalign(0.0).build());
            let b = gtk::Button::builder().child(&row).css_classes(["flat", "menu-item"]).build();
            if destructive {
                b.add_css_class("destructive");
            }
            let p = pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                f();
            });
            list.append(&b);
        };
        let sep = || list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        if meta.sizes.len() > 1 {
            for &size in meta.sizes {
                let (weak, id) = (Rc::downgrade(self), item.id.clone());
                add(size.name(), Some(size == item.size), false, Box::new(move || {
                    if let Some(d) = weak.upgrade() {
                        d.resize(&id, size);
                    }
                }));
            }
            sep();
        }
        if !meta.settings.is_empty() {
            let (weak, id, a) = (Rc::downgrade(self), item.id.clone(), area.clone());
            add(&format!("Edit “{}”…", meta.name), None, false, Box::new(move || {
                if let Some(d) = weak.upgrade() {
                    let (d2, a2, id2) = (d.clone(), a.clone(), id.clone());
                    // After this popover has gone, so the two don't fight over the grab.
                    glib::idle_add_local_once(move || d2.open_settings(&a2, &id2));
                }
            }));
        }
        let weak = Rc::downgrade(self);
        add("Edit Widgets…", None, false, Box::new(move || {
            if let Some(d) = weak.upgrade() {
                d.host().set_editing(true, Some(d.mon.index), false);
            }
        }));
        sep();
        let (weak, id) = (Rc::downgrade(self), item.id.clone());
        add("Remove Widget", None, true, Box::new(move || {
            if let Some(d) = weak.upgrade() {
                d.host().remove_item(&id);
            }
        }));

        pop.set_child(Some(&list));
        pop.set_parent(area);
        pop.set_has_arrow(false);
        pop.set_position(gtk::PositionType::Bottom);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    fn resize(self: &Rc<Self>, id: &str, size: Size) {
        let host = self.host();
        let Some(item) = host.item(id) else { return };
        let (x, y) = self.cell_pos(item.col, item.row);
        let Some((c, r)) = self.nearest_widget_spot(id, x, y, size) else { return };
        host.update_item(id, |i| (i.col, i.row, i.size) = (c, r, size));
        self.make_room(id);
        host.save();
        if let Some(item) = host.item(id) {
            self.place(&item);
        }
        self.render_icons();
        self.update_input();
    }

    fn open_settings(self: &Rc<Self>, area: &gtk::Widget, id: &str) {
        let host = self.host();
        let Some(item) = host.item(id) else { return };
        let meta = widgets::meta(item.widget);
        let grid = gtk::Grid::builder().row_spacing(10).column_spacing(12).margin_top(14).margin_bottom(14).margin_start(14).margin_end(14).build();
        let title = gtk::Label::new(Some(meta.name));
        title.add_css_class("heading");
        title.set_halign(gtk::Align::Start);
        grid.attach(&title, 0, 0, 2, 1);
        let set_value = {
            let (weak, id) = (Rc::downgrade(self), id.to_string());
            Rc::new(move |key: &str, value: String| {
                let Some(d) = weak.upgrade() else { return };
                let host = d.host();
                host.update_item(&id, |i| {
                    i.settings.insert(key.to_string(), serde_json::Value::String(value.clone()));
                });
                host.save();
                d.redraw(None);
            })
        };
        let pop = gtk::Popover::new();
        for (row, s) in meta.settings.iter().enumerate() {
            let row = row as i32 + 1;
            match s {
                Setting::Text { key, label, placeholder } => {
                    grid.attach(&gtk::Label::builder().label(*label).halign(gtk::Align::End).css_classes(["dim-label"]).build(), 0, row, 1, 1);
                    let entry = gtk::Entry::builder().placeholder_text(*placeholder).width_chars(26).text(item.setting(key).unwrap_or("")).build();
                    let (sv, k) = (set_value.clone(), *key);
                    entry.connect_activate(move |e| sv(k, e.text().trim().to_string()));
                    let (sv, k, e) = (set_value.clone(), *key, entry.clone());
                    pop.connect_closed(move |_| sv(k, e.text().trim().to_string()));
                    grid.attach(&entry, 1, row, 1, 1);
                }
                Setting::Choice { key, label, options, default } => {
                    grid.attach(&gtk::Label::builder().label(*label).halign(gtk::Align::End).css_classes(["dim-label"]).build(), 0, row, 1, 1);
                    let labels: Vec<&str> = options.iter().map(|o| o.1).collect();
                    let dd = gtk::DropDown::from_strings(&labels);
                    let current = item.setting(key).unwrap_or(default);
                    dd.set_selected(options.iter().position(|o| o.0 == current).unwrap_or(0) as u32);
                    let (sv, k, opts) = (set_value.clone(), *key, *options);
                    dd.connect_selected_notify(move |d| {
                        if let Some(o) = opts.get(d.selected() as usize) {
                            sv(k, o.0.to_string());
                        }
                    });
                    grid.attach(&dd, 1, row, 1, 1);
                }
            }
        }
        pop.set_child(Some(&grid));
        pop.set_parent(area);
        pop.set_position(gtk::PositionType::Right);
        let (w, h) = item.size.px();
        pop.set_pointing_to(Some(&gdk::Rectangle::new((M + w) as i32, M as i32, 1, h as i32)));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    // Edit mode and gallery ----------------------------------------------------------

    pub fn set_editing(self: &Rc<Self>, on: bool, gallery: bool) {
        if on && gallery {
            self.show_gallery();
        } else if let Some(g) = self.gallery.take() {
            self.overlay.remove_overlay(&g);
        }
        self.redraw(None);
        self.update_input();
    }

    fn show_gallery(self: &Rc<Self>) {
        if self.gallery.borrow().is_some() {
            return;
        }
        let sheet = gtk::Box::new(gtk::Orientation::Vertical, 0);
        sheet.add_css_class("gallery");
        sheet.set_halign(gtk::Align::Center);
        sheet.set_valign(gtk::Align::End);
        sheet.set_margin_bottom(104);
        sheet.set_size_request(((self.mon.width - 64) as f64).min(980.0) as i32, ((self.mon.height - 180) as f64).min(460.0) as i32);

        let header = gtk::CenterBox::new();
        header.add_css_class("gallery-header");
        let title = gtk::Label::new(Some("Widgets"));
        title.add_css_class("title-3");
        header.set_start_widget(Some(&title));
        let done = gtk::Button::with_label("Done");
        done.add_css_class("suggested-action");
        let weak = self.host.clone();
        done.connect_clicked(move |_| {
            if let Some(h) = weak.upgrade() {
                h.set_editing(false, None, false);
            }
        });
        header.set_end_widget(Some(&done));
        sheet.append(&header);

        let list = gtk::Box::new(gtk::Orientation::Vertical, 26);
        list.add_css_class("gallery-list");
        for kind in widgets::ALL {
            let meta = widgets::meta(kind);
            let section = gtk::Box::new(gtk::Orientation::Vertical, 3);
            let name = gtk::Label::builder().label(meta.name).halign(gtk::Align::Start).css_classes(["heading"]).build();
            let desc = gtk::Label::builder().label(meta.description).halign(gtk::Align::Start).css_classes(["dim-label"]).build();
            section.append(&name);
            section.append(&desc);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 22);
            row.set_margin_top(10);
            for &size in meta.sizes {
                row.append(&self.preview(kind, size));
            }
            section.append(&row);
            list.append(&section);
        }
        let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        sheet.append(&scroll);
        self.overlay.add_overlay(&sheet);
        *self.gallery.borrow_mut() = Some(sheet);
    }

    fn preview(self: &Rc<Self>, kind: Kind, size: Size) -> gtk::Widget {
        let (w, h) = size.px();
        let item = Item::new(kind, size, 0, 0);
        let area = gtk::DrawingArea::builder().content_width((w * PREVIEW) as i32).content_height((h * PREVIEW) as i32).build();
        area.set_cursor_from_name(Some("pointer"));
        let weak = self.host.clone();
        let draw_item = item.clone();
        area.set_draw_func(move |_, cr, _, _| {
            let Some(host) = weak.upgrade() else { return };
            cr.scale(PREVIEW, PREVIEW);
            rounded(cr, 0.0, 0.0, w, h, RADIUS);
            cr.clip();
            let pal = host.palette_active();
            let ctx = Ctx { w, h, size, pal: &pal, item: &draw_item, hub: &host.hub, assets: &host.assets };
            if !widgets::background(kind, cr, &ctx) {
                set(cr, hex(0x3a3a3e, 1.0));
                let _ = cr.paint();
            }
            widgets::draw(kind, cr, &ctx);
        });
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            let Some(d) = weak.upgrade() else { return };
            if let Some((c, r)) = d.first_free(size.span(), false) {
                let item = Item::new(kind, size, c, r);
                let host = d.host();
                host.layout.borrow_mut().widgets.push(item);
                host.save();
                d.render();
                d.redraw(None);
            }
        });
        area.add_controller(click);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
        b.append(&area);
        b.append(&gtk::Label::builder().label(size.name()).css_classes(["dim-label", "caption"]).build());
        b.set_valign(gtk::Align::Start);
        b.upcast()
    }

    // Desktop icons ------------------------------------------------------------

    /// Brings the icon tiles in line with ~/Desktop and their saved cells.
    pub fn render_icons(self: &Rc<Self>) {
        let host = self.host();
        let items = host.items.borrow().clone();
        let mut changed = false;
        // Fit the saved cells to this display first (in memory only).
        self.reflow();
        let mut keys = Vec::new();
        for it in &items {
            let saved = host.layout.borrow().icons.get(&it.key).copied();
            let pos = match saved {
                Some(p) => p,
                None => {
                    // New on the desktop: where it was dropped, else the next
                    // free cell from the top right.
                    let spot = host.pending.borrow_mut().remove(&it.key).filter(|p| self.can_place(&it.key, p.col, p.row, (1, 1)))
                        .map(|p| (p.col, p.row))
                        .or_else(|| self.first_free((1, 1), true));
                    let Some((c, r)) = spot else { continue };
                    changed = true;
                    IconPos { col: c, row: r }
                }
            };
            host.layout.borrow_mut().icons.insert(it.key.clone(), pos);
            keys.push(it.key.clone());
            if !self.icon_tiles.borrow().iter().any(|t| t.key == it.key) {
                self.add_icon_tile(&it.key);
            }
            self.place_icon(&it.key, pos.col, pos.row);
        }
        self.icon_tiles.borrow_mut().retain(|t| {
            if keys.contains(&t.key) {
                t.area.queue_draw();
                return true;
            }
            self.fixed.remove(&t.area);
            false
        });
        if changed {
            host.save();
        }
    }

    fn icon_area(&self, key: &str) -> Option<gtk::DrawingArea> {
        self.icon_tiles.borrow().iter().find(|t| t.key == key).map(|t| t.area.clone())
    }

    fn place_icon(&self, key: &str, col: i32, row: i32) {
        let Some(area) = self.icon_area(key) else { return };
        let (x, y) = self.cell_pos(col, row);
        area.set_content_width((UNIT - GAP + 2.0 * ICON_PAD) as i32);
        area.set_content_height((UNIT + 12.0) as i32);
        self.fixed.move_(&area, x - ICON_PAD, y - 2.0);
    }

    /// The icon under a window point, if any.
    fn icon_at(&self, x: f64, y: f64) -> Option<String> {
        let (c, r) = self.cell_at(x, y);
        let host = self.host();
        let layout = host.layout.borrow();
        layout.icons.iter().find(|(_, p)| p.col == c && p.row == r).map(|(k, _)| k.clone())
    }

    fn select(&self, key: Option<String>) {
        if *self.selected.borrow() == key {
            return;
        }
        *self.selected.borrow_mut() = key;
        for t in self.icon_tiles.borrow().iter() {
            t.area.queue_draw();
        }
    }

    fn add_icon_tile(self: &Rc<Self>, key: &str) {
        let area = gtk::DrawingArea::new();
        let weak = Rc::downgrade(self);
        let k = key.to_string();
        area.set_draw_func(move |_, cr, w, _| {
            if let Some(d) = weak.upgrade() {
                d.draw_icon(&k, cr, w as f64);
            }
        });
        // Icons sit beneath widget cards.
        match self.cards.borrow().first() {
            Some(first) => {
                self.fixed.put(&area, 0.0, 0.0);
                area.insert_before(&self.fixed, Some(&first.area));
            }
            None => self.fixed.put(&area, 0.0, 0.0),
        }
        self.icon_tiles.borrow_mut().push(IconTile { key: key.to_string(), area: area.clone() });
        self.attach_icon_gestures(&area, key.to_string());
    }

    fn draw_icon(&self, key: &str, cr: &cairo::Context, w: f64) {
        let host = self.host();
        let Some(item) = host.items.borrow().iter().find(|i| i.key == key).cloned() else { return };
        let selected = self.selected.borrow().as_deref() == Some(key);
        let size = 54.0;
        let ix = (w - size) / 2.0;
        if selected {
            fill_rounded(cr, ix - 5.0, 0.0, size + 10.0, size + 8.0, 10.0, hex(0xffffff, 0.18));
        }
        if let Some(icon) = &item.icon {
            let (sw, sh) = (icon.width() as f64, icon.height() as f64);
            let k = size / sw.max(sh);
            let (dw, dh) = (sw * k, sh * k);
            let (dx, dy) = (ix + (size - dw) / 2.0, 4.0 + (size - dh) / 2.0);
            if item.thumb {
                fill_rounded(cr, dx - 2.0, dy - 2.0, dw + 4.0, dh + 4.0, 3.0, hex(0xffffff, 0.95));
            }
            cr.save().ok();
            cr.translate(dx, dy);
            cr.scale(k, k);
            let _ = cr.set_source_surface(icon, 0.0, 0.0);
            cr.source().set_filter(cairo::Filter::Good);
            let _ = cr.paint();
            cr.restore().ok();
        }
        // Label: two lines, centred, legible on any wallpaper.
        let label = t(&item.name, 12.0).w(500).align(0.5).max(w - 2.0).lines(2);
        let (lw, lh) = label.size(cr);
        let ly = size + 10.0;
        if selected {
            fill_rounded(cr, (w - lw) / 2.0 - 5.0, ly - 1.0, lw + 10.0, lh + 2.0, 5.0, hex(0x0a63d6, 1.0));
        } else {
            t(&item.name, 12.0).w(500).align(0.5).max(w - 2.0).lines(2).c(hex(0x000000, 0.75)).at(cr, w / 2.0, ly + 1.0);
        }
        t(&item.name, 12.0).w(500).align(0.5).max(w - 2.0).lines(2).c(hex(0xffffff, 1.0)).at(cr, w / 2.0, ly);
    }

    fn attach_icon_gestures(self: &Rc<Self>, area: &gtk::DrawingArea, key: String) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(1);
        let origin = Rc::new(Cell::new((0.0, 0.0)));
        let start = Rc::new(Cell::new((0.0, 0.0)));
        let moved = Rc::new(Cell::new(false));
        let pointer = |g: &gtk::GestureDrag| g.current_event().and_then(|e| e.position());
        let (weak, o, st, mv) = (Rc::downgrade(self), origin.clone(), start.clone(), moved.clone());
        drag.connect_drag_begin(move |g, _, _| {
            let (Some(d), Some(p)) = (weak.upgrade(), pointer(g)) else { return };
            o.set(d.fixed.child_position(&g.widget().unwrap()));
            st.set(p);
            mv.set(false);
        });
        let (weak, k, o, st, mv) = (Rc::downgrade(self), key.clone(), origin.clone(), start.clone(), moved.clone());
        drag.connect_drag_update(move |g, _, _| {
            let (Some(d), Some((px, py))) = (weak.upgrade(), pointer(g)) else { return };
            let (sx, sy) = st.get();
            let (dx, dy) = (px - sx, py - sy);
            if !mv.get() {
                if dx.hypot(dy) < 6.0 {
                    return;
                }
                mv.set(true);
                d.dragging.set(true);
                d.select(Some(k.clone()));
                g.widget().unwrap().insert_before(&d.fixed, None::<&gtk::Widget>);
            }
            let (ox, oy) = o.get();
            let area = g.widget().unwrap();
            d.fixed.move_(&area, ox + dx, oy + dy);
            let target = d.icon_at(px, py).filter(|t| *t == TRASH && k != TRASH);
            let spot = if target.is_some() { None } else { d.nearest_free(&k, ox + dx + ICON_PAD, oy + dy + 2.0, (1, 1)) };
            d.show_drop(spot.map(|(c, r)| (c, r, (1, 1))));
        });
        let (weak, k, mv) = (Rc::downgrade(self), key.clone(), moved.clone());
        drag.connect_drag_end(move |g, _, _| {
            let Some(d) = weak.upgrade() else { return };
            if !mv.get() {
                return;
            }
            d.dragging.set(false);
            let host = d.host();
            let over_trash = pointer(g).and_then(|(x, y)| d.icon_at(x, y)).is_some_and(|t| t == TRASH) && k != TRASH;
            if over_trash {
                d.show_drop(None);
                host.trash_icon(&k);
                return;
            }
            if let Some((c, r, _)) = d.drop_at.get() {
                host.layout.borrow_mut().icons.insert(k.clone(), IconPos { col: c, row: r });
                host.save();
            }
            d.show_drop(None);
            d.render_icons();
            // Put widgets back above icons.
            if let (Some(area), Some(first)) = (d.icon_area(&k), d.cards.borrow().first()) {
                area.insert_before(&d.fixed, Some(&first.area));
            }
        });
        area.add_controller(drag);

        let click = gtk::GestureClick::new();
        click.set_button(0);
        let (weak, k, mv) = (Rc::downgrade(self), key.clone(), moved.clone());
        click.connect_pressed(move |g, n, x, y| {
            let Some(d) = weak.upgrade() else { return };
            d.select(Some(k.clone()));
            if g.current_button() == 3 {
                d.icon_menu(&g.widget().unwrap(), &k, x, y);
            } else if n == 2 && !mv.get() {
                d.host().open_icon(&k);
            }
        });
        area.add_controller(click);
    }

    fn popup(&self, parent: &gtk::Widget, x: f64, y: f64, entries: Vec<(Option<&str>, bool, Box<dyn Fn()>)>) {
        let pop = gtk::Popover::new();
        pop.add_css_class("widget-menu");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for (label, destructive, f) in entries {
            let Some(label) = label else {
                list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                continue;
            };
            let b = gtk::Button::builder().child(&gtk::Label::builder().label(label).xalign(0.0).build()).css_classes(["flat", "menu-item"]).build();
            if destructive {
                b.add_css_class("destructive");
            }
            let p = pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                f();
            });
            list.append(&b);
        }
        pop.set_child(Some(&list));
        pop.set_parent(parent);
        pop.set_has_arrow(false);
        pop.set_position(gtk::PositionType::Bottom);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    fn icon_menu(self: &Rc<Self>, area: &gtk::Widget, key: &str, x: f64, y: f64) {
        let host = self.host();
        let h = Rc::downgrade(&host);
        let k = key.to_string();
        let act = move |f: fn(&Rc<Host>, &str)| -> Box<dyn Fn()> {
            let (h, k) = (h.clone(), k.clone());
            Box::new(move || {
                if let Some(h) = h.upgrade() {
                    f(&h, &k);
                }
            })
        };
        let mut entries: Vec<(Option<&str>, bool, Box<dyn Fn()>)> = vec![(Some("Open"), false, act(|h, k| h.open_icon(k)))];
        if key == TRASH {
            if icons::trash_full() {
                entries.push((None, false, Box::new(|| {})));
                entries.push((Some("Empty Trash"), true, act(|h, _| h.empty_trash())));
            }
        } else {
            let (weak, k2, a) = (Rc::downgrade(self), key.to_string(), area.clone());
            entries.push((Some("Rename…"), false, Box::new(move || {
                if let Some(d) = weak.upgrade() {
                    let (d, a, k) = (d.clone(), a.clone(), k2.clone());
                    glib::idle_add_local_once(move || d.rename(&a, &k));
                }
            })));
            entries.push((Some("Show in Files"), false, act(|h, k| h.show_in_files(k))));
            entries.push((None, false, Box::new(|| {})));
            entries.push((Some("Move to Trash"), true, act(|h, k| h.trash_icon(k))));
        }
        self.popup(area, x, y, entries);
    }

    fn desktop_menu(self: &Rc<Self>, x: f64, y: f64) {
        let weak = Rc::downgrade(self);
        let (col, row) = self.cell_at(x, y);
        let with = move |f: Box<dyn Fn(&Rc<Desk>)>| -> Box<dyn Fn()> {
            let w = weak.clone();
            Box::new(move || {
                if let Some(d) = w.upgrade() {
                    f(&d);
                }
            })
        };
        let entries: Vec<(Option<&str>, bool, Box<dyn Fn()>)> = vec![
            (Some("Edit Widgets…"), false, with(Box::new(|d| d.host().set_editing(true, Some(d.mon.index), false)))),
            (None, false, Box::new(|| {})),
            (Some("New Folder"), false, with(Box::new(move |d| d.host().new_folder(col, row)))),
            (Some("Open Desktop in Files"), false, with(Box::new(|d| d.host().run(widgets::Action::Open(glib::filename_to_uri(icons::desktop_dir(), None).unwrap().to_string()))))),
            (Some("Open in Terminal"), false, with(Box::new(|d| d.host().spawn(&["kgx", "--working-directory", &icons::desktop_dir().to_string_lossy()])))),
            (None, false, Box::new(|| {})),
            (Some("Change Background…"), false, with(Box::new(|d| d.host().spawn(&["gnome-control-center", "background"])))),
            (Some("Display Settings"), false, with(Box::new(|d| d.host().spawn(&["gnome-control-center", "display"])))),
        ];
        let parent: gtk::Widget = self.fixed.clone().upcast();
        self.popup(&parent, x, y, entries);
    }

    fn rename(self: &Rc<Self>, area: &gtk::Widget, key: &str) {
        let host = self.host();
        let Some(item) = host.items.borrow().iter().find(|i| i.key == key).cloned() else { return };
        let entry = gtk::Entry::builder().text(&item.name).width_chars(22).build();
        let pop = gtk::Popover::builder().child(&entry).build();
        pop.set_parent(area);
        pop.set_position(gtk::PositionType::Bottom);
        let (h, k, p) = (Rc::downgrade(&host), key.to_string(), pop.clone());
        entry.connect_activate(move |e| {
            if let Some(h) = h.upgrade() {
                h.rename_icon(&k, e.text().trim());
            }
            p.popdown();
        });
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
        // Select the name without the extension, like Files does.
        let stem = item.name.rfind('.').filter(|&i| i > 0 && item.kind != ItemKind::Folder).unwrap_or(item.name.chars().count());
        entry.grab_focus();
        entry.select_region(0, stem as i32);
    }

    pub fn destroy(&self) {
        self.cards.borrow_mut().clear();
        self.icon_tiles.borrow_mut().clear();
        self.window.destroy();
    }

    /// Called once a second: redraws only the cards whose clock is due.
    pub fn tick(&self, now: u64, active: bool) {
        let host = self.host();
        let layout = host.layout.borrow();
        for c in self.cards.borrow().iter() {
            let Some(item) = layout.widgets.iter().find(|i| i.id == c.id) else { continue };
            if let Some(period) = widgets::period(item.widget, item.size, active, &item.id, &host.hub) {
                if now % period == 0 {
                    c.area.queue_draw();
                }
            }
        }
    }
}
