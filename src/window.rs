// Top bar, tabs, shortcuts and the bookmark, history, downloads and settings windows.

use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;
use webkit::prelude::*;

use crate::{AppState, Download, address, home, privacy, tab, theme};

static DEFAULT_DOWNLOADS: Once = Once::new();

pub struct BrowserWindow {
    pub window: adw::ApplicationWindow,
    pub state: Rc<AppState>,
    pub private: bool,
    pub session: webkit::NetworkSession,
    pub content_manager: webkit::UserContentManager,
    pub tab_view: adw::TabView,
    pub back: gtk::Button,
    pub forward: gtk::Button,
    pub reload: gtk::Button,
    pub new_tab_button: gtk::Button,
    pub tab_bar: adw::TabBar,
    pub entry: gtk::Entry,
    pub ext_switch: gtk::Switch,
    pub ext_status: gtk::Label,
    pub adblock_count: gtk::Label,
    pub downloads_button: gtk::Button,
    pub bookmarks_bar: gtk::Box,
    pub bookmarks_scroll: gtk::ScrolledWindow,
    pub progress: gtk::ProgressBar,
    pub loading: Cell<bool>,
    closing: Cell<bool>,
    pub closed_tabs: RefCell<Vec<(String, String)>>,
}

/// Make a browser window. Private windows get an ephemeral WebKit session.
pub fn build_window(app: &adw::Application, state: Rc<AppState>, private: bool) -> Rc<BrowserWindow> {
    let session = if private {
        privacy::new_private_session()
    } else {
        privacy::default_session()
    };
    let content_manager = privacy::content_manager();

    // Downloads start on the network session, so connect the handler once.
    if private {
        let st = state.clone();
        session.connect_download_started(move |_, download| {
            start_download(&st, download);
        });
    } else {
        let st = state.clone();
        let s = session.clone();
        DEFAULT_DOWNLOADS.call_once(move || {
            s.connect_download_started(move |_, download| {
                start_download(&st, download);
            });
        });
    }

    let (win_width, win_height) = state.storage.window_size();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("NEXORA")
        .default_width(win_width)
        .default_height(win_height)
        .build();
    if !state.storage.compact_address() {
        window.add_css_class("roomy-address");
    }

    // Web pages fill everything below the bars.
    let tab_view = adw::TabView::new();
    tab_view.set_hexpand(true);
    tab_view.set_vexpand(true);

    // Top row: tab strip with the "+" button right after the last tab, and
    // the window controls at the right edge. The strip only takes the width
    // its tabs need, so "+" stays next to them, and AdwTabBar scrolls once
    // there are more tabs than fit.
    let new_tab_button = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .tooltip_text("New Tab")
        .valign(gtk::Align::Center)
        .build();

    let tab_bar = adw::TabBar::new();
    tab_bar.set_view(Some(&tab_view));
    tab_bar.set_autohide(state.storage.tab_bar_autohide());
    tab_bar.set_expand_tabs(false);
    tab_bar.set_hexpand(false);

    // The header bar's own window controls are turned off below; this box
    // carries the real ones at the right edge of the same row.
    let window_controls = gtk::WindowControls::new(gtk::PackType::End);

    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let tab_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tab_row.set_hexpand(true);
    tab_row.append(&tab_bar);
    tab_row.append(&new_tab_button);
    tab_row.append(&spacer);
    tab_row.append(&window_controls);

    let tab_header = adw::HeaderBar::new();
    tab_header.set_decoration_layout(Some(":"));
    tab_header.set_title_widget(Some(&tab_row));

    // Second row: [back] [forward] [reload] [ address bar ] [menu]
    let back = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text("Back")
        .build();
    let forward = gtk::Button::builder()
        .icon_name("go-next-symbolic")
        .tooltip_text("Forward")
        .build();
    let reload = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Reload")
        .build();
    back.set_sensitive(false);
    forward.set_sensitive(false);

    let entry = gtk::Entry::builder()
        .placeholder_text("Search or enter address")
        .hexpand(true)
        .build();
    entry.add_css_class("address-pill");
    entry.set_icon_from_icon_name(
        gtk::EntryIconPosition::Secondary,
        Some("non-starred-symbolic"),
    );
    entry.set_icon_tooltip_text(gtk::EntryIconPosition::Secondary, Some("Bookmark"));

    // Thin loading line along the bottom edge of the address pill.
    let progress = gtk::ProgressBar::new();
    progress.add_css_class("thin");
    progress.set_valign(gtk::Align::End);
    progress.set_margin_start(18);
    progress.set_margin_end(18);
    progress.set_margin_bottom(3);
    progress.set_can_target(false);
    progress.set_visible(false);

    let address_box = gtk::Overlay::new();
    address_box.set_hexpand(true);
    address_box.set_valign(gtk::Align::Center);
    address_box.set_child(Some(&entry));
    address_box.add_overlay(&progress);

    let menu = gio::Menu::new();
    menu.append(Some("New Private Window"), Some("app.new-private-window"));
    let section = gio::Menu::new();
    section.append(Some("Bookmarks"), Some("win.bookmarks"));
    section.append(Some("History"), Some("win.history"));
    section.append(Some("Downloads"), Some("win.downloads"));
    section.append(Some("Settings"), Some("win.settings"));
    menu.append_section(None, &section);

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Main Menu")
        .menu_model(&menu)
        .primary(true)
        .valign(gtk::Align::Center)
        .build();

    // Extensions popover (puzzle-piece button): holds the ad blocker switch.
    let ext_popover = gtk::Popover::new();
    ext_popover.add_css_class("extensions-popover");

    let ext_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    ext_box.set_margin_top(14);
    ext_box.set_margin_bottom(14);
    ext_box.set_margin_start(14);
    ext_box.set_margin_end(14);

    let ext_heading = gtk::Label::new(Some("Extensions"));
    ext_heading.set_xalign(0.0);
    ext_heading.add_css_class("heading");

    let ext_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let ext_icon = gtk::Image::from_icon_name("application-x-addon-symbolic");
    ext_icon.set_pixel_size(28);
    ext_icon.set_valign(gtk::Align::Center);

    let ext_text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    ext_text.set_hexpand(true);
    let ext_name = gtk::Label::new(Some("Ad Blocker"));
    ext_name.set_xalign(0.0);
    ext_name.add_css_class("ext-name");
    let ext_status = gtk::Label::new(None);
    ext_status.set_xalign(0.0);
    ext_status.set_wrap(true);
    ext_status.set_max_width_chars(34);
    ext_status.add_css_class("ext-status");
    ext_text.append(&ext_name);
    ext_text.append(&ext_status);

    let ext_switch = gtk::Switch::new();
    ext_switch.set_valign(gtk::Align::Center);
    ext_switch.set_active(state.storage.adblock_enabled());
    ext_switch.set_tooltip_text(Some("Turn ad and tracker blocking on or off"));

    ext_row.append(&ext_icon);
    ext_row.append(&ext_text);
    ext_row.append(&ext_switch);
    ext_box.append(&ext_heading);
    ext_box.append(&ext_row);
    ext_popover.set_child(Some(&ext_box));

    // Ad blocker button: shield icon with the live count of blocked items.
    let adblock_count = gtk::Label::new(Some("0"));
    adblock_count.add_css_class("adblock-count");
    let adblock_icon = gtk::Image::from_icon_name("security-high-symbolic");
    let adblock_content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    adblock_content.set_valign(gtk::Align::Center);
    adblock_content.append(&adblock_icon);
    adblock_content.append(&adblock_count);

    let extensions_button = gtk::MenuButton::builder()
        .tooltip_text("Ad blocker")
        .popover(&ext_popover)
        .valign(gtk::Align::Center)
        .build();
    extensions_button.set_child(Some(&adblock_content));

    // Downloads button: opens the downloads window.
    let downloads_button = gtk::Button::builder()
        .icon_name("folder-download-symbolic")
        .tooltip_text("Downloads")
        .valign(gtk::Align::Center)
        .build();

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    toolbar.set_hexpand(true);
    toolbar.set_margin_start(4);
    toolbar.set_margin_end(4);
    toolbar.append(&back);
    toolbar.append(&forward);
    toolbar.append(&reload);
    toolbar.append(&address_box);
    toolbar.append(&extensions_button);
    toolbar.append(&downloads_button);
    toolbar.append(&menu_button);

    // The toolbar is the title widget, so keep show-title on: turning it off
    // hides the title widget as well. No window controls here; the tab row
    // above already has them.
    let toolbar_header = adw::HeaderBar::new();
    toolbar_header.set_decoration_layout(Some(":"));
    toolbar_header.set_title_widget(Some(&toolbar));

    // Bookmarks bar: one button per bookmark, right-click to rename or delete.
    let bookmarks_bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bookmarks_bar.set_margin_top(3);
    bookmarks_bar.set_margin_bottom(3);
    bookmarks_bar.set_margin_start(6);
    bookmarks_bar.set_margin_end(6);
    let bookmarks_scroll = gtk::ScrolledWindow::new();
    bookmarks_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    bookmarks_scroll.set_child(Some(&bookmarks_bar));
    bookmarks_scroll.add_css_class("bookmarks-bar");
    bookmarks_scroll.set_visible(state.storage.bookmarks_bar_enabled());

    let toolbar_view = adw::ToolbarView::new();
    // Tab row on top, address bar row below it, bookmarks bar, then the page.
    toolbar_view.add_top_bar(&tab_header);
    toolbar_view.add_top_bar(&toolbar_header);
    toolbar_view.add_top_bar(&bookmarks_scroll);
    toolbar_view.set_top_bar_style(adw::ToolbarStyle::Flat);
    toolbar_view.set_extend_content_to_top_edge(false);
    toolbar_view.set_content(Some(&tab_view));
    window.set_content(Some(&toolbar_view));

    let bw = Rc::new(BrowserWindow {
        window,
        state,
        private,
        session,
        content_manager,
        tab_view,
        back,
        forward,
        reload,
        new_tab_button,
        tab_bar,
        entry,
        ext_switch,
        ext_status,
        adblock_count,
        downloads_button,
        bookmarks_bar,
        bookmarks_scroll,
        progress,
        loading: Cell::new(false),
        closing: Cell::new(false),
        closed_tabs: RefCell::new(Vec::new()),
    });

    if private {
        bw.open_tab(None);
    } else {
        // Open the tabs from the last session, or one new tab.
        let saved = bw.state.storage.session_tabs();
        if saved.is_empty() {
            bw.open_tab(None);
        } else {
            for url in &saved {
                bw.open_tab(Some(url));
            }
            bw.select_tab_at(0);
        }
    }
    bw.connect_events();
    bw.refresh_bookmarks_bar();
    bw.sync_protection();
    update_tab_bar_width(&bw);

    // The ad blocker switch inside the extensions popover drives the shared
    // app action, so the settings switch, popover and home page stay in sync.
    let weak = Rc::downgrade(&bw);
    bw.ext_switch.connect_active_notify(move |sw| {
        let enabled = sw.is_active();
        let Some(bw) = weak.upgrade() else {
            return;
        };
        if bw.state.storage.adblock_enabled() == enabled {
            return;
        }
        let _ = gtk::prelude::WidgetExt::activate_action(
            &bw.window,
            "app.adblock",
            None::<&glib::Variant>,
        );
    });

    // Follow window resizes so the tab strip never pushes "+" out of view.
    let weak = Rc::downgrade(&bw);
    bw.window.connect_realize(move |win| {
        if let Some(surface) = win.surface() {
            let weak = weak.clone();
            surface.connect_layout(move |_, _, _| {
                if let Some(bw) = weak.upgrade() {
                    update_tab_bar_width(&bw);
                }
            });
        }
    });

    // Ask before closing a window with several tabs open, if enabled.
    let weak = Rc::downgrade(&bw);
    bw.window.connect_close_request(move |win| {
        let Some(me) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        me.save_session();
        if me.closing.get() || !me.state.storage.confirm_close_multiple() {
            return glib::Propagation::Proceed;
        }
        let tabs = me.tab_view.n_pages();
        if tabs <= 1 {
            return glib::Propagation::Proceed;
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Close all tabs?")
            .body(format!("{tabs} tabs are open in this window."))
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("close", "Close All");
        dialog.set_response_appearance("close", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let me2 = me.clone();
        let win_ref = win.clone();
        dialog.connect_response(None, move |dialog: &adw::AlertDialog, response: &str| {
            dialog.close();
            if response == "close" {
                me2.closing.set(true);
                win_ref.close();
            }
        });
        dialog.present(Some(win));
        glib::Propagation::Stop
    });

    // Keep track of live windows so settings can update all of them.
    {
        let mut windows = bw.state.windows.borrow_mut();
        windows.retain(|w| w.strong_count() > 0);
        windows.push(Rc::downgrade(&bw));
    }

    bw.window.present();
    bw
}

impl BrowserWindow {
    /// Remember window size and open tabs when a normal window closes, so the
    /// next start looks the same.
    fn save_session(&self) {
        if self.private {
            return;
        }
        let (w, h) = (self.window.width(), self.window.height());
        if w > 200 && h > 200 {
            self.state.storage.set_window_size(w, h);
        }
        let mut urls = Vec::new();
        let pages = self.tab_view.pages();
        for i in 0..pages.n_items() {
            let Some(page) = pages
                .item(i)
                .and_then(|o| o.downcast::<adw::TabPage>().ok())
            else {
                continue;
            };
            let Ok(view) = page.child().downcast::<webkit::WebView>() else {
                continue;
            };
            if let Some(uri) = view.uri() {
                let uri = uri.to_string();
                if uri.starts_with("http://") || uri.starts_with("https://") {
                    urls.push(uri);
                }
            }
        }
        self.state.storage.set_session_tabs(&urls);
    }

    fn selected_page(&self) -> Option<adw::TabPage> {
        self.tab_view.selected_page()
    }

    fn selected_view(&self) -> Option<webkit::WebView> {
        let page = self.selected_page()?;
        page.child().downcast::<webkit::WebView>().ok()
    }

    /// Open a new tab, optionally with a URL. Its page is blank at first.
    pub fn open_tab(self: &Rc<Self>, uri: Option<&str>) {
        let view = tab::create_webview(&self.session, &self.content_manager);
        let page = self.tab_view.append(&view);
        page.set_title("New Tab");
        self.tab_view.set_selected_page(&page);
        self.wire_webview(&view, &page);
        match uri {
            Some(u) => view.load_uri(u),
            None => {
                let start = self.state.storage.start_page();
                if start.is_empty() {
                    view.load_uri(home::NEW_TAB_URI);
                } else {
                    view.load_uri(&start);
                }
                view.grab_focus();
            }
        }
    }

    fn focus_address(&self) {
        self.entry.grab_focus();
        self.entry.select_region(0, -1);
    }

    fn update_window_title(&self) {
        let title = self
            .selected_page()
            .map(|p| p.title().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "NEXORA".to_string());
        if self.private {
            self.window.set_title(Some(&format!("{title} — Private")));
        } else {
            self.window.set_title(Some(&title));
        }
    }

    fn update_nav_buttons(&self) {
        match self.selected_view() {
            Some(view) => {
                self.back.set_sensitive(view.can_go_back());
                self.forward.set_sensitive(view.can_go_forward());
            }
            None => {
                self.back.set_sensitive(false);
                self.forward.set_sensitive(false);
            }
        }
    }

    fn update_address(&self) {
        if let Some(view) = self.selected_view() {
            let uri = view.uri().map(|u| u.to_string()).unwrap_or_default();
            if uri == "about:blank" || home::is_home_uri(&uri) {
                self.entry.set_text("");
            } else {
                self.entry.set_text(&uri);
            }
        }
        self.update_nav_buttons();
        self.update_star();
        self.update_window_title();
        self.update_progress_from_selected();
    }

    fn update_progress_from_selected(&self) {
        let is_loading = self
            .selected_view()
            .map(|v| v.is_loading())
            .unwrap_or(false);
        self.loading.set(is_loading);
        self.progress.set_visible(is_loading);
        if is_loading {
            self.progress.set_fraction(
                self.selected_view()
                    .map(|v| v.estimated_load_progress())
                    .unwrap_or(0.0),
            );
        } else {
            self.progress.set_fraction(0.0);
        }
        if let Some(page) = self.selected_page() {
            page.set_loading(is_loading);
        }
    }

    fn update_star(&self) {
        let icon = match self.selected_view().and_then(|v| v.uri()) {
            Some(uri)
                if self
                    .state
                    .storage
                    .find_bookmark(uri.as_str())
                    .is_some() =>
            {
                "starred-symbolic"
            }
            _ => "non-starred-symbolic",
        };
        self.entry
            .set_icon_from_icon_name(gtk::EntryIconPosition::Secondary, Some(icon));
    }

    fn toggle_bookmark(&self) {
        let Some(view) = self.selected_view() else {
            return;
        };
        let Some(uri) = view.uri().map(|u| u.to_string()) else {
            return;
        };
        if !(uri.starts_with("http://") || uri.starts_with("https://")) {
            return;
        }
        if let Some(bookmark) = self.state.storage.find_bookmark(&uri) {
            self.state.storage.delete_bookmark(bookmark.id);
        } else {
            let title = view
                .title()
                .map(|t| t.to_string())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| uri.clone());
            self.state.storage.add_bookmark(title.trim(), &uri);
        }
        self.update_star();
        refresh_bookmarks_bars(&self.state);
    }

    fn navigate_from_entry(self: &Rc<Self>) {
        let text = self.entry.text().to_string();
        if text.trim().is_empty() {
            if let Some(view) = self.selected_view() {
                view.load_uri(home::NEW_TAB_URI);
                view.grab_focus();
            }
            return;
        }
        let engine = self.state.storage.search_engine();
        let url = address::to_url_or_search(&text, &engine);
        if let Some(view) = self.selected_view() {
            view.load_uri(&url);
            view.grab_focus();
        } else {
            self.open_tab(Some(&url));
        }
    }

    /// Keep the extensions popover's ad blocker row in sync with settings.
    pub fn sync_protection(&self) {
        let enabled = self.state.storage.adblock_enabled();
        if self.ext_switch.is_active() != enabled {
            self.ext_switch.set_active(enabled);
        }
        let total = self.state.storage.blocked_total();
        let status = if !enabled {
            "Off — ads and trackers are not blocked".to_string()
        } else if total == 0 {
            "On — no ads or trackers blocked yet".to_string()
        } else {
            format!(
                "On — {} ads & trackers blocked",
                home::format_count(total)
            )
        };
        self.ext_status.set_text(&status);
        let count = if enabled {
            home::format_count(total)
        } else {
            "Off".to_string()
        };
        self.adblock_count.set_text(&count);
    }

    fn close_current_tab(&self) {
        if let Some(page) = self.selected_page() {
            self.tab_view.close_page(&page);
        }
    }

    fn current_tab_index(&self) -> Option<usize> {
        let page = self.selected_page()?;
        let pages = self.tab_view.pages();
        (0..pages.n_items()).find(|&i| {
            pages
                .item(i)
                .and_then(|o| o.downcast::<adw::TabPage>().ok())
                .is_some_and(|p| p == page)
        })
        .map(|i| i as usize)
    }

    fn select_tab_at(&self, index: usize) {
        let pages = self.tab_view.pages();
        if let Some(page) = pages
            .item(index as u32)
            .and_then(|o| o.downcast::<adw::TabPage>().ok())
        {
            self.tab_view.set_selected_page(&page);
        }
    }

    /// Switch tabs like Brave: Ctrl+Tab moves to the next tab and wraps around.
    fn switch_tab(&self, delta: i32) {
        let n = self.tab_view.n_pages();
        if n <= 1 {
            return;
        }
        let current = self.current_tab_index().unwrap_or(0) as i32;
        let next = (current + delta).rem_euclid(n) as usize;
        self.select_tab_at(next);
    }

    /// Open the last closed tab again (Ctrl+Shift+T).
    fn reopen_closed_tab(self: &Rc<Self>) {
        let tab = self.closed_tabs.borrow_mut().pop();
        if let Some((url, _title)) = tab {
            self.open_tab(Some(&url));
        }
    }

    fn wire_webview(self: &Rc<Self>, view: &webkit::WebView, page: &adw::TabPage) {
        // Loading state, progress and history.
        let me = self.clone();
        let page_ref = page.clone();
        view.connect_load_changed(move |view, event| {
            let selected = me.selected_view().as_ref() == Some(view);
            match event {
                webkit::LoadEvent::Started => {
                    page_ref.set_loading(true);
                    if selected {
                        me.loading.set(true);
                        me.progress.set_fraction(0.0);
                        me.progress.set_visible(true);
                    }
                }
                webkit::LoadEvent::Redirected => {
                    if selected {
                        me.progress.set_fraction(view.estimated_load_progress());
                        me.progress.set_visible(true);
                    }
                }
                webkit::LoadEvent::Finished => {
                    page_ref.set_loading(false);
                    if selected {
                        me.loading.set(false);
                        me.progress.set_visible(false);
                        me.progress.set_fraction(0.0);
                    }
                    if !me.private
                        && me.state.storage.save_history_enabled()
                        && let Some(uri) = view.uri()
                    {
                        let uri = uri.to_string();
                        if uri.starts_with("http://") || uri.starts_with("https://") {
                            let title = view
                                .title()
                                .map(|t| t.to_string())
                                .filter(|t| !t.trim().is_empty())
                                .unwrap_or_else(|| uri.clone());
                            me.state.storage.add_history(title.trim(), &uri);
                        }
                    }
                }
                _ => {}
            }
            if selected {
                me.update_nav_buttons();
                me.update_star();
            }
        });

        let me = self.clone();
        view.connect_notify_local(Some("estimated-load-progress"), move |view, _| {
            if view.is_loading() && me.selected_view().as_ref() == Some(view) {
                me.progress.set_fraction(view.estimated_load_progress());
                me.progress.set_visible(true);
            }
        });

        // Address bar text follows the current page.
        let me = self.clone();
        view.connect_notify_local(Some("uri"), move |view, _| {
            if me.selected_view().as_ref() == Some(view) {
                me.update_address();
            }
        });

        // Tab and window title.
        let me = self.clone();
        let page_ref = page.clone();
        view.connect_notify_local(Some("title"), move |view, _| {
            let title = view
                .title()
                .map(|t| t.to_string())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "New Tab".to_string());
            page_ref.set_title(title.trim());
            if me.selected_view().as_ref() == Some(view) {
                me.update_window_title();
            }
        });

        // target="_blank" and window.open() links open in a new tab.
        let me = self.clone();
        view.connect_decide_policy(move |_view, decision, decision_type| {
            if decision_type == webkit::PolicyDecisionType::NewWindowAction {
                if let Some(nav) = decision.downcast_ref::<webkit::NavigationPolicyDecision>()
                    && let Some(uri) = nav
                        .navigation_action()
                        .and_then(|action| action.request())
                        .and_then(|req| req.uri())
                {
                    me.open_tab(Some(uri.as_str()));
                }
                return true;
            }
            false
        });
    }

    fn connect_events(self: &Rc<Self>) {
        // Toolbar buttons
        let me = self.clone();
        self.back.connect_clicked(move |_| {
            if let Some(view) = me.selected_view()
                && view.can_go_back()
            {
                view.go_back();
            }
        });
        let me = self.clone();
        self.forward.connect_clicked(move |_| {
            if let Some(view) = me.selected_view()
                && view.can_go_forward()
            {
                view.go_forward();
            }
        });
        let me = self.clone();
        self.reload.connect_clicked(move |_| {
            if let Some(view) = me.selected_view() {
                view.reload();
            }
        });
        let me = self.clone();
        self.new_tab_button.connect_clicked(move |_| {
            me.open_tab(None);
        });
        let me = self.clone();
        self.entry.connect_activate(move |_| {
            me.navigate_from_entry();
        });
        let me = self.clone();
        self.entry.connect_icon_press(move |_entry, pos| {
            if pos == gtk::EntryIconPosition::Secondary {
                me.toggle_bookmark();
            }
        });
        let me = self.clone();
        self.downloads_button.connect_clicked(move |_| {
            show_downloads(&me);
        });

        // Close the window when its last tab is closed.
        let me = self.clone();
        self.tab_view.connect_notify_local(Some("n-pages"), move |tv, _| {
            if tv.n_pages() == 0 {
                me.window.close();
            } else {
                update_tab_bar_width(&me);
            }
        });
        let me = self.clone();
        self.tab_view
            .connect_notify_local(Some("selected-page"), move |_, _| {
                me.update_address();
            });

        // Remember closed tabs so Ctrl+Shift+T can reopen them.
        let me = self.clone();
        self.tab_view.connect_close_page(move |_view, page| {
            if let Ok(view) = page.child().downcast::<webkit::WebView>()
                && let Some(uri) = view.uri()
            {
                let uri = uri.to_string();
                if uri.starts_with("http://") || uri.starts_with("https://") {
                    let title = page.title().to_string();
                    let mut closed = me.closed_tabs.borrow_mut();
                    closed.push((uri, title));
                    if closed.len() > 20 {
                        closed.remove(0);
                    }
                }
            }
            glib::Propagation::Proceed
        });

        // Actions and shortcuts
        self.add_action("new-tab", &["<Control>t"], |w| {
            w.open_tab(None);
        });
        self.add_action("close-tab", &["<Control>w"], |w| {
            w.close_current_tab();
        });
        self.add_action("focus-address", &["<Control>l"], |w| {
            w.focus_address();
        });
        self.add_action("reload", &["<Control>r"], |w| {
            if let Some(view) = w.selected_view() {
                view.reload();
            }
        });
        self.add_action("bookmark", &["<Control>d"], |w| {
            w.toggle_bookmark();
        });
        self.add_action("history", &["<Control>h"], |w| {
            show_history(w);
        });
        self.add_action("back", &["<Alt>Left"], |w| {
            if let Some(view) = w.selected_view()
                && view.can_go_back()
            {
                view.go_back();
            }
        });
        self.add_action("bookmarks", &[], show_bookmarks);
        self.add_action("downloads", &[], show_downloads);
        self.add_action("settings", &[], show_settings);

        // Tab switching like Brave
        self.add_action(
            "next-tab",
            &["<Control>Tab", "<Control>Page_Down"],
            |w| w.switch_tab(1),
        );
        self.add_action(
            "prev-tab",
            &[
                "<Control><Shift>Tab",
                "<Control><Shift>ISO_Left_Tab",
                "<Control>Page_Up",
            ],
            |w| w.switch_tab(-1),
        );
        self.add_action("reopen-closed-tab", &["<Control><Shift>t"], |w| {
            w.reopen_closed_tab();
        });
        // Ctrl+1..8 selects that tab, Ctrl+9 selects the last tab.
        for i in 0..9usize {
            let name = format!("select-tab-{i}");
            let accel = format!("<Control>{}", i + 1);
            self.add_action(&name, &[accel.as_str()], move |w| {
                let n = w.tab_view.n_pages() as usize;
                if n == 0 {
                    return;
                }
                let index = if i == 8 { n - 1 } else { i };
                if index < n {
                    w.select_tab_at(index);
                }
            });
        }
    }

    fn add_action<F>(self: &Rc<Self>, name: &str, accels: &[&str], f: F)
    where
        F: Fn(&Rc<BrowserWindow>) + 'static,
    {
        let me = self.clone();
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(move |_, _| {
            f(&me);
        });
        self.window.add_action(&action);
        if let Some(app) = self.window.application() {
            let full = format!("win.{name}");
            app.set_accels_for_action(&full, accels);
        }
    }
}

