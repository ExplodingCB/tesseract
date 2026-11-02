// Claude plan usage as Activity-style rings: session outside, weekly inside.

use super::{Ctx, Size, PAD};
use crate::draw::{hex, set, t, Rgba};
use gtk::{cairo, glib};
use std::f64::consts::PI;

/// Same wording and rounding as the top-bar indicator's menu.
fn resets(iso: &str) -> String {
    let Ok(at) = glib::DateTime::from_iso8601(iso, None) else { return String::new() };
    let ms = at.difference(&glib::DateTime::now_utc().unwrap()).as_milliseconds();
    if ms <= 0 {
        return "Reset".into();
    }
    let mins = (ms as f64 / 60000.0).round() as i64;
    let (d, h, m) = (mins / 1440, mins % 1440 / 60, mins % 60);
    if d > 0 {
        format!("Resets in {d}d {h}h")
    } else if h > 0 {
        format!("Resets in {h}h {m}m")
    } else {
        format!("Resets in {m}m")
    }
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let d = c.hub.data.borrow().claude.clone();
    let p = c.pal;
    let session_c = if p.mono { p.fg } else { hex(0xd97757, 1.0) };
    let weekly_c = if p.mono { p.fg2 } else if p.dark { hex(0xf2c4a2, 1.0) } else { hex(0xb8693f, 1.0) };

    // Header: Clawd + name.
    cr.save().ok();
    cr.translate(PAD, PAD - 1.0);
    let s = 18.0 / c.assets.clawd.width() as f64;
    cr.scale(s, s);
    let _ = cr.set_source_surface(&c.assets.clawd, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Nearest);
    let _ = cr.paint_with_alpha(if p.mono { 0.7 } else { 1.0 });
    cr.restore().ok();
    t("Claude", 13.0).w(700).c(p.fg).at(cr, PAD + 24.0, PAD);

    if d.session.is_none() {
        let msg = if d.error { "Usage Unavailable" } else { "Loading…" };
        t(msg, 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0);
        return;
    }
    let medium = c.size == Size::Medium;
    let size = if medium { 106.0 } else { 74.0 };
    let (cx, cy) = (PAD + size / 2.0, if medium { c.h / 2.0 + 10.0 } else { 34.0 + size / 2.0 + 4.0 });
    let k = size / 100.0;
    let ring = |r: f64, frac: f64, color: Rgba| {
        cr.set_line_width(13.0 * k);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.new_sub_path();
        cr.arc(cx, cy, r * k, 0.0, 2.0 * PI);
        set(cr, color.alpha(0.2));
        let _ = cr.stroke();
        cr.new_sub_path();
        cr.arc(cx, cy, r * k, -PI / 2.0, -PI / 2.0 + 2.0 * PI * frac.clamp(0.005, 1.0));
        set(cr, color);
        let _ = cr.stroke();
    };
    ring(42.0, d.session.as_ref().map(|s| s.0 / 100.0).unwrap_or(0.0), session_c);
    ring(26.0, d.weekly.as_ref().map(|s| s.0 / 100.0).unwrap_or(0.0), weekly_c);

    let x = PAD + size + if medium { 22.0 } else { 14.0 };
    let big = if medium { 24.0 } else { 20.0 };
    let stats = [("SESSION", &d.session, session_c), ("WEEKLY", &d.weekly, weekly_c)];
    let block = if medium { 52.0 } else { 40.0 };
    let top = cy - block;
    for (i, (name, v, color)) in stats.iter().enumerate() {
        let y = top + i as f64 * (block + if medium { 4.0 } else { 0.0 });
        let pct = v.as_ref().map(|v| (v.0 as i64).to_string()).unwrap_or("–".into());
        let (pw, ph) = t(&pct, big).w(700).c(*color).tnum().at(cr, x, y);
        t("%", big * 0.62).w(700).c(*color).at(cr, x + pw + 1.0, y + ph * 0.32);
        t(name, 10.0).w(700).c(p.fg2).spacing(0.4).at(cr, x, y + ph - 2.0);
        if medium {
            if let Some(v) = v {
                t(&resets(&v.1), 11.0).c(p.fg2).max(c.w - x - PAD).at(cr, x, y + ph + 11.0);
            }
        }
    }
    if !medium {
        if let Some(s) = &d.session {
            t(&resets(&s.1), 11.0).w(500).c(p.fg2).max(c.w - 2.0 * PAD).at(cr, PAD, c.h - PAD - 13.0);
        }
    }
}
