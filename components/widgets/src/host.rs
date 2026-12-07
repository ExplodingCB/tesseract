// App-wide state: the layout, live data, and the link to the GNOME Shell
// extension (monitors, desktop focus, edit mode) over D-Bus.

use crate::data::{Hub, Topic};
use crate::desk::{grid_cols, Desk};
use crate::icons::{self, DesktopItem, ItemKind, TRASH};
use crate::layout::{IconPos, Item, Layout};
use crate::material::Wallpaper;
use crate::widgets::{Action, Assets, Kind, Pal};
use gtk::{gio, glib, prelude::*};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A monitor's work area (x, y, width, height) and full geometry.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct MonitorInfo {
    pub index: i32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub geometry: Rect,
    pub primary: bool,
}

#[derive(Deserialize, Clone, Default, Debug)]
pub struct ShellState {
    pub monitors: Vec<MonitorInfo>,
    #[serde(rename = "desktopActive")]
    pub desktop_active: bool,
    #[serde(default)]
    pub editing: bool,
}

pub struct Host {
    pub app: gtk::Application,
    pub hub: Rc<Hub>,
    pub assets: Assets,
    pub wallpaper: Rc<Wallpaper>,
    pub layout: RefCell<Layout>,
    pub state: RefCell<ShellState>,
    pub desks: RefCell<Vec<Rc<Desk>>>,
    pub editing: Cell<bool>,
    /// What's on the desktop: the Trash and ~/Desktop's files.
    pub items: RefCell<Vec<DesktopItem>>,
    /// Where a not-yet-seen desktop file should appear (dropped/created there).
    pub pending: RefCell<HashMap<String, IconPos>>,
    monitors: RefCell<Vec<gio::FileMonitor>>,
    rescan_id: RefCell<Option<glib::SourceId>>,
    /// Pending (debounced) rebuild of the desk after the display changed.
    sync_id: RefCell<Option<glib::SourceId>>,
    /// Old per-monitor layouts are carried over to the primary once.
    migrated: Cell<bool>,
    conn: gio::DBusConnection,
}

const SHELL: &str = "org.gnome.Shell";
const PATH: &str = "/org/local/Widgets";
const IFACE: &str = "org.local.Widgets";

impl Host {
    pub fn new(app: &gtk::Application) -> Option<Rc<Host>> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        let reply = conn
            .call_sync(Some(SHELL), PATH, IFACE, "GetState", None, None, gio::DBusCallFlags::NONE, 5000, gio::Cancellable::NONE)
            .map_err(|e| eprintln!("Widgets: GetState failed: {e}"))
            .ok()?;
        let state: ShellState = serde_json::from_str(reply.child_value(0).str()?).ok()?;
        eprintln!("Widgets: monitors {:?}", state.monitors.iter().map(|m| (m.index, m.width, m.height)).collect::<Vec<_>>());

        let host = Rc::new_cyclic(|weak: &std::rc::Weak<Host>| {
            let w = weak.clone();
            Host {
                app: app.clone(),
                hub: Hub::new(),
                assets: Assets::load(),
                wallpaper: Wallpaper::new(move || {
                    if let Some(h) = w.upgrade() {
                        h.redraw(None);
                    }
                }),
                layout: RefCell::new(Layout::load()),
                state: RefCell::new(ShellState::default()),
                desks: RefCell::new(Vec::new()),
                editing: Cell::new(false),
                items: RefCell::new(icons::scan()),
                pending: RefCell::new(HashMap::new()),
                monitors: RefCell::new(Vec::new()),
                rescan_id: RefCell::new(None),
                sync_id: RefCell::new(None),
                migrated: Cell::new(false),
                conn: conn.clone(),
            }
        });

        let weak = Rc::downgrade(&host);
        host.hub.on_change.borrow_mut().push(Box::new(move |topic| {
            if let Some(h) = weak.upgrade() {
                match topic {
                    Topic::System => h.redraw(Some(Kind::System)),
                    Topic::Media => h.redraw(Some(Kind::NowPlaying)),
                    Topic::Weather => {
                        for k in [Kind::Weather, Kind::Sun, Kind::AirQuality] {
                            h.redraw(Some(k));
                        }
                    }
                    Topic::Claude => h.redraw(Some(Kind::Claude)),
                    Topic::Clean => h.redraw(Some(Kind::Clean)),
                    Topic::Network => h.redraw(Some(Kind::Network)),
                    Topic::Storage => h.redraw(Some(Kind::Storage)),
                    Topic::Github => h.redraw(Some(Kind::Github)),
                    Topic::Tailscale => h.redraw(Some(Kind::Tailscale)),
                    Topic::Timer => h.redraw(Some(Kind::Timer)),
                    Topic::Record => h.redraw(Some(Kind::Recorder)),
                    Topic::CpuCap => h.redraw(Some(Kind::CpuCap)),
                }
            }
        }));

