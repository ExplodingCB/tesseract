// Download/upload speed with the last two minutes as a graph.

use super::{Ctx, Size, PAD};
use crate::draw::{set, t, Rgba};
use gtk::cairo;

pub fn rate(bps: f64) -> (String, &'static str) {
    if bps < 1000.0 {
        (format!("{bps:.0}"), "B/s")
    } else if bps < 1e6 {
        (format!("{:.0}", bps / 1e3), "KB/s")
    } else if bps < 1e7 {
        (format!("{:.1}", bps / 1e6), "MB/s")
    } else {
        (format!("{:.0}", bps / 1e6), "MB/s")
    }
}

fn arrow(cr: &cairo::Context, x: f64, y: f64, up: bool, color: Rgba) {
    cr.save().ok();
    cr.translate(x, y);
    if up {
        cr.translate(0.0, 12.0);
        cr.scale(1.0, -1.0);
    }
    cr.move_to(5.0, 1.0);
    cr.line_to(5.0, 10.0);
    cr.move_to(1.2, 6.6);
    cr.line_to(5.0, 10.6);
    cr.line_to(8.8, 6.6);
    set(cr, color);
    cr.set_line_width(2.0);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    let _ = cr.stroke();
    cr.restore().ok();
}

fn graph(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, down: &[f64], up: &[f64], c: &Ctx) {
    let max = down.iter().chain(up).cloned().fold(64_000.0, f64::max) * 1.1;
    set(cr, c.pal.fill);
    cr.rectangle(x, y + h, w, 1.0);
    let _ = cr.fill();
    for (series, color, fill) in [(down, c.pal.blue, true), (up, c.pal.orange, false)] {
        if series.len() < 2 {
            continue;
        }
        let pad = 60.0 - series.len() as f64;
        let pt = |i: usize, v: f64| (x + w * (pad + i as f64) / 59.0, y + h - h * (v / max).min(1.0));
        cr.move_to(pt(0, series[0]).0, pt(0, series[0]).1);
        for (i, v) in series.iter().enumerate().skip(1) {
            let (px, py) = pt(i, *v);
            cr.line_to(px, py);
        }
        let line = cr.copy_path().unwrap();
        if fill {
            cr.line_to(x + w, y + h);
            cr.line_to(pt(0, 0.0).0, y + h);
            cr.close_path();
            let g = cairo::LinearGradient::new(0.0, y, 0.0, y + h);
            g.add_color_stop_rgba(0.0, color.0, color.1, color.2, 0.3);
            g.add_color_stop_rgba(1.0, color.0, color.1, color.2, 0.0);
            let _ = cr.set_source(&g);
            let _ = cr.fill();
        }
        cr.new_path();
        cr.append_path(&line);
        set(cr, color);
        cr.set_line_width(1.5);
        cr.set_line_join(cairo::LineJoin::Round);
        let _ = cr.stroke();
    }
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let n = c.hub.data.borrow().net.clone();
    let p = c.pal;
    let label = if n.label.is_empty() { "NETWORK".to_string() } else { n.label.to_uppercase() };
    t(&label, 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    let row = |y: f64, value: f64, up: bool, color: Rgba| {
        arrow(cr, PAD, y + 9.0, up, color);
        let (v, unit) = rate(value);
        let (vw, _) = t(&v, 24.0).w(600).c(p.fg).tnum().at(cr, PAD + 16.0, y);
        t(unit, 12.0).w(600).c(p.fg2).at(cr, PAD + 16.0 + vw + 4.0, y + 10.0);
    };
    row(PAD + 18.0, n.down, false, p.blue);
    row(PAD + 50.0, n.up, true, p.orange);
    if c.size == Size::Small {
        graph(cr, PAD, c.h - PAD - 38.0, c.w - 2.0 * PAD, 38.0, &n.hist_down, &n.hist_up, c);
    } else {
        graph(cr, PAD + 150.0, PAD + 4.0, c.w - 2.0 * PAD - 150.0, c.h - 2.0 * PAD - 4.0, &n.hist_down, &n.hist_up, c);
    }
}