/// Size the tab strip to the tabs it holds so the "+" button sits right after
/// the last tab, while capping it at the row width so tabs scroll when full.
fn update_tab_bar_width(bw: &Rc<BrowserWindow>) {
    let window_width = match bw.window.width() {
        0 => 1200,
        w => w,
    };
    let available = (window_width - 180).max(120);
    let tabs = bw.tab_view.n_pages().max(1);
    let desired = tabs * 155 + 5;
    bw.tab_bar.set_width_request(desired.min(available));
}

/// Refresh the home pages and protection UI in every open window. Called
/// after the blocked count, ad blocker state, theme or search engine changes.
pub fn refresh_protection(state: &Rc<AppState>) {
    let windows: Vec<_> = state
        .windows
        .borrow()
        .iter()
        .filter_map(|w| w.upgrade())
        .collect();
    let total = state.storage.blocked_total();
    let mode = state.storage.theme();
    let accent = theme::resolve_accent(&state.storage.accent());
    let engine = state.storage.search_engine();
    let script = home::state_script(total, &mode, &accent, &engine);

    for win in windows {
        win.sync_protection();
        let pages = win.tab_view.pages();
        for i in 0..pages.n_items() {
            let Some(page) = pages
                .item(i)
                .and_then(|o| o.downcast::<adw::TabPage>().ok())
            else {
                continue;
            };
            let Ok(view) = page.child().downcast::<webkit::WebView>() else {
                continue;
            };
            if view.uri().is_some_and(|u| home::is_home_uri(u.as_str())) {
                view.evaluate_javascript(
                    &script,
                    None,
                    None,
                    None::<&gio::Cancellable>,
                    |_| {},
                );
            }
        }
    }
}

