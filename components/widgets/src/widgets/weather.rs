// Apple-style weather: a sky that follows the conditions, current temp,
// hourly row (medium+) and a week list (large).

use super::{Action, Ctx, Pal, Size, PAD};
use crate::data::Weather;
use crate::draw::{hex, rounded, set, t, Rgba};
use gtk::cairo;

fn settings(c: &Ctx) -> (String, String) {
    (c.item.setting("city").unwrap_or("").to_string(), c.item.setting("units").unwrap_or("f").to_string())
}

fn current(c: &Ctx) -> Option<Result<Weather, ()>> {
    let (city, units) = settings(c);
    c.hub.weather(&city, &units)
}

pub fn describe(code: i64, day: bool) -> (&'static str, &'static str) {
    let dn = |d, n| if day { d } else { n };
    match code {
        0 => (dn("Sunny", "Clear"), dn("clear-day", "clear-night")),
        1 => (dn("Mostly Sunny", "Mostly Clear"), dn("partly-cloudy-day", "partly-cloudy-night")),
        2 => ("Partly Cloudy", dn("partly-cloudy-day", "partly-cloudy-night")),
        3 => ("Cloudy", "cloudy"),
        45 | 48 => ("Foggy", dn("fog-day", "fog-night")),
        51..=55 => ("Drizzle", "drizzle"),
        56 | 57 | 66 | 67 => ("Freezing Rain", "sleet"),
        61 => ("Light Rain", "rain"),
        63 => ("Rain", "rain"),
        65 => ("Heavy Rain", "rain"),
        75 => ("Heavy Snow", "snow"),
        71..=77 => ("Snow", "snow"),
        80..=82 => ("Showers", dn("partly-cloudy-day-rain", "partly-cloudy-night-rain")),
        85 | 86 => ("Snow Showers", dn("partly-cloudy-day-snow", "partly-cloudy-night-snow")),
        95 => ("Thunderstorms", dn("thunderstorms-day", "thunderstorms-night")),
        96 | 99 => ("Thunderstorms", "thunderstorms-rain"),
        _ => ("—", "not-available"),
    }
}

fn sky(code: i64, day: bool) -> (Rgba, Rgba) {
    let kind = match code {
        0 | 1 => 0,
        2 => 1,
        3 => 2,
        45 | 48 => 3,
        95..=99 => 6,
        71..=77 | 85 | 86 => 5,
        _ => 4,
    };
    let d = [(0x2f84de, 0x74b9f3), (0x4383c6, 0x86b5df), (0x62748a, 0x909fb2), (0x7a8593, 0xa5aeb9), (0x4c5b6d, 0x78889a), (0x7b8fa9, 0xadbacb), (0x363e4c, 0x5b6474)];
    let n = [(0x0b1631, 0x25396a), (0x141f38, 0x33466e), (0x1e2632, 0x3a4453), (0x252b34, 0x454d59), (0x1b2330, 0x36424f), (0x2a3546, 0x4c5a6f), (0x161a22, 0x333a47)];
    let (a, b) = if day { d[kind] } else { n[kind] };
    (hex(a, 1.0), hex(b, 1.0))
}

pub fn background(cr: &cairo::Context, c: &Ctx) -> bool {
    let Some(Ok(w)) = current(c) else { return false };
    let (top, bottom) = sky(w.code, w.is_day);
    let g = cairo::LinearGradient::new(0.0, 0.0, 0.0, c.h);
    g.add_color_stop_rgba(0.0, top.0, top.1, top.2, 1.0);
    g.add_color_stop_rgba(1.0, bottom.0, bottom.1, bottom.2, 1.0);
    let _ = cr.set_source(&g);
    let _ = cr.paint();
    true
}

fn icon(cr: &cairo::Context, c: &Ctx, name: &str, x: f64, y: f64, size: f64) {
    let Some((color, gray)) = c.assets.weather.get(name) else { return };
    let surf = if c.pal.mono { gray } else { color };
    cr.save().ok();
    cr.translate(x, y);
    let s = size / surf.width() as f64;
    cr.scale(s, s);
    let _ = cr.set_source_surface(surf, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Good);
    let _ = cr.paint();
    cr.restore().ok();
}

