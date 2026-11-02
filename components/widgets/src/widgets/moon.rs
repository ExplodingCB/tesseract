// Moon phase, computed (no network): days since a known new moon.

use super::{Ctx, PAD};
use crate::draw::{hex, set, t};
use gtk::{cairo, glib};
use std::f64::consts::PI;

const SYNODIC: f64 = 29.530588853;

/// Fraction through the lunar cycle: 0 new, 0.5 full.
fn phase() -> f64 {
    let now = glib::DateTime::now_utc().unwrap().to_unix() as f64;
    let known_new = 947182440.0; // 2000-01-06 18:14 UTC
    ((now - known_new) / 86400.0 / SYNODIC).rem_euclid(1.0)
}

fn name(p: f64) -> &'static str {
    match p {
        p if !(0.0339..=0.9661).contains(&p) => "New Moon",
        p if p < 0.2161 => "Waxing Crescent",
        p if p < 0.2839 => "First Quarter",
        p if p < 0.4661 => "Waxing Gibbous",
        p if p < 0.5339 => "Full Moon",
        p if p < 0.7161 => "Waning Gibbous",
        p if p < 0.7839 => "Last Quarter",
        _ => "Waning Crescent",
    }
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let f = phase();
    let (cx, cy, r) = (c.w / 2.0, PAD + 40.0, 38.0);

    // Unlit disc, then the lit part: a half disc plus/minus a half ellipse.
    cr.new_sub_path();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    set(cr, hex(0x3a3a40, if p.dark { 0.9 } else { 0.35 }));
    let _ = cr.fill();
    let lit = hex(0xecebe4, 1.0);
    cr.save().ok();
    cr.translate(cx, cy);
    if f > 0.5 {
        cr.scale(-1.0, 1.0); // waning: lit on the left
    }
    let k = (2.0 * PI * f).cos();
    cr.new_sub_path();
    cr.arc(0.0, 0.0, r, -PI / 2.0, PI / 2.0);
    cr.save().ok();
    cr.scale(k.abs().max(0.001), 1.0);
    // Crescent: the terminator bulges toward the lit edge; gibbous: away.
    if k > 0.0 {
        cr.arc_negative(0.0, 0.0, r, PI / 2.0, -PI / 2.0);
    } else {
        cr.arc(0.0, 0.0, r, PI / 2.0, 1.5 * PI);
    }
    cr.restore().ok();
    cr.close_path();
    let g = cairo::RadialGradient::new(-r * 0.3, -r * 0.3, r * 0.1, 0.0, 0.0, r * 1.1);
    g.add_color_stop_rgb(0.0, lit.0, lit.1, lit.2);
    g.add_color_stop_rgb(1.0, 0.78, 0.77, 0.73);
    let _ = cr.set_source(&g);
    let _ = cr.fill();
    cr.restore().ok();

    let illum = (1.0 - (2.0 * PI * f).cos()) / 2.0;
    t(name(f), 13.0).w(700).c(p.fg).align(0.5).at(cr, cx, cy + r + 10.0);
    t(&format!("{:.0}% illuminated", illum * 100.0), 11.0).w(500).c(p.fg2).align(0.5).at(cr, cx, cy + r + 28.0);
    let to_full = if f < 0.5 { 0.5 - f } else { 1.5 - f } * SYNODIC;
    let next = if to_full < 1.0 { "Full Moon tonight".to_string() } else { format!("Full Moon in {:.0} days", to_full.round()) };
    t(&next, 11.0).w(500).c(p.fg2).align(0.5).at(cr, cx, cy + r + 43.0);
}
