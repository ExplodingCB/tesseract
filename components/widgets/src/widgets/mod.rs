// The widget kinds: their metadata, palette and drawing entry points.

mod air;
mod calendar;
mod claude;
mod clean;
mod clock;
mod countdown;
mod cpucap;
mod github;
mod media;
mod moon;
mod network;
mod recorder;
mod storage;
mod sun;
mod system;
mod tailscale;
mod timer;
mod weather;

use crate::data::Hub;
use crate::draw::{hex, surface_from_pixbuf, Rgba};
use crate::layout::Item;
use gtk::{cairo, gdk_pixbuf, gio, glib};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;

pub const CELL: f64 = 170.0;
pub const GAP: f64 = 16.0;
/// One grid unit, shared by icons (1x1) and widgets (small = 2x2).
pub const UNIT: f64 = (CELL + GAP) / 2.0;
pub const PAD: f64 = 16.0;
pub const RADIUS: f64 = 22.0;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Clock,
    Calendar,
    Weather,
    NowPlaying,
    System,
    Claude,
    Clean,
    Network,
    Storage,
    Timer,
    Countdown,
    Sun,
    Moon,
    AirQuality,
    Github,
    Tailscale,
    Recorder,
    CpuCap,
}

/// Gallery order.
pub const ALL: [Kind; 18] = [
    Kind::AirQuality, Kind::Calendar, Kind::Claude, Kind::Clean, Kind::Clock, Kind::CpuCap, Kind::Countdown, Kind::Github, Kind::Moon,
    Kind::Network, Kind::NowPlaying, Kind::Recorder, Kind::Storage, Kind::Sun, Kind::System, Kind::Tailscale, Kind::Timer, Kind::Weather,
];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Size {
    /// Size in grid units.
    pub fn span(self) -> (i32, i32) {
        match self {
            Size::Small => (2, 2),
            Size::Medium => (4, 2),
            Size::Large => (4, 4),
        }
    }
    pub fn px(self) -> (f64, f64) {
        let (c, r) = self.span();
        (c as f64 * UNIT - GAP, r as f64 * UNIT - GAP)
    }
    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Medium => "Medium",
            Size::Large => "Large",
        }
    }
}

