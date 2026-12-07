// Four power modes for the CPU: Full speed, Cool, Chill and Eco. Click a pill
// to pick one. A mode is a boost-clock cap plus (for the lower ones) how
// eagerly the CPU clocks up. The root helper /usr/local/bin/cpu-cap-apply sets
// them (through pkexec, no password: see org.local.cpucap.policy); this only
// reads and draws.

use super::{Action, Ctx, PAD};
use crate::draw::{fill_rounded, hex, t};
use gtk::cairo;

/// name, cap in MHz (0 = hardware max), power preference ("" = performance), what it is for.
pub const MODES: [(&str, u32, &str, &str); 4] = [
    ("Full", 0, "", "Full boost"),
    ("Cool", 4800, "", "Slight cap"),
    ("Chill", 4000, "balance_performance", "Cooler, quieter"),
    ("Eco", 3200, "balance_power", "Coolest, for calls"),
];

const PILL_H: f64 = 28.0;
const GAP: f64 = 6.0;
const GRID_Y: f64 = 74.0;

/// Which mode the CPU is in now: the one whose cap is nearest.
pub fn current(limit: u32, max: u32) -> usize {
    (0..MODES.len())
        .min_by_key(|&i| {
            let mhz = if MODES[i].1 == 0 { max } else { MODES[i].1 };
            (limit as i64 - mhz as i64).abs()
        })
        .unwrap_or(0)
}

/// Pill i in a 2x2 grid: x, y, width, height.
fn pill(c: &Ctx, i: usize) -> (f64, f64, f64, f64) {
    let w = (c.w - 2.0 * PAD - GAP) / 2.0;
    (PAD + (i % 2) as f64 * (w + GAP), GRID_Y + (i / 2) as f64 * (PILL_H + GAP), w, PILL_H)
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let s = c.hub.data.borrow().cpucap;
    t("CPU CLOCK", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    if s.max == 0 {
        t("Unavailable", 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
        return;
    }
    if let Some(v) = s.temp {
        t(&format!("{v:.0}°C"), 10.5).w(700).c(p.fg2).align(1.0).at(cr, c.w - PAD, PAD);
    }

    let cur = current(s.limit, s.max);
    let (nw, _) = t(&format!("{:.1}", s.limit as f64 / 1000.0), 36.0).w(300).c(p.fg).tnum().at(cr, PAD - 1.0, PAD + 14.0);
    t("GHz max", 11.0).w(700).c(p.fg2).at(cr, PAD + nw + 5.0, PAD + 36.0);

    for (i, m) in MODES.iter().enumerate() {
        let (x, y, w, h) = pill(c, i);
        let on = i == cur;
        fill_rounded(cr, x, y, w, h, 10.0, if on { p.fg.alpha(if s.busy { 0.6 } else { 0.9 }) } else { p.fill });
        // Text on the solid pill is the opposite of the foreground.
        let ink = if on { if p.dark { hex(0x000000, 0.85) } else { hex(0xffffff, 1.0) } } else { p.fg };
        t(m.0, 12.5).w(if on { 700 } else { 600 }).c(ink).align(0.5).max(w - 8.0).at(cr, x + w / 2.0, y + 6.5);
    }
    let what = if s.busy { "Applying…" } else { MODES[cur].3 };
    t(what, 11.0).w(600).c(p.fg2).max(c.w - 2.0 * PAD).at(cr, PAD, GRID_Y + 2.0 * PILL_H + GAP + 8.0);
}

pub fn click(x: f64, y: f64, c: &Ctx) -> Option<Action> {
    for (i, m) in MODES.iter().enumerate() {
        let (px, py, pw, ph) = pill(c, i);
        // Forgive a little slop around the small pills.
        if x >= px - GAP / 2.0 && x <= px + pw + GAP / 2.0 && y >= py - GAP / 2.0 && y <= py + ph + GAP / 2.0 {
            return Some(Action::CpuCap(m.1, m.2));
        }
    }
    None
}
