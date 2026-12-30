// Turn typed text into a URL or a search.

/// Search engines: display name and query URL prefix.
pub const ENGINES: &[(&str, &str)] = &[
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave", "https://search.brave.com/search?q="),
    ("Startpage", "https://www.startpage.com/sp/search?query="),
    ("Ecosia", "https://www.ecosia.org/search?q="),
];

pub const DEFAULT_ENGINE: &str = "DuckDuckGo";

/// Convert the address bar text into a URL to load.
pub fn to_url_or_search(input: &str, engine: &str) -> String {
    let text = input.trim();
    if text.is_empty() {
        return "about:blank".to_string();
    }

    // Already has a known scheme, such as https:, about:, file:.
    if let Some((scheme, _)) = text.split_once(':') {
        let known = [
            "http",
            "https",
            "about",
            "file",
            "view-source",
            "data",
            "ftp",
            "mailto",
        ];
        let scheme = scheme.to_ascii_lowercase();
        if known.contains(&scheme.as_str()) {
            return text.to_string();
        }
    }

    // A single word with a dot, or localhost, looks like a host. Try HTTPS first.
    if !text.chars().any(char::is_whitespace) {
        let host = text.split('/').next().unwrap_or(text);
        let host = host.split(':').next().unwrap_or(host);
        let looks_like_host = host.eq_ignore_ascii_case("localhost")
            || (host.contains('.') && !host.starts_with('.') && !host.ends_with('.'));
        if looks_like_host {
            return format!("https://{text}");
        }
    }

    search_url(text, engine)
}

/// Clean a typed start page address. Empty text gives an empty string, which
/// means the built-in new tab page. Text without a scheme gets https://.
pub fn to_start_url(input: &str) -> String {
    let text = input.trim();
    if text.is_empty() {
        return String::new();
    }
    if text.contains("://") || text.starts_with("about:") {
        return text.to_string();
    }
    format!("https://{text}")
}

/// Build a search URL for the named engine. Unknown names fall back to DuckDuckGo.
pub fn search_url(query: &str, engine: &str) -> String {
    let prefix = ENGINES
        .iter()
        .find(|(name, _)| *name == engine)
        .map(|(_, prefix)| *prefix)
        .unwrap_or("https://duckduckgo.com/?q=");
    format!("{prefix}{}", percent_encode(query))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_https_for_hosts() {
        assert_eq!(to_url_or_search("example.com", DEFAULT_ENGINE), "https://example.com");
        assert_eq!(to_url_or_search("localhost:8080", DEFAULT_ENGINE), "https://localhost:8080");
    }

    #[test]
    fn keeps_explicit_scheme() {
        assert_eq!(to_url_or_search("http://example.com", DEFAULT_ENGINE), "http://example.com");
        assert_eq!(to_url_or_search("about:blank", DEFAULT_ENGINE), "about:blank");
    }

    #[test]
    fn builds_start_urls() {
        assert_eq!(to_start_url("  "), "");
        assert_eq!(to_start_url("example.com"), "https://example.com");
        assert_eq!(to_start_url("http://example.com"), "http://example.com");
        assert_eq!(to_start_url("about:blank"), "about:blank");
    }

    #[test]
    fn searches_plain_text() {
        assert_eq!(
            to_url_or_search("rust gtk", DEFAULT_ENGINE),
            "https://duckduckgo.com/?q=rust+gtk"
        );
        assert_eq!(
            to_url_or_search("rust", "Brave"),
            "https://search.brave.com/search?q=rust"
        );
    }
}
