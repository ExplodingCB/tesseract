// US AQI with its colour scale, plus UV and PM2.5.

use super::{Ctx, PAD};
use crate::draw::{circle, hex, rounded, t, Rgba};
use gtk::cairo;

const LEVELS: [(i64, &str, u32); 6] = [
    (50, "Good", 0x30d158),
    (100, "Moderate", 0xffd60a),
    (150, "Unhealthy for Some", 0xff9f0a),
    (200, "Unhealthy", 0xff453a),
    (300, "Very Unhealthy", 0xbf5af2),
    (500, "Hazardous", 0x9c2a45),
];

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let city = c.item.setting("city").unwrap_or("").to_string();
    t("AIR QUALITY", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    let air = match c.hub.air(&city) {
        Some(Ok(a)) => a,
        other => {
            let msg = if matches!(other, Some(Err(()))) { "Unavailable" } else { "Loading…" };
            t(msg, 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
            return;
        }
    };
    let (_, name, color) = LEVELS.iter().find(|l| air.aqi <= l.0).copied().unwrap_or(LEVELS[5]);
    let accent: Rgba = if p.mono { p.fg } else { hex(color, 1.0) };
    let (nw, _) = t(&air.aqi.to_string(), 44.0).w(300).c(p.fg).tnum().at(cr, PAD - 1.0, PAD + 12.0);
    t("AQI", 12.0).w(700).c(p.fg2).at(cr, PAD + nw + 4.0, PAD + 41.0);
    t(name, 13.0).w(700).c(accent).max(c.w - 2.0 * PAD).at(cr, PAD, PAD + 68.0);

    // Scale bar with a marker.
    let (bx, by, bw) = (PAD, c.h - PAD - 36.0, c.w - 2.0 * PAD);
    rounded(cr, bx, by, bw, 6.0, 3.0);
    let g = cairo::LinearGradient::new(bx, 0.0, bx + bw, 0.0);
    for (i, (_, _, col)) in LEVELS.iter().enumerate() {
        let k = if p.mono { hex(0xffffff, 0.25 + 0.12 * i as f64) } else { hex(*col, 1.0) };
        g.add_color_stop_rgba(i as f64 / 5.0, k.0, k.1, k.2, k.3);
    }
    let _ = cr.set_source(&g);
    let _ = cr.fill();
    let mx = bx + bw * (air.aqi as f64 / 300.0).clamp(0.0, 1.0);
    circle(cr, mx, by + 3.0, 6.0, hex(0xffffff, 1.0));
    circle(cr, mx, by + 3.0, 4.0, accent);
    t(&format!("UV {:.0}  ·  PM2.5 {:.0}", air.uv, air.pm25), 11.0).w(500).c(p.fg2).at(cr, PAD, c.h - PAD - 14.0);
}
