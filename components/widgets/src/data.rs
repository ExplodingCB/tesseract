// Live data for the widgets. Everything slow (processes, HTTP) runs on a
// worker thread; results land in `Data` on the main thread and the cards
// that show them are redrawn.

use crate::draw::surface_from_pixbuf;
use crate::widgets::Kind;
use gtk::{cairo, gdk_pixbuf, gio, glib, prelude::*};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

// CPU budget: nothing is sampled unless a widget on screen shows it, and
// everything slows down while an app window has focus (`Hub::active` false).

const HISTORY: usize = 60;
/// Clean rescans at most this often while on screen...
const CLEAN_EVERY: Duration = Duration::from_secs(6 * 3600);
/// ...or when the desktop comes back into view after at least this long.
const CLEAN_RETURN: Duration = Duration::from_secs(30 * 60);

#[derive(Default, Clone)]
pub struct System {
    pub cpu: f64,
    pub cpu_temp: Option<f64>,
    pub mem_used: f64,
    pub mem_total: f64,
    pub gpu: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub hist_cpu: Vec<f64>,
    pub hist_gpu: Vec<f64>,
    pub hist_mem: Vec<f64>,
}

#[derive(Default, Clone)]
pub struct Media {
    pub bus: String,
    pub player: String,
    pub desktop_entry: Option<String>,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub art_url: Option<String>,
    pub length: f64,
    pub position: f64,
    pub fetched: Option<Instant>,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub track_id: Option<String>,
}

impl Media {
    /// Position now, in microseconds, interpolated since the last poll.
    pub fn position_now(&self) -> f64 {
        let extra = match (self.playing, self.fetched) {
            (true, Some(t)) => t.elapsed().as_micros() as f64,
            _ => 0.0,
        };
        if self.length > 0.0 { (self.position + extra).min(self.length) } else { self.position + extra }
    }
}

#[derive(Clone)]
pub struct Art {
    pub color: cairo::ImageSurface,
    pub gray: cairo::ImageSurface,
    /// Tiny copy; scaled up it is the blurred backdrop.
    pub blur: cairo::ImageSurface,
}

#[derive(Default, Clone)]
pub struct Net {
    pub label: String,
    pub down: f64,
    pub up: f64,
    pub hist_down: Vec<f64>,
    pub hist_up: Vec<f64>,
}

#[derive(Clone)]
pub struct Disk {
    pub name: String,
    pub total: f64,
    pub free: f64,
}

#[derive(Default, Clone)]
pub struct Github {
    pub login: String,
    pub total: u32,
    /// (date "YYYY-MM-DD", contributions), oldest first.
    pub days: Vec<(String, u32)>,
    pub error: bool,
}

#[derive(Clone)]
pub struct Peer {
    pub name: String,
    pub online: bool,
    pub me: bool,
}

#[derive(Clone)]
pub struct Air {
    pub aqi: i64,
    pub uv: f64,
    pub pm25: f64,
}

#[derive(Default, Clone)]
pub struct TimerState {
    pub started: Option<Instant>,
    pub elapsed: f64,
    pub done: bool,
}

impl TimerState {
    pub fn elapsed_now(&self) -> f64 {
        self.elapsed + self.started.map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0)
    }
}

/// The audio recorder (one at a time, whichever Recorder widget started it).
#[derive(Default, Clone)]
pub struct RecState {
    pub started: Option<Instant>,
    /// The finished file from the last recording, if any.
    pub last: Option<std::path::PathBuf>,
    pub failed: bool,
}

/// The CPU boost-clock limit (cpufreq) and the CPU temperature.
#[derive(Default, Clone, Copy, PartialEq)]
pub struct CpuCap {
    /// Highest clock the cores may boost to, and the hardware maximum, MHz.
    pub limit: u32,
    pub max: u32,
    pub temp: Option<f64>,
    /// A change is being applied.
    pub busy: bool,
}

#[derive(Default, Clone)]
pub struct Claude {
    pub session: Option<(f64, String)>,
    pub weekly: Option<(f64, String)>,
    pub error: bool,
}

/// What PC Clean could free, and startup entries it hasn't seen before.
#[derive(Clone, Debug, PartialEq)]
pub struct Clean {
    pub bytes: f64,
    pub new_startup: usize,
}

/// The Clean widget's button: idle, running `pc-clean clean`, or showing the result.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum CleanRun {
    #[default]
    Idle,
    Running,
    Freed(f64),
}

#[derive(Clone)]
pub struct Weather {
    pub place: String,
    pub auto: bool,
    pub lat: f64,
    pub lon: f64,
    pub temp: i64,
    pub code: i64,
    pub is_day: bool,
    pub high: i64,
    pub low: i64,
    /// (hour label hour, temp, code, is_day)
    pub hourly: Vec<(u32, i64, i64, bool)>,
    /// (weekday 0=Sun.., low, high, code)
    pub daily: Vec<(u32, i64, i64, i64)>,
    /// Today's and tomorrow's sunrise/sunset, "YYYY-MM-DDTHH:MM" local to the place.
    pub sun: Vec<(String, String)>,
    /// The place's UTC offset, seconds.
    pub utc_offset: i64,
}

#[derive(Default)]
pub struct Data {
    pub system: System,
    pub media: Option<Media>,
    pub art: HashMap<String, Art>,
    pub icons: HashMap<String, Option<cairo::ImageSurface>>,
    pub claude: Claude,
    /// None until the first scan lands; Err if it failed and nothing older is kept.
    pub clean: Option<Result<Clean, ()>>,
    pub clean_run: CleanRun,
    pub net: Net,
    pub disks: Vec<Disk>,
    pub github: Github,
    pub peers: Option<Vec<Peer>>,
    pub air: HashMap<String, Result<Air, ()>>,
    air_at: HashMap<String, Instant>,
    pub timers: HashMap<String, TimerState>,
    pub rec: RecState,
    pub cpucap: CpuCap,
    /// Keyed by "city|units"; None while loading, Err on failure.
    pub weather: HashMap<String, Result<Weather, ()>>,
    weather_at: HashMap<String, Instant>,
    ip_place: Option<(String, f64, f64)>,
    last_player: Option<String>,
}

pub type Shared = Rc<RefCell<Data>>;

#[derive(Clone, Copy, PartialEq)]
pub enum Topic {
    System,
    Media,
    Weather,
    Claude,
    Clean,
    Network,
    Storage,
    Github,
    Tailscale,
    Timer,
    Record,
    CpuCap,
}

