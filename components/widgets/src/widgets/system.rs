// Small: four ring gauges. Medium: a row per resource with its history.

use super::{Ctx, Size, PAD};
use crate::draw::{rounded, set, t, Rgba};
use gtk::cairo;
use std::f64::consts::PI;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

fn ring(cr: &cairo::Context, c: &Ctx, cx: f64, cy: f64, frac: f64, value: &str, unit: &str, name: &str, color: Rgba) {
    let r = 21.5;
    cr.set_line_width(5.5);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.new_sub_path();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    set(cr, c.pal.fill);
    let _ = cr.stroke();
    if frac > 0.004 {
        cr.new_sub_path();
        cr.arc(cx, cy, r, -PI / 2.0, -PI / 2.0 + 2.0 * PI * frac.min(1.0));
        set(cr, color);
        let _ = cr.stroke();
    }
    let v = t(value, 12.5).w(700).c(c.pal.fg).tnum();
    let u = t(unit, 8.5).w(600).c(c.pal.fg);
    let ((vw, vh), (uw, _)) = (v.size(cr), u.size(cr));
    let x = cx - (vw + uw) / 2.0;
    v.at(cr, x, cy - vh / 2.0);
    u.at(cr, x + vw + 0.5, cy - vh / 2.0 + 3.6);
    t(name, 10.0).w(700).c(c.pal.fg2).spacing(0.4).align(0.5).at(cr, cx, cy + r + 6.0);
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let s = c.hub.data.borrow().system.clone();
    let p = c.pal;
    let mem_pct = if s.mem_total > 0.0 { 100.0 * s.mem_used / s.mem_total } else { 0.0 };

    if c.size == Size::Small {
        let (x1, x2) = (c.w * 0.3, c.w * 0.7);
        let (y1, y2) = (PAD + 27.0, c.h - PAD - 44.0);
        ring(cr, c, x1, y1, s.cpu / 100.0, &format!("{:.0}", s.cpu), "%", "CPU", p.blue);
        match s.gpu {
            Some(g) => ring(cr, c, x2, y1, g / 100.0, &format!("{g:.0}"), "%", "GPU", p.green),
            None => ring(cr, c, x2, y1, 0.0, "—", "", "GPU", p.green),
        }
        ring(cr, c, x1, y2, mem_pct / 100.0, &format!("{mem_pct:.0}"), "%", "MEMORY", p.purple);
        let temp = s.cpu_temp.or(s.gpu_temp);
        match temp {
            Some(tc) => ring(cr, c, x2, y2, (tc - 30.0) / 65.0, &format!("{tc:.0}"), "°", "TEMP", p.orange),
            None => ring(cr, c, x2, y2, 0.0, "—", "", "TEMP", p.orange),
        }
        return;
    }

    let rows: [(&str, Rgba, String, String, &Vec<f64>); 3] = [
        ("CPU", p.blue, format!("{:.0}%", s.cpu), s.cpu_temp.map(|v| format!("{v:.0}°C")).unwrap_or_default(), &s.hist_cpu),
        ("GPU", p.green, s.gpu.map(|g| format!("{g:.0}%")).unwrap_or("—".into()), s.gpu_temp.map(|v| format!("{v:.0}°C")).unwrap_or_default(), &s.hist_gpu),
        ("MEMORY", p.purple, format!("{:.1}", s.mem_used / GIB), format!("of {:.0} GB", s.mem_total / GIB), &s.hist_mem),
    ];
    let rh = (c.h - 2.0 * PAD - 16.0) / 3.0;
    for (i, (name, color, value, sub, hist)) in rows.iter().enumerate() {
        let y = PAD + i as f64 * (rh + 8.0);
        t(name, 10.5).w(700).c(*color).spacing(0.4).at(cr, PAD, y + 1.0);
        let (vw, _) = t(value, 19.0).w(600).c(p.fg).tnum().at(cr, PAD, y + 14.0);
        t(sub, 12.0).w(600).c(p.fg2).at(cr, PAD + vw + 4.0, y + 20.0);
        // Sparkline over the last two minutes.
        let (gx, gw, gy, gh) = (PAD + 116.0, c.w - PAD - (PAD + 116.0), y + 2.0, rh - 4.0);
        set(cr, p.fill);
        cr.rectangle(gx, gy + gh, gw, 1.0);
        let _ = cr.fill();
        if hist.len() > 1 {
            let n = 60.0;
            let pad = n - hist.len() as f64;
            let pt = |j: usize, v: f64| (gx + gw * (pad + j as f64) / (n - 1.0), gy + gh - gh * 0.95 * v.clamp(0.0, 100.0) / 100.0);
            cr.move_to(pt(0, hist[0]).0, pt(0, hist[0]).1);
            for (j, v) in hist.iter().enumerate().skip(1) {
                let (x, yy) = pt(j, *v);
                cr.line_to(x, yy);
            }
            let line = cr.copy_path().unwrap();
            cr.line_to(gx + gw, gy + gh);
            cr.line_to(pt(0, 0.0).0, gy + gh);
            cr.close_path();
            let g = cairo::LinearGradient::new(0.0, gy, 0.0, gy + gh);
            g.add_color_stop_rgba(0.0, color.0, color.1, color.2, 0.32);
            g.add_color_stop_rgba(1.0, color.0, color.1, color.2, 0.0);
            let _ = cr.set_source(&g);
            let _ = cr.fill();
            cr.new_path();
            cr.append_path(&line);
            set(cr, *color);
            cr.set_line_width(1.6);
            cr.set_line_join(cairo::LineJoin::Round);
            let _ = cr.stroke();
        }
    }
    let _ = rounded;
}
