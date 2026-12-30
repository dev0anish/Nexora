# NEXORA

NEXORA is a fast, private web browser for Linux. It is written in Rust with
GTK4, libadwaita and WebKitGTK 6.0.

## Features

- **Brave-style layout**: the address bar is on top, with the tab row below it.
- **Bookmarks bar**: saved bookmarks sit under the address bar. Click one to
  open it. Right-click one to rename or delete it. The bar only shows when
  you have at least one bookmark. Add the current page with the star in the
  address bar, Ctrl+D, or the add button in the Bookmarks window. You can
  hide the bar in Settings → Appearance.
- **Downloads**: the download button in the toolbar opens the downloads list.
  Each download asks where to save the file first.
- **Ad and tracker blocking**: uses Brave's filter lists and Brave's adblock
  engine. The shield button in the toolbar shows the live count of blocked
  ads and trackers. You can turn blocking on or off from the shield popover
  or Settings → Privacy.
- **Privacy**: no telemetry, no search suggestions, third-party cookies are
  blocked, and WebKit tracking prevention is on.
- **Private windows**: each one uses an ephemeral session and keeps no local
  data.
- **HTTPS first**: a bare host name opens with `https://`.
- **DuckDuckGo** is the default search engine. You can change it in Settings.
- **History and bookmarks** are saved in a local SQLite file. You can search,
  delete and clear them.
- **Downloads** are saved to your Downloads folder.
- **Tabs stay loaded** when you switch between them.
- **Themes**: system, light, dark or black, with an accent color choice.
- **Closed tabs**: reopen the last closed tab with Ctrl+Shift+T (20 are kept).
- **Built-in new tab page** at `nexora://newtab` with a search box and a live
  blocked-ads counter.
- **About section** in Settings shows the version, the blocked total and a
  shortcut list.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+T | New tab |
| Ctrl+W | Close tab |
| Ctrl+L | Focus the address bar |
| Ctrl+R | Reload |
| Ctrl+D | Bookmark this page |
| Ctrl+H | History |
| Alt+Left | Back |
| Ctrl+Tab / Ctrl+Page Down | Next tab |
| Ctrl+Shift+Tab / Ctrl+Page Up | Previous tab |
| Ctrl+1 to Ctrl+8 | Select tab by number |
| Ctrl+9 | Select the last tab |
| Ctrl+Shift+T | Reopen the last closed tab |

## Build from source

You need Rust 1.92 or newer and these system libraries (Arch names):

```
sudo pacman -S gtk4 libadwaita webkitgtk-6.0
```

Then build and run:

```
cargo build --release
./target/release/nexora
```

For development:

```
cargo run
cargo clippy
cargo test
```

## Install on Ubuntu and other distros (Flatpak)

The Flatpak carries its own GTK4, libadwaita and WebKitGTK, so it runs on
older Linux versions and other distros. You need Flatpak on the machine.

1. Install Flatpak and add Flathub (Ubuntu example):

   ```
   sudo apt install flatpak
   flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
   ```

   On other distros, use the package manager to install `flatpak`, then run
the same `flatpak remote-add` command.

2. Install the runtime and the bundle:

   ```
   flatpak install -y flathub org.gnome.Platform//51
   flatpak install -y ./nexora.flatpak
   ```

3. Start NEXORA from your app menu, or with:

   ```
   flatpak run io.github.dev0anish.Nexora
   ```

After a log out and log in, NEXORA also shows in the app menu.

## Install from the .deb (Ubuntu 24.04 or newer)

The `.deb` file is small and uses the GTK4, libadwaita and WebKitGTK libraries
that Ubuntu already has. It needs GTK 4.14 or newer, libadwaita 1.5 or newer
and WebKitGTK 6.0. This is true for Ubuntu 24.04 and newer, Linux Mint 22 and
newer, and Debian 13 and newer.

```
sudo apt install ./nexora_0.1.1_amd64.deb
```

Start NEXORA from your app menu, or run `nexora` in a terminal. To remove it:

```
sudo apt remove nexora
```

## Build the Flatpak and bundle

The Flatpak manifest is `io.github.dev0anish.Nexora.yml`. It uses the GNOME
runtime and the Rust SDK extension. Crates are vendored in `vendor/` so the
build needs no network.

```
flatpak-builder --user --install --force-clean build-dir io.github.dev0anish.Nexora.yml
flatpak build-bundle ~/.local/share/flatpak/repo nexora.flatpak io.github.dev0anish.Nexora master
```

## Saved state

- All settings (theme, accent, search engine, ad blocker, history and
  privacy switches) are saved in the data file and applied again on start.
- Window size and open tabs are saved when a normal window closes and are
  opened again on the next start. Private windows save nothing.

## Data location

All local data is in `~/.local/share/io.github.dev0anish.Nexora/` for a normal
build. The Flatpak keeps its data in
`~/.var/app/io.github.dev0anish.Nexora/data/io.github.dev0anish.Nexora/`. On first
start the Flatpak copies the data from the normal build folder. To import it
again, delete the Flatpak data folder and start the app.

- `data.db` — bookmarks, history and settings (SQLite)
- `adblock/rules.json` — compiled ad block rules, refreshed every 7 days
- `filters/` — WebKit content filters

Data from the older `io.github.anish94dev.Nexora` and `io.github.anishb.Nexora` app ids (both the normal build
and the Flatpak) is copied here on first start. Data from the older
`io.github.anishb.Browser` folder is also copied.

## Project layout

```
src/main.rs      app entry, actions, CSS, home page scheme
src/window.rs    window, top bars, tabs, shortcuts and dialogs
src/tab.rs       WebKit web view setup
src/privacy.rs   sessions, cookies, content filters, ad counter
src/adblock.rs   filter list download and rule compile
src/storage.rs   SQLite storage
src/address.rs   address parsing and search engines
src/home.rs      new tab page
src/theme.rs     light, dark and black themes plus accent color
src/filters.json small fallback filter list
```
