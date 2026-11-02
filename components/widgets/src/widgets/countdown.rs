// Days until an event (Christmas unless set).

use super::{Ctx, PAD};
use crate::draw::t;
use gtk::{cairo, glib};

fn target(c: &Ctx) -> (String, glib::DateTime) {
    let today = glib::DateTime::now_local().unwrap();
    let parsed = c.item.setting("date").and_then(|s| {
        let p: Vec<i32> = s.split('-').filter_map(|x| x.trim().parse().ok()).collect();
        (p.len() == 3).then(|| glib::DateTime::from_local(p[0], p[1], p[2], 0, 0, 0.0).ok()).flatten()
    });
    match parsed {
        Some(d) => (c.item.setting("event").unwrap_or("Event").to_string(), d),
        None => {
            let mut xmas = glib::DateTime::from_local(today.year(), 12, 25, 0, 0, 0.0).unwrap();
            if xmas.day_of_year() < today.day_of_year() && xmas.year() == today.year() {
                xmas = glib::DateTime::from_local(today.year() + 1, 12, 25, 0, 0, 0.0).unwrap();
            }
            (c.item.setting("event").unwrap_or("Christmas").to_string(), xmas)
        }
    }
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let (event, when) = target(c);
    let now = glib::DateTime::now_local().unwrap();
    let midnight = glib::DateTime::from_local(now.year(), now.month(), now.day_of_month(), 0, 0, 0.0).unwrap();
    let days = (when.difference(&midnight).as_seconds() as f64 / 86400.0).round() as i64;

    t(&event.to_uppercase(), 13.0).w(700).c(p.orange).spacing(0.2).max(c.w - 2.0 * PAD).at(cr, PAD, PAD - 1.0);
    let (big, unit) = match days {
        0 => ("Today".to_string(), ""),
        1 => ("1".to_string(), "day"),
        d if d < 0 => (format!("{}", -d), if d == -1 { "day ago" } else { "days ago" }),
        d => (d.to_string(), "days"),
    };
    let size = if days == 0 { 40.0 } else { 56.0 };
    let (bw, bh) = t(&big, size).w(300).c(p.fg).tnum().at(cr, PAD - 2.0, PAD + 14.0);
    if !unit.is_empty() {
        t(unit, 15.0).w(600).c(p.fg2).at(cr, PAD + bw + 4.0, PAD + 14.0 + bh - 26.0);
    }
    let date = when.format("%A, %b %-d").map(|s| s.to_string()).unwrap_or_default();
    let (_, h) = t(&date, 12.0).w(500).c(p.fg2).size(cr);
    t(&date, 12.0).w(500).c(p.fg2).at(cr, PAD, c.h - PAD - h);
}
