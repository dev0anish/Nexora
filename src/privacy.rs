// Cookies, sessions and content filters.

use gtk::glib;
use std::cell::{Cell, RefCell};
use std::sync::Once;

use crate::adblock;

/// Small built-in filter list, used only until the Brave lists are ready.
const FALLBACK_FILTERS: &str = include_str!("filters.json");

thread_local! {
    static CONTENT_MANAGER: webkit::UserContentManager = webkit::UserContentManager::new();
    static CURRENT_FILTER: RefCell<Option<webkit::UserContentFilter>> = const { RefCell::new(None) };
    static FILTER_ADDED: Cell<bool> = const { Cell::new(false) };
    static ADBLOCK_ENABLED: Cell<bool> = const { Cell::new(true) };
    static COUNTER_SETUP: Cell<bool> = const { Cell::new(false) };
}

/// Watches pages for ad and tracker elements hidden by the content blocker
/// and reports how many were newly found, so the UI can show a live total.
const AD_COUNT_JS: &str = r#"(function () {
  if (window.top !== window) return;
  if (!window.webkit || !window.webkit.messageHandlers || !window.webkit.messageHandlers.browserAds) return;
  var AD_HOST = /(doubleclick|googlesyndication|googleadservices|google-analytics|googletagmanager|googletagservices|adservice|adsystem|adnxs|adsrvr|taboola|outbrain|criteo|pubmatic|rubiconproject|openx|zedo|casalemedia|moatads|scorecardresearch|quantserve|amazon-adsystem|adform|flashtalking|sharethrough|teads|smartadserver|yieldmo|spotx|adroll|bidswitch|liadm|agkn|bluekai|demdex|everesttech|krxd|mathtag|omtrdc|2o7.net|hotjar|mixpanel|segment.io|fullstory|clarity.ms|advertising.com|adcolony|applovin|chartboost|inmobi|unityads|vungle|adjust.com|branch.io|kochava|tune.com)/i;
  var AD_SELECTOR = [
    '[id*="google_ads"]',
    '[id*="ad-container"]',
    '[id*="ad_wrapper"]',
    '[class*="ad-banner"]',
    '[class*="ad-slot"]',
    '[class*="ad-container"]',
    '[class*="advertisement"]',
    '[class*="adsbygoogle"]',
    '[class*="sponsored"]',
    '[data-testid*="ad-"]',
    'iframe[src*="doubleclick"]',
    'iframe[src*="googlesyndication"]',
    'iframe[src*="adservice"]',
    'ins.adsbygoogle'
  ].join(',');
  var seen = new WeakSet();
  var pending = 0;
  function flush() {
    if (!pending) return;
    var n = pending;
    pending = 0;
    try { window.webkit.messageHandlers.browserAds.postMessage(String(n)); } catch (e) {}
  }
  function scanNode(el) {
    if (!el || el.nodeType !== 1 || seen.has(el)) return;
    var hit = false;
    var tag = el.tagName;
    if (tag === 'IFRAME' || tag === 'SCRIPT' || tag === 'IMG' || tag === 'INS' || tag === 'EMBED' || tag === 'OBJECT' || tag === 'LINK') {
      var src = el.getAttribute('src') || el.getAttribute('data-src') || el.getAttribute('href') || '';
      if (src && AD_HOST.test(src)) hit = true;
    }
    if (!hit && el.matches && el.matches(AD_SELECTOR)) hit = true;
    if (hit) { seen.add(el); pending += 1; }
  }
  function scanTree(root) {
    if (!root || root.nodeType !== 1) return;
    scanNode(root);
    if (root.querySelectorAll) {
      root.querySelectorAll('iframe,script,img,ins,embed,object,link').forEach(scanNode);
      root.querySelectorAll(AD_SELECTOR).forEach(scanNode);
    }
  }
  function start() {
    scanTree(document.documentElement);
    flush();
    var observer = new MutationObserver(function (mutations) {
      for (var i = 0; i < mutations.length; i++) {
        var m = mutations[i];
        if (m.type === 'attributes') { scanNode(m.target); continue; }
        for (var j = 0; j < m.addedNodes.length; j++) {
          if (m.addedNodes[j].nodeType === 1) scanTree(m.addedNodes[j]);
        }
      }
      if (pending) flush();
    });
    if (document.documentElement) {
      observer.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['src', 'data-src', 'class', 'id'] });
    }
    setInterval(flush, 1500);
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, { once: true });
  } else {
    start();
  }
})();
"#;

/// Whether the ad blocker is currently switched on.
pub fn is_adblock_enabled() -> bool {
    ADBLOCK_ENABLED.with(|e| e.get())
}

