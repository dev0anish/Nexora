// Ad and tracker blocking with Brave's filter lists and Brave's adblock engine.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Brave's list set: EasyList, EasyPrivacy, Brave lists and uBlock Origin filters.
const LISTS: &[&str] = &[
    "https://easylist.to/easylist/easylist.txt",
    "https://easylist.to/easylist/easyprivacy.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-social.txt",
    "https://ublockorigin.github.io/uAssets/filters/filters.txt",
    "https://ublockorigin.github.io/uAssets/filters/badware.txt",
    "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
    "https://ublockorigin.github.io/uAssets/filters/resource-abuse.txt",
    "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
];

/// WebKit content blocker rule limit is 50,000. Stay below it.
const MAX_RULES: usize = 45_000;
/// Share of the rule budget kept for element-hiding (cosmetic) rules.
const MAX_COSMETIC_RULES: usize = 8_000;
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

fn cache_dir() -> PathBuf {
    crate::data_dir().join("adblock")
}

/// Cached compiled rules and their age.
pub fn cached_rules() -> Option<(String, Duration)> {
    let path = cache_dir().join("rules.json");
    let json = std::fs::read_to_string(&path).ok()?;
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).unwrap_or_default();
    Some((json, age))
}

pub fn is_fresh(age: Duration) -> bool {
    age < MAX_AGE
}

pub fn save_rules(json: &str) -> Result<(), std::io::Error> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join("rules.json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, dir.join("rules.json"))
}

/// Download the lists on a worker thread and compile them into WebKit content blocker JSON.
pub fn download_and_compile() -> Result<String, String> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .new_agent();
    let mut lists = String::new();
    for url in LISTS {
        let mut resp = agent
            .get(*url)
            .call()
            .map_err(|e| format!("{url}: {e}"))?;
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("{url}: {e}"))?;
        lists.push_str(&body);
        lists.push('\n');
    }
    compile(&lists)
}

/// Convert ABP filter text into WebKit content blocker JSON with Brave's adblock engine.
pub fn compile(lists: &str) -> Result<String, String> {
    let rules = convert(lists)?;
    let rules = cap_rules(rules, MAX_COSMETIC_RULES);
    serde_json::to_string(&rules).map_err(|e| e.to_string())
}

fn convert(lists: &str) -> Result<Vec<adblock::content_blocking::CbRule>, String> {
    use adblock::lists::{FilterSet, ParseOptions};

    // Debug mode keeps the raw rules, which the content blocking conversion needs.
    let mut set = FilterSet::new(true);
    set.add_filter_list(lists.to_string(), ParseOptions::default());
    let (rules, _used) = set
        .into_content_blocking()
        .map_err(|_| "content blocking conversion failed".to_string())?;
    Ok(rules)
}

/// Keep at most `MAX_RULES` rules. Exception rules at the end and a share of
/// element-hiding (cosmetic) rules are always kept.
fn cap_rules(
    mut rules: Vec<adblock::content_blocking::CbRule>,
    max_cosmetic: usize,
) -> Vec<adblock::content_blocking::CbRule> {
    use adblock::content_blocking::CbType;

    if rules.len() <= MAX_RULES {
        return rules;
    }
    let first_exception = rules
        .iter()
        .position(|r| matches!(r.action.typ, CbType::IgnorePreviousRules))
        .unwrap_or(rules.len());
    let tail = rules.split_off(first_exception);
    let budget = MAX_RULES.saturating_sub(tail.len());

    // Split the remaining rules into network rules and cosmetic rules.
    let (mut network, mut cosmetic): (Vec<_>, Vec<_>) = rules
        .into_iter()
        .partition(|r| !matches!(r.action.typ, CbType::CssDisplayNone));
    cosmetic.truncate(max_cosmetic.min(budget));
    let network_budget = budget.saturating_sub(cosmetic.len());
    network.truncate(network_budget);

    network.extend(cosmetic);
    network.extend(tail);
    network
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_basic_rules() {
        let json = compile("||ads.example.com^\n||tracker.example.org^$third-party\n##.ad-banner\n").unwrap();
        let rules: serde_json::Value = serde_json::from_str(&json).unwrap();
        let arr = rules.as_array().unwrap();
        assert!(arr.len() >= 3, "got {json}");
        let first = arr[0]["trigger"]["url-filter"].as_str().unwrap();
        assert!(first.contains(r"ads\.example\.com"), "got {first}");
        assert_eq!(arr[0]["action"]["type"], "block");
    }

    #[test]
    fn caps_rules_but_keeps_exceptions_and_cosmetics() {
        use adblock::content_blocking::{CbAction, CbRule, CbType};

        let block = || CbRule {
            action: CbAction {
                typ: CbType::Block,
                selector: None,
            },
            trigger: Default::default(),
        };
        let cosmetic = || CbRule {
            action: CbAction {
                typ: CbType::CssDisplayNone,
                selector: Some(".ad".to_string()),
            },
            trigger: Default::default(),
        };
        let exception = || CbRule {
            action: CbAction {
                typ: CbType::IgnorePreviousRules,
                selector: None,
            },
            trigger: Default::default(),
        };

        let mut rules: Vec<CbRule> = (0..MAX_RULES + 10).map(|_| block()).collect();
        rules.extend((0..20).map(|_| cosmetic()));
        rules.push(exception());

        let capped = cap_rules(rules, 10);
        assert_eq!(capped.len(), MAX_RULES);
        let count = |typ: CbType| {
            capped
                .iter()
                .filter(|r| r.action.typ == typ)
                .count()
        };
        assert_eq!(count(CbType::CssDisplayNone), 10);
        assert_eq!(count(CbType::IgnorePreviousRules), 1);
        assert_eq!(count(CbType::Block), MAX_RULES - 11);
        assert!(
            capped
                .last()
                .is_some_and(|r| r.action.typ == CbType::IgnorePreviousRules)
        );
    }
}