/// Refresh the bookmarks bar in every open window. Called after a bookmark
/// is added, renamed or deleted.
pub fn refresh_bookmarks_bars(state: &Rc<AppState>) {
    let windows: Vec<_> = state
        .windows
        .borrow()
        .iter()
        .filter_map(|w| w.upgrade())
        .collect();
    for w in windows {
        w.refresh_bookmarks_bar();
    }
}

/// Re-apply window-level settings to every open browser window.
pub fn apply_to_windows(state: &Rc<AppState>) {
    let windows: Vec<_> = state
        .windows
        .borrow()
        .iter()
        .filter_map(|w| w.upgrade())
        .collect();
    for w in windows {
        w.apply_settings();
    }
}

impl BrowserWindow {
    /// Apply tab bar visibility and toolbar density settings to this window.
    fn apply_settings(self: &Rc<Self>) {
        self.tab_bar
            .set_autohide(self.state.storage.tab_bar_autohide());
        self.bookmarks_scroll.set_visible(
            self.state.storage.bookmarks_bar_enabled()
                && !self.state.storage.bookmarks().is_empty(),
        );
        if self.state.storage.compact_address() {
            self.window.remove_css_class("roomy-address");
        } else {
            self.window.add_css_class("roomy-address");
        }
    }

    /// Fill the bookmarks bar with the saved bookmarks and an add button.
    /// The bar only shows when it is enabled and at least one bookmark exists.
    pub fn refresh_bookmarks_bar(self: &Rc<Self>) {
        while let Some(child) = self.bookmarks_bar.first_child() {
            self.bookmarks_bar.remove(&child);
        }
        let bookmarks = self.state.storage.bookmarks();
        self.bookmarks_scroll.set_visible(
            self.state.storage.bookmarks_bar_enabled() && !bookmarks.is_empty(),
        );
        for b in bookmarks {
            let button = gtk::Button::builder()
                .label(&b.title)
                .tooltip_text(&b.url)
                .build();
            button.add_css_class("flat");
            button.add_css_class("bookmark-item");
            button.set_valign(gtk::Align::Center);
            let me = self.clone();
            let url = b.url.clone();
            button.connect_clicked(move |_| {
                if let Some(view) = me.selected_view() {
                    view.load_uri(&url);
                } else {
                    me.open_tab(Some(&url));
                }
            });

            // Right-click opens a small menu to rename or delete the bookmark.
            let pop = gtk::Popover::new();
            let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            pop_box.set_margin_top(6);
            pop_box.set_margin_bottom(6);
            pop_box.set_margin_start(6);
            pop_box.set_margin_end(6);
            let rename = gtk::Button::with_label("Rename");
            rename.add_css_class("flat");
            let delete = gtk::Button::with_label("Delete");
            delete.add_css_class("flat");
            pop_box.append(&rename);
            pop_box.append(&delete);
            pop.set_child(Some(&pop_box));
            pop.set_parent(&button);

            {
                let me = self.clone();
                let pop_ref = pop.clone();
                let id = b.id;
                let old_title = b.title.clone();
                rename.connect_clicked(move |_| {
                    pop_ref.popdown();
                    prompt_rename_bookmark(&me, id, &old_title);
                });
            }
            {
                let me = self.clone();
                let pop_ref = pop.clone();
                let id = b.id;
                delete.connect_clicked(move |_| {
                    pop_ref.popdown();
                    me.state.storage.delete_bookmark(id);
                    me.update_star();
                    refresh_bookmarks_bars(&me.state);
                });
            }

            let gesture = gtk::GestureClick::new();
            gesture.set_button(3);
            let pop_ref = pop.clone();
            gesture.connect_pressed(move |_, _, _, _| pop_ref.popup());
            button.add_controller(gesture);

            self.bookmarks_bar.append(&button);
        }

        let add = gtk::Button::builder()
            .icon_name("bookmark-new-symbolic")
            .tooltip_text("Bookmark this page")
            .build();
        add.add_css_class("flat");
        add.set_valign(gtk::Align::Center);
        let me = self.clone();
        add.connect_clicked(move |_| prompt_add_bookmark(&me, None));
        self.bookmarks_bar.append(&add);
    }
}

