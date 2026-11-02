// How full each drive is: rings (small) or bars (medium).

use super::{Ctx, Size, PAD};
use crate::draw::{fill_rounded, set, t, Rgba};
use gtk::cairo;
use std::f64::consts::PI;

fn bytes(b: f64) -> String {
    if b >= 1e12 {
        format!("{:.1} TB", b / 1e12)
    } else {
        format!("{:.0} GB", b / 1e9)
    }
}

fn color(c: &Ctx, used: f64) -> Rgba {
    if used > 0.95 {
        c.pal.red
    } else if used > 0.85 {
        c.pal.orange
    } else {
        c.pal.blue
    }
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let disks = c.hub.data.borrow().disks.clone();
    let p = c.pal;
    t("STORAGE", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    if disks.is_empty() {
        t("Loading…", 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0);
        return;
    }
    if c.size == Size::Small {
        let shown: Vec<_> = disks.iter().take(2).collect();
        let col = (c.w - 2.0 * PAD) / shown.len() as f64;
        let r = if shown.len() == 1 { 34.0 } else { 26.0 };
        for (i, d) in shown.iter().enumerate() {
            let used = 1.0 - d.free / d.total;
            let cx = PAD + col * (i as f64 + 0.5);
            let cy = PAD + 30.0 + r;
            cr.set_line_width(if shown.len() == 1 { 8.0 } else { 6.0 });
            cr.set_line_cap(cairo::LineCap::Round);
            cr.new_sub_path();
            cr.arc(cx, cy, r, 0.0, 2.0 * PI);
            set(cr, p.fill);
            let _ = cr.stroke();
            cr.new_sub_path();
            cr.arc(cx, cy, r, -PI / 2.0, -PI / 2.0 + 2.0 * PI * used.max(0.01));
            set(cr, color(c, used));
            let _ = cr.stroke();
            let pct = format!("{:.0}%", used * 100.0);
            let tt = t(&pct, if shown.len() == 1 { 17.0 } else { 13.0 }).w(700).c(p.fg).align(0.5).tnum();
            let (_, h) = tt.size(cr);
            tt.at(cr, cx, cy - h / 2.0);
            t(&d.name, 12.0).w(600).c(p.fg).align(0.5).max(col - 6.0).at(cr, cx, cy + r + 9.0);
            t(&format!("{} free", bytes(d.free)), 10.5).w(500).c(p.fg2).align(0.5).max(col).at(cr, cx, cy + r + 25.0);
        }
        return;
    }
    let shown: Vec<_> = disks.iter().take(3).collect();
    let rowh = (c.h - 2.0 * PAD - 22.0) / 3.0;
    for (i, d) in shown.iter().enumerate() {
        let used = 1.0 - d.free / d.total;
        let y = PAD + 24.0 + i as f64 * rowh;
        t(&d.name, 13.0).w(600).c(p.fg).at(cr, PAD, y);
        t(&format!("{} of {}", bytes(d.total - d.free), bytes(d.total)), 12.0).w(500).c(p.fg2).align(1.0).tnum().at(cr, c.w - PAD, y + 1.0);
        let bw = c.w - 2.0 * PAD;
        fill_rounded(cr, PAD, y + 21.0, bw, 7.0, 3.5, p.fill);
        fill_rounded(cr, PAD, y + 21.0, (bw * used).max(7.0), 7.0, 3.5, color(c, used));
    }
}
