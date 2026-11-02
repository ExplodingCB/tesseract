// Which widgets are on the desktop, where, and their settings:
// ~/.config/widgets/layout.json

use crate::widgets::{Kind, Size};
use gtk::glib;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub id: String,
    pub widget: Kind,
    pub size: Size,
    /// Old files kept a monitor index per widget. Everything lives on the
    /// primary monitor now; this is only read once, to carry items over from
    /// another monitor's grid (see `migrate_legacy`), and never written.
    #[serde(default, rename = "monitor", skip_serializing)]
    pub legacy_monitor: Option<i32>,
    /// Placed by `migrate_legacy` from another monitor: yields cells to
    /// native items when the two collide.
    #[serde(skip)]
    pub migrated: bool,
    pub col: i32,
    pub row: i32,
    #[serde(default)]
    pub settings: Map<String, Value>,
}

impl Item {
    pub fn new(widget: Kind, size: Size, col: i32, row: i32) -> Item {
        Item { id: glib::uuid_string_random().to_string(), widget, size, legacy_monitor: None, migrated: false, col, row, settings: Map::new() }
    }

    pub fn setting(&self, key: &str) -> Option<&str> {
        self.settings.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
    }
}

/// Where a desktop icon sits (grid units, like widgets).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct IconPos {
    pub col: i32,
    pub row: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Layout {
    pub version: u32,
    pub widgets: Vec<Item>,
    /// Keyed by file name in ~/Desktop (or "::trash").
    #[serde(default)]
    pub icons: HashMap<String, IconPos>,
    /// Items the current screen is too small for: key -> (saved cell, cell
    /// they were moved to). In memory only; `save` writes the saved cell, so a
    /// smaller or missing monitor never costs anyone their place.
    #[serde(skip)]
    pub clamped: HashMap<String, ((i32, i32), (i32, i32))>,
}

fn file() -> PathBuf {
    glib::user_config_dir().join("widgets").join("layout.json")
}

impl Layout {
    pub fn load() -> Layout {
        let mut layout: Layout = std::fs::read_to_string(file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| Layout {
                version: 2,
                widgets: vec![
                    Item::new(Kind::Clock, Size::Small, 0, 0),
                    Item::new(Kind::Calendar, Size::Small, 2, 0),
                    Item::new(Kind::Weather, Size::Medium, 0, 2),
                    Item::new(Kind::NowPlaying, Size::Medium, 0, 4),
                    Item::new(Kind::System, Size::Small, 0, 6),
                    Item::new(Kind::Claude, Size::Small, 2, 6),
                ],
                icons: HashMap::new(),
                clamped: HashMap::new(),
            });
        // Version 1 counted whole small-widget cells; the shared grid with the
        // icons is twice as fine.
        if layout.version < 2 {
            for w in &mut layout.widgets {
                w.col *= 2;
                w.row *= 2;
            }
            layout.version = 2;
        }
        layout
    }