pub struct Hub {
    pub data: Shared,
    pub on_change: RefCell<Vec<Box<dyn Fn(Topic)>>>,
    conn: Option<gio::DBusConnection>,
    /// The desktop has focus (or widgets are being edited): full refresh rate.
    pub active: Cell<bool>,
    /// Widget kinds currently on screen; only their data is sampled.
    pub wanted: RefCell<HashSet<Kind>>,
    claude_monitor: RefCell<Option<gio::FileMonitor>>,
    clean_at: Cell<Option<Instant>>,
    clean_busy: Cell<bool>,
    clean_active: Cell<bool>,
    rec_proc: RefCell<Option<gio::Subprocess>>,
}

impl Hub {
    pub fn new() -> Rc<Hub> {
        let hub = Rc::new(Hub {
            data: Rc::new(RefCell::new(Data::default())),
            on_change: RefCell::new(Vec::new()),
            conn: gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok(),
            active: Cell::new(true),
            wanted: RefCell::new(HashSet::new()),
            claude_monitor: RefCell::new(None),
            clean_at: Cell::new(None),
            clean_busy: Cell::new(false),
            clean_active: Cell::new(false),
            rec_proc: RefCell::new(None),
        });
        hub.start();
        hub
    }

    pub fn wants(&self, kind: Kind) -> bool {
        self.wanted.borrow().contains(&kind)
    }

    /// `active` seconds while the desktop has focus, `idle` otherwise.
    fn pace(&self, active: u64, idle: u64) -> Duration {
        Duration::from_secs(if self.active.get() { active } else { idle })
    }

    fn changed(&self, topic: Topic) {
        for f in self.on_change.borrow().iter() {
            f(topic);
        }
    }

