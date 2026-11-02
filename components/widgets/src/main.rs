// Widgets: macOS-style desktop widgets for GNOME, drawn natively with
// GTK 4 + Cairo. The "Widgets" GNOME Shell extension (extension.js) launches
// this process and turns its windows into desktop windows.

mod data;
mod desk;
mod draw;
mod host;
mod icons;
mod layout;
mod material;
mod widgets;

use gtk::{gdk, gio, glib, prelude::*};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static HOST: RefCell<Option<Rc<host::Host>>> = const { RefCell::new(None) };
}

const CSS: &str = "
window.widgets-desk { background: none; }
.gallery {
    background-color: rgba(30, 30, 32, 0.99);
    border-radius: 18px;
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.08), 0 30px 70px rgba(0, 0, 0, 0.5);
    color: white;
}
.gallery-header { padding: 16px 18px 8px 24px; }
.gallery-list { padding: 10px 24px 28px 24px; }
.gallery .dim-label { color: rgba(255, 255, 255, 0.55); }
.widget-menu > contents { padding: 5px; min-width: 190px; }
.widget-menu .menu-item { padding: 3px 10px 3px 6px; min-height: 22px; border-radius: 6px; font-weight: normal; }
.widget-menu .menu-item:hover { background-color: #0a63d6; color: white; }
.widget-menu .menu-item.destructive { color: #ff6961; }
.widget-menu .menu-item.destructive:hover { color: white; }
.widget-menu separator { margin: 4px 8px; }
";

fn main() -> glib::ExitCode {
    if std::env::var("WIDGETS_MANAGED").as_deref() != Ok("1") {
        eprintln!("Widgets is started by the \"Widgets\" GNOME Shell extension; enable that instead.");
        return glib::ExitCode::FAILURE;
    }
    let app = gtk::Application::builder().application_id("org.local.Widgets").build();
    app.connect_startup(|app| {
        let css = gtk::CssProvider::new();
        css.load_from_string(CSS);
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        let Some(host) = host::Host::new(app) else {
            app.quit();
            return;
        };
        // `gapplication action org.local.Widgets gallery` (the Widgets launcher).
        let gallery = gio::SimpleAction::new("gallery", None);
        let weak = Rc::downgrade(&host);
        gallery.connect_activate(move |_, _| {
            if let Some(h) = weak.upgrade() {
                let primary = h.primary_index();
                h.set_editing(true, Some(primary), false);
            }
        });
        app.add_action(&gallery);
        std::mem::forget(app.hold());
        HOST.with(|h| *h.borrow_mut() = Some(host));
    });
    app.connect_activate(|_| {});
    app.run_with_args(&[] as &[&str])
}