    pub fn save(&self) {
        let path = file();
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let tmp = path.with_extension("json.tmp");
        if let Ok(s) = serde_json::to_string_pretty(&self.persisted()) {
            // Write-then-rename so a crash mid-write can't eat the layout.
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

type Rect = (i32, i32, i32, i32);

fn overlap(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn fits(c: i32, r: i32, (w, h): (i32, i32), cols: i32, rows: i32) -> bool {
    c >= 0 && r >= 0 && c + w <= cols && r + h <= rows
}

/// The free spot closest to `home` (ties go to the lower column, then row).
fn nearest_free(home: (i32, i32), span: (i32, i32), cols: i32, rows: i32, taken: &[Rect]) -> Option<(i32, i32)> {
    let (w, h) = span;
    let mut best = None;
    let mut dist = i64::MAX;
    for c in 0..=(cols - w) {
        for r in 0..=(rows - h) {
            if taken.iter().any(|&t| overlap((c, r, w, h), t)) {
                continue;
            }
            let d = ((c - home.0) as i64).pow(2) + ((r - home.1) as i64).pow(2);
            if d < dist {
                dist = d;
                best = Some((c, r));
            }
        }
    }
    best
}

/// Places a batch of `(key, home, span)` on a `cols` x `rows` grid among
/// `taken`: whatever fits at its home stays there, the rest goes to the
/// nearest free cell. Returns the cell for each key, in order.
fn settle(batch: &[(String, (i32, i32), (i32, i32))], cols: i32, rows: i32, taken: &mut Vec<Rect>) -> Vec<(i32, i32)> {
    let mut out: Vec<Option<(i32, i32)>> = vec![None; batch.len()];
    for (i, (_, home, span)) in batch.iter().enumerate() {
        let rect = (home.0, home.1, span.0, span.1);
        if fits(home.0, home.1, *span, cols, rows) && !taken.iter().any(|&t| overlap(rect, t)) {
            out[i] = Some(*home);
            taken.push(rect);
        }
    }
    for (i, (_, home, span)) in batch.iter().enumerate() {
        if out[i].is_some() {
            continue;
        }
        // No room anywhere (a tiny screen): stack it inside the grid rather
        // than lose it.
        let spot = nearest_free(*home, *span, cols, rows, taken)
            .unwrap_or(((home.0).min(cols - span.0).max(0), (home.1).min(rows - span.1).max(0)));
        taken.push((spot.0, spot.1, span.0, span.1));
        out[i] = Some(spot);
    }
    out.into_iter().map(|o| o.unwrap()).collect()
}

impl Layout {
    fn home(&self, key: &str, now: (i32, i32)) -> (i32, i32) {
        match self.clamped.get(key) {
            Some(&(home, placed)) if placed == now => home,
            _ => now,
        }
    }

    fn note(&mut self, key: String, home: (i32, i32), now: (i32, i32)) {
        if home == now {
            self.clamped.remove(&key);
        } else {
            self.clamped.insert(key, (home, now));
        }
    }

    /// Fits everything onto a `cols` x `rows` grid. Positions that no longer
    /// fit (a smaller screen) or collide are moved to the nearest free cell
    /// for as long as that is needed; the saved position is kept and comes
    /// back when the room does. Widgets claim their cells first, then the
    /// shown icons arrange around them.
    pub fn reflow(&mut self, cols: i32, rows: i32, shown_icons: &[String]) {
        let mut order: Vec<usize> = (0..self.widgets.len()).collect();
        order.sort_by_key(|&i| self.widgets[i].migrated); // stable
        let batch: Vec<_> = order
            .iter()
            .map(|&i| {
                let w = &self.widgets[i];
                (format!("w:{}", w.id), self.home(&format!("w:{}", w.id), (w.col, w.row)), w.size.span())
            })
            .collect();
        let mut taken = Vec::new();
        let placed = settle(&batch, cols, rows, &mut taken);
        for ((&i, (key, home, _)), at) in order.iter().zip(&batch).zip(placed) {
            (self.widgets[i].col, self.widgets[i].row) = at;
            self.note(key.clone(), *home, at);
        }

        let mut keys: Vec<&String> = self.icons.keys().filter(|k| shown_icons.contains(k)).collect();
        keys.sort_by_key(|k| {
            let p = self.icons[*k];
            (p.col, p.row, (*k).clone())
        });
        let keys: Vec<String> = keys.into_iter().cloned().collect();
        let batch: Vec<_> = keys
            .iter()
            .map(|k| {
                let p = self.icons[k];
                (format!("i:{k}"), self.home(&format!("i:{k}"), (p.col, p.row)), (1, 1))
            })
            .collect();
        let placed = settle(&batch, cols, rows, &mut taken);
        for ((k, (key, home, _)), at) in keys.iter().zip(&batch).zip(placed) {
            let p = self.icons.get_mut(k).unwrap();
            (p.col, p.row) = at;
            self.note(key.clone(), *home, at);
        }
        // Forget entries for things that are gone.
        let (widgets, icons) = (&self.widgets, &self.icons);
        self.clamped.retain(|k, _| match k.split_once(':') {
            Some(("w", id)) => widgets.iter().any(|w| w.id == id),
            Some(("i", name)) => icons.contains_key(name),
            _ => false,
        });
    }

    /// What goes to disk: saved cells, not the cells things were squeezed into.
    fn persisted(&self) -> Layout {
        let mut out = self.clone();
        for w in &mut out.widgets {
            (w.col, w.row) = self.home(&format!("w:{}", w.id), (w.col, w.row));
        }
        for (k, p) in out.icons.iter_mut() {
            (p.col, p.row) = self.home(&format!("i:{k}"), (p.col, p.row));
        }
        out
    }

    /// Old layouts gave every widget a monitor index. Carries items that sat on
    /// a monitor other than `primary` over to the primary's grid: the ones in
    /// the right half keep their distance from the right edge (`cols_of`
    /// gives a monitor's grid width, `new_cols` is the primary's), and they
    /// yield to items that were already there. Returns whether anything changed.
    pub fn migrate_legacy(&mut self, primary: i32, cols_of: impl Fn(i32) -> Option<i32>, new_cols: i32) -> bool {
        let mut changed = false;
        for w in &mut self.widgets {
            let Some(m) = w.legacy_monitor.take() else { continue };
            changed = true;
            if m < 0 || m == primary {
                continue;
            }
            w.migrated = true;
            if let Some(old) = cols_of(m) {
                if 2 * w.col + w.size.span().0 > old {
                    w.col = (w.col + new_cols - old).max(0);
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(widgets: Vec<(Kind, Size, i32, i32)>, icons: &[(&str, i32, i32)]) -> Layout {
        Layout {
            version: 2,
            widgets: widgets.into_iter().map(|(k, s, c, r)| Item::new(k, s, c, r)).collect(),
            icons: icons.iter().map(|&(k, col, row)| (k.to_string(), IconPos { col, row })).collect(),
            clamped: HashMap::new(),
        }
    }

    fn rects(l: &Layout) -> Vec<Rect> {
        let mut v: Vec<Rect> = l.widgets.iter().map(|w| (w.col, w.row, w.size.span().0, w.size.span().1)).collect();
        v.extend(l.icons.values().map(|p| (p.col, p.row, 1, 1)));
        v
    }

    fn assert_clean(l: &Layout, cols: i32, rows: i32) {
        let r = rects(l);
        for (i, a) in r.iter().enumerate() {
            assert!(fits(a.0, a.1, (a.2, a.3), cols, rows), "{a:?} off the {cols}x{rows} grid");
            for b in &r[i + 1..] {
                assert!(!overlap(*a, *b), "{a:?} overlaps {b:?}");
            }
        }
    }

    /// Positions only, in a fixed order (ids are random, maps unordered).
    fn snap(l: &Layout) -> (Vec<(i32, i32)>, Vec<(String, i32, i32)>) {
        let mut icons: Vec<_> = l.icons.iter().map(|(k, p)| (k.clone(), p.col, p.row)).collect();
        icons.sort();
        (l.widgets.iter().map(|w| (w.col, w.row)).collect(), icons)
    }

    fn big() -> Layout {
        layout(
            vec![(Kind::Clock, Size::Small, 24, 0), (Kind::Weather, Size::Medium, 22, 4), (Kind::Calendar, Size::Small, 0, 10)],
            &[("::trash", 0, 0), ("a.txt", 26, 2), ("b.txt", 26, 3)],
        )
    }

    fn shown() -> Vec<String> {
        ["::trash", "a.txt", "b.txt"].iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn fitting_layout_is_untouched() {
        let mut l = big();
        let before = rects(&l);
        l.reflow(27, 14, &shown());
        assert_eq!(rects(&l), before);
        assert!(l.clamped.is_empty());
    }

    #[test]
    fn smaller_screen_reflows_without_losing_saved_cells() {
        let mut l = big();
        let saved = snap(&l.persisted());
        l.reflow(20, 11, &shown());
        assert_clean(&l, 20, 11);
        // The disk copy is unchanged even though the live positions moved.
        assert_eq!(snap(&l.persisted()), saved);
        // Reflowing again is stable.
        let once = snap(&l);
        l.reflow(20, 11, &shown());
        assert_eq!(snap(&l), once);
        // Room comes back: everything returns to where it was saved.
        l.reflow(27, 14, &shown());
        assert_eq!(snap(&l), snap(&big()));
        assert!(l.clamped.is_empty());
    }

    #[test]
    fn missing_monitor_and_back_through_several_sizes() {
        let mut l = big();
        for (c, r) in [(20, 11), (8, 6), (27, 14), (14, 9), (27, 14)] {
            l.reflow(c, r, &shown());
            assert_clean(&l, c, r);
        }
        assert!(l.clamped.is_empty());
        assert_eq!(snap(&l), snap(&big()));
    }

    #[test]
    fn moved_item_forgets_its_old_home() {
        let mut l = big();
        l.reflow(20, 11, &shown());
        let clock = l.widgets[0].id.clone();
        assert!(l.clamped.contains_key(&format!("w:{clock}")));
        // The user drags it somewhere else on the small screen.
        l.widgets[0].col = 10;
        l.widgets[0].row = 0;
        l.reflow(20, 11, &shown());
        assert_eq!((l.widgets[0].col, l.widgets[0].row), (10, 0));
        assert_eq!((l.persisted().widgets[0].col, l.persisted().widgets[0].row), (10, 0));
    }

    #[test]
    fn icons_make_way_for_widgets() {
        let mut l = layout(vec![(Kind::Weather, Size::Medium, 0, 0)], &[("::trash", 1, 0)]);
        l.reflow(20, 11, &["::trash".to_string()]);
        assert_clean(&l, 20, 11);
        assert_eq!(l.persisted().icons["::trash"].col, 1);
    }

    #[test]
    fn tiny_grid_never_drops_anything() {
        let mut l = big();
        l.reflow(2, 2, &shown());
        assert_eq!(l.widgets.len(), 3);
        assert_eq!(l.persisted().widgets[1].col, 22);
    }

    #[test]
    fn legacy_secondary_monitor_items_land_on_the_primary() {
        let mut l = big();
        l.widgets[0].legacy_monitor = Some(0);
        l.widgets[1].legacy_monitor = Some(0);
        l.widgets[2].legacy_monitor = Some(1);
        // Monitor 0 had 20 columns, the primary (1) has 27.
        assert!(l.migrate_legacy(1, |m| (m == 0).then_some(20), 27));
        // Right half items keep their gap to the right edge; the left one stays.
        assert_eq!((l.widgets[0].col, l.widgets[1].col, l.widgets[2].col), (31, 29, 0));
        l.reflow(27, 14, &shown());
        assert_clean(&l, 27, 14);
        assert!(!l.migrate_legacy(1, |_| None, 27));
    }

    #[test]
    fn old_files_load() {
        let l: Layout = serde_json::from_str(
            r#"{"version":2,"widgets":[{"id":"x","widget":"clock","size":"small","monitor":0,"col":3,"row":2,"settings":{}}],
                "icons":{"::trash":{"monitor":0,"col":0,"row":0}}}"#,
        )
        .unwrap();
        assert_eq!(l.widgets[0].legacy_monitor, Some(0));
        assert_eq!(l.icons["::trash"].col, 0);
        assert!(!serde_json::to_string(&l).unwrap().contains("monitor"));
    }
}
