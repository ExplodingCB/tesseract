// Now Playing from any MPRIS player, with controls. The album art, blurred,
// is the background while something with art is loaded.

use super::{Action, Ctx, Pal, Size, PAD};
use crate::data::Media;
use crate::draw::{circle, hex, paint_cover, rounded, set, t, Rgba};
use gtk::cairo;

const ART_M: f64 = 138.0;
const ART_S: f64 = 72.0;

fn media(c: &Ctx) -> Option<Media> {
    c.hub.data.borrow().media.clone()
}

pub fn background(cr: &cairo::Context, c: &Ctx) -> bool {
    let Some(m) = media(c) else { return false };
    let Some(art) = m.art_url.as_ref().and_then(|u| c.hub.data.borrow().art.get(u).cloned()) else { return false };
    paint_cover(cr, &art.blur, -20.0, -20.0, c.w + 40.0, c.h + 40.0, 1.0);
    set(cr, hex(0x000000, 0.4));
    let _ = cr.paint();
    true
}

fn icon(cr: &cairo::Context, kind: &str, cx: f64, cy: f64, size: f64, color: Rgba) {
    cr.save().ok();
    cr.translate(cx - size / 2.0, cy - size / 2.0);
    cr.scale(size / 24.0, size / 24.0);
    set(cr, color);
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_width(1.6);
    let tri = |pts: &[(f64, f64)]| {
        cr.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] {
            cr.line_to(p.0, p.1);
        }
        cr.close_path();
        let _ = cr.fill_preserve();
        let _ = cr.stroke();
    };
    match kind {
        "play" => tri(&[(7.5, 4.5), (7.5, 19.5), (19.5, 12.0)]),
        "pause" => {
            rounded(cr, 5.5, 4.0, 4.6, 16.0, 1.3);
            rounded(cr, 13.9, 4.0, 4.6, 16.0, 1.3);
            let _ = cr.fill();
        }
        "next" => {
            tri(&[(3.0, 6.5), (3.0, 17.5), (11.6, 12.0)]);
            tri(&[(12.6, 6.5), (12.6, 17.5), (21.2, 12.0)]);
        }
        "prev" => {
            tri(&[(21.0, 6.5), (21.0, 17.5), (12.4, 12.0)]);
            tri(&[(11.4, 6.5), (11.4, 17.5), (2.8, 12.0)]);
        }
        _ => {
            // Music note.
            cr.rectangle(17.2, 3.2, 1.8, 11.6);
            cr.rectangle(7.4, 5.6, 1.8, 11.2);
            let _ = cr.fill();
            tri(&[(7.4, 4.9), (19.0, 2.2), (19.0, 5.4), (7.4, 8.1)]);
            circle(cr, 15.8, 14.8, 3.2, color);
            circle(cr, 6.0, 16.8, 3.2, color);
        }
    }
    cr.restore().ok();
}

