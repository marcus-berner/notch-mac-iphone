//! Small helpers for the json and text files the notch shares with Python.
use serde_json::Value;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the notch keeps its files, and whether this run may change them.
#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
    pub write: bool,
}

impl Store {
    /// Every writer asks here first, so a run that only looks can never write.
    pub fn may_write(&self) -> io::Result<()> {
        if self.write { Ok(()) } else { Err(io::Error::new(ErrorKind::PermissionDenied, "this run only looks")) }
    }
    pub fn at(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

pub enum Read {
    Json(Value),
    Missing,
    /// There but not readable json, most likely caught halfway through a write.
    Broken,
}

pub fn read(p: &Path) -> Read {
    match fs::read(p) {
        Ok(b) => serde_json::from_slice(&b).map_or(Read::Broken, Read::Json),
        Err(e) if e.kind() == ErrorKind::NotFound => Read::Missing,
        Err(_) => Read::Broken,
    }
}

pub fn json(p: &Path) -> Option<Value> {
    match read(p) {
        Read::Json(v) => Some(v),
        _ => None,
    }
}

/// Text of a file, "" when it is not there. Bad bytes become a replacement mark.
pub fn text(p: &Path) -> String {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

/// The .json files in a folder, sorted by name.
pub fn list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
        .collect();
    v.sort();
    v
}

pub fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Seconds since a file last changed.
pub fn age(p: &Path, now: f64) -> Option<f64> {
    Some(now - super::clock::since(fs::metadata(p).ok()?.modified().ok()?))
}

/// Writes through a temp file, so a crash never leaves half a file.
pub fn save(p: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".notch-tmp");
    fs::write(&tmp, bytes)?;
    // Windows refuses to replace a file someone has open, so try again briefly
    for _ in 0..19 {
        match fs::rename(&tmp, p) {
            Err(e) if e.kind() == ErrorKind::PermissionDenied => std::thread::sleep(Duration::from_millis(50)),
            done => return done,
        }
    }
    fs::rename(&tmp, p)
}

// ---- reading fields the way the Python code does, a wrong type counts as empty
pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
pub fn f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Lines the way Python's splitlines gives them.
pub fn lines(t: &str) -> impl Iterator<Item = &str> {
    let t = t.strip_prefix('\u{feff}').unwrap_or(t);
    let t = t.strip_suffix("\r\n").or_else(|| t.strip_suffix(['\n', '\r'])).unwrap_or(t);
    let mut rest = Some(t).filter(|t| !t.is_empty());
    std::iter::from_fn(move || {
        let t = rest?;
        match t.find(['\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}']) {
            None => rest.take(),
            Some(i) => {
                let cut = if t[i..].starts_with("\r\n") { 2 } else { t[i..].chars().next().unwrap().len_utf8() };
                rest = Some(&t[i + cut..]);
                Some(&t[..i])
            }
        }
    })
}
