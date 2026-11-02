// GitHub contribution graph (via the `gh` CLI) and current streak.

use super::{Ctx, Size, PAD};
use crate::draw::{fill_rounded, hex, t, Rgba};
use gtk::cairo;

fn level_color(c: &Ctx, level: usize) -> Rgba {
    if level == 0 {
        return c.pal.fill;
    }
    if c.pal.mono {
        return c.pal.fg.alpha(0.2 + 0.2 * level as f64);
    }
    hex([0x0e4429, 0x006d32, 0x26a641, 0x39d353][level - 1], 1.0)
}

fn streak(days: &[(String, u32)]) -> u32 {
    let mut it = days.iter().rev().peekable();
    // Today not committed yet doesn't break the streak.
    if it.peek().is_some_and(|d| d.1 == 0) {
        it.next();
    }
    it.take_while(|d| d.1 > 0).count() as u32
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let g = c.hub.data.borrow().github.clone();
    let p = c.pal;
    t("GITHUB", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    if g.days.is_empty() {
        let msg = if g.error { "Run gh auth login" } else { "Loading…" };
        t(msg, 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
        return;
    }
    let max = g.days.iter().map(|d| d.1).max().unwrap_or(1).max(1) as f64;
    let level = |n: u32| if n == 0 { 0 } else { (1.0 + 3.0 * (n as f64 / max).sqrt()).floor().min(4.0) as usize };

    let (cell, gap) = if c.size == Size::Small { (13.0, 3.0) } else { (11.0, 3.0) };
    let grid_w = c.w - 2.0 * PAD;
    let weeks = ((grid_w + gap) / (cell + gap)).floor() as usize;
    let grid_h = 7.0 * (cell + gap) - gap;
    let top = c.h - PAD - grid_h;
    // Columns are weeks (Sunday at the top), newest on the right.
    let last_dow = g.days.last().and_then(|d| {
        let p: Vec<i32> = d.0.split('-').filter_map(|x| x.parse().ok()).collect();
        gtk::glib::DateTime::from_local(p[0], p[1], p[2], 12, 0, 0.0).ok()
    }).map(|d| d.day_of_week() % 7).unwrap_or(6) as usize;
    let shown = (weeks - 1) * 7 + last_dow + 1;
    let start = g.days.len().saturating_sub(shown);
    for (i, (_, n)) in g.days[start..].iter().enumerate() {
        let (col, row) = (i / 7, i % 7);
        let x = PAD + col as f64 * (cell + gap);
        let y = top + row as f64 * (cell + gap);
        fill_rounded(cr, x, y, cell, cell, 2.5, level_color(c, level(*n)));
    }

    let s = streak(&g.days);
    if c.size == Size::Small {
        let (nw, _) = t(&s.to_string(), 30.0).w(600).c(p.fg).tnum().at(cr, PAD, PAD + 14.0);
        t(if s == 1 { "day streak" } else { "day streak" }, 12.0).w(600).c(p.fg2).at(cr, PAD + nw + 5.0, PAD + 30.0);
    } else {
        t(&g.login, 13.0).w(700).c(p.fg).align(1.0).at(cr, c.w - PAD, PAD - 2.0);
        let total = format!("{} contributions in the last year", g.total);
        t(&total, 13.0).w(600).c(p.fg).at(cr, PAD, PAD + 16.0);
        t(&format!("{s}-day streak"), 12.0).w(500).c(p.fg2).at(cr, PAD, PAD + 34.0);
    }
}
