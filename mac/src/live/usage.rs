//! Session and week percent from the same place /usage reads, with the logins of the
//! Claude accounts on this PC. All go to accounts.json, the main one also to
//! session.json like the hook does. The file reader shows them.
use super::http;
use crate::data::clock::unix;
use crate::data::files::{self, Store, s};
use crate::data::claude::epoch;
use crate::mine::ACCOUNTS;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The name of each account and where its Claude Code lives.
pub fn logins() -> Vec<(String, PathBuf)> {
    let home = crate::sys::home();
    ACCOUNTS.iter().map(|(name, dir)| (name.to_string(), home.join(dir))).collect()
}

const EVERY: u64 = 180;
const MOST: u64 = 1800; // longest wait after repeated errors

/// What session.json gets, None when there is no percent in the answer.
pub fn parse(body: &[u8], now: f64) -> Option<Value> {
    let d: Value = serde_json::from_slice(body).ok()?;
    let five = &d["five_hour"];
    let pct = five["utilization"].as_f64()?;
    let week = &d["seven_day"];
    let (reset, week_reset) = (epoch(&five["resets_at"]), epoch(&week["resets_at"]));
    Some(json!({"pct": pct, "reset": reset, "week": week["utilization"].as_f64(), "week_reset": week_reset, "t": now, "src": "usage"}))
}

/// Doubles up to 30 min, or longer when the server asks for it.
pub fn back_off(wait: u64, after: Option<u64>) -> u64 {
    (wait * 2).max(after.unwrap_or(0)).min(MOST)
}

/// accounts.json with a new reading of one account, the other stays as it was.
pub fn with(old: &Value, name: &str, mut new: Value) -> Value {
    new["name"] = name.into();
    let had = |n: &str| old.as_array().into_iter().flatten().find(|a| s(a, "name") == n).cloned();
    ACCOUNTS.iter().filter_map(|(n, _)| if *n == name { Some(new.clone()) } else { had(n) }).collect()
}

/// The key of a login, None when it ran out. Claude Code renews it the next time it runs there.
pub fn key(login: &Value, now: f64) -> Option<&str> {
    let d = &login["claudeAiOauth"];
    let key = s(d, "accessToken");
    // a key with a line break in it would add headers of its own
    let clean = !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic());
    let fresh = d["expiresAt"].as_f64().is_none_or(|t| t / 1000.0 > now);
    (clean && fresh).then_some(key)
}

/// On a Mac Claude Code keeps its login in the Keychain, not in a file. macOS asks once if
/// the notch may read it. With the environment variable NOTCH_USAGE=off it never looks.
fn chain(dir: &std::path::Path) -> Option<Value> {
    if !cfg!(target_os = "macos") || std::env::var("NOTCH_USAGE").is_ok_and(|v| v == "off") {
        return None;
    }
    let text = crate::sys::ask("/usr/bin/security", &["find-generic-password", "-s", &service(dir, &crate::sys::home()), "-w"])?;
    serde_json::from_str(&text).ok()
}

/// The name of the login in the Keychain. Another settings folder than .claude has its own.
fn service(dir: &std::path::Path, home: &std::path::Path) -> String {
    const NAME: &str = "Claude Code-credentials";
    if dir == home.join(".claude") {
        return NAME.into();
    }
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(dir.to_string_lossy().as_bytes());
    format!("{NAME}-{}", hash[..4].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Asks for one account and saves the answer. Gives the seconds until the next time.
fn ask(store: &Store, i: usize, dir: &std::path::Path, wait: u64) -> u64 {
    let login = files::json(&dir.join(".credentials.json")).or_else(|| chain(dir)).unwrap_or_default();
    let Some(key) = key(&login, unix()) else { return EVERY }; // no login, or it ran out
    let head = format!("Authorization: Bearer {key}\r\nanthropic-beta: oauth-2025-04-20\r\n");
    match http::get("api.anthropic.com", "/api/oauth/usage", &head).ok() {
        Some(r) if r.status == 200 => {
            if let Some(v) = parse(&r.body, unix())
                && store.may_write().is_ok()
            {
                if i == 0 {
                    let _ = files::save(&store.at("session.json"), v.to_string().as_bytes());
                }
                let at = store.at("accounts.json");
                let all = with(&files::json(&at).unwrap_or_default(), ACCOUNTS[i].0, v);
                let _ = files::save(&at, all.to_string().as_bytes());
            }
            EVERY
        }
        r => back_off(wait, r.and_then(|r| r.retry_after)),
    }
}

pub fn run(store: &Store) {
    let home = crate::sys::home();
    let mut next: Vec<_> = ACCOUNTS.iter().map(|(_, dir)| (home.join(dir), EVERY, Instant::now())).collect();
    loop {
        for (i, (dir, wait, due)) in next.iter_mut().enumerate() {
            if *due <= Instant::now() {
                *wait = ask(store, i, dir, *wait);
                *due = Instant::now() + Duration::from_secs(*wait);
            }
        }
        let first = next.iter().map(|n| n.2).min().unwrap_or_else(Instant::now);
        std::thread::sleep(first.saturating_duration_since(Instant::now()));
    }
}
