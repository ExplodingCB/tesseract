// How much space PC Clean can free, with a button to do it, and new startup
// items. Clicking anywhere else opens the app.

use super::{Action, Ctx, PAD};
use crate::data::CleanRun;
use crate::draw::{fill_rounded, t};
use gtk::cairo;

/// The number and its unit, split so the unit can be set smaller.
fn size(b: f64) -> (String, &'static str) {
    if b >= 1e12 {
        (format!("{:.1}", b / 1e12), "TB")
    } else if b >= 1e11 {
        (format!("{:.0}", b / 1e9), "GB")
    } else if b >= 1e9 {
        (format!("{:.1}", b / 1e9), "GB")
    } else {
        (format!("{:.0}", b / 1e6), "MB")
    }
}

/// Where the button sits: x, y, idle width, height.
const BTN: (f64, f64, f64, f64) = (PAD, PAD + 63.0, 64.0, 26.0);

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    t("CLEAN", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);
    let (clean, run) = {
        let d = c.hub.data.borrow();
        (d.clean.clone(), d.clean_run)
    };
    let clean = match clean {
        Some(Ok(clean)) => clean,
        other => {
            let msg = if matches!(other, Some(Err(()))) { "Unavailable" } else { "Loading…" };
            t(msg, 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 - 8.0);
            return;
        }
    };
    let (num, unit) = size(clean.bytes);
    let (nw, _) = t(&num, 44.0).w(300).c(p.fg).tnum().at(cr, PAD - 1.0, PAD + 12.0);
    t(unit, 12.0).w(700).c(p.fg2).at(cr, PAD + nw + 4.0, PAD + 41.0);

    let (bx, by, bw, bh) = BTN;
    let caption = |s: &str| {
        t(s, 13.0).w(500).c(p.fg2).max(c.w - 2.0 * PAD).at(cr, PAD, by + 5.0);
    };
    match run {
        CleanRun::Freed(b) => {
            let (n, u) = size(b);
            caption(&format!("Freed {n} {u}"));
        }
        CleanRun::Running => {
            fill_rounded(cr, bx, by, 88.0, bh, bh / 2.0, p.fill2);
            let label = t("Cleaning…", 12.0).w(600).c(p.fg2).align(0.5);
            let (_, h) = label.size(cr);
            label.at(cr, bx + 44.0, by + (bh - h) / 2.0);
        }
        CleanRun::Idle if clean.bytes < 1e6 => caption("All clean"),
        CleanRun::Idle => {
            fill_rounded(cr, bx, by, bw, bh, bh / 2.0, p.fill);
            let label = t("Clean", 12.0).w(600).c(p.fg).align(0.5);
            let (_, h) = label.size(cr);
            label.at(cr, bx + bw / 2.0, by + (bh - h) / 2.0);
        }
    }
    if clean.new_startup > 0 {
        let s = if clean.new_startup == 1 { "" } else { "s" };
        t(&format!("{} new startup item{s}", clean.new_startup), 11.0).w(600).c(p.orange).max(c.w - 2.0 * PAD).at(cr, PAD, c.h - PAD - 14.0);
    }
}

pub fn click(x: f64, y: f64, c: &Ctx) -> Option<Action> {
    let (run, bytes) = {
        let d = c.hub.data.borrow();
        (d.clean_run, d.clean.as_ref().and_then(|r| r.as_ref().ok()).map(|k| k.bytes))
    };
    let (bx, by, bw, bh) = BTN;
    match run {
        // The running button swallows clicks so nothing starts twice.
        CleanRun::Running if x >= bx && x <= bx + 88.0 && y >= by && y <= by + bh => None,
        CleanRun::Idle if bytes.is_some_and(|b| b >= 1e6) && x >= bx && x <= bx + bw && y >= by && y <= by + bh => Some(Action::CleanRun),
        _ => Some(Action::LaunchOr("pc-clean", "pc-clean-app")),
    }
}