        let weak = Rc::downgrade(&host);
        #[allow(deprecated)]
        conn.signal_subscribe(Some(SHELL), Some(IFACE), Some("StateChanged"), Some(PATH), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, params| {
            let (Some(h), Some(json)) = (weak.upgrade(), params.child_value(0).str().map(String::from)) else { return };
            if let Ok(s) = serde_json::from_str::<ShellState>(&json) {
                h.set_state(s);
            }
        });

        // Keep the icons in step with ~/Desktop and the Trash.
        for file in [gio::File::for_path(icons::desktop_dir()), gio::File::for_uri("trash:///")] {
            if let Ok(mon) = file.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
                let weak = Rc::downgrade(&host);
                mon.connect_changed(move |_, _, _, _| {
                    if let Some(h) = weak.upgrade() {
                        h.queue_rescan();
                    }
                });
                host.monitors.borrow_mut().push(mon);
            }
        }

        // A previous run may have died mid-edit; start from a clean desktop.
        if state.editing {
            conn.call(Some(SHELL), PATH, IFACE, "SetEditing", Some(&(false,).to_variant()), None, gio::DBusCallFlags::NONE, -1, gio::Cancellable::NONE, |_| {});
        }
        host.set_state(state);

        // One wake-up a second for every clock-driven card on every display.
        let weak = Rc::downgrade(&host);
        glib::timeout_add_seconds_local(1, move || {
            let Some(h) = weak.upgrade() else { return glib::ControlFlow::Break };
            let now = glib::real_time() as u64 / 1_000_000;
            let active = h.hub.active.get();
            for d in h.desks.borrow().iter() {
                d.tick(now, active);
            }
            glib::ControlFlow::Continue
        });
        Some(host)
    }

    fn set_state(self: &Rc<Self>, mut s: ShellState) {
        let (dim, edit_ended) = {
            let old = self.state.borrow();
            // A monitor list that is momentarily empty (mid hotplug) says
            // nothing; keep what we had.
            if s.monitors.is_empty() {
                s.monitors = old.monitors.clone();
            }
            (old.desktop_active != s.desktop_active, self.editing.get() && !s.editing)
        };
        *self.state.borrow_mut() = s;
        self.update_demand();
        self.queue_sync();
        if edit_ended {
            self.set_editing(false, None, true);
        } else if dim {
            self.redraw(None);
        }
    }

    /// The only display that carries widgets and icons.
    fn primary_monitor(&self) -> Option<MonitorInfo> {
        let s = self.state.borrow();
        s.monitors.iter().find(|m| m.primary).or(s.monitors.first()).cloned()
    }

    /// Makes the one desk window match the primary monitor. The first desk is
    /// built at once; later changes wait for the display to settle, since
    /// monitors flicker while being plugged or rearranged. Other monitors
    /// are never touched, so nothing can end up on them.
    fn queue_sync(self: &Rc<Self>) {
        if let Some(id) = self.sync_id.take() {
            id.remove();
        }
        let have = self.desks.borrow().first().map(|d| d.mon.clone());
        let want = self.primary_monitor();
        if want.is_none() || want == have {
            return;
        }
        if have.is_none() {
            self.sync_now();
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            if let Some(h) = weak.upgrade() {
                h.sync_id.take();
                h.sync_now();
            }
        });
        *self.sync_id.borrow_mut() = Some(id);
    }

    fn sync_now(self: &Rc<Self>) {
        let Some(want) = self.primary_monitor() else { return };
        if self.desks.borrow().first().is_some_and(|d| d.mon == want) {
            return;
        }
        if !self.migrated.replace(true) {
            let monitors = self.state.borrow().monitors.clone();
            let cols_of = |i: i32| monitors.iter().find(|m| m.index == i).map(|m| grid_cols(m.width));
            if self.layout.borrow_mut().migrate_legacy(want.index, cols_of, grid_cols(want.width)) {
                eprintln!("Widgets: moved items from other monitors onto the primary display");
                self.save();
            }
        }
        for d in self.desks.borrow_mut().drain(..) {
            d.destroy();
        }
        eprintln!("Widgets: desktop on monitor {} ({}x{})", want.index, want.width, want.height);
        let desk = Desk::new(self, want);
        if self.editing.get() {
            desk.set_editing(true, false);
        }
        self.desks.borrow_mut().push(desk);
    }

    pub fn palette(&self) -> Pal {
        Pal::new(self.wallpaper.dark(), !self.state.borrow().desktop_active && !self.editing.get())
    }

    pub fn palette_active(&self) -> Pal {
        Pal::new(self.wallpaper.dark(), false)
    }

    pub fn item(&self, id: &str) -> Option<Item> {
        self.layout.borrow().widgets.iter().find(|i| i.id == id).cloned()
    }

    pub fn update_item(&self, id: &str, f: impl FnOnce(&mut Item)) {
        if let Some(i) = self.layout.borrow_mut().widgets.iter_mut().find(|i| i.id == id) {
            f(i);
        }
    }

    pub fn remove_item(&self, id: &str) {
        self.layout.borrow_mut().widgets.retain(|i| i.id != id);
        self.save();
        self.render_all();
    }

    pub fn save(&self) {
        self.layout.borrow().save();
        self.update_demand();
    }

    pub fn render_all(&self) {
        let desks = self.desks.borrow().clone();
        for d in desks {
            d.render();
        }
        self.update_demand();
    }

    /// Tells the data layer what is on screen and how fast to refresh it.
    pub fn update_demand(&self) {
        let editing = self.editing.get();
        self.hub.active.set(editing || self.state.borrow().desktop_active);
        let wanted = if editing {
            crate::widgets::ALL.into_iter().collect()
        } else {
            self.layout.borrow().widgets.iter().map(|i| i.widget).collect()
        };
        *self.hub.wanted.borrow_mut() = wanted;
        self.hub.refresh_clean();
    }

    pub fn redraw(&self, kind: Option<Kind>) {
        for d in self.desks.borrow().iter() {
            d.redraw(kind);
        }
    }

    fn queue_rescan(self: &Rc<Self>) {
        if let Some(id) = self.rescan_id.take() {
            id.remove();
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            if let Some(h) = weak.upgrade() {
                h.rescan_id.take();
                h.rescan();
            }
        });
        *self.rescan_id.borrow_mut() = Some(id);
    }

    pub fn rescan(self: &Rc<Self>) {
        *self.items.borrow_mut() = icons::scan();
        let keys: Vec<String> = self.items.borrow().iter().map(|i| i.key.clone()).collect();
        self.layout.borrow_mut().icons.retain(|k, _| keys.contains(k));
        let desks = self.desks.borrow().clone();
        for d in desks {
            d.render_icons();
        }
    }

    fn item_path(&self, key: &str) -> Option<std::path::PathBuf> {
        self.items.borrow().iter().find(|i| i.key == key).and_then(|i| i.path.clone())
    }

    pub fn open_icon(self: &Rc<Self>, key: &str) {
        let Some(item) = self.items.borrow().iter().find(|i| i.key == key).cloned() else { return };
        match (item.kind, item.path) {
            (ItemKind::Trash, _) => self.run(Action::Open("trash:///".into())),
            (ItemKind::Launcher, Some(p)) => self.spawn(&["gio", "launch", &p.to_string_lossy()]),
            (_, Some(p)) => {
                if let Ok(uri) = glib::filename_to_uri(&p, None) {
                    self.run(Action::Open(uri.to_string()));
                }
            }
            _ => {}
        }
    }

    pub fn trash_icon(&self, key: &str) {
        if key == TRASH {
            return;
        }
        if let Some(p) = self.item_path(key) {
            if let Err(e) = gio::File::for_path(&p).trash(gio::Cancellable::NONE) {
                eprintln!("Widgets: trash {}: {e}", p.display());
            }
        }
    }

    pub fn empty_trash(&self) {
        self.spawn(&["gio", "trash", "--empty"]);
    }

    pub fn show_in_files(&self, key: &str) {
        if let Some(p) = self.item_path(key) {
            self.spawn(&["nautilus", "--select", &p.to_string_lossy()]);
        }
    }

    pub fn rename_icon(&self, key: &str, name: &str) {
        let Some(p) = self.item_path(key) else { return };
        if name.is_empty() || name.contains('/') || name == key {
            return;
        }
        match gio::File::for_path(&p).set_display_name(name, gio::Cancellable::NONE) {
            Ok(f) => {
                let new_key = f.basename().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default();
                let mut layout = self.layout.borrow_mut();
                if let Some(pos) = layout.icons.remove(key) {
                    layout.icons.insert(new_key, pos);
                }
                drop(layout);
                self.save();
            }
            Err(e) => eprintln!("Widgets: rename: {e}"),
        }
    }

    pub fn new_folder(&self, col: i32, row: i32) {
        let name = icons::unique_name("Untitled Folder");
        self.pending.borrow_mut().insert(name.clone(), IconPos { col, row });
        let _ = std::fs::create_dir_all(icons::desktop_dir().join(&name));
    }

    /// Moves dropped files onto the Desktop, appearing where they were dropped.
    pub fn import_files(&self, paths: Vec<std::path::PathBuf>, col: i32, row: i32) {
        let dir = icons::desktop_dir();
        let mut moves = Vec::new();
        for (i, src) in paths.into_iter().enumerate() {
            if src.parent() == Some(dir.as_path()) {
                continue;
            }
            let Some(name) = src.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            let name = if dir.join(&name).exists() { icons::unique_name(&name) } else { name };
            self.pending.borrow_mut().insert(name.clone(), IconPos { col, row: row + i as i32 });
            moves.push((src, dir.join(name)));
        }
        gio::spawn_blocking(move || {
            for (src, dst) in moves {
                if std::fs::rename(&src, &dst).is_err() {
                    let _ = std::process::Command::new("cp").arg("-a").arg(&src).arg(&dst).status();
                }
            }
        });
    }

    pub fn spawn(&self, argv: &[&str]) {
        if let Err(e) = std::process::Command::new(argv[0]).args(&argv[1..]).spawn() {
            eprintln!("Widgets: {}: {e}", argv[0]);
        }
    }

    pub fn primary_index(&self) -> i32 {
        let s = self.state.borrow();
        s.monitors.iter().find(|m| m.primary).or(s.monitors.first()).map(|m| m.index).unwrap_or(0)
    }

    /// Edit mode on every display; the gallery opens on `gallery`'s display.
    pub fn set_editing(self: &Rc<Self>, on: bool, gallery: Option<i32>, from_shell: bool) {
        let changed = self.editing.get() != on;
        self.editing.set(on);
        self.update_demand();
        let desks = self.desks.borrow().clone();
        for d in &desks {
            d.set_editing(on, on && gallery == Some(d.mon.index));
        }
        if changed && !from_shell {
            self.conn.call(Some(SHELL), PATH, IFACE, "SetEditing", Some(&(on,).to_variant()), None, gio::DBusCallFlags::NONE, -1, gio::Cancellable::NONE, |_| {});
        }
    }

    pub fn run(self: &Rc<Self>, action: Action) {
        match action {
            Action::Open(uri) => {
                if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE) {
                    eprintln!("Widgets: open {uri}: {e}");
                }
            }
            Action::Launch(id) => {
                let want = format!("{id}.desktop");
                if let Some(app) = gio::AppInfo::all().into_iter().find(|a| a.id().is_some_and(|i| i == want)) {
                    let _ = app.launch(&[], gio::AppLaunchContext::NONE);
                }
            }
            Action::LaunchOr(id, cmd) => {
                let want = format!("{id}.desktop");
                match gio::AppInfo::all().into_iter().find(|a| a.id().is_some_and(|i| i == want)) {
                    Some(app) => {
                        let _ = app.launch(&[], gio::AppLaunchContext::NONE);
                    }
                    // The app may not be installed yet; fail silently.
                    None => {
                        let _ = std::process::Command::new(cmd).spawn();
                    }
                }
            }
            Action::CleanRun => self.hub.run_clean(),
            Action::Media(a) => self.hub.media_control(a),
            Action::Seek(f) => self.hub.media_seek(f),
            // Timers need the widget's id; the desk handles them.
            Action::TimerToggle | Action::TimerReset => {}
            Action::Record(mode) => self.hub.record_toggle(&mode),
            Action::CpuCap(mhz, epp) => self.hub.cpucap_set(mhz, epp),
        }
    }
}

