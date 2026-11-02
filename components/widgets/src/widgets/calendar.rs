// Small: the date with this week underneath. Medium: date + month.
// Large: a big month.

use super::{Ctx, Size, PAD};
use crate::draw::{circle, hex, t};
use gtk::{cairo, glib};

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let now = glib::DateTime::now_local().unwrap();
    let week_start = c.item.setting("weekStart").and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
    let dow = now.day_of_week() % 7; // 0 = Sunday
    let weekday = WEEKDAYS[dow as usize];
    let month = MONTHS[(now.month() - 1) as usize];
    let p = c.pal;
    let white = hex(0xffffff, 1.0);

    match c.size {
        Size::Small => {
            t(&weekday.to_uppercase(), 13.0).w(600).c(p.red).spacing(0.15).at(cr, PAD, PAD - 1.0);
            t(&now.day_of_month().to_string(), 56.0).w(300).c(p.fg).tnum().at(cr, PAD - 2.0, PAD + 12.0);
            // This week along the bottom.
            let col = (c.w - 2.0 * PAD) / 7.0;
            let top = c.h - PAD - 34.0;
            for i in 0..7 {
                let d = now.add_days(i - ((dow - week_start + 7) % 7)).unwrap();
                let x = PAD + col * (i as f64 + 0.5);
                let wd = d.day_of_week() % 7;
                t(&WEEKDAYS[wd as usize][..1], 9.5).w(700).c(p.fg2).align(0.5).at(cr, x, top);
                let today = d.day_of_month() == now.day_of_month() && d.month() == now.month();
                if today {
                    circle(cr, x, top + 24.0, 9.5, p.red);
                }
                let num = d.day_of_month().to_string();
                let tt = t(&num, 11.0).w(if today { 700 } else { 600 }).c(if today { white } else { p.fg }).align(0.5).tnum();
                let (_, h) = tt.size(cr);
                tt.at(cr, x, top + 24.0 - h / 2.0);
            }
        }
        Size::Medium => {
            t(&weekday.to_uppercase(), 13.0).w(600).c(p.red).spacing(0.15).at(cr, PAD, PAD - 1.0);
            t(&now.day_of_month().to_string(), 56.0).w(300).c(p.fg).tnum().at(cr, PAD - 2.0, PAD + 12.0);
            let tt = t(month, 12.0).w(600).c(p.fg);
            let (_, h) = tt.size(cr);
            tt.at(cr, PAD, c.h - PAD - h);
            t(&month.to_uppercase(), 11.0).w(700).c(p.red).spacing(0.3).at(cr, 130.0, PAD - 1.0);
            month_grid(cr, c, &now, week_start, 130.0, PAD + 18.0, c.w - PAD - 130.0, c.h - 2.0 * PAD - 18.0, 10.5, 19.0);
        }
        Size::Large => {
            let (dw, _) = t(&now.day_of_month().to_string(), 34.0).w(300).c(p.fg).tnum().at(cr, 18.0, 12.0);
            t(&weekday.to_uppercase(), 15.0).w(600).c(p.red).at(cr, 18.0 + dw + 10.0, 25.0);
            let year = format!("{month} {}", now.year());
            t(&year, 15.0).w(600).c(p.fg).align(1.0).at(cr, c.w - 18.0, 25.0);
            month_grid(cr, c, &now, week_start, 18.0, 64.0, c.w - 36.0, c.h - 64.0 - 14.0, 14.0, 32.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn month_grid(cr: &cairo::Context, c: &Ctx, now: &glib::DateTime, week_start: i32, x: f64, y: f64, w: f64, h: f64, font: f64, dot: f64) {
    let p = c.pal;
    let first = glib::DateTime::from_local(now.year(), now.month(), 1, 12, 0, 0.0).unwrap();
    let lead = (first.day_of_week() % 7 - week_start + 7) % 7;
    let days = first.add_months(1).unwrap().add_days(-1).unwrap().day_of_month();
    let rows = ((lead + days) as f64 / 7.0).ceil() as i32;
    let colw = w / 7.0;
    let rowh = h / (rows + 1) as f64;
    for i in 0..7 {
        let wd = ((i + week_start) % 7) as usize;
        let tt = t(&WEEKDAYS[wd][..1], font * 0.9).w(700).c(p.fg2).align(0.5);
        let (_, th) = tt.size(cr);
        tt.at(cr, x + colw * (i as f64 + 0.5), y + rowh / 2.0 - th / 2.0);
    }
    for n in 1..=days {
        let i = lead + n - 1;
        let (col, row) = (i % 7, i / 7 + 1);
        let cx = x + colw * (col as f64 + 0.5);
        let cy = y + rowh * (row as f64 + 0.5);
        let today = n == now.day_of_month();
        let weekend = matches!((col + week_start) % 7, 0 | 6);
        if today {
            circle(cr, cx, cy, dot / 2.0, p.red);
        }
        let color = if today { hex(0xffffff, 1.0) } else if weekend { p.fg2 } else { p.fg };
        let num = n.to_string();
        let tt = t(&num, font).w(if today { 700 } else { 500 }).c(color).align(0.5).tnum();
        let (_, th) = tt.size(cr);
        tt.at(cr, cx, cy - th / 2.0);
    }
}