pub enum Setting {
    Text { key: &'static str, label: &'static str, placeholder: &'static str },
    Choice { key: &'static str, label: &'static str, options: &'static [(&'static str, &'static str)], default: &'static str },
}

pub struct Meta {
    pub name: &'static str,
    pub description: &'static str,
    pub sizes: &'static [Size],
    pub default: Size,
    pub settings: Vec<Setting>,
}

pub const CITIES: &[(&str, &str)] = &[
    ("Pacific/Honolulu", "Honolulu"), ("America/Anchorage", "Anchorage"), ("America/Los_Angeles", "Los Angeles"),
    ("America/Denver", "Denver"), ("America/Chicago", "Chicago"), ("America/New_York", "New York"),
    ("America/Toronto", "Toronto"), ("America/Mexico_City", "Mexico City"), ("America/Sao_Paulo", "São Paulo"),
    ("Europe/London", "London"), ("Europe/Paris", "Paris"), ("Europe/Berlin", "Berlin"), ("Europe/Madrid", "Madrid"),
    ("Africa/Cairo", "Cairo"), ("Europe/Moscow", "Moscow"), ("Asia/Dubai", "Dubai"), ("Asia/Kolkata", "Mumbai"),
    ("Asia/Singapore", "Singapore"), ("Asia/Hong_Kong", "Hong Kong"), ("Asia/Shanghai", "Shanghai"),
    ("Asia/Seoul", "Seoul"), ("Asia/Tokyo", "Tokyo"), ("Australia/Sydney", "Sydney"), ("Pacific/Auckland", "Auckland"),
];

pub fn meta(kind: Kind) -> Meta {
    use Size::*;
    match kind {
        Kind::Clock => Meta {
            name: "Clock",
            description: "An analog clock, or the time in four cities.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![
                Setting::Choice { key: "city1", label: "Second city", options: CITIES, default: "Europe/London" },
                Setting::Choice { key: "city2", label: "Third city", options: CITIES, default: "Asia/Tokyo" },
                Setting::Choice { key: "city3", label: "Fourth city", options: CITIES, default: "America/Los_Angeles" },
            ],
        },
        Kind::Calendar => Meta {
            name: "Calendar",
            description: "Today's date, or the whole month at a glance.",
            sizes: &[Small, Medium, Large],
            default: Small,
            settings: vec![
                Setting::Choice { key: "weekStart", label: "Week starts on", options: &[("0", "Sunday"), ("1", "Monday")], default: "0" },
                Setting::Text { key: "link", label: "Clicking opens", placeholder: "https://calendar.google.com" },
            ],
        },
        Kind::Weather => Meta {
            name: "Weather",
            description: "Current conditions, the next few hours, and the week ahead.",
            sizes: &[Small, Medium, Large],
            default: Medium,
            settings: vec![
                Setting::Text { key: "city", label: "Location", placeholder: "Current Location (e.g. Austin, TX)" },
                Setting::Choice { key: "units", label: "Units", options: &[("f", "Fahrenheit (°F)"), ("c", "Celsius (°C)")], default: "f" },
            ],
        },
        Kind::NowPlaying => Meta {
            name: "Now Playing",
            description: "What's playing in TIDAL, Spotify, your browser or any other player, with controls.",
            sizes: &[Small, Medium],
            default: Medium,
            settings: vec![],
        },
        Kind::System => Meta {
            name: "System",
            description: "CPU, graphics and memory load with temperatures.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![],
        },
        Kind::Claude => Meta {
            name: "Claude",
            description: "Your Claude plan usage: the current session and the weekly limit.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![],
        },
        Kind::Clean => Meta {
            name: "Clean",
            description: "How much space PC Clean can free, and any new startup items.",
            sizes: &[Small],
            default: Small,
            settings: vec![],
        },
        Kind::CpuCap => Meta {
            name: "CPU Clock",
            description: "Four power modes for the CPU (Full, Cool, Chill, Eco): lower ones run cooler and quieter. Resets at reboot.",
            sizes: &[Small],
            default: Small,
            settings: vec![],
        },
        Kind::Network => Meta {
            name: "Network",
            description: "Download and upload speed right now, and the last couple of minutes.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![],
        },
        Kind::Storage => Meta {
            name: "Storage",
            description: "How full your drives are.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![],
        },
        Kind::Timer => Meta {
            name: "Timer",
            description: "A countdown timer. Click to start or pause; you get a notification when it ends.",
            sizes: &[Small],
            default: Small,
            settings: vec![
                Setting::Choice { key: "minutes", label: "Length", options: &[("5", "5 minutes"), ("10", "10 minutes"), ("15", "15 minutes"), ("20", "20 minutes"), ("25", "25 minutes"), ("30", "30 minutes"), ("45", "45 minutes"), ("60", "1 hour")], default: "25" },
                Setting::Text { key: "label", label: "Name", placeholder: "Focus" },
            ],
        },
        Kind::Countdown => Meta {
            name: "Countdown",
            description: "Days until something you're looking forward to.",
            sizes: &[Small],
            default: Small,
            settings: vec![
                Setting::Text { key: "event", label: "Event", placeholder: "Christmas" },
                Setting::Text { key: "date", label: "Date", placeholder: "YYYY-MM-DD (e.g. 2026-12-25)" },
            ],
        },
        Kind::Sun => Meta {
            name: "Sun",
            description: "Sunrise, sunset and where the sun is right now.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![Setting::Text { key: "city", label: "Location", placeholder: "Current Location (e.g. Austin, TX)" }],
        },
        Kind::Moon => Meta {
            name: "Moon",
            description: "Tonight's moon phase and the next full moon.",
            sizes: &[Small],
            default: Small,
            settings: vec![],
        },
        Kind::AirQuality => Meta {
            name: "Air Quality",
            description: "The US air quality index, UV and fine particles where you are.",
            sizes: &[Small],
            default: Small,
            settings: vec![Setting::Text { key: "city", label: "Location", placeholder: "Current Location (e.g. Austin, TX)" }],
        },
        Kind::Github => Meta {
            name: "GitHub",
            description: "Your contribution graph and streak.",
            sizes: &[Small, Medium],
            default: Medium,
            settings: vec![],
        },
        Kind::Recorder => Meta {
            name: "Recorder",
            description: "Record your computer audio and microphone together. Click to start, click to stop.",
            sizes: &[Small],
            default: Small,
            settings: vec![Setting::Choice {
                key: "mode",
                label: "Record",
                options: &[("both", "Computer audio + microphone"), ("computer", "Computer audio only"), ("mic", "Microphone only")],
                default: "both",
            }],
        },
        Kind::Tailscale => Meta {
            name: "Tailscale",
            description: "Which of your devices are online.",
            sizes: &[Small, Medium],
            default: Small,
            settings: vec![],
        },
    }
}

