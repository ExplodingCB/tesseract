// Desktop icons: the files in ~/Desktop plus the Trash, drawn on the same
// grid as the widgets.

use crate::draw::surface_from_pixbuf;
use gtk::{cairo, gdk_pixbuf, gio, glib, prelude::*};
use std::path::PathBuf;

pub const TRASH: &str = "::trash";
const ICON_PX: i32 = 112; // loaded at 2x for crisp scaling

#[derive(Clone, Copy, PartialEq)]
pub enum ItemKind {
    Trash,
    Folder,
    File,
    Launcher,
}

#[derive(Clone)]
pub struct DesktopItem {
    /// File name, or TRASH.
    pub key: String,
    pub name: String,
    pub path: Option<PathBuf>,
    pub kind: ItemKind,
    pub icon: Option<cairo::ImageSurface>,
    /// The icon is a thumbnail of the file (draw it with a frame).
    pub thumb: bool,
}

pub fn desktop_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Desktop).unwrap_or_else(|| glib::home_dir().join("Desktop"))
}

fn load_icon(icon: &gio::Icon) -> Option<cairo::ImageSurface> {
    let display = gtk::gdk::Display::default()?;
    let theme = gtk::IconTheme::for_display(&display);
    let paintable = theme.lookup_by_gicon(icon, ICON_PX, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
    let path = paintable.file()?.path()?;
    let pix = gdk_pixbuf::Pixbuf::from_file_at_scale(path, ICON_PX, ICON_PX, true).ok()?;
    Some(surface_from_pixbuf(&pix, false))
}

fn load_named(name: &str) -> Option<cairo::ImageSurface> {
    load_icon(&gio::ThemedIcon::new(name).upcast())
}

pub fn trash_full() -> bool {
    gio::File::for_uri("trash:///")
        .query_info("trash::item-count", gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE)
        .map(|i| i.attribute_uint32("trash::item-count") > 0)
        .unwrap_or(false)
}

pub fn scan() -> Vec<DesktopItem> {
    let mut items = vec![DesktopItem {
        key: TRASH.into(),
        name: "Trash".into(),
        path: None,
        kind: ItemKind::Trash,
        icon: load_named(if trash_full() { "user-trash-full" } else { "user-trash" }),
        thumb: false,
    }];
    let dir = gio::File::for_path(desktop_dir());
    let Ok(iter) = dir.enumerate_children(
        "standard::name,standard::display-name,standard::icon,standard::type,standard::is-hidden,standard::is-backup,thumbnail::path",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    ) else {
        return items;
    };
    let mut files = Vec::new();
    while let Ok(Some(info)) = iter.next_file(gio::Cancellable::NONE) {
        if info.is_hidden() || info.is_backup() {
            continue;
        }
        let key = info.name().to_string_lossy().into_owned();
        let path = desktop_dir().join(&key);
        let mut name = info.display_name().to_string();
        let mut kind = if info.file_type() == gio::FileType::Directory { ItemKind::Folder } else { ItemKind::File };
        let mut icon = None;
        let mut thumb = false;
        if key.ends_with(".desktop") {
            let kf = glib::KeyFile::new();
            if kf.load_from_file(&path, glib::KeyFileFlags::NONE).is_ok() {
                kind = ItemKind::Launcher;
                if let Ok(n) = kf.locale_string("Desktop Entry", "Name", None) {
                    name = n.to_string();
                }
                if let Ok(i) = kf.string("Desktop Entry", "Icon") {
                    icon = if i.starts_with('/') {
                        gdk_pixbuf::Pixbuf::from_file_at_scale(i.as_str(), ICON_PX, ICON_PX, true).ok().map(|p| surface_from_pixbuf(&p, false))
                    } else {
                        load_named(&i)
                    };
                }
            }
        }
        if icon.is_none() {
            if let Some(t) = info.attribute_byte_string("thumbnail::path") {
                icon = gdk_pixbuf::Pixbuf::from_file_at_scale(t.as_str(), ICON_PX, ICON_PX, true).ok().map(|p| surface_from_pixbuf(&p, false));
                thumb = icon.is_some();
            }
        }
        if icon.is_none() {
            icon = info.icon().and_then(|i| load_icon(&i));
        }
        files.push(DesktopItem { key, name, path: Some(path), kind, icon, thumb });
    }
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    items.extend(files);
    items
}

/// A name in ~/Desktop that isn't taken yet ("Untitled Folder 2"...).
pub fn unique_name(base: &str) -> String {
    let dir = desktop_dir();
    (1..)
        .map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") })
        .find(|n| !dir.join(n).exists())
        .unwrap()
}
