mod adblock;
mod address;
mod home;
mod privacy;
mod storage;
mod tab;
mod theme;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

pub struct Download {
    pub filename: String,
    pub destination: String,
    pub progress: f64,
    pub done: bool,
}

pub struct AppState {
    pub storage: storage::Storage,
    pub downloads: RefCell<Vec<Download>>,
    pub downloads_ui: RefCell<Option<(adw::Window, gtk::ListBox)>>,
    pub windows: RefCell<Vec<std::rc::Weak<window::BrowserWindow>>>,
}

const APP_ID: &str = "io.github.anish94dev.Nexora";

/// Folder for all local data (settings, history, ad block cache).
pub fn data_dir() -> std::path::PathBuf {
    glib::user_data_dir().join(APP_ID)
}

const CSS: &str = "
progressbar.thin { min-height: 3px; }
progressbar.thin trough {
    min-height: 3px;
    padding: 0;
    border: none;
    background: transparent;
}
progressbar.thin progress {
    min-height: 3px;
    border-radius: 2px;
}
entry.address-pill {
    min-height: 24px;
    border-radius: 8px;
    padding: 2px 8px 2px 12px;
}
window.roomy-address entry.address-pill {
    min-height: 32px;
    border-radius: 10px;
    padding: 4px 10px 4px 14px;
}
button.accent-swatch {
    min-width: 22px;
    min-height: 22px;
    padding: 0;
    border: none;
    border-radius: 9999px;
    background-image: none;
    box-shadow: none;
}
button.accent-swatch.selected {
    box-shadow: 0 0 0 2px @window_bg_color, 0 0 0 4px @accent_bg_color;
}
button.accent-swatch.accent-blue { background-color: #3584e4; }
button.accent-swatch.accent-teal { background-color: #2190a4; }
button.accent-swatch.accent-green { background-color: #2ec27e; }
button.accent-swatch.accent-yellow { background-color: #e5a50a; }
button.accent-swatch.accent-orange { background-color: #e66100; }
button.accent-swatch.accent-red { background-color: #e01b24; }
button.accent-swatch.accent-pink { background-color: #d56199; }
button.accent-swatch.accent-purple { background-color: #9141ac; }
button.accent-swatch.accent-slate { background-color: #6f8396; }
button.accent-swatch.accent-custom {
    background-image: linear-gradient(135deg, #f66151, #e5a50a, #2ec27e, #3584e4, #9141ac);
}
.extensions-popover {
    padding: 0;
}
.ext-name {
    font-weight: 700;
}
.ext-status {
    font-size: 0.88em;
    opacity: 0.7;
}
.adblock-count {
    font-weight: 600;
    font-size: 0.85em;
    min-width: 10px;
}
button.bookmark-item {
    padding: 2px 8px;
    min-height: 24px;
    font-size: 0.9em;
}
";

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Serve the built-in home page from nexora://newtab. The handler builds a
/// fresh page each time, so stats and theme are always current.
fn register_home_scheme(state: Rc<AppState>) {
    let Some(context) = webkit::WebContext::default() else {
        return;
    };
    if let Some(security) = context.security_manager() {
        security.register_uri_scheme_as_secure("nexora");
        security.register_uri_scheme_as_cors_enabled("nexora");
    }
    context.register_uri_scheme("nexora", move |request| {
        let html = home::new_tab_html(&state);
        let bytes = glib::Bytes::from_owned(html.into_bytes());
        let len = bytes.len() as i64;
        let stream = gio::MemoryInputStream::from_bytes(&bytes);
        request.finish(&stream, len, Some("text/html; charset=utf-8"));
    });
}

/// Apply a new ad blocker state to storage, the live filter lists, and every
/// open window (home pages and the extensions switch).
fn apply_adblock(state: &Rc<AppState>, action: &gio::SimpleAction, enabled: bool) {
    if action.state().and_then(|v| v.get::<bool>()) == Some(enabled) {
        return;
    }
    action.set_state(&enabled.to_variant());
    state.storage.set_adblock_enabled(enabled);
    privacy::set_adblock_enabled(enabled);
    window::refresh_protection(state);
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();

    let storage = match storage::Storage::open() {
        Ok(storage) => storage,
        Err(err) => {
            eprintln!("cannot open Nexora data: {err}");
            return glib::ExitCode::FAILURE;
        }
    };
    let state = Rc::new(AppState {
        storage,
        downloads: RefCell::new(Vec::new()),
        downloads_ui: RefCell::new(None),
        windows: RefCell::new(Vec::new()),
    });

    // Action: ad blocker switch (extensions popover and Settings switch).
    // Activating it toggles; changing its state sets an explicit value.
    let adblock_on = state.storage.adblock_enabled();
    let adblock = gio::SimpleAction::new_stateful("adblock", None, &adblock_on.to_variant());
    let st = state.clone();
    adblock.connect_activate(move |action, _| {
        let current = action.state().and_then(|v| v.get::<bool>()).unwrap_or(true);
        apply_adblock(&st, action, !current);
    });
    let st = state.clone();
    adblock.connect_change_state(move |action, value| {
        if let Some(enabled) = value.and_then(|v| v.get::<bool>()) {
            apply_adblock(&st, action, enabled);
        }
    });
    app.add_action(&adblock);

    // Action: open a new private window.
    let app_weak = app.downgrade();
    let st = state.clone();
    let new_private = gio::SimpleAction::new("new-private-window", None);
    new_private.connect_activate(move |_, _| {
        if let Some(app) = app_weak.upgrade() {
            window::build_window(&app, st.clone(), true);
        }
    });
    app.add_action(&new_private);

    let st_start = state.clone();
    app.connect_startup(move |_| {
        load_css();
        theme::apply(&st_start.storage.theme(), &st_start.storage.accent());
        register_home_scheme(st_start.clone());
        privacy::setup_adblock(adblock_on);
        let st_ads_inner = st_start.clone();
        privacy::setup_blocked_counter(move |count| {
            let total = st_ads_inner.storage.blocked_total().saturating_add(count);
            st_ads_inner.storage.set_blocked_total(total);
            window::refresh_protection(&st_ads_inner);
        });
        // In System mode, follow live changes of the desktop color scheme.
        let st = st_start.clone();
        adw::StyleManager::default().connect_dark_notify(move |_| {
            if st.storage.theme() == "system" {
                theme::apply("system", &st.storage.accent());
                window::refresh_protection(&st);
            }
        });
    });

    let st = state.clone();
    app.connect_activate(move |app| {
        if app.windows().is_empty() {
            window::build_window(app, st.clone(), false);
        } else if let Some(win) = app.windows().first() {
            win.present();
        }
    });

    app.run()
}
