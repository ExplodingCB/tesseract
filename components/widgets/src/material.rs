// The frosted-glass material: a small, blurred copy of the wallpaper as GNOME
// draws it on each monitor ("zoom"), so a card can paint the slice that is
// behind it.

use gtk::{cairo, gdk_pixbuf, gio, glib, prelude::*};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Wallpaper pixels per material pixel. The blur hides the upscaling.
pub const DOWNSCALE: f64 = 8.0;

pub struct Wallpaper {
    bg: gio::Settings,
    iface: gio::Settings,
    cache: RefCell<HashMap<(i32, i32), cairo::ImageSurface>>,
    pending: RefCell<Vec<(i32, i32)>>,
}

impl Wallpaper {
    pub fn new(on_change: impl Fn() + 'static) -> Rc<Wallpaper> {
        let w = Rc::new(Wallpaper {
            bg: gio::Settings::new("org.gnome.desktop.background"),
            iface: gio::Settings::new("org.gnome.desktop.interface"),
            cache: RefCell::new(HashMap::new()),
            pending: RefCell::new(Vec::new()),
        });
        let on_change = Rc::new(on_change);
        for s in [&w.bg, &w.iface] {
            let weak = Rc::downgrade(&w);
            let cb = on_change.clone();
            s.connect_changed(None, move |_, key| {
                if key.starts_with("picture") || key == "color-scheme" || key == "primary-color" {
                    if let Some(w) = weak.upgrade() {
                        w.cache.borrow_mut().clear();
                    }
                    cb();
                }
            });
        }
        w
    }

    pub fn dark(&self) -> bool {
        self.iface.string("color-scheme") == "prefer-dark"
    }

    fn path(&self) -> Option<String> {
        let dark = self.bg.string("picture-uri-dark");
        let uri = if self.dark() && !dark.is_empty() { dark } else { self.bg.string("picture-uri") };
        glib::filename_from_uri(&uri).ok().map(|(p, _)| p.to_string_lossy().into_owned())
    }

    /// The material for a monitor of this size, rendering it in the
    /// background the first time (`ready` runs once it exists).
    pub fn get(self: &Rc<Self>, mw: i32, mh: i32, ready: impl Fn() + 'static) -> Option<cairo::ImageSurface> {
        if let Some(s) = self.cache.borrow().get(&(mw, mh)) {
            return Some(s.clone());
        }
        if self.pending.borrow().contains(&(mw, mh)) {
            return None;
        }
        self.pending.borrow_mut().push((mw, mh));
        let path = self.path();
        let color = self.bg.string("primary-color").to_string();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let (w, h) = ((mw as f64 / DOWNSCALE).round() as i32, (mh as f64 / DOWNSCALE).round() as i32);
            let pixels = gio::spawn_blocking(move || render(path, &color, w, h)).await.ok();
            this.pending.borrow_mut().retain(|k| *k != (mw, mh));
            if let Some(px) = pixels {
                let stride = cairo::Format::ARgb32.stride_for_width(w as u32).unwrap();
                if let Ok(s) = cairo::ImageSurface::create_for_data(px, cairo::Format::ARgb32, w, h, stride) {
                    this.cache.borrow_mut().insert((mw, mh), s);
                    ready();
                }
            }
        });
        None
    }
}

// Runs on a worker thread: decode, cover-crop, blur, saturate -> BGRA rows.
fn render(path: Option<String>, color: &str, w: i32, h: i32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut rgb = vec![0f32; w * h * 3];
    let mut loaded = false;
    if let Some(path) = path.filter(|p| !p.ends_with(".xml")) {
        if let Some((_, iw, ih)) = gdk_pixbuf::Pixbuf::file_info(&path) {
            let s = (w as f64 / iw as f64).max(h as f64 / ih as f64);
            let (sw, sh) = ((iw as f64 * s).ceil() as i32, (ih as f64 * s).ceil() as i32);
            if let Ok(pix) = gdk_pixbuf::Pixbuf::from_file_at_scale(&path, sw.max(w as i32), sh.max(h as i32), false) {
                let (ox, oy) = (((pix.width() as usize) - w) / 2, ((pix.height() as usize) - h) / 2);
                let n = pix.n_channels() as usize;
                let rs = pix.rowstride() as usize;
                let bytes = pix.read_pixel_bytes();
                for y in 0..h {
                    for x in 0..w {
                        let i = (y + oy) * rs + (x + ox) * n;
                        let o = (y * w + x) * 3;
                        for c in 0..3 {
                            rgb[o + c] = bytes[i + c] as f32;
                        }
                    }
                }
                loaded = true;
            }
        }
    }
    if !loaded {
        let v = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0x202020);
        for px in rgb.chunks_mut(3) {
            px[0] = ((v >> 16) & 0xff) as f32;
            px[1] = ((v >> 8) & 0xff) as f32;
            px[2] = (v & 0xff) as f32;
        }
    }
    // Three box blurs approximate a gaussian (~30 px at full size).
    for _ in 0..3 {
        box_blur(&mut rgb, w, h, 3);
    }
    let mut out = vec![0u8; w * h * 4];
    for i in 0..w * h {
        let (r, g, b) = (rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let sat = |c: f32| (l + (c - l) * 1.35).clamp(0.0, 255.0) as u8;
        out[i * 4] = sat(b);
        out[i * 4 + 1] = sat(g);
        out[i * 4 + 2] = sat(r);
        out[i * 4 + 3] = 255;
    }
    out
}

fn box_blur(px: &mut [f32], w: usize, h: usize, r: usize) {
    let mut tmp = px.to_vec();
    let clamp = |v: isize, max: usize| v.clamp(0, max as isize - 1) as usize;
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let mut sum = 0.0;
                for k in -(r as isize)..=(r as isize) {
                    sum += px[(y * w + clamp(x as isize + k, w)) * 3 + c];
                }
                tmp[(y * w + x) * 3 + c] = sum / (2 * r + 1) as f32;
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let mut sum = 0.0;
                for k in -(r as isize)..=(r as isize) {
                    sum += tmp[(clamp(y as isize + k, h) * w + x) * 3 + c];
                }
                px[(y * w + x) * 3 + c] = sum / (2 * r + 1) as f32;
            }
        }
    }
}
