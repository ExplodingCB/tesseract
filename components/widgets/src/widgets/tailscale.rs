// Tailscale devices and which are online.

use super::{Ctx, Size, PAD};
use crate::draw::{circle, t};
use gtk::cairo;

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let peers = c.hub.data.borrow().peers.clone();
    t("TAILSCALE", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    let Some(peers) = peers else {
        t("Loading…", 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
        return;
    };
    if peers.is_empty() {
        t("Not Connected", 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
        return;
    }
    let online = peers.iter().filter(|d| d.online).count();
    t(&format!("{online} of {} online", peers.len()), 15.0).w(700).c(p.fg).at(cr, PAD, PAD + 15.0);

    let (cols, rows) = if c.size == Size::Small { (1, 4) } else { (2, 4) };
    let colw = (c.w - 2.0 * PAD) / cols as f64;
    for (i, d) in peers.iter().take(cols * rows).enumerate() {
        let (col, row) = (i / rows, i % rows);
        let x = PAD + col as f64 * colw;
        let y = PAD + 44.0 + row as f64 * 22.0;
        circle(cr, x + 4.0, y + 8.0, 4.0, if d.online { p.green } else { p.fg3 });
        let name = if d.me { format!("{} (this PC)", d.name) } else { d.name.clone() };
        t(&name, 12.0).w(if d.me { 600 } else { 500 }).c(if d.online { p.fg } else { p.fg2 }).max(colw - 18.0).at(cr, x + 14.0, y);
    }
}