/// Ask for a new title for a bookmark and save it.
fn prompt_rename_bookmark(w: &Rc<BrowserWindow>, id: i64, old_title: &str) {
    let dialog = adw::AlertDialog::builder()
        .heading("Rename bookmark")
        .build();
    let entry = gtk::Entry::builder()
        .text(old_title)
        .activates_default(true)
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("rename", "Rename");
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    let me = w.clone();
    dialog.connect_response(None, move |dialog: &adw::AlertDialog, response: &str| {
        if response == "rename" {
            let new_title = entry.text().trim().to_string();
            if !new_title.is_empty() {
                me.state.storage.rename_bookmark(id, &new_title);
                refresh_bookmarks_bars(&me.state);
            }
        }
        dialog.close();
    });
    dialog.present(Some(&w.window));
}

/// Add the current page as a bookmark, with its title as the default name.
/// `on_added` runs after the bookmark is saved.
fn prompt_add_bookmark(w: &Rc<BrowserWindow>, on_added: Option<Rc<dyn Fn()>>) {
    let Some(view) = w.selected_view() else {
        return;
    };
    let Some(uri) = view.uri().map(|u| u.to_string()) else {
        return;
    };
    if !(uri.starts_with("http://") || uri.starts_with("https://")) {
        return;
    }
    if w.state.storage.find_bookmark(&uri).is_some() {
        refresh_bookmarks_bars(&w.state);
        w.update_star();
        return;
    }
    let title = view
        .title()
        .map(|t| t.to_string())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| uri.clone());
    let dialog = adw::AlertDialog::builder()
        .heading("Add bookmark")
        .body(&uri)
        .build();
    let entry = gtk::Entry::builder()
        .text(title.trim())
        .activates_default(true)
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("add", "Add");
    dialog.set_response_appearance("add", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("add"));
    dialog.set_close_response("cancel");
    let me = w.clone();
    let url = uri.clone();
    dialog.connect_response(None, move |dialog: &adw::AlertDialog, response: &str| {
        if response == "add" {
            let name = entry.text().trim().to_string();
            let name = if name.is_empty() {
                url.clone()
            } else {
                name
            };
            me.state.storage.add_bookmark(&name, &url);
            me.update_star();
            refresh_bookmarks_bars(&me.state);
            if let Some(cb) = &on_added {
                cb();
            }
        }
        dialog.close();
    });
    dialog.present(Some(&w.window));
}

