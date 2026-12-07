// Records computer audio + microphone into one file. Click to start, click
// to stop; the small button afterwards opens the recordings folder.

use super::{Action, Ctx, PAD};
use crate::data::Hub;
use crate::draw::{circle, fill_rounded, set, t};
use gtk::cairo;

fn mode<'a>(c: &'a Ctx<'a>) -> &'a str {
    c.item.setting("mode").unwrap_or("both")
}

fn folder_button(c: &Ctx) -> (f64, f64) {
    (c.w - PAD - 12.0, c.h - PAD - 12.0)
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let p = c.pal;
    let rec = c.hub.rec();
    let (cx, cy) = (c.w / 2.0, c.h / 2.0 - 8.0);
    let recording = rec.started.is_some();

    t("RECORDER", 10.5).w(700).c(p.fg2).spacing(0.4).at(cr, PAD, PAD);

    // The record button: a ring with a red dot that squares off while recording.
    cr.set_line_width(3.0);
    cr.new_sub_path();
    cr.arc(cx, cy, 27.0, 0.0, std::f64::consts::TAU);
    set(cr, if recording { p.red } else { p.fg.alpha(0.85) });
    let _ = cr.stroke();
    if recording {
        fill_rounded(cr, cx - 11.0, cy - 11.0, 22.0, 22.0, 5.0, p.red);
    } else {
        circle(cr, cx, cy, 20.0, p.red);
    }

    let (text, color) = match rec.started {
        Some(s) => {
            let secs = s.elapsed().as_secs();
            let txt = if secs >= 3600 {
                format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
            } else {
                format!("{}:{:02}", secs / 60, secs % 60)
            };
            (txt, p.fg)
        }
        None if rec.failed => ("Couldn't record".to_string(), p.orange),
        None => (
            match mode(c) {
                "computer" => "Computer audio",
                "mic" => "Microphone",
                _ => "Computer + mic",
            }
            .to_string(),
            p.fg2,
        ),
    };
    t(&text, if recording { 15.0 } else { 11.0 }).w(if recording { 600 } else { 500 }).c(color).align(0.5).tnum().max(c.w - 2.0 * PAD).at(cr, cx, c.h - PAD - 20.0);

    if !recording && rec.last.is_some() {
        let (bx, by) = folder_button(c);
        circle(cr, bx, by, 12.0, p.fill);
        // A little folder.
        fill_rounded(cr, bx - 6.0, by - 4.0, 12.0, 9.0, 2.0, p.fg);
        fill_rounded(cr, bx - 6.0, by - 6.5, 6.0, 4.0, 1.5, p.fg);
    }
}

pub fn click(x: f64, y: f64, c: &Ctx) -> Option<Action> {
    let rec = c.hub.rec();
    let (bx, by) = folder_button(c);
    if rec.started.is_none() && rec.last.is_some() && (x - bx).hypot(y - by) < 14.0 {
        return Some(Action::Open(format!("file://{}", Hub::recordings_dir().display())));
    }
    Some(Action::Record(mode(c).to_string()))
}