/// Install the page script that reports blocked ad elements. The callback
/// receives the number of newly detected ads, only while blocking is on.
pub fn setup_blocked_counter<F: Fn(u64) + 'static>(on_blocked: F) {
    let manager = content_manager();
    let already = COUNTER_SETUP.with(|s| s.replace(true));
    if already {
        return;
    }
    manager.register_script_message_handler("browserAds", None);
    manager.connect_script_message_received(Some("browserAds"), move |_manager, value| {
        if !is_adblock_enabled() {
            return;
        }
        let count: u64 = value.to_str().trim().parse().unwrap_or(0);
        if count > 0 {
            on_blocked(count);
        }
    });
    let script = webkit::UserScript::new(
        AD_COUNT_JS,
        webkit::UserContentInjectedFrames::TopFrame,
        webkit::UserScriptInjectionTime::End,
        &[],
        &[],
    );
    manager.add_script(&script);
}

static SETUP: Once = Once::new();

/// The shared web view helper that holds content filters (ads and trackers).
pub fn content_manager() -> webkit::UserContentManager {
    CONTENT_MANAGER.with(|m| m.clone())
}

/// The shared session for normal windows. It keeps cookies and cache on disk.
pub fn default_session() -> webkit::NetworkSession {
    let session = webkit::NetworkSession::default().expect("default WebKit network session");
    apply_rules(&session);
    session
}

/// A fresh session for a private window. Its data stays in memory only.
pub fn new_private_session() -> webkit::NetworkSession {
    let session = webkit::NetworkSession::new_ephemeral();
    apply_rules(&session);
    session
}

fn apply_rules(session: &webkit::NetworkSession) {
    // Block third-party cookies: accept only cookies from the page's own site.
    if let Some(cookies) = session.cookie_manager() {
        cookies.set_accept_policy(webkit::CookieAcceptPolicy::NoThirdParty);
    }
    // Turn on WebKit's tracking prevention (Intelligent Tracking Prevention).
    session.set_itp_enabled(true);
}

/// Load ad filters once at startup. Use cached Brave rules if present,
/// else the built-in fallback, and refresh old lists in the background.
pub fn setup_adblock(enabled: bool) {
    ADBLOCK_ENABLED.with(|e| e.set(enabled));
    SETUP.call_once(|| {
        let manager = content_manager();
        let cached = adblock::cached_rules();
        let fresh = cached
            .as_ref()
            .is_some_and(|(_, age)| adblock::is_fresh(*age));

        match cached {
            Some((json, _)) => install_json(&manager, "brave-lists", &json),
            None => install_json(&manager, "fallback", FALLBACK_FILTERS),
        }

        if fresh {
            return;
        }
        std::thread::spawn(move || {
            match adblock::download_and_compile() {
                Ok(json) => {
                    if let Err(err) = adblock::save_rules(&json) {
                        eprintln!("adblock cache error: {err}");
                    }
                    glib::MainContext::default().invoke(move || {
                        let manager = content_manager();
                        install_json(&manager, "brave-lists", &json);
                    });
                }
                Err(err) => eprintln!("adblock update failed: {err}"),
            }
        });
    });
}

/// Turn the ad blocker on or off right away, for all windows.
pub fn set_adblock_enabled(enabled: bool) {
    ADBLOCK_ENABLED.with(|e| e.set(enabled));
    let manager = content_manager();
    CURRENT_FILTER.with(|c| {
        let Some(filter) = c.borrow().as_ref().cloned() else {
            return;
        };
        if enabled {
            let added = FILTER_ADDED.with(|a| a.replace(true));
            if !added {
                manager.add_filter(&filter);
            }
        } else {
            let was_added = FILTER_ADDED.with(|a| a.replace(false));
            if was_added
                && let Some(id) = filter.identifier()
            {
                manager.remove_filter_by_id(&id);
            }
        }
    });
}

fn install_json(manager: &webkit::UserContentManager, id: &str, json: &str) {
    let dir = crate::data_dir().join("filters");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let store = webkit::UserContentFilterStore::new(&dir.to_string_lossy());
    let bytes = glib::Bytes::from_owned(json.as_bytes().to_vec());
    let manager = manager.clone();
    let id = id.to_string();

    glib::spawn_future_local(async move {
        match store.save_future(&id, &bytes).await {
            Ok(filter) => {
                let old = CURRENT_FILTER.with(|c| c.replace(Some(filter.clone())));
                if let Some(old) = old
                    && let Some(old_id) = old.identifier()
                {
                    manager.remove_filter_by_id(&old_id);
                }
                FILTER_ADDED.with(|a| a.set(false));
                if ADBLOCK_ENABLED.with(|e| e.get()) {
                    manager.add_filter(&filter);
                    FILTER_ADDED.with(|a| a.set(true));
                }
            }
            Err(err) => eprintln!("content filter error: {err}"),
        }
    });
}