// Downloads model updates

fn sanitize_filename(name: &str) -> String {
    let base = name.split('?').next().unwrap_or("");
    let clean: String = base
        .chars()
        .map(|c| if c == '/' || c == '\\' { '_' } else { c })
        .collect();
    let clean = clean.trim().to_string();
    if clean.is_empty() {
        "download".to_string()
    } else {
        clean
    }
}

/// Find an open browser window to use as the parent of a dialog.
fn active_window(state: &Rc<AppState>) -> Option<adw::ApplicationWindow> {
    let windows = state.windows.borrow();
    let mut first = None;
    for w in windows.iter() {
        let Some(bw) = w.upgrade() else {
            continue;
        };
        if bw.window.is_active() {
            return Some(bw.window.clone());
        }
        if first.is_none() {
            first = Some(bw.window.clone());
        }
    }
    first
}

/// A download starts here. Ask the user where to save the file, then track
/// its progress in the downloads list.
fn start_download(state: &Rc<AppState>, download: &webkit::Download) {
    let index: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));

    let st = state.clone();
    let idx = index.clone();
    download.connect_received_data(move |dl, _len| {
        if let Some(i) = idx.get() {
            if let Some(item) = st.downloads.borrow_mut().get_mut(i) {
                item.progress = dl.estimated_progress();
            }
            refresh_downloads(&st);
        }
    });

    let st = state.clone();
    let idx = index.clone();
    download.connect_finished(move |_| {
        if let Some(i) = idx.get() {
            if let Some(item) = st.downloads.borrow_mut().get_mut(i) {
                item.progress = 1.0;
                item.done = true;
            }
            refresh_downloads(&st);
        }
    });

    let st = state.clone();
    download.connect_decide_destination(move |dl, suggested| {
        let suggested = sanitize_filename(suggested);
        let parent = active_window(&st);
        let dialog = gtk::FileDialog::builder()
            .title("Save File")
            .modal(true)
            .build();
        dialog.set_initial_name(Some(&suggested));
        let dl_ref = dl.clone();
        let st_ref = st.clone();
        let idx = index.clone();
        dialog.save(
            parent.as_ref(),
            None::<&gio::Cancellable>,
            move |result| match result {
                Ok(file) => {
                    let Some(path) = file.path() else {
                        dl_ref.cancel();
                        return;
                    };
                    let destination = path.to_string_lossy().to_string();
                    let filename = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| suggested.clone());
                    dl_ref.set_destination(&destination);
                    let i = {
                        let mut downloads = st_ref.downloads.borrow_mut();
                        downloads.push(Download {
                            filename,
                            destination,
                            progress: 0.0,
                            done: false,
                        });
                        downloads.len() - 1
                    };
                    idx.set(Some(i));
                    refresh_downloads(&st_ref);
                }
                // The user closed the dialog: stop the download.
                Err(_) => dl_ref.cancel(),
            },
        );
        true
    });
}

