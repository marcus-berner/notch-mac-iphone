//! Today card facts: countdowns, journal, night jobs, newest work files.
//! Port of notch/today.py.
use super::clock::{Date, since};
use super::files::{self, s};
use serde_json::Value;
use std::path::{Path, PathBuf};

const TYPES: [&str; 7] = ["pptx", "docx", "xlsx", "pdf", "md", "html", "mp4"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Today {
    pub countdowns: Vec<(String, i64)>, // what and days left
    pub journal: Option<(bool, bool)>,  // morning and night done, None when no folder is set
    pub night_row: bool, // the night jobs are set up here
    pub night_on: Option<bool>,
    pub files: Vec<PathBuf>,
    pub calendar: Option<PathBuf>, // opens with a click on the next event
}

/// Up to 6 big moments ahead, soonest first, past ones drop off.
pub fn countdowns(cfg: &Value, today: Date) -> Vec<(String, i64)> {
    let list = cfg.get("countdowns").and_then(Value::as_array);
    let mut v: Vec<_> = list
        .into_iter()
        .flatten()
        .filter_map(|c| Some((s(c, "label").to_string(), Date::parse(s(c, "date"))?.0 - today.0)))
        .filter(|(_, d)| *d >= 0)
        .collect();
    v.sort_by_key(|(_, d)| *d);
    v.truncate(6);
    v
}

/// Only looks at file names and headings, never reads the words out.
pub fn journal(dir: &Path, today: Date) -> (bool, bool) {
    let d = today.iso();
    let day = dir.join(format!("{d}.md"));
    let am = day.exists();
    let heading = |l: &str| l.starts_with('#') && l.to_lowercase().contains("pm");
    let pm = dir.join(format!("{d} PM transcript.md")).exists() || (am && files::lines(&files::text(&day)).any(heading));
    (am, pm)
}

/// Newest 3 work files from the last 7 days.
pub fn recent(dir: &Path, now: f64) -> Vec<PathBuf> {
    let (mut found, mut todo) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                if !name.starts_with(['.', '_']) && !name.starts_with("Old") && name != "node_modules" {
                    todo.push(e.path());
                }
                continue;
            }
            let p = e.path();
            let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            if name.starts_with("~$") || name.starts_with('.') || !TYPES.contains(&ext.as_str()) {
                continue;
            }
            // Windows hands the time over with the folder listing, no extra look per file
            if let Some(t) = e.metadata().ok().and_then(|m| m.modified().ok()).filter(|t| since(*t) > now - 7.0 * 86_400.0) {
                found.push((t, p));
            }
        }
    }
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().take(3).map(|(_, p)| p).collect()
}

/// Whether a scheduled task of Windows is switched on. A Mac has none, so None.
pub fn task_on(_name: &str) -> Option<bool> {
    None
}
