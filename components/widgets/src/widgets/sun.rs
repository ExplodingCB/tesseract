// Sunrise, sunset and the sun's position along today's arc.

use super::{Ctx, Size, PAD};
use crate::data::Weather;
use crate::draw::{circle, set, t};
use gtk::{cairo, glib};
use std::f64::consts::PI;

/// Minutes since the Unix epoch for a place-local "YYYY-MM-DDTHH:MM".
fn minutes(s: &str) -> Option<f64> {
    let (d, tm) = s.split_once('T')?;
    let d: Vec<i32> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    let tm: Vec<i32> = tm.split(':').filter_map(|x| x.parse().ok()).collect();
    let dt = glib::DateTime::new(&glib::TimeZone::utc(), d[0], d[1], d[2], tm[0], tm[1], 0.0).ok()?;
    Some(dt.to_unix() as f64 / 60.0)
}

fn clock(s: &str) -> String {
    let Some(tm) = s.split_once('T').map(|x| x.1) else { return String::new() };
    let (h, m) = tm.split_once(':').unwrap_or(("0", "0"));
    let (h, m): (u32, u32) = (h.parse().unwrap_or(0), m.parse().unwrap_or(0));
    format!("{}:{m:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" })
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let city = c.item.setting("city").unwrap_or("").to_string();
    let w: Weather = match c.hub.weather(&city, "f") {
        Some(Ok(w)) if !w.sun.is_empty() => w,
        other => {
            let msg = if matches!(other, Some(Err(()))) { "Unavailable" } else { "Loading…" };
            t(msg, 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
            return;
        }
    };
    let now = glib::DateTime::now_utc().unwrap().to_unix() as f64 / 60.0 + w.utc_offset as f64 / 60.0;
    let (rise, set_) = (&w.sun[0].0, &w.sun[0].1);
    let (r0, s0) = (minutes(rise).unwrap_or(0.0), minutes(set_).unwrap_or(0.0));
    let day = now >= r0 && now < s0;
    // The next event: sunset during the day, otherwise the next sunrise.
    let (label, next, other_label, other) = if day {
        ("SUNSET", set_.clone(), "Sunrise", rise.clone())
    } else if now < r0 {
        ("SUNRISE", rise.clone(), "Sunset", set_.clone())
    } else {
        let tomorrow = w.sun.get(1).map(|x| x.0.clone()).unwrap_or_default();
        ("SUNRISE", tomorrow, "Sunset", set_.clone())
    };
    let frac = ((now - r0) / (s0 - r0)).clamp(0.0, 1.0);

    let medium = c.size == Size::Medium;
    t(label, 11.0).w(700).c(p.orange).spacing(0.4).at(cr, PAD, PAD);
    t(&clock(&next), 28.0).w(600).c(p.fg).tnum().at(cr, PAD, PAD + 14.0);

    // Arc: a sine curve over the horizon, the sun riding on it.
    let (ax, aw) = if medium { (176.0, c.w - PAD - 176.0) } else { (PAD, c.w - 2.0 * PAD) };
    let (horizon, amp) = if medium { (c.h - PAD - 34.0, 70.0) } else { (c.h - PAD - 30.0, 34.0) };
    let curve = |x: f64| horizon - amp * (PI * x).sin();
    set(cr, p.fill);
    cr.rectangle(ax, horizon, aw, 1.0);
    let _ = cr.fill();
    cr.move_to(ax, curve(0.0));
    for i in 1..=40 {
        let x = i as f64 / 40.0;
        cr.line_to(ax + aw * x, curve(x));
    }
    set(cr, p.fg3);
    cr.set_line_width(1.5);
    cr.set_dash(&[3.0, 3.0], 0.0);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
    if day {
        let (sx, sy) = (ax + aw * frac, curve(frac));
        circle(cr, sx, sy, 9.0, p.orange.alpha(0.25));
        circle(cr, sx, sy, 6.0, p.orange);
    }
    if medium {
        let len = (s0 - r0).max(0.0);
        t(&format!("{other_label} {}", clock(&other)), 12.0).w(500).c(p.fg2).at(cr, PAD, PAD + 52.0);
        t(&format!("Daylight {}h {}m", (len / 60.0) as i64, (len % 60.0) as i64), 12.0).w(500).c(p.fg2).at(cr, PAD, PAD + 70.0);
        t(&w.place, 12.0).w(600).c(p.fg2).max(150.0).at(cr, PAD, c.h - PAD - 15.0);
    } else {
        t(&format!("{other_label} {}", clock(&other)), 11.0).w(500).c(p.fg2).at(cr, PAD, c.h - PAD - 14.0);
    }
}