/// Rebuild the downloads list if its window is open.
pub fn refresh_downloads(state: &Rc<AppState>) {
    let ui = state.downloads_ui.borrow().clone();
    let Some((_window, list)) = ui else {
        return;
    };
    clear_list(&list);
    let downloads = state.downloads.borrow();
    if downloads.is_empty() {
        list.append(&placeholder_row("No downloads yet"));
        return;
    }
    for item in downloads.iter().rev() {
        let row = adw::ActionRow::builder()
            .title(&item.filename)
            .subtitle(&item.destination)
            .build();
        if item.done {
            let label = gtk::Label::new(Some("Finished"));
            label.add_css_class("dim-label");
            label.set_valign(gtk::Align::Center);
            row.add_suffix(&label);
        } else {
            let bar = gtk::ProgressBar::new();
            bar.set_fraction(item.progress);
            bar.set_valign(gtk::Align::Center);
            bar.set_size_request(120, -1);
            row.add_suffix(&bar);
        }
        list.append(&row);
    }
}

fn clear_list(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn placeholder_row(text: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(text).build();
    row.add_css_class("dim-label");
    row.set_activatable(false);
    row
}

fn make_list() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_valign(gtk::Align::Start);
    list
}

fn make_scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_vexpand(true);
    scroll.set_child(Some(child));
    scroll
}

fn make_dialog_window(w: &Rc<BrowserWindow>, title: &str, width: i32, height: i32) -> adw::Window {
    adw::Window::builder()
        .title(title)
        .default_width(width)
        .default_height(height)
        .transient_for(&w.window)
        .build()
}

// Bookmarks window

fn show_bookmarks(w: &Rc<BrowserWindow>) {
    let win = make_dialog_window(w, "Bookmarks", 560, 520);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Label::new(Some("Bookmarks"))));

    let add_button = gtk::Button::builder()
        .icon_name("bookmark-new-symbolic")
        .tooltip_text("Bookmark current page")
        .build();
    header.pack_end(&add_button);

    let list = make_list();
    fill_bookmarks(&list, w, &win);

    {
        let me = w.clone();
        let list_ref = list.clone();
        let win_ref = win.clone();
        add_button.connect_clicked(move |_| {
            let me2 = me.clone();
            let list2 = list_ref.clone();
            let win2 = win_ref.clone();
            prompt_add_bookmark(
                &me,
                Some(Rc::new(move || fill_bookmarks(&list2, &me2, &win2))),
            );
        });
    }

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    let scroll = make_scroll(&list);
    scroll.set_margin_top(12);
    scroll.set_margin_bottom(12);
    scroll.set_margin_start(12);
    scroll.set_margin_end(12);
    toolbar.set_content(Some(&scroll));
    win.set_content(Some(&toolbar));
    win.present();
}

fn fill_bookmarks(list: &gtk::ListBox, w: &Rc<BrowserWindow>, win: &adw::Window) {
    clear_list(list);
    let bookmarks = w.state.storage.bookmarks();
    if bookmarks.is_empty() {
        list.append(&placeholder_row("No bookmarks yet"));
        return;
    }
    for b in bookmarks {
        let row = adw::ActionRow::builder()
            .title(&b.title)
            .subtitle(&b.url)
            .title_lines(1)
            .subtitle_lines(1)
            .activatable(true)
            .build();

        let rename = gtk::Button::builder()
            .icon_name("document-edit-symbolic")
            .tooltip_text("Rename")
            .valign(gtk::Align::Center)
            .build();
        rename.add_css_class("flat");
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Delete")
            .valign(gtk::Align::Center)
            .build();
        delete.add_css_class("flat");
        row.add_suffix(&rename);
        row.add_suffix(&delete);

        // Open the bookmark in a new tab and close this window.
        let me = w.clone();
        let url = b.url.clone();
        let win_ref = win.clone();
        row.connect_activated(move |_| {
            me.open_tab(Some(&url));
            win_ref.close();
        });

        // Rename
        let me = w.clone();
        let list_ref = list.clone();
        let win_ref = win.clone();
        let id = b.id;
        let old_title = b.title.clone();
        rename.connect_clicked(move |_| {
            let dialog = adw::AlertDialog::builder()
                .heading("Rename bookmark")
                .build();
            let entry = gtk::Entry::builder()
                .text(&old_title)
                .activates_default(true)
                .build();
            dialog.set_extra_child(Some(&entry));
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("rename", "Rename");
            dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
            dialog.set_default_response(Some("rename"));
            dialog.set_close_response("cancel");

            let me2 = me.clone();
            let list2 = list_ref.clone();
            let win2 = win_ref.clone();
            dialog.connect_response(None, move |dialog: &adw::AlertDialog, response: &str| {
                if response == "rename" {
                    let new_title = entry.text().trim().to_string();
                    if !new_title.is_empty() {
                        me2.state.storage.rename_bookmark(id, &new_title);
                        fill_bookmarks(&list2, &me2, &win2);
                        refresh_bookmarks_bars(&me2.state);
                    }
                }
                dialog.close();
            });
            dialog.present(Some(&win_ref));
        });

        // Delete
        let me = w.clone();
        let list_ref = list.clone();
        let win_ref = win.clone();
        delete.connect_clicked(move |_| {
            me.state.storage.delete_bookmark(id);
            fill_bookmarks(&list_ref, &me, &win_ref);
            refresh_bookmarks_bars(&me.state);
        });

        list.append(&row);
    }
}

// History window

fn show_history(w: &Rc<BrowserWindow>) {
    let win = make_dialog_window(w, "History", 620, 560);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Label::new(Some("History"))));

    let clear_button = gtk::Button::with_label("Clear All");
    clear_button.set_tooltip_text(Some("Delete all history"));
    header.pack_end(&clear_button);

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search history"));
    search.set_margin_top(8);
    search.set_margin_bottom(8);
    search.set_margin_start(12);
    search.set_margin_end(12);

    let list = make_list();
    fill_history(&list, w, &win, "");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&search);
    let scroll = make_scroll(&list);
    scroll.set_margin_bottom(12);
    scroll.set_margin_start(12);
    scroll.set_margin_end(12);
    content.append(&scroll);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));
    win.set_content(Some(&toolbar));

    let me = w.clone();
    let list_ref = list.clone();
    let win_ref = win.clone();
    search.connect_search_changed(move |entry| {
        fill_history(&list_ref, &me, &win_ref, entry.text().as_str());
    });

    let me = w.clone();
    let list_ref = list.clone();
    let win_ref = win.clone();
    let search_ref = search.clone();
    clear_button.connect_clicked(move |_| {
        me.state.storage.clear_history();
        fill_history(&list_ref, &me, &win_ref, search_ref.text().as_str());
    });

    win.present();
}

fn format_time(ts: i64) -> String {
    glib::DateTime::from_unix_local(ts)
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn fill_history(list: &gtk::ListBox, w: &Rc<BrowserWindow>, win: &adw::Window, query: &str) {
    clear_list(list);
    let entries = w.state.storage.history(query);
    if entries.is_empty() {
        let text = if query.trim().is_empty() {
            "No history yet"
        } else {
            "No matching history"
        };
        list.append(&placeholder_row(text));
        return;
    }
    for e in entries {
        let title = if e.title.trim().is_empty() {
            e.url.clone()
        } else {
            e.title.clone()
        };
        let row = adw::ActionRow::builder()
            .title(&title)
            .subtitle(format!("{}  ·  {}", e.url, format_time(e.visited_at)))
            .title_lines(1)
            .subtitle_lines(1)
            .activatable(true)
            .build();
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Delete entry")
            .valign(gtk::Align::Center)
            .build();
        delete.add_css_class("flat");
        row.add_suffix(&delete);

        let me = w.clone();
        let url = e.url.clone();
        let win_ref = win.clone();
        row.connect_activated(move |_| {
            me.open_tab(Some(&url));
            win_ref.close();
        });

        let me = w.clone();
        let list_ref = list.clone();
        let win_ref = win.clone();
        let id = e.id;
        let query = query.to_string();
        delete.connect_clicked(move |_| {
            me.state.storage.delete_history(id);
            fill_history(&list_ref, &me, &win_ref, &query);
        });

        list.append(&row);
    }
}

// Downloads window

fn show_downloads(w: &Rc<BrowserWindow>) {
    if let Some((window, _list)) = w.state.downloads_ui.borrow().as_ref() {
        window.present();
        return;
    }
    let win = make_dialog_window(w, "Downloads", 560, 480);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Label::new(Some("Downloads"))));

    let list = make_list();
    let scroll = make_scroll(&list);
    scroll.set_margin_top(12);
    scroll.set_margin_bottom(12);
    scroll.set_margin_start(12);
    scroll.set_margin_end(12);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));
    win.set_content(Some(&toolbar));

    *w.state.downloads_ui.borrow_mut() = Some((win.clone(), list));
    refresh_downloads(&w.state);

    let state = w.state.clone();
    win.connect_close_request(move |_| {
        *state.downloads_ui.borrow_mut() = None;
        glib::Propagation::Proceed
    });

    win.present();
}

