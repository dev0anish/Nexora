// Bookmarks, history and settings, stored in one local SQLite file.

use gtk::glib;
use rusqlite::{Connection, params};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::address;

pub struct Bookmark {
    pub id: i64,
    pub title: String,
    pub url: String,
}

pub struct HistoryEntry {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub visited_at: i64,
}

pub struct Storage {
    conn: Connection,
}

/// Copy old data on first start, so history, bookmarks and settings stay
/// after the rename. Also import the data of a normal build into the Flatpak,
/// which uses its own data folder.
fn migrate_old_data(new: &Path) {
    if new.exists() {
        return;
    }
    let home = glib::home_dir();
    let candidates = [
        home.join(".var/app/io.github.anish94dev.Nexora/data/io.github.dev0anish.Nexora"),
        home.join(".local/share/io.github.anish94dev.Nexora"),
        home.join(".var/app/io.github.anishb.Nexora/data/io.github.anishb.Nexora"),
        glib::user_data_dir().join("io.github.anishb.Browser"),
        home.join(".local/share/io.github.anishb.Nexora"),
        home.join(".local/share/io.github.anishb.Browser"),
    ];
    for old in candidates {
        if old != new && old.is_dir() && copy_dir(&old, new).is_ok() {
            return;
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Storage {
    pub fn open() -> Result<Self, Box<dyn std::error::Error>> {
        let dir = crate::data_dir();
        migrate_old_data(&dir);
        std::fs::create_dir_all(&dir)?;
        let conn = Connection::open(dir.join("data.db"))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS bookmarks(
                 id INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 url TEXT NOT NULL UNIQUE,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS history(
                 id INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 url TEXT NOT NULL,
                 visited_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS history_visited_at ON history(visited_at DESC);
             CREATE TABLE IF NOT EXISTS settings(
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );",
        )?;
        Ok(Self { conn })
    }

    // Bookmarks

    pub fn bookmarks(&self) -> Vec<Bookmark> {
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id, title, url FROM bookmarks ORDER BY title COLLATE NOCASE")
        else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |row| {
            Ok(Bookmark {
                id: row.get(0)?,
                title: row.get(1)?,
                url: row.get(2)?,
            })
        });
        match rows {
            Ok(rows) => rows.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn find_bookmark(&self, url: &str) -> Option<Bookmark> {
        self.conn
            .query_row(
                "SELECT id, title, url FROM bookmarks WHERE url = ?1",
                params![url],
                |row| {
                    Ok(Bookmark {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        url: row.get(2)?,
                    })
                },
            )
            .ok()
    }

    pub fn add_bookmark(&self, title: &str, url: &str) {
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO bookmarks(title, url, created_at) VALUES (?1, ?2, ?3)",
            params![title, url, now_unix()],
        );
    }

    pub fn rename_bookmark(&self, id: i64, title: &str) {
        let _ = self.conn.execute(
            "UPDATE bookmarks SET title = ?1 WHERE id = ?2",
            params![title, id],
        );
    }

    pub fn delete_bookmark(&self, id: i64) {
        let _ = self
            .conn
            .execute("DELETE FROM bookmarks WHERE id = ?1", params![id]);
    }

    // History

    pub fn add_history(&self, title: &str, url: &str) {
        let _ = self.conn.execute(
            "INSERT INTO history(title, url, visited_at) VALUES (?1, ?2, ?3)",
            params![title, url, now_unix()],
        );
    }

    pub fn history(&self, query: &str) -> Vec<HistoryEntry> {
        let q = query.trim();
        let pattern = format!(
            "%{}%",
            q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
        );
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, title, url, visited_at FROM history
             WHERE title LIKE ?1 ESCAPE '\\' OR url LIKE ?1 ESCAPE '\\'
             ORDER BY visited_at DESC LIMIT 500",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![pattern], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                title: row.get(1)?,
                url: row.get(2)?,
                visited_at: row.get(3)?,
            })
        });
        match rows {
            Ok(rows) => rows.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn delete_history(&self, id: i64) {
        let _ = self
            .conn
            .execute("DELETE FROM history WHERE id = ?1", params![id]);
    }

    pub fn clear_history(&self) {
        let _ = self.conn.execute("DELETE FROM history", []);
    }

    // Settings

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        let _ = self.conn.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        );
    }

    pub fn search_engine(&self) -> String {
        self.get_setting("search_engine")
            .unwrap_or_else(|| address::DEFAULT_ENGINE.to_string())
    }

    pub fn adblock_enabled(&self) -> bool {
        self.get_setting("adblock_enabled").as_deref() != Some("0")
    }

    pub fn set_adblock_enabled(&self, enabled: bool) {
        self.set_setting("adblock_enabled", if enabled { "1" } else { "0" });
    }

    pub fn theme(&self) -> String {
        self.get_setting("theme")
            .unwrap_or_else(|| "system".to_string())
    }

    pub fn set_theme(&self, theme: &str) {
        self.set_setting("theme", theme);
    }

    pub fn accent(&self) -> String {
        self.get_setting("accent")
            .unwrap_or_else(|| "blue".to_string())
    }

    pub fn set_accent(&self, accent: &str) {
        self.set_setting("accent", accent);
    }

    pub fn tab_bar_autohide(&self) -> bool {
        self.get_setting("tab_bar_autohide").as_deref() == Some("1")
    }

    pub fn compact_address(&self) -> bool {
        self.get_setting("compact_address").as_deref() != Some("0")
    }

    pub fn save_history_enabled(&self) -> bool {
        self.get_setting("save_history").as_deref() != Some("0")
    }

    pub fn confirm_close_multiple(&self) -> bool {
        self.get_setting("confirm_close_multiple").as_deref() == Some("1")
    }

    pub fn bookmarks_bar_enabled(&self) -> bool {
        self.get_setting("bookmarks_bar").as_deref() != Some("0")
    }

    /// Custom start page URL. Empty means the NEXORA new tab page.
    pub fn start_page(&self) -> String {
        self.get_setting("start_page").unwrap_or_default()
    }

    pub fn set_start_page(&self, url: &str) {
        self.set_setting("start_page", url.trim());
    }

    pub fn blocked_total(&self) -> u64 {
        self.get_setting("blocked_total")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    pub fn set_blocked_total(&self, total: u64) {
        self.set_setting("blocked_total", &total.to_string());
    }

    /// Last window size, so a new window opens the same way.
    pub fn window_size(&self) -> (i32, i32) {
        let w = self
            .get_setting("window_width")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1200);
        let h = self
            .get_setting("window_height")
            .and_then(|v| v.parse().ok())
            .unwrap_or(800);
        (w.clamp(480, 10000), h.clamp(320, 10000))
    }

    pub fn set_window_size(&self, width: i32, height: i32) {
        self.set_setting("window_width", &width.to_string());
        self.set_setting("window_height", &height.to_string());
    }

    /// URLs of the tabs that were open when the browser closed.
    pub fn session_tabs(&self) -> Vec<String> {
        self.get_setting("session_tabs")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn set_session_tabs(&self, urls: &[String]) {
        let json = serde_json::to_string(urls).unwrap_or_else(|_| "[]".to_string());
        self.set_setting("session_tabs", &json);
    }
}

impl Drop for Storage {
    /// Fold the write-ahead log into the data file when the browser quits.
    fn drop(&mut self) {
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
    }
}