fn clock(us: f64) -> String {
    let s = (us / 1e6).max(0.0).round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

struct Geometry {
    x0: f64,
    width: f64,
    track_y: f64,
    controls_y: f64,
}

fn geometry(c: &Ctx) -> Geometry {
    let x0 = PAD + ART_M + 14.0;
    Geometry { x0, width: c.w - PAD - x0, track_y: c.h - PAD - 52.0, controls_y: c.h - PAD - 13.0 }
}

fn small_button(c: &Ctx) -> (f64, f64) {
    (c.w - PAD - 18.0, PAD + 18.0)
}

pub fn draw(cr: &cairo::Context, c: &Ctx) {
    let Some(m) = media(c) else {
        let p = c.pal;
        icon(cr, "note", c.w / 2.0, c.h / 2.0 - 12.0, 30.0, p.fg2.alpha(0.6));
        t("Not Playing", 13.0).w(600).c(p.fg2).align(0.5).at(cr, c.w / 2.0, c.h / 2.0 + 8.0);
        return;
    };
    let art = m.art_url.as_ref().and_then(|u| c.hub.data.borrow().art.get(u).cloned());
    let on_color;
    let p: &Pal = if art.is_some() && !c.pal.mono {
        on_color = c.pal.on_color();
        &on_color
    } else {
        c.pal
    };
    let art_size = if c.size == Size::Small { ART_S } else { ART_M };

    // Artwork with a soft shadow.
    for i in 0..6 {
        rounded(cr, PAD - i as f64, PAD - i as f64 + 4.0, art_size + 2.0 * i as f64, art_size + 2.0 * i as f64, 10.0 + i as f64);
        set(cr, hex(0x000000, 0.035));
        let _ = cr.fill();
    }
    cr.save().ok();
    rounded(cr, PAD, PAD, art_size, art_size, if c.size == Size::Small { 8.0 } else { 10.0 });
    cr.clip();
    match &art {
        Some(a) => paint_cover(cr, if c.pal.mono { &a.gray } else { &a.color }, PAD, PAD, art_size, art_size, 1.0),
        None => {
            set(cr, p.fill2);
            let _ = cr.paint();
            icon(cr, "note", PAD + art_size / 2.0, PAD + art_size / 2.0, art_size * 0.4, p.fg3);
        }
    }
    cr.restore().ok();

    let play_icon = if m.playing { "pause" } else { "play" };
    if c.size == Size::Small {
        let (bx, by) = small_button(c);
        circle(cr, bx, by, 18.0, p.fill);
        icon(cr, play_icon, bx + if m.playing { 0.0 } else { 1.0 }, by, 18.0, p.fg);
        let w = c.w - 2.0 * PAD;
        t(&m.artist, 12.0).c(p.fg2).max(w).at(cr, PAD, c.h - PAD - 15.0);
        t(&m.title, 13.0).w(600).c(p.fg).max(w).at(cr, PAD, c.h - PAD - 32.0);
        return;
    }

    let g = geometry(c);
    let mut y = PAD;
    if let Some(entry) = &m.desktop_entry {
        if let Some(ic) = c.hub.icon(entry, 32) {
            cr.save().ok();
            rounded(cr, g.x0, y, 16.0, 16.0, 4.0);
            cr.clip();
            paint_cover(cr, &ic, g.x0, y, 16.0, 16.0, 1.0);
            cr.restore().ok();
        }
    }
    t(&m.player.to_uppercase(), 11.0).w(600).c(p.fg2).spacing(0.2).max(g.width - 21.0).at(cr, g.x0 + 21.0, y + 1.0);
    y += 23.0;
    let (_, th) = t(&m.title, 15.0).w(700).c(p.fg).max(g.width).lines(2).at(cr, g.x0, y);
    t(&m.artist, 13.0).c(p.fg2).max(g.width).at(cr, g.x0, y + th + 2.0);

    if m.length > 0.0 {
        let pos = m.position_now();
        rounded(cr, g.x0, g.track_y, g.width, 4.0, 2.0);
        set(cr, p.fill);
        let _ = cr.fill();
        rounded(cr, g.x0, g.track_y, (g.width * pos / m.length).clamp(4.0, g.width), 4.0, 2.0);
        set(cr, p.fg.alpha(0.9));
        let _ = cr.fill();
        t(&clock(pos), 10.0).w(600).c(p.fg2).tnum().at(cr, g.x0, g.track_y + 8.0);
        t(&format!("−{}", clock(m.length - pos)), 10.0).w(600).c(p.fg2).tnum().align(1.0).at(cr, g.x0 + g.width, g.track_y + 8.0);
    }
    let cx = g.x0 + g.width / 2.0;
    icon(cr, "prev", cx - 44.0, g.controls_y, 20.0, if m.can_prev { p.fg } else { p.fg3 });
    icon(cr, play_icon, cx, g.controls_y, 24.0, p.fg);
    icon(cr, "next", cx + 44.0, g.controls_y, 20.0, if m.can_next { p.fg } else { p.fg3 });
}

pub fn click(x: f64, y: f64, c: &Ctx) -> Option<Action> {
    let m = media(c)?;
    let near = |cx: f64, cy: f64, r: f64| (x - cx).hypot(y - cy) <= r;
    if c.size == Size::Small {
        let (bx, by) = small_button(c);
        return Some(if near(bx, by, 20.0) { Action::Media("PlayPause") } else { Action::Media("Raise") });
    }
    let g = geometry(c);
    let cx = g.x0 + g.width / 2.0;
    if near(cx, g.controls_y, 18.0) {
        return Some(Action::Media("PlayPause"));
    }
    if near(cx - 44.0, g.controls_y, 16.0) {
        return Some(Action::Media("Previous"));
    }
    if near(cx + 44.0, g.controls_y, 16.0) {
        return Some(Action::Media("Next"));
    }
    if m.can_seek && x >= g.x0 && x <= g.x0 + g.width && (y - g.track_y - 2.0).abs() < 8.0 {
        return Some(Action::Seek((x - g.x0) / g.width));
    }
    Some(Action::Media("Raise"))
}