// Settings window

fn history_summary(state: &Rc<AppState>) -> (String, bool) {
    let n = state.storage.history("").len();
    match n {
        0 => ("No history stored".to_string(), false),
        1 => ("1 entry stored".to_string(), true),
        _ => (format!("{n} entries stored"), true),
    }
}

fn show_settings(w: &Rc<BrowserWindow>) {
    let dialog = adw::PreferencesDialog::builder()
        .title("Settings")
        .search_enabled(true)
        .content_width(640)
        .content_height(620)
        .build();

    // Appearance

    let appearance = adw::PreferencesPage::builder()
        .title("Appearance")
        .icon_name("applications-graphics-symbolic")
        .build();

    let mode_group = adw::PreferencesGroup::builder()
        .title("Color mode")
        .description("Light, dark, pure black for OLED screens, or follow the system.")
        .build();
    let mode_names: Vec<&str> = theme::MODES.iter().map(|(_, name)| *name).collect();
    let mode_model = gtk::StringList::new(&mode_names);
    let mode_combo = adw::ComboRow::builder()
        .title("Theme")
        .model(&mode_model)
        .build();
    let current_theme = w.state.storage.theme();
    if let Some(index) = theme::MODES
        .iter()
        .position(|(key, _)| *key == current_theme)
    {
        mode_combo.set_selected(index as u32);
    }
    let state = w.state.clone();
    mode_combo.connect_selected_notify(move |row| {
        let Some(&(key, _)) = theme::MODES.get(row.selected() as usize) else {
            return;
        };
        state.storage.set_theme(key);
        theme::apply(key, &state.storage.accent());
        refresh_protection(&state);
    });
    mode_group.add(&mode_combo);
    appearance.add(&mode_group);

    let accent_group = adw::PreferencesGroup::builder()
        .title("Accent color")
        .description("Highlights buttons, switches and selections across the browser.")
        .build();
    let current_accent = w.state.storage.accent();
    let accent_row = adw::ActionRow::builder()
        .title("Accent color")
        .subtitle(theme::accent_label(&current_accent))
        .build();
    accent_row.set_activatable(false);

    let swatches = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    swatches.set_valign(gtk::Align::Center);

    let buttons: Rc<RefCell<Vec<(String, gtk::Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let resolved_current = theme::resolve_accent(&current_accent);
    for &(key, name, hex) in theme::ACCENTS {
        let button = gtk::Button::new();
        button.add_css_class("accent-swatch");
        button.add_css_class(&format!("accent-{key}"));
        button.set_tooltip_text(Some(name));
        button.set_valign(gtk::Align::Center);
        if hex.eq_ignore_ascii_case(&resolved_current) {
            button.add_css_class("selected");
        }
        let state = w.state.clone();
        let row_ref = accent_row.clone();
        let buttons_ref = buttons.clone();
        let key_string = key.to_string();
        button.connect_clicked(move |_| {
            state.storage.set_accent(&key_string);
            theme::apply(&state.storage.theme(), &key_string);
            refresh_protection(&state);
            for (k, b) in buttons_ref.borrow().iter() {
                if *k == key_string {
                    b.add_css_class("selected");
                } else {
                    b.remove_css_class("selected");
                }
            }
            row_ref.set_subtitle(&theme::accent_label(&key_string));
        });
        buttons.borrow_mut().push((key.to_string(), button.clone()));
        swatches.append(&button);
    }

    // Custom accent picker: a rainbow swatch that opens the color dialog.
    let custom_button = gtk::Button::new();
    custom_button.add_css_class("accent-swatch");
    custom_button.add_css_class("accent-custom");
    custom_button.set_tooltip_text(Some("Custom color"));
    custom_button.set_valign(gtk::Align::Center);
    if !theme::ACCENTS
        .iter()
        .any(|(_, _, h)| h.eq_ignore_ascii_case(&resolved_current))
    {
        custom_button.add_css_class("selected");
    }
    buttons.borrow_mut().push((String::new(), custom_button.clone()));
    {
        let state = w.state.clone();
        let row_ref = accent_row.clone();
        let buttons_ref = buttons.clone();
        let custom_ref = custom_button.clone();
        let dialog_parent = w.window.clone();
        let color_dialog = gtk::ColorDialog::builder()
            .title("Accent color")
            .with_alpha(false)
            .build();
        custom_button.connect_clicked(move |_| {
            let initial = theme::rgba_of(&state.storage.accent());
            let state = state.clone();
            let row_ref = row_ref.clone();
            let buttons_ref = buttons_ref.clone();
            let custom_ref = custom_ref.clone();
            color_dialog.choose_rgba(
                Some(&dialog_parent),
                Some(&initial),
                None::<&gio::Cancellable>,
                move |result| {
                    let Ok(rgba) = result else {
                        return;
                    };
                    let hex = theme::hex_of_rgba(&rgba);
                    state.storage.set_accent(&hex);
                    theme::apply(&state.storage.theme(), &hex);
                    refresh_protection(&state);
                    for (_, b) in buttons_ref.borrow().iter() {
                        b.remove_css_class("selected");
                    }
                    custom_ref.add_css_class("selected");
                    row_ref.set_subtitle(&theme::accent_label(&hex));
                },
            );
        });
    }
    swatches.append(&custom_button);
    accent_row.add_suffix(&swatches);
    accent_group.add(&accent_row);
    appearance.add(&accent_group);

    let interface_group = adw::PreferencesGroup::builder()
        .title("Interface")
        .build();
    let compact_switch = adw::SwitchRow::builder()
        .title("Compact address bar")
        .subtitle("Use a slimmer toolbar with a shorter address field")
        .active(w.state.storage.compact_address())
        .build();
    let state = w.state.clone();
    compact_switch.connect_active_notify(move |row| {
        state.storage.set_setting(
            "compact_address",
            if row.is_active() { "1" } else { "0" },
        );
        apply_to_windows(&state);
    });
    interface_group.add(&compact_switch);

    let tab_switch = adw::SwitchRow::builder()
        .title("Auto-hide the tab bar")
        .subtitle("Hide the tab strip when only one tab is open")
        .active(w.state.storage.tab_bar_autohide())
        .build();
    let state = w.state.clone();
    tab_switch.connect_active_notify(move |row| {
        state.storage.set_setting(
            "tab_bar_autohide",
            if row.is_active() { "1" } else { "0" },
        );
        apply_to_windows(&state);
    });
    interface_group.add(&tab_switch);

    let bookmarks_switch = adw::SwitchRow::builder()
        .title("Show bookmarks bar")
        .subtitle("Show saved bookmarks under the address bar")
        .active(w.state.storage.bookmarks_bar_enabled())
        .build();
    let state = w.state.clone();
    bookmarks_switch.connect_active_notify(move |row| {
        state.storage.set_setting(
            "bookmarks_bar",
            if row.is_active() { "1" } else { "0" },
        );
        apply_to_windows(&state);
    });
    interface_group.add(&bookmarks_switch);
    appearance.add(&interface_group);

    dialog.add(&appearance);

    // Browsing

    let browsing = adw::PreferencesPage::builder()
        .title("Browsing")
        .icon_name("web-browser-symbolic")
        .build();

    let search_group = adw::PreferencesGroup::builder()
        .title("Search")
        .description("Used when the text in the address bar is not a URL.")
        .build();
    let names: Vec<String> = address::ENGINES
        .iter()
        .map(|(name, _)| (*name).to_string())
        .collect();
    let model = gtk::StringList::new(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let combo = adw::ComboRow::builder()
        .title("Search engine")
        .model(&model)
        .build();
    let current = w.state.storage.search_engine();
    if let Some(index) = names.iter().position(|n| *n == current) {
        combo.set_selected(index as u32);
    }
    let state = w.state.clone();
    let names_ref = names.clone();
    combo.connect_selected_notify(move |row| {
        if let Some(name) = names_ref.get(row.selected() as usize) {
            state.storage.set_setting("search_engine", name);
            refresh_protection(&state);
        }
    });
    search_group.add(&combo);
    browsing.add(&search_group);

    let start_group = adw::PreferencesGroup::builder()
        .title("Start page")
        .description("Shown in a new tab and when the browser starts with no saved tabs.")
        .build();
    let start_model = gtk::StringList::new(&["New tab page", "Custom page"]);
    let start_combo = adw::ComboRow::builder()
        .title("Open new tabs with")
        .model(&start_model)
        .build();
    let current_start = w.state.storage.start_page();
    let start_custom = !current_start.is_empty();
    start_combo.set_selected(if start_custom { 1 } else { 0 });
    let start_entry = adw::EntryRow::builder()
        .title("Custom address")
        .text(&current_start)
        .show_apply_button(true)
        .build();
    start_entry.set_visible(start_custom);
    start_group.add(&start_combo);
    start_group.add(&start_entry);
    {
        let state = w.state.clone();
        let entry_ref = start_entry.clone();
        start_combo.connect_selected_notify(move |row| {
            if row.selected() == 1 {
                entry_ref.set_visible(true);
                entry_ref.grab_focus();
            } else {
                state.storage.set_start_page("");
                entry_ref.set_visible(false);
            }
        });
    }
    {
        let state = w.state.clone();
        let save = move |entry: &adw::EntryRow| {
            let url = address::to_start_url(&entry.text());
            if entry.text().trim() != url {
                entry.set_text(&url);
            }
            state.storage.set_start_page(&url);
        };
        start_entry.connect_apply(save.clone());
        start_entry.connect_entry_activated(save);
    }
    browsing.add(&start_group);

    let privacy_group = adw::PreferencesGroup::builder()
        .title("Privacy")
        .build();
    let adblock_switch = adw::SwitchRow::builder()
        .title("Block ads and trackers")
        .subtitle("Uses Brave's filter lists")
        .active(w.state.storage.adblock_enabled())
        .build();
    let window_ref = w.window.clone();
    let state = w.state.clone();
    adblock_switch.connect_active_notify(move |row| {
        let wanted = row.is_active();
        if state.storage.adblock_enabled() != wanted {
            let _ = gtk::prelude::WidgetExt::activate_action(
                &window_ref,
                "app.adblock",
                None::<&glib::Variant>,
            );
        }
    });
    privacy_group.add(&adblock_switch);

    let history_switch = adw::SwitchRow::builder()
        .title("Save browsing history")
        .subtitle("Record pages you visit so they appear in History")
        .active(w.state.storage.save_history_enabled())
        .build();
    let state = w.state.clone();
    history_switch.connect_active_notify(move |row| {
        state.storage.set_setting(
            "save_history",
            if row.is_active() { "1" } else { "0" },
        );
    });
    privacy_group.add(&history_switch);

    let (summary, has_history) = history_summary(&w.state);
    let clear_row = adw::ActionRow::builder()
        .title("Clear browsing history")
        .subtitle(&summary)
        .title_lines(1)
        .subtitle_lines(1)
        .build();
    clear_row.set_activatable(false);
    let clear_button = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text("Clear all history")
        .valign(gtk::Align::Center)
        .build();
    clear_button.add_css_class("flat");
    clear_button.set_sensitive(has_history);
    clear_row.add_suffix(&clear_button);
    let state = w.state.clone();
    let row_ref = clear_row.clone();
    let button_ref = clear_button.clone();
    clear_button.connect_clicked(move |_| {
        state.storage.clear_history();
        row_ref.set_subtitle("No history stored");
        button_ref.set_sensitive(false);
    });
    privacy_group.add(&clear_row);
    browsing.add(&privacy_group);

    let windows_group = adw::PreferencesGroup::builder()
        .title("Tabs and windows")
        .build();
    let confirm_switch = adw::SwitchRow::builder()
        .title("Confirm closing multiple tabs")
        .subtitle("Ask before closing a window with more than one tab open")
        .active(w.state.storage.confirm_close_multiple())
        .build();
    let state = w.state.clone();
    confirm_switch.connect_active_notify(move |row| {
        state.storage.set_setting(
            "confirm_close_multiple",
            if row.is_active() { "1" } else { "0" },
        );
    });
    windows_group.add(&confirm_switch);
    browsing.add(&windows_group);

    dialog.add(&browsing);

    // About

    let about = adw::PreferencesPage::builder()
        .title("About")
        .icon_name("help-about-symbolic")
        .build();
    let about_group = adw::PreferencesGroup::new();

    let app_row = adw::ActionRow::builder()
        .title("NEXORA")
        .subtitle(format!("Version {}", env!("CARGO_PKG_VERSION")))
        .build();
    let app_icon = gtk::Image::from_icon_name(crate::APP_ID);
    app_icon.set_pixel_size(48);
    app_row.add_prefix(&app_icon);
    about_group.add(&app_row);

    let built_row = adw::ActionRow::builder()
        .title("Built with")
        .subtitle("Rust, GTK4, libadwaita and WebKitGTK 6.0")
        .build();
    about_group.add(&built_row);

    let privacy_row = adw::ActionRow::builder()
        .title("Privacy")
        .subtitle("No telemetry and no search suggestions. Your data stays on this computer.")
        .build();
    about_group.add(&privacy_row);

    let blocked_row = adw::ActionRow::builder()
        .title("Ads and trackers blocked")
        .subtitle(home::format_count(w.state.storage.blocked_total()))
        .build();
    about_group.add(&blocked_row);

    let shortcuts_row = adw::ActionRow::builder()
        .title("Keyboard shortcuts")
        .subtitle("Show all shortcuts")
        .activatable(true)
        .build();
    shortcuts_row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
    let parent_window = w.window.clone();
    shortcuts_row.connect_activated(move |_| {
        let dialog = adw::AlertDialog::builder()
            .heading("Keyboard shortcuts")
            .body(
                "Ctrl+T — New tab\nCtrl+W — Close tab\nCtrl+L — Address bar\nCtrl+R — Reload\nCtrl+D — Bookmark this page\nCtrl+H — History\nAlt+Left — Back\nCtrl+Tab — Next tab\nCtrl+Shift+Tab — Previous tab\nCtrl+1 to 8 — Select tab\nCtrl+9 — Last tab\nCtrl+Shift+T — Reopen closed tab",
            )
            .build();
        dialog.add_response("close", "Close");
        dialog.set_default_response(Some("close"));
        dialog.present(Some(&parent_window));
    });
    about_group.add(&shortcuts_row);

    about.add(&about_group);
    dialog.add(&about);

    dialog.present(Some(&w.window));
}
