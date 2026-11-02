// A countdown ring. Click to start/pause; the small button resets it.

use super::{Action, Ctx, PAD};
use crate::draw::{circle, hex, set, t};
use gtk::cairo;
use std::f64::consts::PI;

pub fn duration(c: &Ctx) -> f64 {
    c.item.setting("minutes").and_then(|m| m.parse::<f64>().ok()).unwrap_or(25.0) * 60.0
}

fn reset_button(c: &Ctx) -> (f64, f64) {
    (c.w - PAD - 12.0, c.h - PAD - 12.0)
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let total = duration(c);
    let state = c.hub.timer(&c.item.id);
    let elapsed = state.elapsed_now().min(total);
    let left = (total - elapsed).max(0.0);
    let running = state.started.is_some();
    let (cx, cy, r) = (c.w / 2.0, c.h / 2.0 - 2.0, c.w / 2.0 - PAD - 6.0);

    cr.set_line_width(9.0);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.new_sub_path();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    set(cr, p.fill);
    let _ = cr.stroke();
    let frac = if state.done { 1.0 } else { left / total };
    if frac > 0.001 {
        cr.new_sub_path();
        cr.arc(cx, cy, r, -PI / 2.0, -PI / 2.0 + 2.0 * PI * frac);
        set(cr, if state.done { p.green } else { p.orange });
        let _ = cr.stroke();
    }

    let secs = left.ceil() as i64;
    let big = if state.done { "Done".to_string() } else { format!("{}:{:02}", secs / 60, secs % 60) };
    let tt = t(&big, 28.0).w(600).c(p.fg).align(0.5).tnum();
    let (_, h) = tt.size(cr);
    tt.at(cr, cx, cy - h / 2.0 - 4.0);
    let label = c.item.setting("label").unwrap_or("Timer").to_uppercase();
    let sub = if state.done {
        "CLICK TO RESET".to_string()
    } else if running {
        label
    } else if elapsed > 0.0 {
        "PAUSED".into()
    } else {
        label
    };
    t(&sub, 10.0).w(700).c(p.fg2).spacing(0.4).align(0.5).max(r * 1.5).at(cr, cx, cy + h / 2.0 - 2.0);

    if !running && elapsed > 0.0 && !state.done {
        let (bx, by) = reset_button(c);
        circle(cr, bx, by, 12.0, p.fill);
        cr.new_sub_path();
        cr.arc(bx, by, 5.0, -PI * 0.1, PI * 1.45);
        set(cr, p.fg);
        cr.set_line_width(1.6);
        let _ = cr.stroke();
        cr.move_to(bx + 5.4, by - 3.6);
        cr.line_to(bx + 5.2, by + 0.6);
        cr.line_to(bx + 1.4, by - 1.0);
        cr.close_path();
        let _ = cr.fill();
    }
    let _ = hex;
}

pub fn click(x: f64, y: f64, c: &Ctx) -> Option<Action> {
    let state = c.hub.timer(&c.item.id);
    let (bx, by) = reset_button(c);
    if state.started.is_none() && state.elapsed > 0.0 && !state.done && (x - bx).hypot(y - by) < 14.0 {
        return Some(Action::TimerReset);
    }
    Some(Action::TimerToggle)
}