    fn start(self: &Rc<Self>) {
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let mut prev: Option<(f64, f64)> = None;
            let temp_path = cpu_temp_path();
            let nvml = Nvml::open();
            loop {
                if hub.wants(Kind::System) {
                    let (cpu, mem) = sample_cpu_mem(&mut prev);
                    let temp = temp_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| s.trim().parse::<f64>().ok()).map(|t| t / 1000.0);
                    let gpu = match &nvml {
                        Some(n) => n.sample(),
                        None => gio::spawn_blocking(sample_gpu_smi).await.ok().flatten(),
                    };
                    {
                        let mut d = hub.data.borrow_mut();
                        let s = &mut d.system;
                        s.cpu = cpu;
                        s.cpu_temp = temp;
                        (s.mem_used, s.mem_total) = mem;
                        s.gpu = gpu.map(|g| g.0);
                        s.gpu_temp = gpu.map(|g| g.1);
                        let mem_pct = if mem.1 > 0.0 { 100.0 * mem.0 / mem.1 } else { 0.0 };
                        push(&mut s.hist_cpu, cpu);
                        push(&mut s.hist_gpu, gpu.map(|g| g.0).unwrap_or(0.0));
                        push(&mut s.hist_mem, mem_pct);
                    }
                    hub.changed(Topic::System);
                } else {
                    prev = None;
                }
                glib::timeout_future(hub.pace(2, 10)).await;
            }
        });

        let hub = self.clone();
        glib::spawn_future_local(async move {
            let mut prev: Option<(u64, u64, Instant)> = None;
            loop {
                if hub.wants(Kind::Network) {
                    if let Some((label, rx, tx)) = read_net() {
                        if let Some((prx, ptx, t)) = prev {
                            let dt = t.elapsed().as_secs_f64().max(0.1);
                            let mut d = hub.data.borrow_mut();
                            let n = &mut d.net;
                            n.label = label;
                            n.down = rx.saturating_sub(prx) as f64 / dt;
                            n.up = tx.saturating_sub(ptx) as f64 / dt;
                            let (down, up) = (n.down, n.up);
                            push(&mut n.hist_down, down);
                            push(&mut n.hist_up, up);
                        }
                        prev = Some((rx, tx, Instant::now()));
                        hub.changed(Topic::Network);
                    }
                } else {
                    prev = None;
                }
                glib::timeout_future(hub.pace(2, 10)).await;
            }
        });

        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                if hub.wants(Kind::Storage) {
                    let disks = gio::spawn_blocking(read_disks).await.unwrap_or_default();
                    hub.data.borrow_mut().disks = disks;
                    hub.changed(Topic::Storage);
                    glib::timeout_future(hub.pace(60, 300)).await;
                } else {
                    glib::timeout_future(Duration::from_secs(3)).await;
                }
            }
        });

        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                if hub.wants(Kind::Github) {
                    let gh = gio::spawn_blocking(fetch_github).await.ok().flatten();
                    {
                        let mut d = hub.data.borrow_mut();
                        match gh {
                            Some(g) => d.github = g,
                            None => d.github.error = d.github.days.is_empty(),
                        }
                    }
                    hub.changed(Topic::Github);
                    glib::timeout_future(Duration::from_secs(3600)).await;
                } else {
                    glib::timeout_future(Duration::from_secs(3)).await;
                }
            }
        });

        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                if hub.wants(Kind::Tailscale) {
                    let peers = gio::spawn_blocking(read_tailscale).await.ok().flatten();
                    hub.data.borrow_mut().peers = Some(peers.unwrap_or_default());
                    hub.changed(Topic::Tailscale);
                    glib::timeout_future(hub.pace(60, 300)).await;
                } else {
                    glib::timeout_future(Duration::from_secs(3)).await;
                }
            }
        });

        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                if !hub.wants(Kind::NowPlaying) {
                    glib::timeout_future(Duration::from_secs(3)).await;
                    continue;
                }
                hub.poll_media().await;
                let playing = hub.data.borrow().media.as_ref().is_some_and(|m| m.playing);
                let ms = match (playing, hub.active.get()) {
                    (true, true) => 1500,
                    (true, false) => 5000,
                    (false, true) => 4000,
                    (false, false) => 10000,
                };
                glib::timeout_future(Duration::from_millis(ms)).await;
            }
        });

        // The CPU Clock widget: two sysfs reads every few seconds, only while it is on screen.
        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                if hub.wants(Kind::CpuCap) {
                    hub.read_cpucap();
                }
                glib::timeout_future(hub.pace(3, 10)).await;
            }
        });

        // The only clock the Clean widget has: one wake-up every few hours.
        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(CLEAN_EVERY).await;
                hub.refresh_clean();
            }
        });

        // Claude usage comes from the same place as the top-bar indicator:
        // the helper's cache file, which every refresh rewrites. Watching it
        // keeps the widget and the bar on identical numbers with no extra
        // probes. The helper is only run here if nothing else has refreshed
        // it lately (the top-bar indicator disabled, say).
        let limits = claude_cache_file();
        if let Some(dir) = limits.parent() {
            let _ = std::fs::create_dir_all(dir);
            if let Ok(mon) = gio::File::for_path(dir).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
                let weak = Rc::downgrade(self);
                let name = limits.file_name().map(|n| n.to_owned());
                mon.connect_changed(move |_, file, other, _| {
                    let hit = |f: Option<&gio::File>| f.and_then(|f| f.basename()).map(|b| b.into_os_string()) == name;
                    if let Some(hub) = weak.upgrade().filter(|_| hit(Some(file)) || hit(other)) {
                        hub.read_claude();
                    }
                });
                // The monitor lives as long as the hub.
                self.claude_monitor.replace(Some(mon));
            }
        }
        let hub = self.clone();
        glib::spawn_future_local(async move {
            loop {
                if hub.wants(Kind::Claude) {
                    let age = std::fs::metadata(claude_cache_file()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                    if age.is_none_or(|a| a > Duration::from_secs(300)) {
                        let _ = gio::spawn_blocking(|| run(&["/usr/share/omarchy/bin/omarchy-agent-usage-claude", "--limits-only"])).await;
                    }
                    hub.read_claude();
                }
                glib::timeout_future(Duration::from_secs(60)).await;
            }
        });
    }

    fn read_cpucap(&self) {
        static TEMP: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        let khz = |f: &str| std::fs::read_to_string(format!("/sys/devices/system/cpu/cpufreq/policy0/{f}")).ok()?.trim().parse::<u32>().ok();
        let temp = TEMP
            .get_or_init(cpu_temp_path)
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(|t| t / 1000.0);
        let (limit, max) = (khz("scaling_max_freq").unwrap_or(0) / 1000, khz("cpuinfo_max_freq").unwrap_or(0) / 1000);
        let new = CpuCap { limit, max, temp, busy: self.data.borrow().cpucap.busy };
        let changed = {
            let mut d = self.data.borrow_mut();
            let changed = d.cpucap != new;
            d.cpucap = new;
            changed
        };
        if changed {
            self.changed(Topic::CpuCap);
        }
    }

    /// The CPU Clock modes: caps the boost clock at `mhz` (0 lifts the cap) and
    /// sets the power preference. The root helper is allowed without a password by polkit.
    pub fn cpucap_set(self: &Rc<Self>, mhz: u32, epp: &'static str) {
        {
            let mut d = self.data.borrow_mut();
            if d.cpucap.busy {
                return;
            }
            d.cpucap.busy = true;
        }
        self.changed(Topic::CpuCap);
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let arg = if mhz == 0 { "off".to_string() } else { mhz.to_string() };
            let _ = gio::spawn_blocking(move || {
                if epp.is_empty() || mhz == 0 {
                    run(&["pkexec", "/usr/local/bin/cpu-cap-apply", &arg])
                } else {
                    run(&["pkexec", "/usr/local/bin/cpu-cap-apply", &arg, epp])
                }
            })
            .await;
            hub.data.borrow_mut().cpucap.busy = false;
            hub.read_cpucap();
            hub.changed(Topic::CpuCap);
        });
    }

    /// Scans for the Clean widget when it is on screen and the numbers are
    /// stale: at start, when it first appears, every few hours, and when the
    /// desktop comes back into view after a while. Called whenever demand
    /// changes; it does nothing at all the rest of the time.
    pub fn refresh_clean(self: &Rc<Self>) {
        let active = self.active.get();
        let came_back = active && !self.clean_active.replace(active);
        if !self.wants(Kind::Clean) || self.clean_busy.get() || self.data.borrow().clean_run != CleanRun::Idle {
            return;
        }
        let age = self.clean_at.get().map(|t| t.elapsed());
        let stale = match age {
            None => true,
            Some(a) => a >= CLEAN_EVERY || (came_back && a >= CLEAN_RETURN),
        };
        if !stale {
            return;
        }
        self.clean_busy.set(true);
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(read_clean).await.ok().flatten();
            hub.clean_busy.set(false);
            hub.clean_at.set(Some(Instant::now()));
            {
                let mut d = hub.data.borrow_mut();
                match found {
                    Some(c) => d.clean = Some(Ok(c)),
                    // Keep older numbers if a later scan fails.
                    None if !matches!(d.clean, Some(Ok(_))) => d.clean = Some(Err(())),
                    None => {}
                }
            }
            hub.changed(Topic::Clean);
        });
    }

    /// The Clean button: frees the default items, then shows what was freed
    /// for a few seconds and rescans. Root items raise one pkexec prompt.
    pub fn run_clean(self: &Rc<Self>) {
        if self.data.borrow().clean_run != CleanRun::Idle {
            return;
        }
        self.data.borrow_mut().clean_run = CleanRun::Running;
        self.changed(Topic::Clean);
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let freed = gio::spawn_blocking(run_clean).await.ok().flatten();
            // Cancelled or failed: straight back to normal. Otherwise show the
            // result briefly, then rescan once.
            let shown = freed.filter(|f| *f > 0.0);
            hub.data.borrow_mut().clean_run = shown.map_or(CleanRun::Idle, CleanRun::Freed);
            hub.changed(Topic::Clean);
            if freed.is_none() {
                return;
            }
            if shown.is_some() {
                glib::timeout_future(Duration::from_secs(5)).await;
                hub.data.borrow_mut().clean_run = CleanRun::Idle;
            }
            hub.clean_at.set(None);
            hub.refresh_clean();
            hub.changed(Topic::Clean);
        });
    }

    fn read_claude(&self) {
        let parsed = std::fs::read_to_string(claude_cache_file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        {
            let mut d = self.data.borrow_mut();
            match parsed {
                Some(v) => {
                    let now = glib::DateTime::now_utc().unwrap();
                    let find = |prefix: &str| {
                        v["limits"].as_array()?.iter().find(|l| l["label"].as_str().is_some_and(|s| s.starts_with(prefix))).map(|l| {
                            let resets = l["resetsAt"].as_str().unwrap_or("").to_string();
                            // Same rules as the bar: an elapsed window counts as unused,
                            // and percentages round half up.
                            let expired = glib::DateTime::from_iso8601(&resets, None).is_ok_and(|r| r.difference(&now).as_seconds() <= 0);
                            let pct = if expired { 0.0 } else { (l["percent"].as_f64().unwrap_or(0.0).max(0.0) * 100.0).round() };
                            (pct, resets)
                        })
                    };
                    d.claude = Claude { session: find("Session"), weekly: find("Weekly"), error: false };
                }
                None => d.claude.error = d.claude.session.is_none(),
            }
        }
        self.changed(Topic::Claude);
    }

    // Media ------------------------------------------------------------------

    async fn call(&self, dest: &str, path: &str, iface: &str, method: &str, args: Option<glib::Variant>) -> Option<glib::Variant> {
        let conn = self.conn.as_ref()?;
        conn.call_future(Some(dest), path, iface, method, args.as_ref(), None, gio::DBusCallFlags::NONE, 1500)
            .await
            .ok()
    }

    async fn props(&self, bus: &str, iface: &str) -> HashMap<String, glib::Variant> {
        let mut out = HashMap::new();
        if let Some(v) = self.call(bus, "/org/mpris/MediaPlayer2", "org.freedesktop.DBus.Properties", "GetAll", Some((iface,).to_variant())).await {
            let dict = v.child_value(0);
            for i in 0..dict.n_children() {
                let e = dict.child_value(i);
                if let Some(k) = e.child_value(0).str() {
                    out.insert(k.to_string(), e.child_value(1).as_variant().unwrap_or(e.child_value(1)));
                }
            }
        }
        out
    }

    async fn players(&self) -> Vec<(String, HashMap<String, glib::Variant>, HashMap<String, glib::Variant>)> {
        let names: Vec<String> = self
            .call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", None)
            .await
            .and_then(|v| v.child_value(0).get::<Vec<String>>())
            .unwrap_or_default();
        let mut out = Vec::new();
        for bus in names.into_iter().filter(|n| n.starts_with("org.mpris.MediaPlayer2.")) {
            let player = self.props(&bus, "org.mpris.MediaPlayer2.Player").await;
            let root = self.props(&bus, "org.mpris.MediaPlayer2").await;
            out.push((bus, player, root));
        }
        out
    }

    async fn poll_media(self: &Rc<Self>) {
        let players = self.players().await;
        let status = |p: &HashMap<String, glib::Variant>| p.get("PlaybackStatus").and_then(|v| v.str().map(String::from)).unwrap_or_default();
        let last = self.data.borrow().last_player.clone();
        let pick = players
            .iter()
            .find(|p| status(&p.1) == "Playing")
            .or_else(|| players.iter().find(|p| Some(&p.0) == last.as_ref()))
            .or_else(|| players.iter().find(|p| status(&p.1) == "Paused"));
        let media = pick.map(|(bus, p, root)| {
            let md: HashMap<String, glib::Variant> = p
                .get("Metadata")
                .map(|v| {
                    (0..v.n_children())
                        .filter_map(|i| {
                            let e = v.child_value(i);
                            Some((e.child_value(0).str()?.to_string(), e.child_value(1).as_variant()?))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let s = |k: &str| md.get(k).and_then(|v| v.str().map(String::from));
            let num = |v: Option<&glib::Variant>| v.and_then(|v| v.get::<i64>().or_else(|| v.get::<u64>().map(|u| u as i64))).unwrap_or(0) as f64;
            Media {
                bus: bus.clone(),
                player: root.get("Identity").and_then(|v| v.str().map(String::from)).unwrap_or_else(|| bus[23..].to_string()),
                desktop_entry: root.get("DesktopEntry").and_then(|v| v.str().map(String::from)),
                playing: status(p) == "Playing",
                title: s("xesam:title").unwrap_or_default(),
                artist: md.get("xesam:artist").and_then(|v| v.get::<Vec<String>>()).map(|a| a.join(", ")).or_else(|| s("xesam:album")).unwrap_or_default(),
                art_url: s("mpris:artUrl").filter(|u| !u.is_empty()),
                length: num(md.get("mpris:length")),
                position: num(p.get("Position")),
                fetched: Some(Instant::now()),
                can_next: p.get("CanGoNext").and_then(|v| v.get::<bool>()).unwrap_or(false),
                can_prev: p.get("CanGoPrevious").and_then(|v| v.get::<bool>()).unwrap_or(false),
                can_seek: p.get("CanSeek").and_then(|v| v.get::<bool>()).unwrap_or(false),
                track_id: s("mpris:trackid"),
            }
        });
        if let Some(m) = &media {
            if m.playing {
                self.data.borrow_mut().last_player = Some(m.bus.clone());
            }
            if let Some(url) = m.art_url.clone() {
                if !self.data.borrow().art.contains_key(&url) {
                    self.load_art(url);
                }
            }
            if let Some(entry) = m.desktop_entry.clone() {
                self.icon(&entry, 32);
            }
        }
        self.data.borrow_mut().media = media.filter(|m| !m.title.is_empty());
        self.changed(Topic::Media);
    }

    fn load_art(self: &Rc<Self>, url: String) {
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let u = url.clone();
            let bytes = gio::spawn_blocking(move || -> Option<Vec<u8>> {
                if let Some(path) = u.strip_prefix("file://") {
                    std::fs::read(glib::Uri::unescape_string(path, None::<&str>).map(|s| s.to_string()).unwrap_or(path.to_string())).ok()
                } else if u.starts_with("http") {
                    std::process::Command::new("curl").args(["-sfL", "--max-time", "15", &u]).output().ok().filter(|o| o.status.success()).map(|o| o.stdout)
                } else {
                    None
                }
            })
            .await
            .ok()
            .flatten();
            let Some(bytes) = bytes else { return };
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
            let Ok(pix) = gdk_pixbuf::Pixbuf::from_stream_at_scale(&stream, 300, 300, true, gio::Cancellable::NONE) else { return };
            let tiny = pix.scale_simple(12, 12, gdk_pixbuf::InterpType::Bilinear).unwrap_or(pix.clone());
            let art = Art { color: surface_from_pixbuf(&pix, false), gray: surface_from_pixbuf(&pix, true), blur: surface_from_pixbuf(&tiny, false) };
            {
                let mut d = hub.data.borrow_mut();
                if d.art.len() > 20 {
                    d.art.clear();
                }
                d.art.insert(url, art);
            }
            hub.changed(Topic::Media);
        });
    }

    pub fn media_control(self: &Rc<Self>, action: &'static str) {
        let Some(bus) = self.data.borrow().media.as_ref().map(|m| m.bus.clone()) else { return };
        if action == "PlayPause" {
            if let Some(m) = self.data.borrow_mut().media.as_mut() {
                m.position = m.position_now();
                m.fetched = Some(Instant::now());
                m.playing = !m.playing;
            }
            self.changed(Topic::Media);
        }
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let iface = if action == "Raise" { "org.mpris.MediaPlayer2" } else { "org.mpris.MediaPlayer2.Player" };
            hub.call(&bus, "/org/mpris/MediaPlayer2", iface, action, None).await;
            if action != "Raise" {
                glib::timeout_future(Duration::from_millis(250)).await;
                hub.poll_media().await;
            }
        });
    }

    pub fn media_seek(self: &Rc<Self>, fraction: f64) {
        let Some((bus, track, pos)) = self.data.borrow().media.as_ref().and_then(|m| {
            Some((m.bus.clone(), m.track_id.clone()?, m.length * fraction.clamp(0.0, 1.0)))
        }) else {
            return;
        };
        if let Some(m) = self.data.borrow_mut().media.as_mut() {
            m.position = pos;
            m.fetched = Some(Instant::now());
        }
        self.changed(Topic::Media);
        let hub = self.clone();
        glib::spawn_future_local(async move {
            let Ok(path) = glib::variant::ObjectPath::try_from(track) else { return };
            hub.call(&bus, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "SetPosition", Some((path, pos as i64).to_variant())).await;
        });
    }

    /// An icon from the current theme as a surface (cached; loads lazily).
    pub fn icon(&self, name: &str, size: i32) -> Option<cairo::ImageSurface> {
        let key = format!("{name}@{size}");
        if let Some(s) = self.data.borrow().icons.get(&key) {
            return s.clone();
        }
        let surf = gtk::gdk::Display::default().and_then(|display| {
            let theme = gtk::IconTheme::for_display(&display);
            if !theme.has_icon(name) {
                return None;
            }
            let paintable = theme.lookup_icon(name, &[], size, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
            let path = paintable.file()?.path()?;
            let pix = gdk_pixbuf::Pixbuf::from_file_at_scale(path, size, size, true).ok()?;
            Some(surface_from_pixbuf(&pix, false))
        });
        self.data.borrow_mut().icons.insert(key, surf.clone());
        surf
    }

    // Weather ----------------------------------------------------------------

    /// Current forecast for a widget's settings; starts a fetch when stale.
    pub fn weather(self: &Rc<Self>, city: &str, units: &str) -> Option<Result<Weather, ()>> {
        let key = format!("{city}|{units}");
        let stale = self.data.borrow().weather_at.get(&key).is_none_or(|t| t.elapsed() > Duration::from_secs(600));
        if stale {
            self.data.borrow_mut().weather_at.insert(key.clone(), Instant::now());
            let hub = self.clone();
            let (city, units) = (city.to_string(), units.to_string());
            glib::spawn_future_local(async move {
                let ip = hub.data.borrow().ip_place.clone();
                let result = gio::spawn_blocking(move || fetch_weather(&city, &units, ip)).await.ok().flatten();
                {
                    let mut d = hub.data.borrow_mut();
                    match result {
                        Some((w, ip)) => {
                            if ip.is_some() {
                                d.ip_place = ip;
                            }
                            d.weather.insert(key, Ok(w));
                        }
                        None => {
                            d.weather.entry(key).or_insert(Err(()));
                        }
                    }
                }
                hub.changed(Topic::Weather);
            });
        }
        self.data.borrow().weather.get(&format!("{city}|{units}")).cloned()
    }
}

impl Hub {
    /// Air quality for the same place as a Weather widget with this city.
    pub fn air(self: &Rc<Self>, city: &str) -> Option<Result<Air, ()>> {
        let key = city.to_string();
        let place = match self.weather(city, "f")? {
            Ok(w) => (w.lat, w.lon),
            Err(()) => return Some(Err(())),
        };
        let stale = self.data.borrow().air_at.get(&key).is_none_or(|t| t.elapsed() > Duration::from_secs(1800));
        if stale {
            self.data.borrow_mut().air_at.insert(key.clone(), Instant::now());
            let hub = self.clone();
            let k = key.clone();
            glib::spawn_future_local(async move {
                let air = gio::spawn_blocking(move || {
                    let r = curl_json(&format!(
                        "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={}&longitude={}&current=us_aqi,uv_index,pm2_5",
                        place.0, place.1
                    ))?;
                    let c = &r["current"];
                    Some(Air { aqi: c["us_aqi"].as_f64()?.round() as i64, uv: c["uv_index"].as_f64().unwrap_or(0.0), pm25: c["pm2_5"].as_f64().unwrap_or(0.0) })
                })
                .await
                .ok()
                .flatten();
                hub.data.borrow_mut().air.insert(k, air.ok_or(()));
                hub.changed(Topic::Weather);
            });
        }
        self.data.borrow().air.get(&key).cloned()
    }

    pub fn timer(&self, id: &str) -> TimerState {
        self.data.borrow().timers.get(id).cloned().unwrap_or_default()
    }

    /// Start/pause (or reset once finished). Fires a notification at the end.
    pub fn timer_toggle(self: &Rc<Self>, id: &str, duration: f64, label: &str) {
        let mut t = self.timer(id);
        if t.done {
            t = TimerState::default();
        } else if t.started.is_some() {
            t.elapsed = t.elapsed_now();
            t.started = None;
        } else {
            t.started = Some(Instant::now());
            let left = (duration - t.elapsed).max(0.0);
            let (hub, id, label, run) = (self.clone(), id.to_string(), label.to_string(), t.started);
            glib::timeout_add_local_once(Duration::from_secs_f64(left), move || {
                let mut timer = hub.timer(&id);
                // Still the same run (not paused or reset since)?
                if timer.started != run || timer.started.is_none() {
                    return;
                }
                timer.started = None;
                timer.elapsed = duration;
                timer.done = true;
                hub.data.borrow_mut().timers.insert(id, timer);
                hub.changed(Topic::Timer);
                if let Some(app) = gio::Application::default() {
                    let n = gio::Notification::new(if label.is_empty() { "Timer" } else { &label });
                    n.set_body(Some("Time's up."));
                    app.send_notification(Some("widgets-timer"), &n);
                }
            });
        }
        self.data.borrow_mut().timers.insert(id.to_string(), t);
        self.changed(Topic::Timer);
    }

    pub fn timer_reset(&self, id: &str) {
        self.data.borrow_mut().timers.remove(id);
        self.changed(Topic::Timer);
    }

    pub fn rec(&self) -> RecState {
        self.data.borrow().rec.clone()
    }

    pub fn recordings_dir() -> std::path::PathBuf {
        glib::user_special_dir(glib::UserDirectory::Music)
            .unwrap_or_else(|| glib::home_dir().join("Music"))
            .join("Recordings")
    }

    /// Start recording, or stop and save. `mode` is "both", "computer" or "mic".
    /// ffmpeg reads the default microphone and/or the default output's monitor
    /// (everything you hear) and mixes them into one file.
    pub fn record_toggle(self: &Rc<Self>, mode: &str) {
        if let Some(proc) = self.rec_proc.borrow().as_ref() {
            // SIGINT lets ffmpeg finish the file properly; wait_async then reports it.
            proc.send_signal(libc::SIGINT);
            return;
        }
        let dir = Self::recordings_dir();
        let _ = std::fs::create_dir_all(&dir);
        let stamp = glib::DateTime::now_local().ok().and_then(|d| d.format("%Y-%m-%d %H.%M.%S").ok()).map(|s| s.to_string()).unwrap_or_else(|| "recording".into());
        let path = dir.join(format!("Recording {stamp}.m4a"));
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"].map(String::from).to_vec();
        let (mic, computer) = (mode != "computer", mode != "mic");
        let mut n = 0;
        for (on, dev) in [(mic, "@DEFAULT_SOURCE@"), (computer, "@DEFAULT_MONITOR@")] {
            if on {
                args.extend(["-f", "pulse", "-i", dev].map(String::from));
                n += 1;
            }
        }
        if n == 2 {
            args.extend(["-filter_complex", "amix=inputs=2:duration=longest:normalize=0"].map(String::from));
        }
        // Fragmented MP4 stays playable even if the host dies mid-recording.
        args.extend(["-ac", "2", "-c:a", "aac", "-b:a", "192k", "-movflags", "frag_keyframe+empty_moov"].map(String::from));
        args.push(path.to_string_lossy().into_owned());
        let argv: Vec<&std::ffi::OsStr> = std::iter::once("ffmpeg").chain(args.iter().map(|a| a.as_str())).map(std::ffi::OsStr::new).collect();
        let proc = match gio::Subprocess::newv(&argv, gio::SubprocessFlags::STDERR_PIPE) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Widgets: record: {e}");
                self.data.borrow_mut().rec.failed = true;
                self.changed(Topic::Record);
                return;
            }
        };
        *self.rec_proc.borrow_mut() = Some(proc.clone());
        {
            let mut d = self.data.borrow_mut();
            d.rec.started = Some(Instant::now());
            d.rec.failed = false;
        }
        self.changed(Topic::Record);
        let hub = self.clone();
        proc.clone().wait_async(gio::Cancellable::NONE, move |_| {
            let ok = path.metadata().map(|m| m.len() > 1024).unwrap_or(false);
            *hub.rec_proc.borrow_mut() = None;
            {
                let mut d = hub.data.borrow_mut();
                d.rec.started = None;
                d.rec.failed = !ok;
                if ok {
                    d.rec.last = Some(path.clone());
                }
            }
            hub.changed(Topic::Record);
            if ok && let Some(app) = gio::Application::default() {
                let n = gio::Notification::new("Recording saved");
                n.set_body(path.file_name().and_then(|f| f.to_str()));
                app.send_notification(Some("widgets-recorder"), &n);
            }
        });
    }
}

