//! The file shelf, a list of paths in shelf.json. Port of notch/shelf.py.
//! It never moves, copies or deletes a file, only the list changes.
use super::files::{self, Store, f, s};
use serde_json::{Value, json};
use std::io;
use std::path::{Component, Path, PathBuf};

pub const MAX: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: String,
    pub name: String,
    pub added: f64,
    pub missing: bool,
    pub folder: bool,
}

/// Same file, same key, whatever the slashes, dots and capitals.
fn key(p: &str) -> String {
    let mut out = PathBuf::new();
    for c in Path::new(p).components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn item(path: String, name: String, added: f64) -> Item {
    let meta = std::fs::metadata(&path);
    Item { missing: meta.is_err(), folder: meta.is_ok_and(|m| m.is_dir()), path, name, added }
}

/// Items in the order they were added, with whether each file is still there.
pub fn load(path: &Path) -> Vec<Item> {
    let raw = files::json(path).unwrap_or_default();
    let list = raw.get("items").or(Some(&raw)).and_then(Value::as_array);
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .flatten()
        .filter(|v| !s(v, "path").is_empty() && seen.insert(key(s(v, "path"))))
        .take(MAX)
        .map(|v| {
            let p = s(v, "path");
            let name = if s(v, "name").is_empty() { files::name(Path::new(p)) } else { s(v, "name").into() };
            item(p.into(), name, f(v, "added"))
        })
        .collect()
}

pub fn save(store: &Store, items: &[Item]) -> io::Result<()> {
    store.may_write()?;
    let list: Vec<Value> = items.iter().map(|i| json!({"path": i.path, "name": i.name, "added": i.added})).collect();
    files::save(&store.at("shelf.json"), json!({"items": list}).to_string().as_bytes())
}

/// Puts new files at the end. Gives the short line for the card.
pub fn add(items: &mut Vec<Item>, paths: &[&str], now: f64) -> String {
    let (mut added, mut dup, mut full) = (0, 0, 0);
    for p in paths.iter().filter(|p| !p.is_empty()) {
        let p = Path::new(p).components().collect::<PathBuf>().to_string_lossy().into_owned();
        if items.iter().any(|i| key(&i.path) == key(&p)) {
            dup += 1;
        } else if items.len() >= MAX {
            full += 1;
        } else {
            let name = Some(files::name(Path::new(&p))).filter(|n| !n.is_empty()).unwrap_or(p.clone());
            items.push(item(p, name, now));
            added += 1;
        }
    }
    match (added, dup, full) {
        (0, _, 1..) => format!("Shelf is full, {MAX} max"),
        (0, 1.., 0) => "Already on the shelf".into(),
        (0, 0, 0) => "Nothing to add".into(),
        _ => {
            let a = if added > 1 { format!("{added} on the shelf") } else { "On the shelf".into() };
            if full > 0 { format!("{a}, {full} did not fit") } else { a }
        }
    }
}

/// Only the line on the list goes, never the file.
pub fn remove(items: &mut Vec<Item>, path: &str) {
    items.retain(|i| key(&i.path) != key(path));
}
