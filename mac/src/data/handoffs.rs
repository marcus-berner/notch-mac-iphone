//! Handoff blurbs, files hooks/handoff.py writes. Port of notch/handoffs.py.
//! Copying one moves its file to handoffs/used, so nothing is ever lost.
use super::areas::Config;
use super::claude::Again;
use super::clock::{Local, unix};
use super::files::{self, Read, Store, f, s};
use serde_json::json;
use std::fs;
use std::io::{self, Write};

#[derive(Clone, Debug, PartialEq)]
pub struct Blurb {
    pub id: String,
    pub area: String,
    pub title: String,
    pub text: String,
    pub t: f64,
}

/// Waiting blurbs, oldest first.
pub fn read(store: &Store, cfg: &Config, now: f64) -> Result<Vec<Blurb>, Again> {
    let mut out = Vec::new();
    for p in files::list(&store.at("handoffs")) {
        let d = match files::read(&p) {
            Read::Json(d) => d,
            Read::Broken if files::age(&p, now).is_some_and(|a| a < 5.0) => return Err(Again),
            _ => continue,
        };
        let g = |k| s(&d, k).to_string();
        if cfg.has(s(&d, "area")) && !s(&d, "text").is_empty() {
            out.push(Blurb { id: files::stem(&p), area: g("area"), title: g("title"), text: g("text"), t: f(&d, "t") });
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(out)
}

fn log(store: &Store, what: &str, id: &str) -> io::Result<()> {
    let line = json!({"t": unix(), "what": what, "id": id});
    let path = store.at("handoffs").join("used").join("used.log");
    writeln!(fs::OpenOptions::new().append(true).create(true).open(path)?, "{line}")
}

/// Copied, so it leaves the card. The file moves to used.
pub fn take(store: &Store, id: &str) -> io::Result<()> {
    store.may_write()?;
    let dir = store.at("handoffs");
    fs::create_dir_all(dir.join("used"))?;
    fs::rename(dir.join(format!("{id}.json")), dir.join("used").join(format!("{id}.json")))?;
    log(store, "used", id)
}

pub fn undo(store: &Store, id: &str) -> io::Result<()> {
    store.may_write()?;
    let dir = store.at("handoffs");
    fs::rename(dir.join("used").join(format!("{id}.json")), dir.join(format!("{id}.json")))?;
    log(store, "undo", id)
}

/// Put a copied blurb back. The same text as a used one returns to the card, other
/// text that starts with /start <area> is saved as new. "" when nothing fits.
pub fn paste_back(store: &Store, cfg: &Config, text: &str) -> io::Result<String> {
    store.may_write()?;
    let plain = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let want = plain(text);
    let dir = store.at("handoffs");
    if want.is_empty() {
        return Ok(String::new());
    }
    for p in files::list(&dir.join("used")).iter().rev() {
        let Some(d) = files::json(p).filter(|d| plain(s(d, "text")) == want) else { continue };
        fs::rename(p, dir.join(p.file_name().unwrap_or_default()))?;
        log(store, "pasted back", &files::stem(p))?;
        return Ok(format!("Back on the card, {}, {}", cfg.name_of(s(&d, "area")), s(&d, "title")));
    }
    let rows: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut first = rows[0].split_whitespace().map(str::to_lowercase);
    let area = match (first.next(), first.next()) {
        (Some(a), Some(b)) if a == "/start" && cfg.has(&b) => b,
        _ => return Ok(String::new()),
    };
    let title: String = rows.get(1).unwrap_or(&"Handoff").chars().take(60).collect();
    let now = Local::now();
    let ((y, mo, d), (h, mi)) = (now.date().ymd(), now.hm());
    let id = format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{:02}-{}", now.0.rem_euclid(60), std::process::id());
    let body = json!({"id": id, "area": area, "title": title, "text": text.trim_matches('\n'), "t": unix()});
    fs::create_dir_all(dir.join("used"))?;
    files::save(&dir.join(format!("{id}.json")), body.to_string().as_bytes())?;
    log(store, "pasted new", &id)?;
    Ok(format!("Saved as new, {}, {title}", cfg.name_of(&area)))
}