fn claude_cache_file() -> std::path::PathBuf {
    glib::user_cache_dir().join("omarchy").join("agent-usage").join("claude-limits.json")
}

fn push(v: &mut Vec<f64>, x: f64) {
    v.push(x);
    if v.len() > HISTORY {
        v.remove(0);
    }
}

fn run(argv: &[&str]) -> Option<String> {
    let out = std::process::Command::new(argv[0]).args(&argv[1..]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `scan` is `pc-clean scan --json`; `startup` is `pc-clean startup --json`
/// (optional: the widget still works without it).
fn parse_clean(scan: &str, startup: Option<&str>) -> Option<Clean> {
    let scan: Value = serde_json::from_str(scan).ok()?;
    let bytes = scan["total_default"].as_f64()?;
    let new_startup = startup
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|v| Some(v["items"].as_array()?.iter().filter(|i| i["new"].as_bool() == Some(true)).count()))
        .unwrap_or(0);
    Some(Clean { bytes, new_startup })
}

/// Bytes freed by `pc-clean clean default --json`, or None if nothing ran
/// (the password prompt was cancelled, or the command failed).
fn parse_clean_run(out: &str) -> Option<f64> {
    let v: Value = serde_json::from_str(out).ok()?;
    let results = v["results"].as_array()?;
    results.iter().any(|r| r["status"].as_str() == Some("ok")).then(|| v["freed"].as_f64().unwrap_or(0.0))
}

fn run_clean() -> Option<f64> {
    let bin = glib::home_dir().join(".local/bin/pc-clean");
    parse_clean_run(&run(&["nice", "-n", "19", &bin.to_string_lossy(), "clean", "default", "--json"])?)
}

fn read_clean() -> Option<Clean> {
    let bin = glib::home_dir().join(".local/bin/pc-clean");
    let bin = bin.to_string_lossy();
    let scan = run(&["nice", "-n", "19", &bin, "scan", "--json"])?;
    let startup = run(&["nice", "-n", "19", &bin, "startup", "--json"]);
    parse_clean(&scan, startup.as_deref())
}

fn curl_json(url: &str) -> Option<Value> {
    serde_json::from_str(&run(&["curl", "-sfL", "--max-time", "15", "-A", "Widgets/1.0", url])?).ok()
}

fn sample_cpu_mem(prev: &mut Option<(f64, f64)>) -> (f64, (f64, f64)) {
    let mut cpu = 0.0;
    if let Ok(stat) = std::fs::read_to_string("/proc/stat") {
        let v: Vec<f64> = stat.lines().next().unwrap_or("").split_whitespace().skip(1).filter_map(|s| s.parse().ok()).collect();
        if v.len() >= 5 {
            // Busy = user + nice + system, the same definition the Vitals
            // top-bar indicator uses, so the two read the same.
            let busy = v[0] + v[1] + v[2];
            let total: f64 = v.iter().sum();
            if let Some((pb, pt)) = *prev {
                if total > pt {
                    cpu = 100.0 * (busy - pb) / (total - pt);
                }
            }
            *prev = Some((busy, total));
        }
    }
    let mut mem = (0.0, 0.0);
    if let Ok(info) = std::fs::read_to_string("/proc/meminfo") {
        let kb = |key: &str| {
            info.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0) * 1024.0
        };
        mem = (kb("MemTotal:") - kb("MemAvailable:"), kb("MemTotal:"));
    }
    (cpu.clamp(0.0, 100.0), mem)
}

