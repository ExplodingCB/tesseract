// Small Cairo/Pango helpers shared by every widget.

use gtk::{cairo, gdk_pixbuf, pango};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct Rgba(pub f64, pub f64, pub f64, pub f64);

pub const fn hex(v: u32, a: f64) -> Rgba {
    Rgba(((v >> 16) & 0xff) as f64 / 255.0, ((v >> 8) & 0xff) as f64 / 255.0, (v & 0xff) as f64 / 255.0, a)
}

impl Rgba {
    pub fn alpha(self, a: f64) -> Rgba {
        Rgba(self.0, self.1, self.2, self.3 * a)
    }
}

pub fn set(cr: &cairo::Context, c: Rgba) {
    cr.set_source_rgba(c.0, c.1, c.2, c.3);
}

pub fn rounded(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

pub fn fill_rounded(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {
    rounded(cr, x, y, w, h, r);
    set(cr, c);
    let _ = cr.fill();
}

pub fn circle(cr: &cairo::Context, x: f64, y: f64, r: f64, c: Rgba) {
    cr.new_sub_path();
    cr.arc(x, y, r, 0.0, 2.0 * PI);
    set(cr, c);
    let _ = cr.fill();
}

/// Text, positioned by its top-left corner (or centre/right with `align`).
pub struct T<'a> {
    s: &'a str,
    size: f64,
    weight: i32,
    color: Rgba,
    align: f64,
    max: Option<f64>,
    lines: i32,
    tnum: bool,
    spacing: f64,
}

pub fn t(s: &str, size: f64) -> T<'_> {
    T { s, size, weight: 400, color: Rgba(1.0, 1.0, 1.0, 1.0), align: 0.0, max: None, lines: 1, tnum: false, spacing: 0.0 }
}

impl<'a> T<'a> {
    pub fn w(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }
    pub fn c(mut self, c: Rgba) -> Self {
        self.color = c;
        self
    }
    /// 0 = left, 0.5 = centred on x, 1 = right edge at x.
    pub fn align(mut self, a: f64) -> Self {
        self.align = a;
        self
    }
    pub fn max(mut self, w: f64) -> Self {
        self.max = Some(w);
        self
    }
    pub fn lines(mut self, n: i32) -> Self {
        self.lines = n;
        self
    }
    pub fn tnum(mut self) -> Self {
        self.tnum = true;
        self
    }
    pub fn spacing(mut self, px: f64) -> Self {
        self.spacing = px;
        self
    }

    fn layout(&self, cr: &cairo::Context) -> pango::Layout {
        let layout = pangocairo::functions::create_layout(cr);
        let mut fd = pango::FontDescription::from_string("Adwaita Sans");
        fd.set_absolute_size(self.size * pango::SCALE as f64);
        fd.set_weight(match self.weight {
            w if w <= 300 => pango::Weight::Light,
            w if w <= 400 => pango::Weight::Normal,
            w if w <= 500 => pango::Weight::Medium,
            w if w <= 600 => pango::Weight::Semibold,
            w if w <= 700 => pango::Weight::Bold,
            _ => pango::Weight::Heavy,
        });
        layout.set_font_description(Some(&fd));
        let attrs = pango::AttrList::new();
        if self.tnum {
            attrs.insert(pango::AttrFontFeatures::new("tnum"));
        }
        if self.spacing != 0.0 {
            attrs.insert(pango::AttrInt::new_letter_spacing((self.spacing * pango::SCALE as f64) as i32));
        }
        layout.set_attributes(Some(&attrs));
        if let Some(max) = self.max {
            layout.set_width((max * pango::SCALE as f64) as i32);
            layout.set_ellipsize(pango::EllipsizeMode::End);
            if self.lines > 1 {
                layout.set_wrap(pango::WrapMode::WordChar);
                layout.set_height(-self.lines);
            }
        }
        layout.set_text(self.s);
        layout
    }

    pub fn size(&self, cr: &cairo::Context) -> (f64, f64) {
        let (w, h) = self.layout(cr).pixel_size();
        (w as f64, h as f64)
    }

    /// Draws and returns (width, height).
    pub fn at(&self, cr: &cairo::Context, x: f64, y: f64) -> (f64, f64) {
        let layout = self.layout(cr);
        let (w, h) = layout.pixel_size();
        let (w, h) = (w as f64, h as f64);
        // With a max width set, pango aligns within it; otherwise shift by our width.
        let dx = if self.max.is_some() {
            layout.set_alignment(if self.align >= 0.99 {
                pango::Alignment::Right
            } else if self.align > 0.01 {
                pango::Alignment::Center
            } else {
                pango::Alignment::Left
            });
            self.max.unwrap() * self.align
        } else {
            w * self.align
        };
        cr.move_to(x - dx, y);
        set(cr, self.color);
        pangocairo::functions::show_layout(cr, &layout);
        (w, h)
    }
}

/// A Pixbuf as a Cairo surface, optionally greyscale (for monochrome mode).
pub fn surface_from_pixbuf(pix: &gdk_pixbuf::Pixbuf, gray: bool) -> cairo::ImageSurface {
    let (w, h) = (pix.width(), pix.height());
    let n = pix.n_channels() as usize;
    let stride_in = pix.rowstride() as usize;
    let bytes = pix.read_pixel_bytes();
    let src: &[u8] = &bytes;
    let mut surf = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).expect("surface");
    let stride = surf.stride() as usize;
    {
        let mut data = surf.data().expect("data");
        for y in 0..h as usize {
            for x in 0..w as usize {
                let i = y * stride_in + x * n;
                let (mut r, mut g, mut b) = (src[i] as u32, src[i + 1] as u32, src[i + 2] as u32);
                let a = if n == 4 { src[i + 3] as u32 } else { 255 };
                if gray {
                    let l = (r * 54 + g * 183 + b * 19) / 256;
                    r = l;
                    g = l;
                    b = l;
                }
                let o = y * stride + x * 4;
                data[o] = (b * a / 255) as u8;
                data[o + 1] = (g * a / 255) as u8;
                data[o + 2] = (r * a / 255) as u8;
                data[o + 3] = a as u8;
            }
        }
    }
    surf
}

/// Paints `surf` scaled to cover (x, y, w, h).
pub fn paint_cover(cr: &cairo::Context, surf: &cairo::ImageSurface, x: f64, y: f64, w: f64, h: f64, alpha: f64) {
    let (sw, sh) = (surf.width() as f64, surf.height() as f64);
    let s = (w / sw).max(h / sh);
    cr.save().ok();
    cr.rectangle(x, y, w, h);
    cr.clip();
    cr.translate(x + (w - sw * s) / 2.0, y + (h - sh * s) / 2.0);
    cr.scale(s, s);
    let _ = cr.set_source_surface(surf, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Good);
    let _ = cr.paint_with_alpha(alpha);
    cr.restore().ok();
}
