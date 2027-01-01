//! What a plan will write in his notes, and the writing itself. Every write reads the
//! file again first and changes ONE line, so other programs that edit the same file
//! lose nothing. Port of notch/capture/brain.py.
use super::parse::{Found, Kind, Plan, day, pull_area, tag};
use crate::data::areas::Config;
use crate::data::clock::Date;
use crate::data::files::{self, s};
use fancy_regex::Regex;
use std::collections::HashSet;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

const NOTE: &str = "## Log\nOne line at a time from any terminal. Add only, never rewrite. Say 'log this', the log skill writes here.\n\n## Done today\n\n## What changed\n\n## To do\n\n## Thoughts\n";

/// One line that was written, so it can be taken back.
#[derive(Clone, Debug, PartialEq)]
pub struct Filed {
    pub path: PathBuf,
    pub line: String,
}

/// Where everything goes, from capture_config.json. Never changes while running.
#[derive(Debug, Default)]
pub struct Book {
    pub words: Vec<(String, Vec<String>)>, // the areas in the order of the file, with their words
    pub tags: Vec<(String, Regex)>,        // finds an area he typed
    pub home: String,                      // the area when none fits
    cfg: Config,
    source: String,
    iso: bool, // 2026-12-06 in tasks and reminders
    after_log: String,
    tasks: PathBuf,
    reminders: PathBuf,
    short: PathBuf,
    free: PathBuf,
    daily: PathBuf,
}

impl Book {
    pub fn new(cfg: &Config, brain: &Path) -> Book {
        let or = |k: &str, d: &str| Some(s(&cfg.raw, k)).filter(|v| !v.is_empty()).unwrap_or(d).to_string();
        let at = |kind, default| brain.join(cfg.notes_file(kind, default));
        let words = cfg.area_words();
        Book {
            tags: words.iter().map(|(k, _)| (k.clone(), tag(k))).collect(),
            words,
            home: or("default_area", "life"),
            cfg: cfg.clone(),
            iso: crate::mine::iso(&cfg.raw),
            source: or("source_tag", "source launcher"),
            after_log: or("log_suffix", ""),
            tasks: at("tasks", "Tasks.md"),
            reminders: at("reminders", "Reminders.md"),
            short: at("short_term", "Short term.md"),
            free: at("when_free", "When free.md"),
            daily: at("daily_dir", "Daily"),
        }
    }

    fn section(&self, area: &str) -> String {
        self.cfg.areas.iter().find(|a| a.key == area).map(|a| a.section.clone()).unwrap_or_default()
    }

    /// "work" when he typed it, "work?" when it is a guess.
    pub fn chip(&self, p: &Plan) -> String {
        let a = p.area.as_ref().unwrap_or(&self.home);
        if p.found == Found::Typed { a.clone() } else { format!("{a}?") }
    }

    /// The line it will write, and where. Touches no file.
    pub fn render(&self, p: &Plan, today: Date) -> (String, String) {
        let area = p.area.as_ref().unwrap_or(&self.home);
        let time = |before: &str| p.time.as_ref().map(|t| format!("{before}{t}")).unwrap_or_default();
        let (text, source, short) = (&p.text, &self.source, today.month_day());
        match p.kind {
            Kind::Task => {
                let on = |d: Date| if self.iso { d.iso() } else { format!("due {}", day(d)) };
                let due = p.due.map(|d| format!("{}{}, ", on(d), time(" "))).unwrap_or_default();
                let place = format!("{}, {}", files::name(&self.tasks), title(&self.section(area)));
                (format!("- [ ] {text} ({area}, {due}{source} {short})"), place)
            }
            Kind::Reminder => {
                let on = p.due.unwrap_or(today.plus(1)).iso();
                let line = if self.iso {
                    format!("- [ ] {text}{} ({on})", time(" at "))
                } else {
                    format!("- [ ] {on} | {text}{} | {area}, added from the launcher {short}", time(" at "))
                };
                (line, files::name(&self.reminders))
            }
            Kind::Now => (format!("- [ ] {} | {text} | {area}", today.iso()), "Short term".into()),
            Kind::Free => (format!("- [ ] {text} ({area}, {source} {short})"), "When free".into()),
            Kind::Log => (format!("- {}, {text}{}", self.cfg.name_of(area), self.after_log), "Today's note, Log".into()),
            Kind::Idea => {
                let mut c = text.chars();
                let small: String = c.next().into_iter().flat_map(char::to_lowercase).chain(c).collect();
                (format!("- Maybe, {small}"), "Today's note, Thoughts".into())
            }
            Kind::Nothing => Default::default(),
        }
    }

    /// Writes the line. Gives what to tell him, and the line for undo.
    pub fn file(&self, p: &Plan, today: Date) -> Result<(String, Filed), String> {
        if p.text.is_empty() {
            return Err("Nothing to file yet".into());
        }
        let (line, _) = self.render(p, today);
        let some: String = p.text.chars().take(40).collect();
        let (path, done, said) = match p.kind {
            Kind::Task => {
                let area = p.area.as_ref().unwrap_or(&self.home);
                let sec = self.section(area);
                if sec.is_empty() {
                    return Err(format!("Could not file it, no area {area}"));
                }
                (self.tasks.clone(), under(&self.tasks, &sec, &line), format!("Filed to Tasks, {}", title(&sec)))
            }
            Kind::Reminder => {
                let at = p.time.as_ref().map(|t| format!(" {t}")).unwrap_or_default();
                let said = format!("Reminder set, {}{at}", day(p.due.unwrap_or(today.plus(1))));
                (self.reminders.clone(), append(&self.reminders, &line), said)
            }
            Kind::Now => (self.short.clone(), append(&self.short, &line), format!("Short term, {some}")),
            Kind::Free => (self.free.clone(), append(&self.free, &line), format!("When free, {some}")),
            Kind::Log | Kind::Idea => {
                let note = self.daily.join(format!("{}.md", today.iso()));
                let log = p.kind == Kind::Log;
                let (sec, said) = if log { ("## Log", "Logged to today") } else { ("## Thoughts", "Saved to Thoughts") };
                let done = new_note(&note, today).and_then(|()| under(&note, sec, &line));
                (note, done, said.into())
            }
            Kind::Nothing => return Err("Nothing to file".into()),
        };
        done.map_err(|e| format!("Could not file it, {e}"))?;
        Ok((said, Filed { path, line }))
    }