/// Colours. In monochrome mode (an app has focus) accents turn neutral.
pub struct Pal {
    pub fg: Rgba,
    pub fg2: Rgba,
    pub fg3: Rgba,
    pub fill: Rgba,
    pub fill2: Rgba,
    pub sep: Rgba,
    pub red: Rgba,
    pub orange: Rgba,
    pub green: Rgba,
    pub blue: Rgba,
    pub purple: Rgba,
    pub mono: bool,
    pub dark: bool,
}

impl Pal {
    pub fn new(dark: bool, mono: bool) -> Pal {
        let (fg, base) = if dark { (hex(0xffffff, 1.0), 0xffffff) } else { (hex(0x000000, 1.0), 0x000000) };
        let accent = |d: u32, l: u32| if mono { fg.alpha(0.85) } else if dark { hex(d, 1.0) } else { hex(l, 1.0) };
        Pal {
            fg,
            fg2: hex(base, if dark { 0.6 } else { 0.56 }),
            fg3: hex(base, if dark { 0.36 } else { 0.3 }),
            fill: hex(base, if dark { 0.14 } else { 0.1 }),
            fill2: hex(base, if dark { 0.08 } else { 0.05 }),
            sep: hex(base, if dark { 0.14 } else { 0.12 }),
            red: accent(0xff453a, 0xff3b30),
            orange: accent(0xff9f0a, 0xff9500),
            green: accent(0x30d158, 0x34c759),
            blue: accent(0x0a84ff, 0x007aff),
            purple: accent(0xbf5af2, 0xaf52de),
            mono,
            dark,
        }
    }
    /// Palette for content drawn over a colourful custom background.
    pub fn on_color(&self) -> Pal {
        let mut p = Pal::new(true, self.mono);
        p.fg2 = hex(0xffffff, 0.72);
        p
    }
}

pub struct Assets {
    pub weather: HashMap<&'static str, (cairo::ImageSurface, cairo::ImageSurface)>,
    pub clawd: cairo::ImageSurface,
}

macro_rules! weather_icons {
    ($($n:literal),*) => { [$(($n, &include_bytes!(concat!("../../assets/weather/", $n, ".png"))[..])),*] };
}

impl Assets {
    pub fn load() -> Assets {
        let pix = |bytes: &'static [u8]| {
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(bytes));
            gdk_pixbuf::Pixbuf::from_stream(&stream, gio::Cancellable::NONE).expect("bundled image")
        };
        let icons = weather_icons!(
            "clear-day", "clear-night", "partly-cloudy-day", "partly-cloudy-night", "cloudy", "fog-day", "fog-night",
            "drizzle", "sleet", "rain", "partly-cloudy-day-rain", "partly-cloudy-night-rain", "snow",
            "partly-cloudy-day-snow", "partly-cloudy-night-snow", "thunderstorms-day", "thunderstorms-night",
            "thunderstorms-rain", "not-available"
        );
        Assets {
            weather: icons.into_iter().map(|(n, b)| {
                let p = pix(b);
                (n, (surface_from_pixbuf(&p, false), surface_from_pixbuf(&p, true)))
            }).collect(),
            clawd: surface_from_pixbuf(&pix(include_bytes!("../../assets/clawd.png")), false),
        }
    }
}

pub struct Ctx<'a> {
    pub w: f64,
    pub h: f64,
    pub size: Size,
    pub pal: &'a Pal,
    pub item: &'a Item,
    pub hub: &'a Rc<Hub>,
    pub assets: &'a Assets,
}

