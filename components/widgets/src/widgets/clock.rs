// Small: one analog face with numerals. Medium: four cities.
// Faces are light by day and dark at night, as on macOS.

use super::{Ctx, Size, CITIES};
use crate::draw::{circle, hex, set, t, Rgba};
use gtk::{cairo, glib};
use std::f64::consts::PI;

pub fn local_tz_id() -> String {
    glib::TimeZone::local().identifier().to_string()
}

pub fn city_name(tz: &str) -> String {
    CITIES.iter().find(|(id, _)| *id == tz).map(|(_, n)| n.to_string())
        .unwrap_or_else(|| tz.rsplit('/').next().unwrap_or(tz).replace('_', " "))
}

#[allow(deprecated)]
fn now_in(tz: &str) -> glib::DateTime {
    glib::DateTime::now(&glib::TimeZone::new(Some(tz))).unwrap_or_else(|_| glib::DateTime::now_local().unwrap())
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let local = local_tz_id();
    if c.size == Size::Small {
        let r = (c.w.min(c.h) - 18.0) / 2.0;
        let label: String = city_name(&local).chars().take(3).collect::<String>().to_uppercase();
        face(cr, c.w / 2.0, c.h / 2.0, r, true, &label, &now_in(&local), c.pal.mono);
        return;
    }
    let zones = [
        local.clone(),
        c.item.setting("city1").unwrap_or("Europe/London").to_string(),
        c.item.setting("city2").unwrap_or("Asia/Tokyo").to_string(),
        c.item.setting("city3").unwrap_or("America/Los_Angeles").to_string(),
    ];
    let here = glib::DateTime::now_local().unwrap();
    let col = (c.w - 28.0) / 4.0;
    let r = 37.0f64.min(col / 2.0 - 4.0);
    for (i, tz) in zones.iter().enumerate() {
        let cx = 14.0 + col * (i as f64 + 0.5);
        let cy = 18.0 + r;
        let now = now_in(tz);
        face(cr, cx, cy, r, false, "", &now, c.pal.mono);
        t(&city_name(tz), 12.0).w(600).c(c.pal.fg).align(0.5).max(col - 4.0).at(cr, cx, cy + r + 9.0);
        t(&relative(&here, &now), 10.5).w(500).c(c.pal.fg2).align(0.5).max(col).at(cr, cx, cy + r + 26.0);
    }
}

fn relative(here: &glib::DateTime, there: &glib::DateTime) -> String {
    let day_of = |d: &glib::DateTime| d.year() * 400 + d.day_of_year();
    let days = day_of(there) - day_of(here);
    let day = match days.signum() {
        0 => "Today",
        1 => "Tomorrow",
        _ => "Yesterday",
    };
    let mins = (there.utc_offset().as_minutes() - here.utc_offset().as_minutes()) as i64;
    if mins == 0 {
        return day.into();
    }
    let (h, m) = (mins.abs() / 60, mins.abs() % 60);
    let sign = if mins > 0 { "+" } else { "−" };
    if m == 0 { format!("{day}, {sign}{h}h") } else { format!("{day}, {sign}{h}:{m:02}h") }
}

/// An analog face centred at (cx, cy) with radius r, drawn in a 100-unit
/// design space like the macOS face.
fn face(cr: &cairo::Context, cx: f64, cy: f64, r: f64, numerals: bool, label: &str, now: &glib::DateTime, mono: bool) {
    let day = (6..18).contains(&now.hour());
    let (face, ink, tick, tick_hour) = if day {
        (hex(0xf4f4f6, 1.0), hex(0x1c1c1e, 1.0), hex(0x000000, 0.28), hex(0x000000, 0.72))
    } else {
        (hex(0x1c1c1e, 1.0), hex(0xffffff, 1.0), hex(0xffffff, 0.32), hex(0xffffff, 0.75))
    };
    let orange = if mono { ink } else { hex(0xff9f0a, 1.0) };
    let s = r / 50.0;
    circle(cr, cx, cy, r, face);
    cr.new_sub_path();
    cr.arc(cx, cy, r - 0.3 * s, 0.0, 2.0 * PI);
    set(cr, if day { hex(0x000000, 0.06) } else { hex(0xffffff, 0.08) });
    cr.set_line_width(0.6 * s);
    let _ = cr.stroke();

    cr.set_line_cap(cairo::LineCap::Round);
    for i in 0..60 {
        let hour = i % 5 == 0;
        if !numerals && !hour {
            continue;
        }
        let a = i as f64 * PI / 30.0;
        let (r1, r2, lw) = if numerals { (if hour { 45.0 } else { 46.4 }, 48.0, if hour { 1.1 } else { 0.5 }) } else { (41.0, 46.5, 2.2) };
        cr.move_to(cx + r1 * s * a.sin(), cy - r1 * s * a.cos());
        cr.line_to(cx + r2 * s * a.sin(), cy - r2 * s * a.cos());
        set(cr, if hour { tick_hour } else { tick });
        cr.set_line_width(lw * s);
        let _ = cr.stroke();
    }
    if numerals {
        for n in 1..=12 {
            let a = n as f64 * PI / 6.0;
            let txt = n.to_string();
            let tt = t(&txt, 10.5 * s).w(500).c(ink).align(0.5);
            let (_, h) = tt.size(cr);
            tt.at(cr, cx + 37.0 * s * a.sin(), cy - 37.0 * s * a.cos() - h / 2.0);
        }
        if !label.is_empty() {
            t(label, 6.5 * s).w(600).c(ink.alpha(0.45)).align(0.5).spacing(0.4 * s).at(cr, cx, cy - 22.0 * s);
        }
    }

    let (h, m, sec) = (now.hour() as f64, now.minute() as f64, now.second() as f64);
    let mins = m + sec / 60.0;
    let hours = (h % 12.0) + mins / 60.0;
    let k = if numerals { 1.0 } else { 1.35 };
    let hand = |deg: f64, len: f64, width: f64| {
        cr.save().ok();
        cr.translate(cx, cy);
        cr.rotate(deg.to_radians());
        cr.scale(s, s);
        set(cr, ink);
        crate::draw::rounded(cr, -0.6 * k, -8.0, 1.2 * k, 9.0, 0.6 * k);
        let _ = cr.fill();
        crate::draw::rounded(cr, -width / 2.0, -len, width, len - 7.0, width / 2.0);
        let _ = cr.fill();
        cr.restore().ok();
    };
    hand(hours * 30.0, 25.0, 3.2 * k);
    hand(mins * 6.0, 41.0, 2.6 * k);
    circle(cr, cx, cy, 2.4 * k * s, ink);
    if numerals && !mono {
        cr.save().ok();
        cr.translate(cx, cy);
        cr.rotate((sec * 6.0).to_radians());
        cr.scale(s, s);
        set(cr, orange);
        crate::draw::rounded(cr, -0.4, -43.0, 0.8, 52.0, 0.4);
        let _ = cr.fill();
        cr.restore().ok();
        circle(cr, cx, cy, 1.7 * s, orange);
        circle(cr, cx, cy, 0.6 * s, face);
    }
    let _ = Rgba(0.0, 0.0, 0.0, 0.0);
}