fn arrow(cr: &cairo::Context, x: f64, y: f64, color: Rgba) {
    cr.move_to(x + 9.3, y + 0.7);
    cr.line_to(x + 5.6, y + 9.3);
    cr.line_to(x + 4.7, y + 5.3);
    cr.line_to(x + 0.7, y + 4.4);
    cr.close_path();
    set(cr, color);
    let _ = cr.fill();
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let custom = !c.pal.mono;
    let on_color;
    let p: &Pal = if custom && matches!(current(c), Some(Ok(_))) {
        on_color = c.pal.on_color();
        &on_color
    } else {
        c.pal
    };
    let w = match current(c) {
        Some(Ok(w)) => w,
        other => {
            let msg = if matches!(other, Some(Err(()))) { "Weather Unavailable" } else { "Loading…" };
            let tt = t(msg, 13.0).w(600).c(p.fg2).align(0.5);
            let (_, h) = tt.size(cr);
            tt.at(cr, c.w / 2.0, (c.h - h) / 2.0);
            return;
        }
    };
    let deg = |v: i64| format!("{v}°");
    let (label, icon_name) = describe(w.code, w.is_day);

    // Place + temperature, top-left.
    let place_w = if c.size == Size::Small { c.w - 2.0 * PAD - 14.0 } else { c.w / 2.0 - PAD };
    let (pw, _) = t(&w.place, 15.0).w(600).c(p.fg).max(place_w).at(cr, PAD, PAD - 2.0);
    let pw = t(&w.place, 15.0).w(600).size(cr).0.min(pw);
    if w.auto {
        arrow(cr, PAD + pw + 4.0, PAD + 4.0, p.fg);
    }
    t(&deg(w.temp), 44.0).w(300).c(p.fg).tnum().at(cr, PAD - 1.0, PAD + 15.0);

    let hl = format!("H:{} L:{}", deg(w.high), deg(w.low));
    if c.size == Size::Small {
        let base = c.h - PAD;
        let (_, h2) = t(&hl, 13.0).w(600).c(p.fg).tnum().at(cr, PAD, base - 16.0);
        t(label, 13.0).w(600).c(p.fg).at(cr, PAD, base - 16.0 - h2);
        icon(cr, c, icon_name, PAD - 5.0, base - 16.0 - h2 - 32.0, 32.0);
        return;
    }

    // Summary, top-right.
    let right = c.w - PAD;
    icon(cr, c, icon_name, right - 30.0, PAD - 6.0, 32.0);
    t(label, 13.0).w(600).c(p.fg).align(1.0).at(cr, right, PAD + 24.0);
    t(&hl, 13.0).w(600).c(p.fg).align(1.0).tnum().at(cr, right, PAD + 41.0);

    // Hourly row.
    let row_y = if c.size == Size::Large { PAD + 82.0 } else { c.h - PAD - 62.0 };
    let col = (c.w - 2.0 * PAD) / 6.0;
    for (i, (hour, temp, code, day)) in w.hourly.iter().take(6).enumerate() {
        let x = PAD + col * (i as f64 + 0.5);
        let lbl = if i == 0 { "Now".to_string() } else { format!("{}{}", if hour % 12 == 0 { 12 } else { hour % 12 }, if *hour < 12 { "AM" } else { "PM" }) };
        t(&lbl, 11.0).w(600).c(p.fg2).align(0.5).at(cr, x, row_y);
        icon(cr, c, describe(*code, *day).1, x - 15.0, row_y + 14.0, 30.0);
        t(&deg(*temp), 13.0).w(600).c(p.fg).align(0.5).tnum().at(cr, x, row_y + 44.0);
    }

    if c.size == Size::Large {
        let top = row_y + 72.0;
        set(cr, if custom { hex(0xffffff, 0.24) } else { p.sep });
        cr.rectangle(PAD, top, c.w - 2.0 * PAD, 1.0);
        let _ = cr.fill();
        let days: Vec<_> = w.daily.iter().take(5).collect();
        let lo = days.iter().map(|d| d.1).min().unwrap_or(0) as f64;
        let hi = days.iter().map(|d| d.2).max().unwrap_or(1) as f64;
        const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        for (i, (wd, low, high, code)) in days.iter().enumerate() {
            let y = top + 10.0 + i as f64 * 30.0;
            let name = if i == 0 { "Today" } else { NAMES[*wd as usize % 7] };
            t(name, 13.0).w(600).c(p.fg).at(cr, PAD, y + 6.0);
            icon(cr, c, describe(*code, true).1, PAD + 50.0, y + 1.0, 28.0);
            t(&deg(*low), 13.0).w(600).c(p.fg2).align(1.0).tnum().at(cr, PAD + 122.0, y + 6.0);
            t(&deg(*high), 13.0).w(600).c(p.fg).align(1.0).tnum().at(cr, c.w - PAD, y + 6.0);
            let (bx, bw) = (PAD + 132.0, c.w - 2.0 * PAD - 132.0 - 42.0);
            rounded(cr, bx, y + 13.0, bw, 4.0, 2.0);
            set(cr, hex(0x000000, 0.18));
            let _ = cr.fill();
            let span = (hi - lo).max(1.0);
            let (x0, x1) = (bx + bw * (*low as f64 - lo) / span, bx + bw * (*high as f64 - lo) / span);
            let g = cairo::LinearGradient::new(bx, 0.0, bx + bw, 0.0);
            if p.mono {
                g.add_color_stop_rgba(0.0, p.fg.0, p.fg.1, p.fg.2, 0.8);
                g.add_color_stop_rgba(1.0, p.fg.0, p.fg.1, p.fg.2, 0.8);
            } else {
                g.add_color_stop_rgb(0.0, 0.56, 0.83, 0.96);
                g.add_color_stop_rgb(0.6, 0.99, 0.83, 0.42);
                g.add_color_stop_rgb(1.0, 0.97, 0.64, 0.29);
            }
            rounded(cr, x0, y + 13.0, (x1 - x0).max(4.0), 4.0, 2.0);
            let _ = cr.set_source(&g);
            let _ = cr.fill();
        }
    }
}

pub fn click(c: &Ctx) -> Option<Action> {
    let Some(Ok(w)) = current(c) else { return None };
    Some(Action::Open(format!("https://weather.com/weather/today/l/{:.3},{:.3}", w.lat, w.lon)))
}