/// The hottest sensible CPU sensor: AMD k10temp Tctl, Intel coretemp package.
fn cpu_temp_path() -> Option<String> {
    (0..32).map(|i| format!("/sys/class/hwmon/hwmon{i}")).find_map(|dir| {
        let name = std::fs::read_to_string(format!("{dir}/name")).ok()?;
        matches!(name.trim(), "k10temp" | "coretemp" | "zenpower").then(|| format!("{dir}/temp1_input"))
    })
}

/// NVIDIA GPU load and temperature straight from the driver library: a few
/// microseconds per sample instead of starting nvidia-smi.
struct Nvml {
    _lib: libloading::Library,
    device: *mut std::ffi::c_void,
    util: unsafe extern "C" fn(*mut std::ffi::c_void, *mut [u32; 2]) -> i32,
    temp: unsafe extern "C" fn(*mut std::ffi::c_void, u32, *mut u32) -> i32,
}

impl Nvml {
    fn open() -> Option<Nvml> {
        unsafe {
            let lib = libloading::Library::new("libnvidia-ml.so.1").ok()?;
            let init: unsafe extern "C" fn() -> i32 = *lib.get(b"nvmlInit_v2\0").ok()?;
            let handle: unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32 = *lib.get(b"nvmlDeviceGetHandleByIndex_v2\0").ok()?;
            let util = *lib.get(b"nvmlDeviceGetUtilizationRates\0").ok()?;
            let temp = *lib.get(b"nvmlDeviceGetTemperature\0").ok()?;
            if init() != 0 {
                return None;
            }
            let mut device = std::ptr::null_mut();
            if handle(0, &mut device) != 0 {
                return None;
            }
            Some(Nvml { _lib: lib, device, util, temp })
        }
    }

