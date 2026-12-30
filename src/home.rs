// Built-in new tab (home) page. It shows a search box and live protection
// stats, and is refreshed from Rust when the theme or blocked count changes.

use crate::{AppState, address, theme};

pub const NEW_TAB_URI: &str = "nexora://newtab";

pub fn is_home_uri(uri: &str) -> bool {
    uri.starts_with(NEW_TAB_URI)
}

/// Format a number with thousands separators (12345 -> "12,345").
pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn engine_prefix(engine: &str) -> &'static str {
    address::ENGINES
        .iter()
        .find(|(name, _)| *name == engine)
        .map(|(_, prefix)| *prefix)
        .unwrap_or("https://duckduckgo.com/?q=")
}

fn json_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// JavaScript that updates a live home page after stats, theme or search
/// engine changes.
pub fn state_script(total: u64, mode: &str, accent: &str, engine: &str) -> String {
    format!(
        "window.__browserSetState && window.__browserSetState({total}, {}, {}); window.__browserSetEngine && window.__browserSetEngine({}, {});",
        json_string(mode),
        json_string(accent),
        json_string(engine),
        json_string(engine_prefix(engine))
    )
}

const TEMPLATE: &str = r#"<!DOCTYPE html>
<html lang="en" data-theme="__MODE__">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>New Tab</title>
<style>
:root {
  --accent: __ACCENT_CSS__;
  --accent-fg: __ACCENT_FG__;
  --bg: #fafafb;
  --fg: rgba(0, 0, 6, 0.88);
  --muted: #6b6b73;
  --card: #ffffff;
  --card-border: rgba(0, 0, 6, 0.10);
  --input-bg: #ffffff;
  --input-border: rgba(0, 0, 6, 0.14);
  --shadow: 0 10px 30px rgba(0, 0, 0, 0.06);
}
html[data-theme="dark"] {
  --bg: #222226;
  --fg: #ffffff;
  --muted: #b3b3ba;
  --card: #2e2e32;
  --card-border: rgba(255, 255, 255, 0.10);
  --input-bg: #2e2e32;
  --input-border: rgba(255, 255, 255, 0.14);
  --shadow: 0 10px 30px rgba(0, 0, 0, 0.25);
}
html[data-theme="black"] {
  --bg: #000000;
  --fg: #ffffff;
  --muted: #a8a8b0;
  --card: #0d0d0e;
  --card-border: rgba(255, 255, 255, 0.12);
  --input-bg: #0d0d0e;
  --input-border: rgba(255, 255, 255, 0.16);
  --shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
}
@media (prefers-color-scheme: dark) {
  html[data-theme="system"] {
    --bg: #222226;
    --fg: #ffffff;
    --muted: #b3b3ba;
    --card: #2e2e32;
    --card-border: rgba(255, 255, 255, 0.10);
    --input-bg: #2e2e32;
    --input-border: rgba(255, 255, 255, 0.14);
    --shadow: 0 10px 30px rgba(0, 0, 0, 0.25);
  }
}
* { box-sizing: border-box; }
html, body { min-height: 100%; }
body {
  margin: 0;
  min-height: 100vh;
  background: var(--bg);
  color: var(--fg);
  font-family: system-ui, "Cantarell", "Segoe UI", sans-serif;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: background-color .15s ease, color .15s ease;
}
main { width: min(600px, calc(100% - 48px)); padding: 32px 0; }
.brand { display: flex; align-items: center; justify-content: center; gap: 12px; }
.brand svg { width: 38px; height: 38px; color: var(--accent); }
.brand h1 { font-size: 34px; margin: 0; font-weight: 700; letter-spacing: -0.5px; }
.tagline { text-align: center; color: var(--muted); margin: 10px 0 28px; font-size: 14px; }
.search {
  display: flex;
  align-items: center;
  background: var(--input-bg);
  border: 1.5px solid var(--input-border);
  border-radius: 999px;
  padding: 0 8px 0 18px;
  height: 52px;
  box-shadow: var(--shadow);
  transition: border-color .15s ease, box-shadow .15s ease;
}
.search:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 20%, transparent), var(--shadow);
}
.search svg { flex: none; width: 20px; height: 20px; color: var(--muted); }
.search input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--fg);
  font-size: 16px;
  padding: 0 12px;
  height: 100%;
}
.search input::placeholder { color: var(--muted); }
.search button {
  border: none;
  background: var(--accent);
  color: var(--accent-fg);
  border-radius: 999px;
  height: 38px;
  padding: 0 18px;
  font-size: 14px;
  font-weight: 600;
  cursor: pointer;
}
.search button:hover { filter: brightness(1.08); }
.cards {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
  margin-top: 28px;
}
.card {
  background: var(--card);
  border: 1px solid var(--card-border);
  border-radius: 16px;
  padding: 16px 18px;
  box-shadow: var(--shadow);
  min-width: 0;
}
.card .label {
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: .07em;
  color: var(--muted);
  font-weight: 700;
}
.card .value {
  font-size: 27px;
  font-weight: 700;
  margin-top: 8px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.card .value.small { font-size: 19px; display: flex; align-items: center; gap: 7px; }
@media (max-width: 520px) {
  .cards { grid-template-columns: 1fr; }
}
</style>
</head>
<body>
<main>
  <div class="brand">
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
      <path d="m9 12 2 2 4-4"/>
    </svg>
    <h1>NEXORA</h1>
  </div>
  <p class="tagline">A clean, private start page.</p>
  <form class="search" id="search-form">
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
      <circle cx="11" cy="11" r="7"/>
      <path d="m20 20-3.5-3.5"/>
    </svg>
    <input id="q" type="text" placeholder="Search the web or enter address" autocomplete="off" spellcheck="false" autofocus>
    <button type="submit">Search</button>
  </form>
  <div class="cards">
    <div class="card">
      <div class="label">Ads &amp; trackers blocked</div>
      <div class="value" id="blocked-total">__TOTAL_TEXT__</div>
    </div>
    <div class="card">
      <div class="label">Search engine</div>
      <div class="value small" id="engine-name">__ENGINE_HTML__</div>
    </div>
  </div>
</main>
<script>
(function () {
  var SEARCH = __SEARCH_JS__;
  var input = document.getElementById('q');
  var form = document.getElementById('search-form');
  form.addEventListener('submit', function (e) {
    e.preventDefault();
    var text = input.value.trim();
    if (!text) return;
    if (/^[a-z][a-z0-9+.-]*:/i.test(text)) {
      location.href = text;
    } else if (/^[^\s]+\.[^\s]+$/.test(text) && !/\s/.test(text)) {
      location.href = 'https://' + text;
    } else {
      location.href = SEARCH + encodeURIComponent(text);
    }
  });
  function fmt(n) {
    return Number(n || 0).toLocaleString('en-US');
  }
  window.__browserSetEngine = function (name, prefix) {
    SEARCH = prefix;
    document.getElementById('engine-name').textContent = name;
  };
  window.__browserSetState = function (total, mode, accent) {
    document.documentElement.dataset.theme = mode || 'system';
    document.documentElement.style.setProperty('--accent', accent || '#3584e4');
    document.getElementById('blocked-total').textContent = fmt(total);
  };
  window.__browserSetState(__TOTAL_JS__, __MODE_JS__, __ACCENT_JS__);
  input.focus();
})();
</script>
</body>
</html>
"#;

/// Build the home page HTML for the current settings and blocked count.
pub fn new_tab_html(state: &AppState) -> String {
    let total = state.storage.blocked_total();
    let mode = state.storage.theme();
    let accent_key = state.storage.accent();
    let accent = theme::resolve_accent(&accent_key);
    let accent_fg = theme::accent_foreground(&accent);
    let engine = state.storage.search_engine();
    TEMPLATE
        .replace("__MODE__", &html_escape(&mode))
        .replace("__ACCENT_CSS__", &accent)
        .replace("__ACCENT_FG__", &accent_fg)
        .replace("__TOTAL_TEXT__", &format_count(total))
        .replace("__ENGINE_HTML__", &html_escape(&engine))
        .replace("__SEARCH_JS__", &json_string(engine_prefix(&engine)))
        .replace("__TOTAL_JS__", &total.to_string())
        .replace("__MODE_JS__", &json_string(&mode))
        .replace("__ACCENT_JS__", &json_string(&accent))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_counts_with_separators() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1,000");
        assert_eq!(format_count(1234567), "1,234,567");
    }

    #[test]
    fn recognizes_home_uri() {
        assert!(is_home_uri("nexora://newtab"));
        assert!(is_home_uri("nexora://newtab/"));
        assert!(!is_home_uri("https://example.com"));
    }

    #[test]
    fn state_script_updates_stats_and_engine() {
        let script = state_script(12, "black", "#e01b24", "Google");
        assert!(script.contains("__browserSetState(12, \"black\", \"#e01b24\")"));
        assert!(script.contains("__browserSetEngine(\"Google\", \"https://www.google.com/search?q=\")"));
    }

    #[test]
    fn encodes_engine_prefix() {
        assert_eq!(engine_prefix("Google"), "https://www.google.com/search?q=");
        assert_eq!(engine_prefix("Unknown"), "https://duckduckgo.com/?q=");
    }
}