    /// A task made from an email in the inbox. The area comes from its words and the sender.
    pub fn reply_task(&self, who: &str, subject: &str, addr: &str) -> Plan {
        let first = who.split_whitespace().next().unwrap_or("them").trim_matches('"');
        let text = format!("Reply to {first} about {subject}");
        let (area, _, found) = pull_area(&format!("{text} {addr}"), self);
        Plan { kind: Kind::Task, text, area, found, ..Plan::default() }
    }

    /// The open tasks, with their line numbers from 1.
    pub fn open_tasks(&self) -> Vec<Row> {
        let t = files::text(&self.tasks);
        let open = |(i, l): (usize, &str)| {
            let l = l.trim();
            l.starts_with("- [ ]").then(|| Row { path: self.tasks.clone(), number: i + 1, text: l.into() })
        };
        files::lines(&t).enumerate().filter_map(open).collect()
    }
}

/// A line that is in his notes already.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub number: usize,
    pub text: String,
}

/// Today's note, made when it is not there yet.
fn new_note(p: &Path, today: Date) -> io::Result<()> {
    if p.exists() { Ok(()) } else { files::save(p, format!("# {}\n\n{NOTE}", today.iso()).as_bytes()) }
}

fn title(section: &str) -> &str {
    section.trim_start_matches(['#', ' '])
}

/// The words that count when two lines are compared.
fn words(s: &str) -> HashSet<String> {
    const SKIP: [&str; 23] = [
        "the", "a", "an", "and", "or", "to", "for", "of", "with", "on", "in", "at", "my", "me", "up", "set", "get",
        "about", "by", "from", "is", "it", "do",
    ];
    let low = s.to_lowercase();
    let all = low.split(|c: char| !c.is_ascii_alphanumeric());
    all.filter(|w| w.len() > 1 && !SKIP.contains(w)).map(String::from).collect()
}

/// An open task that says nearly the same as this new one.
pub fn duplicate<'a>(p: &Plan, open: &'a [Row]) -> Option<&'a Row> {
    let mine = words(&p.text);
    if p.kind != Kind::Task || mine.len() < 2 {
        return None;
    }
    let mut best = (None, 0);
    for t in open {
        let l = &t.text[5..];
        // without the "(area, due ...)" at the end
        let body = l.strip_suffix(')').and_then(|b| b.split_once('(')).map_or(l, |(b, _)| b);
        let n = mine.intersection(&words(body)).count();
        if n * 5 >= mine.len() * 3 && n > best.1 {
            best = (Some(t), n);
        }
    }
    best.0
}

// ---- one line in, one line out ---------------------------------------------
/// The file as lines that keep their own ends, so the others stay byte for byte.
struct Page {
    rows: Vec<String>,
    end: &'static str,
}

impl Page {
    fn read(p: &Path) -> io::Result<Page> {
        let bad = |_| io::Error::new(ErrorKind::InvalidData, "not plain text");
        let t = String::from_utf8(std::fs::read(p)?).map_err(bad)?;
        let end = if t.contains("\r\n") { "\r\n" } else { "\n" };
        let mut rows: Vec<String> = t.split_inclusive('\n').map(String::from).collect();
        if let Some(l) = rows.last_mut().filter(|l| !l.ends_with('\n')) {
            l.push_str(end);
        }
        Ok(Page { rows, end })
    }
    fn put(&mut self, at: usize, line: &str) {
        self.rows.insert(at, format!("{line}{}", self.end));
    }
    fn save(self, p: &Path) -> io::Result<()> {
        files::save(p, self.rows.concat().as_bytes())
    }
}

/// Add the line after the last filled line under a heading.
fn under(p: &Path, heading: &str, line: &str) -> io::Result<()> {
    let mut f = Page::read(p)?;
    let Some(top) = f.rows.iter().position(|l| l.trim() == heading) else {
        for l in ["", heading, line] {
            f.put(f.rows.len(), l);
        }
        return f.save(p);
    };
    let mut last = top;
    for (i, l) in f.rows.iter().enumerate().skip(top + 1) {
        if l.starts_with("## ") || l.starts_with("# ") {
            break;
        }
        if !matches!(l.trim(), "" | "-") {
            last = i;
        }
    }
    f.put(last + 1, line);
    f.save(p)
}

/// Add the line at the end. The file may not be there yet.
fn append(p: &Path, line: &str) -> io::Result<()> {
    let mut f = match Page::read(p) {
        Err(e) if e.kind() == ErrorKind::NotFound => Page { rows: vec![], end: "\n" },
        f => f?,
    };
    while f.rows.last().is_some_and(|l| l.trim().is_empty()) {
        f.rows.pop();
    }
    f.put(f.rows.len(), line);
    f.save(p)
}

/// Take a filed line out again. False when it is not there word for word any more.
pub fn take_back(it: &Filed) -> io::Result<bool> {
    let mut f = Page::read(&it.path)?;
    let same = |l: &String| l.trim_end_matches(['\r', '\n']) == it.line;
    let Some(i) = f.rows.iter().rposition(same) else { return Ok(false) };
    f.rows.remove(i);
    f.save(&it.path).map(|()| true)
}