    fn sample(&self) -> Option<(f64, f64)> {
        let mut u = [0u32; 2];
        let mut t = 0u32;
        unsafe {
            if (self.util)(self.device, &mut u) != 0 || (self.temp)(self.device, 0, &mut t) != 0 {
                return None;
            }
        }
        Some((u[0] as f64, t as f64))
    }
}

fn sample_gpu_smi() -> Option<(f64, f64)> {
    let out = run(&["nvidia-smi", "--query-gpu=utilization.gpu,temperature.gpu", "--format=csv,noheader,nounits"])?;
    let mut it = out.lines().next()?.split(',').map(|s| s.trim().parse::<f64>().ok());
    Some((it.next()??, it.next()??))
}

/// Physical interfaces' (label, received, sent) byte counters.
fn read_net() -> Option<(String, u64, u64)> {
    let text = std::fs::read_to_string("/proc/net/dev").ok()?;
    let (mut rx, mut tx, mut label) = (0u64, 0u64, String::new());
    for line in text.lines().skip(2) {
        let (name, rest) = line.split_once(':')?;
        let name = name.trim();
        if ["lo", "tailscale", "docker", "veth", "br-", "virbr", "wg", "tun"].iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() < 9 {
            continue;
        }
        rx += v[0];
        tx += v[8];
        if label.is_empty() && v[0] > 0 {
            label = if name.starts_with("wl") { "Wi-Fi".into() } else { "Ethernet".into() };
        }
    }
    Some((label, rx, tx))
}