pub enum Action {
    Open(String),
    Launch(&'static str),
    /// A desktop-file id, or a command to run if no such app is installed.
    LaunchOr(&'static str, &'static str),
    CleanRun,
    Media(&'static str),
    Seek(f64),
    TimerToggle,
    TimerReset,
    Record(String),
    /// Toggle the CPU clock cap; the string is the cap in MHz.
    /// Cap in MHz (0 = none) and power preference ("" = performance).
    CpuCap(u32, &'static str),
}

/// Paints a widget's own background (Weather's sky, the album art) if it has
/// one right now. Returns false to use the frosted material instead.
pub fn background(kind: Kind, cr: &cairo::Context, c: &Ctx) -> bool {
    if c.pal.mono {
        return false;
    }
    match kind {
        Kind::Weather => weather::background(cr, c),
        Kind::NowPlaying => media::background(cr, c),
        _ => false,
    }
}

pub fn draw(kind: Kind, cr: &cairo::Context, c: &Ctx) {
    match kind {
        Kind::Clock => clock::draw(cr, c),
        Kind::Calendar => calendar::draw(cr, c),
        Kind::Weather => weather::draw(cr, c),
        Kind::NowPlaying => media::draw(cr, c),
        Kind::System => system::draw(cr, c),
        Kind::Claude => claude::draw(cr, c),
        Kind::Clean => clean::draw(cr, c),
        Kind::CpuCap => cpucap::draw(cr, c),
        Kind::Network => network::draw(cr, c),
        Kind::Storage => storage::draw(cr, c),
        Kind::Timer => timer::draw(cr, c),
        Kind::Countdown => countdown::draw(cr, c),
        Kind::Sun => sun::draw(cr, c),
        Kind::Moon => moon::draw(cr, c),
        Kind::AirQuality => air::draw(cr, c),
        Kind::Github => github::draw(cr, c),
        Kind::Tailscale => tailscale::draw(cr, c),
        Kind::Recorder => recorder::draw(cr, c),
    }
}

pub fn click(kind: Kind, x: f64, y: f64, c: &Ctx) -> Option<Action> {
    match kind {
        Kind::Clock => None,
        Kind::Calendar => Some(Action::Open(c.item.setting("link").unwrap_or("https://calendar.google.com").to_string())),
        Kind::Weather => weather::click(c),
        Kind::NowPlaying => media::click(x, y, c),
        Kind::System => Some(Action::Launch("org.gnome.SystemMonitor")),
        Kind::Claude => Some(Action::Open("https://claude.ai/settings/usage".into())),
        Kind::Clean => clean::click(x, y, c),
        Kind::CpuCap => cpucap::click(x, y, c),
        Kind::Network => Some(Action::Launch("org.gnome.SystemMonitor")),
        Kind::Storage => Some(Action::Launch("org.gnome.baobab")),
        Kind::Timer => timer::click(x, y, c),
        Kind::Recorder => recorder::click(x, y, c),
        Kind::Countdown | Kind::Moon => None,
        Kind::Sun | Kind::AirQuality => weather::click(c),
        Kind::Github => Some(Action::Open(format!("https://github.com/{}", c.hub.data.borrow().github.login))),
        Kind::Tailscale => Some(Action::Open("https://login.tailscale.com/admin/machines".into())),
    }
}

/// How often (seconds) a widget needs redrawing on its own, if at all.
/// `active` is false while an app has focus: everything slows down then.
pub fn timer_duration(item: &Item) -> f64 {
    item.setting("minutes").and_then(|m| m.parse::<f64>().ok()).unwrap_or(25.0) * 60.0
}

pub fn period(kind: Kind, size: Size, active: bool, item_id: &str, hub: &Hub) -> Option<u64> {
    match kind {
        Kind::Clock if size == Size::Small && active => Some(1),
        Kind::Clock | Kind::Calendar | Kind::Claude | Kind::Countdown | Kind::Sun => Some(60),
        Kind::Moon => Some(3600),
        Kind::NowPlaying => hub.data.borrow().media.as_ref().filter(|m| m.playing).map(|_| if active { 1 } else { 10 }),
        Kind::Timer => hub.timer(item_id).started.map(|_| if active { 1 } else { 10 }),
        Kind::Recorder => hub.rec().started.map(|_| if active { 1 } else { 5 }),
        _ => None,
    }
}
