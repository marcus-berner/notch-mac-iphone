//! His areas, from the "areas" block of capture_config.json. Port of notch/areas.py.
use super::files::{json, s};
use fancy_regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

const PALETTE: [&str; 12] = [
    "#0A84FF", "#30D158", "#FF9F0A", "#BF5AF2", "#FF375F", "#64D2FF", "#FFD60A", "#66D4CF", "#FF6482", "#AC8E68",
    "#5E5CE6", "#FF453A",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub key: String,
    pub name: String,
    pub color: String,
    pub letter: String,
    pub section: String,
    pub words: Vec<String>,
}

/// capture_config.json, read once at the start like the Python notch does.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub raw: Value,
    pub areas: Vec<Area>,
}

impl Config {
    /// Words that help dictation spell his names. His own hint wins, else the area names.
    pub fn spelling(&self) -> String {
        match self.raw.get("dictation_hint").and_then(Value::as_str).filter(|h| !h.is_empty()) {
            Some(h) => h.into(),
            None => self.areas.iter().map(|a| a.name.as_str()).chain(["Claude", "VS Code"]).collect::<Vec<_>>().join(", ") + ".",
        }
    }

    pub fn load(path: &std::path::Path) -> Config {
        Config::from(json(path).unwrap_or_default())
    }

    pub fn from(raw: Value) -> Config {
        let areas = areas(&raw);
        Config { raw, areas }
    }

    /// A folder or file path from the config, None when it is not set.
    pub fn path(&self, key: &str) -> Option<PathBuf> {
        let p = s(&self.raw, key);
        if p.is_empty() { None } else { Some(expand(p)) }
    }

    /// File name for tasks or reminders from the "files" block.
    pub fn notes_file(&self, kind: &str, default: &str) -> String {
        let n = self.raw.get("files").map_or("", |f| s(f, kind));
        if n.is_empty() { default } else { n }.to_string()
    }

    pub fn has(&self, key: &str) -> bool {
        self.areas.iter().any(|a| a.key == key)
    }

    pub fn name_of(&self, key: &str) -> String {
        self.areas.iter().find(|a| a.key == key).map_or_else(|| default_name(key), |a| a.name.clone())
    }

    /// Words per area in the order the file lists them, the first match wins.
    pub fn area_words(&self) -> Vec<(String, Vec<String>)> {
        keys(&self.raw)
            .into_iter()
            .filter_map(|k| self.areas.iter().find(|a| a.key == k).map(|a| (k, a.words.clone())))
            .collect()
    }

    /// Window title rules, bad entries skipped.
    pub fn title_rules(&self) -> Vec<(String, String)> {
        let list = self.raw.get("title_rules").and_then(Value::as_array);
        list.into_iter()
            .flatten()
            .filter_map(|r| match r.as_array().map(Vec::as_slice) {
                Some([a, b]) => Some((a.as_str()?.to_string(), b.as_str()?.to_lowercase())),
                _ => None,
            })
            .filter(|(_, k)| self.has(k))
            .collect()
    }

    /// Best area for a line of text, "" when nothing matches.
    pub fn guess(&self, text: &str) -> &str {
        let low = text.to_lowercase();
        for a in &self.areas {
            let own = [a.key.clone(), a.name.to_lowercase()];
            if own.iter().chain(&a.words).any(|w| !w.is_empty() && has_word(&low, w)) {
                return &a.key;
            }
        }
        ""
    }
}

/// A pattern that finds this word on its own, not inside a longer one.
pub fn word_rule(w: &str) -> Option<Regex> {
    Regex::new(&format!(r"\b{}\b", fancy_regex::escape(w))).ok()
}

pub fn has_word(low: &str, w: &str) -> bool {
    // most words are not in the text at all, only build a pattern for the ones that are
    low.contains(w) && word_rule(w).is_some_and(|r| r.is_match(low).unwrap_or(false))
}

fn expand(p: &str) -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let mut out = match p.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => home + rest,
        _ => p.to_string(),
    };
    for (k, v) in std::env::vars() {
        for form in [format!("%{k}%"), format!("${{{k}}}")] {
            if out.contains(&form) {
                out = out.replace(&form, &v);
            }
        }
    }
    out.into()
}

fn title_case(k: &str) -> String {
    let mut up = true;
    k.chars()
        .map(|c| {
            let r = if up { c.to_uppercase().to_string() } else { c.to_lowercase().to_string() };
            up = !c.is_alphabetic();
            r
        })
        .collect()
}

pub fn default_name(key: &str) -> String {
    let k = key.replace(['_', '-'], " ");
    let k = k.trim();
    if k.chars().count() <= 2 { k.to_uppercase() } else { title_case(k) }
}

fn keys(raw: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in raw.get("areas").and_then(Value::as_object).into_iter().flat_map(|m| m.keys()) {
        let k = k.trim().to_lowercase();
        if !k.is_empty() && !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}

fn areas(raw: &Value) -> Vec<Area> {
    let all = keys(raw);
    let mut order: Vec<String> = Vec::new();
    for k in strings(raw.get("area_order")).into_iter().chain(all.clone()) {
        if all.contains(&k) && !order.contains(&k) {
            order.push(k);
        }
    }
    let none = Value::Null;
    let spec = |k: &str| {
        let m = raw.get("areas").and_then(Value::as_object);
        m.and_then(|m| m.iter().rfind(|(n, _)| n.trim().to_lowercase() == k)).map_or(&none, |(_, v)| v)
    };
    let or = |v: &str, d: String| if v.is_empty() { d } else { v.to_string() };
    let names: Vec<String> = order.iter().map(|k| or(s(spec(k), "name"), default_name(k))).collect();
    let first = |n: &str| n.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let mut firsts: HashMap<String, u32> = HashMap::new();
    for n in &names {
        *firsts.entry(first(n)).or_default() += 1;
    }
    let taken: Vec<String> = order.iter().map(|k| s(spec(k), "color").to_uppercase()).collect();
    let mut free: Vec<&str> = PALETTE.into_iter().filter(|c| !taken.contains(&c.to_string())).collect();
    if free.is_empty() {
        free = PALETTE.to_vec();
    }
    let mut out = Vec::new();
    for (i, (k, name)) in order.iter().zip(&names).enumerate() {
        let sp = spec(k);
        let color = or(s(sp, "color"), String::new());
        let color = if !color.is_empty() {
            color
        } else if free.is_empty() {
            PALETTE[i % PALETTE.len()].to_string()
        } else {
            free.remove(0).to_string()
        };
        let second = name.chars().nth(1).filter(|_| firsts[&first(name)] > 1);
        let letter = first(name) + &second.map(|c| c.to_lowercase().to_string()).unwrap_or_default();
        let words =
            strings(sp.get("words")).iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
        out.push(Area {
            key: k.clone(),
            name: name.clone(),
            color,
            letter: or(s(sp, "letter"), letter),
            section: or(s(sp, "section"), format!("## {name}")),
            words,
        });
    }
    out
}