fn read_disks() -> Vec<Disk> {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let home = glib::home_dir().to_string_lossy().into_owned();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in mounts.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 {
            continue;
        }
        let (dev, mnt, fs) = (f[0], f[1].replace("\\040", " "), f[2]);
        let real_fs = ["ext4", "btrfs", "xfs", "f2fs", "ntfs3", "ntfs", "exfat", "vfat", "zfs"].contains(&fs);
        let user_mount = mnt == "/" || mnt.starts_with(&format!("{home}/")) || mnt.starts_with("/mnt/") || mnt.starts_with("/run/media/") || mnt.starts_with("/media/");
        if !real_fs || !user_mount || !seen.insert(dev.to_string()) {
            continue;
        }
        let Ok(c) = std::ffi::CString::new(mnt.clone()) else { continue };
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            continue;
        }
        let total = st.f_blocks as f64 * st.f_frsize as f64;
        if total < 1e9 {
            continue;
        }
        let name = if mnt == "/" { "System".to_string() } else { mnt.rsplit('/').next().unwrap_or(&mnt).to_string() };
        out.push(Disk { name, total, free: st.f_bavail as f64 * st.f_frsize as f64 });
    }
    out
}

fn fetch_github() -> Option<Github> {
    let home = glib::home_dir();
    let candidates = ["gh".to_string(), home.join(".local/share/mise/shims/gh").to_string_lossy().into_owned(), "/usr/bin/gh".to_string()];
    let query = "query { viewer { login contributionsCollection { contributionCalendar { totalContributions weeks { contributionDays { date contributionCount } } } } } }";
    let out = candidates.iter().find_map(|gh| run(&[gh, "api", "graphql", "-f", &format!("query={query}")]))?;
    let v: Value = serde_json::from_str(&out).ok()?;
    let viewer = &v["data"]["viewer"];
    let cal = &viewer["contributionsCollection"]["contributionCalendar"];
    let days = cal["weeks"]
        .as_array()?
        .iter()
        .flat_map(|w| w["contributionDays"].as_array().cloned().unwrap_or_default())
        .filter_map(|d| Some((d["date"].as_str()?.to_string(), d["contributionCount"].as_u64()? as u32)))
        .collect();
    Some(Github { login: viewer["login"].as_str().unwrap_or("").to_string(), total: cal["totalContributions"].as_u64().unwrap_or(0) as u32, days, error: false })
}

fn read_tailscale() -> Option<Vec<Peer>> {
    let v: Value = serde_json::from_str(&run(&["tailscale", "status", "--json"])?).ok()?;
    let peer = |p: &Value, me: bool| Peer {
        name: p["HostName"].as_str().unwrap_or("?").replace('\u{2019}', "'"),
        online: me || p["Online"].as_bool().unwrap_or(false),
        me,
    };
    let mut list = vec![peer(&v["Self"], true)];
    let mut others: Vec<Peer> = v["Peer"].as_object().map(|m| m.values().map(|p| peer(p, false)).collect()).unwrap_or_default();
    others.sort_by(|a, b| b.online.cmp(&a.online).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    list.extend(others);
    Some(list)
}

fn fetch_weather(city: &str, units: &str, ip: Option<(String, f64, f64)>) -> Option<(Weather, Option<(String, f64, f64)>)> {
    let (place, lat, lon, new_ip) = if city.is_empty() {
        match ip {
            Some(p) => (p.0.clone(), p.1, p.2, None),
            None => {
                let r = curl_json("https://get.geojs.io/v1/ip/geo.json")?;
                let p = (
                    r["city"].as_str().unwrap_or("Here").to_string(),
                    r["latitude"].as_str()?.parse().ok()?,
                    r["longitude"].as_str()?.parse().ok()?,
                );
                (p.0.clone(), p.1, p.2, Some(p))
            }
        }
    } else {
        let mut parts = city.splitn(2, ',').map(str::trim);
        let name = parts.next().unwrap_or(city);
        let hint = parts.next().map(str::to_lowercase);
        let r = curl_json(&format!(
            "https://geocoding-api.open-meteo.com/v1/search?count=10&language=en&name={}",
            glib::Uri::escape_string(name, None, false)
        ))?;
        let results = r["results"].as_array()?;
        let pick = hint
            .and_then(|h| {
                results.iter().find(|x| {
                    ["admin1", "country", "country_code"].iter().any(|k| x[*k].as_str().is_some_and(|v| v.to_lowercase().starts_with(&h)))
                        || x["admin1"].as_str().and_then(state_abbrev).is_some_and(|a| a.eq_ignore_ascii_case(&h))
                })
            })
            .or(results.first())?;
        (pick["name"].as_str()?.to_string(), pick["latitude"].as_f64()?, pick["longitude"].as_f64()?, None)
    };
    let (tu, wu) = if units == "c" { ("celsius", "kmh") } else { ("fahrenheit", "mph") };
    let r = curl_json(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&timezone=auto&forecast_days=7\
         &temperature_unit={tu}&wind_speed_unit={wu}&current=temperature_2m,weather_code,is_day\
         &hourly=temperature_2m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset"
    ))?;
    let cur = &r["current"];
    let now_hour = cur["time"].as_str()?.get(..13)?.to_string();
    let times = r["hourly"]["time"].as_array()?;
    let start = times.iter().position(|t| t.as_str().is_some_and(|s| s.starts_with(&now_hour))).unwrap_or(0);
    let hourly = (start..(start + 6).min(times.len()))
        .map(|i| {
            let hour = times[i].as_str().and_then(|s| s.get(11..13)).and_then(|s| s.parse().ok()).unwrap_or(0);
            (
                hour,
                r["hourly"]["temperature_2m"][i].as_f64().unwrap_or(0.0).round() as i64,
                r["hourly"]["weather_code"][i].as_i64().unwrap_or(0),
                r["hourly"]["is_day"][i].as_i64().unwrap_or(1) == 1,
            )
        })
        .collect();
    let days = r["daily"]["time"].as_array()?;
    let daily: Vec<(u32, i64, i64, i64)> = days
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let wd = d
                .as_str()
                .and_then(|s| {
                    let p: Vec<i32> = s.split('-').filter_map(|x| x.parse().ok()).collect();
                    glib::DateTime::from_local(p[0], p[1], p[2], 12, 0, 0.0).ok()
                })
                .map(|dt| dt.day_of_week() as u32 % 7)
                .unwrap_or(0);
            (
                wd,
                r["daily"]["temperature_2m_min"][i].as_f64().unwrap_or(0.0).round() as i64,
                r["daily"]["temperature_2m_max"][i].as_f64().unwrap_or(0.0).round() as i64,
                r["daily"]["weather_code"][i].as_i64().unwrap_or(0),
            )
        })
        .collect();
    let w = Weather {
        place,
        auto: city.is_empty(),
        lat,
        lon,
        temp: cur["temperature_2m"].as_f64()?.round() as i64,
        code: cur["weather_code"].as_i64().unwrap_or(0),
        is_day: cur["is_day"].as_i64().unwrap_or(1) == 1,
        high: daily.first().map(|d| d.2).unwrap_or(0),
        low: daily.first().map(|d| d.1).unwrap_or(0),
        hourly,
        daily,
        sun: (0..2)
            .filter_map(|i| Some((r["daily"]["sunrise"][i].as_str()?.to_string(), r["daily"]["sunset"][i].as_str()?.to_string())))
            .collect(),
        utc_offset: r["utc_offset_seconds"].as_i64().unwrap_or(0),
    };
    Some((w, new_ip))
}

fn state_abbrev(name: &str) -> Option<&'static str> {
    const S: &[(&str, &str)] = &[
        ("Alabama", "AL"), ("Alaska", "AK"), ("Arizona", "AZ"), ("Arkansas", "AR"), ("California", "CA"),
        ("Colorado", "CO"), ("Connecticut", "CT"), ("Delaware", "DE"), ("Florida", "FL"), ("Georgia", "GA"),
        ("Hawaii", "HI"), ("Idaho", "ID"), ("Illinois", "IL"), ("Indiana", "IN"), ("Iowa", "IA"),
        ("Kansas", "KS"), ("Kentucky", "KY"), ("Louisiana", "LA"), ("Maine", "ME"), ("Maryland", "MD"),
        ("Massachusetts", "MA"), ("Michigan", "MI"), ("Minnesota", "MN"), ("Mississippi", "MS"), ("Missouri", "MO"),
        ("Montana", "MT"), ("Nebraska", "NE"), ("Nevada", "NV"), ("New Hampshire", "NH"), ("New Jersey", "NJ"),
        ("New Mexico", "NM"), ("New York", "NY"), ("North Carolina", "NC"), ("North Dakota", "ND"), ("Ohio", "OH"),
        ("Oklahoma", "OK"), ("Oregon", "OR"), ("Pennsylvania", "PA"), ("Rhode Island", "RI"), ("South Carolina", "SC"),
        ("South Dakota", "SD"), ("Tennessee", "TN"), ("Texas", "TX"), ("Utah", "UT"), ("Vermont", "VT"),
        ("Virginia", "VA"), ("Washington", "WA"), ("West Virginia", "WV"), ("Wisconsin", "WI"), ("Wyoming", "WY"),
    ];
    S.iter().find(|(n, _)| *n == name).map(|(_, a)| *a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_parses_total_and_new_items() {
        let scan = r#"{"items":[{"id":"a","bytes":5}],"total_default":13800000000}"#;
        let startup = r#"{"items":[{"id":"x","new":true,"enabled":true},{"id":"y","new":false},{"id":"z","new":true}],"has_baseline":true}"#;
        assert_eq!(parse_clean(scan, Some(startup)), Some(Clean { bytes: 13.8e9, new_startup: 2 }));
    }

    #[test]
    fn clean_run_reports_freed_or_cancel() {
        let ok = r#"{"results":[{"id":"a","status":"ok","freed":5},{"id":"b","status":"cancelled","freed":0}],"freed":5}"#;
        assert_eq!(parse_clean_run(ok), Some(5.0));
        let cancelled = r#"{"results":[{"id":"a","status":"cancelled","freed":0}],"freed":0}"#;
        assert_eq!(parse_clean_run(cancelled), None);
        assert_eq!(parse_clean_run("oops"), None);
    }

    #[test]
    fn clean_survives_missing_startup() {
        let scan = r#"{"items":[],"total_default":0}"#;
        assert_eq!(parse_clean(scan, None), Some(Clean { bytes: 0.0, new_startup: 0 }));
        assert_eq!(parse_clean(scan, Some("not json")), Some(Clean { bytes: 0.0, new_startup: 0 }));
        assert_eq!(parse_clean("oops", None), None);
    }
}
