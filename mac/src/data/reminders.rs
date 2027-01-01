//! Reminders and tasks from the Brain. Port of notch/reminders.py.
//! A write changes one line only: the file is read again right before, the whole
//! line must still be there, and every other byte stays as it was.
use super::areas::Config;
use super::clock::Date;
use super::files::{self, lines};
use fancy_regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const AHEAD: i64 = 7; // days in Coming up

static REM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^- \[( |x|X)\] (\d{4}-\d{2}-\d{2}) \| ([^|]*?)\s*(?:\||$)").unwrap());
// "- [ ] what (2026-12-06)", the plain form
static PLAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^- \[( |x|X)\] (.+?) \((?:[^()]*,\s*)?(\d{4}-\d{2}-\d{2})\)\s*$").unwrap());
static DAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?<!\d)\d{4}-\d{2}-\d{2}(?!\d)").unwrap());
static DUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\bdue (?:(?:mon|tue|wed|thu|fri|sat|sun)[a-z]* )?",
        r"(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]* (\d{1,2})\b"
    ))
    .unwrap()
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    Reminders,
    Tasks,
    Now, // the Short term list
    Free,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub file: File,
    pub line: String,
    pub date: Option<Date>,
    pub what: String,
    pub area: String,
    pub ctx: String,
    pub since: String, // "from yesterday" on a short term line that rolled over
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lists {
    pub today: Vec<Item>,
    pub past: Vec<Item>,
    pub coming: Vec<Item>,
    pub tasks: Vec<Item>,
    pub now: Vec<Item>,
    pub free: Vec<Item>,
    pub count: usize, // the badge, everything due that is not done
}

/// "what (area, due ...)" into what and the last bracket group.
pub fn tail_group(line: &str) -> (&str, &str) {
    let s = line.trim_end();
    if s.ends_with(')') {
        let mut depth = 0;
        for (i, c) in s.char_indices().rev() {
            match c {
                ')' => depth += 1,
                '(' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return (s[..i].trim_end(), &s[i + 1..s.len() - 1]);
            }
        }
    }
    (s, "")
}

fn month(s: &str) -> u32 {
    let low = s.to_lowercase();
    super::clock::MONTHS.iter().position(|m| m.to_lowercase() == low).map_or(0, |i| i as u32 + 1)
}

/// First "due Mon Dec 6" in the text, in the year closest to today, else the first 2026-12-06.
pub fn due_date(group: &str, today: Date) -> Option<Date> {
    let Some(c) = DUE.captures(group).ok()? else { return Date::parse(DAY.find(group).ok()??.as_str()) };
    Date::nearest(month(c.get(1)?.as_str()), c.get(2)?.as_str().parse().ok()?, today)
}

/// The parts of "- [ ] 2026-12-06 | what | context" or of the plain form: done, date, what, context.
fn dated(line: &str) -> Option<(bool, Date, &str, &str)> {
    let Some(c) = REM.captures(line).ok()? else {
        let c = PLAIN.captures(line).ok()??;
        return Some((c.get(1)?.as_str() != " ", Date::parse(c.get(3)?.as_str())?, c.get(2)?.as_str().trim(), ""));
    };
    let what = c.get(3)?.as_str().trim();
    let ctx = line.splitn(3, '|').nth(2).unwrap_or("").trim();
    (!what.is_empty()).then_some((c.get(1)?.as_str() != " ", Date::parse(c.get(2)?.as_str())?, what, ctx))
}

fn item(file: File, line: &str, date: Option<Date>, what: &str) -> Item {
    Item {
        file,
        line: line.into(),
        date,
        what: what.into(),
        area: String::new(),
        ctx: String::new(),
        since: String::new(),
        done: false,
    }
}

fn open_tasks(text: &str, file: File) -> impl Iterator<Item = Item> {
    lines(text).filter_map(move |line| {
        let body = line.strip_prefix("- [ ] ").filter(|b| !b.is_empty())?;
        let (what, group) = tail_group(body);
        let area = group.split(',').next().unwrap_or("").trim().to_lowercase();
        Some(Item { area, ctx: group.into(), ..item(file, line, None, what) })
    })
}

pub fn collect(
    rem: &str,
    tasks: &str,
    short: &str,
    free: &str,
    today: Date,
    hidden: &HashSet<String>,
) -> Lists {
    let mut out = Lists::default();
    for line in lines(rem) {
        let Some((done, d, what, ctx)) = dated(line) else { continue };
        let it = Item { ctx: ctx.into(), done, ..item(File::Reminders, line, Some(d), what) };
        if d == today {
            // shown ticked or not, the morning recap ticks them after it emails them
            if !hidden.contains(line) {
                out.today.push(it);
            }
        } else if !done && d < today {
            out.past.push(it);
        } else if !done && d <= today.plus(AHEAD) {
            out.coming.push(it);
        }
    }
    for mut it in open_tasks(tasks, File::Tasks) {
        it.date = due_date(&it.ctx, today).filter(|d| *d <= today);
        if it.date.is_some() {
            out.tasks.push(it);
        }
    }
    for line in lines(short) {
        let Some((false, d, what, area)) = dated(line) else { continue };
        let since = match today.0 - d.0 {
            ..=0 => String::new(),
            1 => "from yesterday".into(),
            _ => format!("from {}", d.month_day()),
        };
        out.now.push(Item { area: area.to_lowercase(), since, ..item(File::Now, line, Some(d), what) });
    }
    out.free = open_tasks(free, File::Free).collect();
    for list in [&mut out.past, &mut out.coming, &mut out.tasks, &mut out.now] {
        list.sort_by_key(|i| i.date);
    }
    out.count = out.today.iter().filter(|i| !i.done).count() + out.past.len() + out.tasks.len() + out.now.len();
    out
}

pub fn ticked(line: &str) -> String {
    line.replacen("- [ ]", "- [x]", 1)
}

/// Open again, dated tomorrow. Reopens a line the recap already ticked.
pub fn snoozed(line: &str, today: Date) -> String {
    match line.get(..16) {
        Some(head) if dated(&format!("{head} | x")).is_some() => format!("- [ ] {}{}", today.plus(1).iso(), &line[16..]),
        _ if dated(line).is_some() => last_day(line, today).replacen("- [x]", "- [ ]", 1).replacen("- [X]", "- [ ]", 1),
        _ => line.into(),
    }
}

/// Swaps the last 2026-12-06 in a line for tomorrow.
fn last_day(line: &str, today: Date) -> String {
    let Some(m) = DAY.find_iter(line).flatten().last() else { return line.into() };
    format!("{}{}{}", &line[..m.start()], today.plus(1).iso(), &line[m.end()..])
}

/// Swaps the last "due Sun Dec 6" in a task for tomorrow, same style.
pub fn snoozed_task(line: &str, today: Date) -> String {
    let Some(m) = DUE.find_iter(line).flatten().last() else { return last_day(line, today) };
    let t = today.plus(1);
    format!("{}due {} {}{}", &line[..m.start()], t.day_name(), t.month_day(), &line[m.end()..])
}

/// Replace one exact line. An error means it is not there any more.
pub fn swap_line(path: &Path, old: &str, new: &str) -> io::Result<()> {
    let bad = |m| io::Error::new(io::ErrorKind::InvalidData, m);
    let text = String::from_utf8(fs::read(path)?).map_err(|_| bad("not plain text"))?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut rows: Vec<&str> = text.split(nl).collect();
    let i = rows.iter().position(|l| *l == old).ok_or(bad("the line changed"))?;
    rows[i] = new;
    files::save(path, rows.join(nl).as_bytes())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Tick,
    Snooze,
}

/// The four note files, the list of hidden lines, and the last change for Undo.
pub struct Notes {
    pub reminders: PathBuf,
    pub tasks: PathBuf,
    pub short: PathBuf,
    pub free: PathBuf,
    pub hidden: PathBuf,
    /// Off until the switch. The Brain is never written by a test run.
    pub write: bool,
    last: Option<(File, String, Option<String>)>, // file, old line, new line or None for a hide
}

impl Notes {
    pub fn new(cfg: &Config, brain: &Path, hidden: PathBuf) -> Notes {
        let at = |kind, default| brain.join(cfg.notes_file(kind, default));
        Notes {
            reminders: at("reminders", "Reminders.md"),
            tasks: at("tasks", "Tasks.md"),
            short: at("short_term", "Short term.md"),
            free: at("when_free", "When free.md"),
            hidden,
            write: false,
            last: None,
        }
    }

    fn path(&self, f: File) -> &Path {
        match f {
            File::Reminders => &self.reminders,
            File::Tasks => &self.tasks,
            File::Now => &self.short,
            File::Free => &self.free,
        }
    }

    fn hidden_lines(&self) -> Map<String, Value> {
        files::json(&self.hidden).and_then(|v| v.as_object().cloned()).unwrap_or_default()
    }

    fn save_hidden(&self, mut h: Map<String, Value>, today: Date) -> io::Result<()> {
        h.retain(|_, v| v.as_str().is_some_and(|d| d >= today.iso().as_str())); // old days drop off
        files::save(&self.hidden, Value::Object(h).to_string().as_bytes())
    }

    /// An error when a file is there but shut, someone is writing it. The old lists stay then.
    pub fn read(&self, today: Date) -> io::Result<Lists> {
        let iso = today.iso();
        let hidden = self.hidden_lines().into_iter().filter(|(_, v)| v == &iso).map(|(k, _)| k).collect();
        let t = |p: &Path| match fs::read(p) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            b => Ok(String::from_utf8_lossy(&b.unwrap_or_default()).into_owned()),
        };
        Ok(collect(&t(&self.reminders)?, &t(&self.tasks)?, &t(&self.short)?, &t(&self.free)?, today, &hidden))
    }

    /// Tick or move to tomorrow. Gives the short line for the card, "" when it could not.
    pub fn act(&mut self, what: Act, it: &Item, today: Date) -> String {
        if !self.write {
            return String::new();
        }
        if what == Act::Tick && it.done {
            // the recap ticked it already, so only hide it for today
            let mut h = self.hidden_lines();
            h.insert(it.line.clone(), today.iso().into());
            if self.save_hidden(h, today).is_err() {
                return String::new();
            }
            self.last = Some((it.file, it.line.clone(), None));
            return format!("Done, {}", it.what);
        }
        let (new, word) = match (what, it.file) {
            (Act::Tick, _) => (ticked(&it.line), "Done"),
            (Act::Snooze, File::Reminders | File::Now) => (snoozed(&it.line, today), "Tomorrow"),
            (Act::Snooze, _) => (snoozed_task(&it.line, today), "Tomorrow"),
        };
        if what == Act::Snooze && new == it.line {
            return format!("Already tomorrow, {}", it.what);
        }
        if swap_line(self.path(it.file), &it.line, &new).is_err() {
            return String::new();
        }
        self.last = Some((it.file, it.line.clone(), Some(new)));
        format!("{word}, {}", it.what)
    }

    pub fn undo(&mut self, today: Date) -> String {
        let Some((file, old, new)) = self.last.take().filter(|_| self.write) else { return String::new() };
        let done = match new {
            Some(new) => swap_line(self.path(file), &new, &old),
            None => {
                let mut h = self.hidden_lines();
                h.remove(&old);
                self.save_hidden(h, today)
            }
        };
        if done.is_ok() { "Undone".into() } else { String::new() }
    }

    /// A prompt a fresh chat can act on, for the Start button.
    pub fn starter_prompt(&self, it: &Item, area: &str, done_script: &str) -> String {
        let head = if area.is_empty() {
            "No area matched, pick the right one from the Brain.".to_string()
        } else {
            let name = if area.len() <= 3 { area.to_uppercase() } else { super::areas::default_name(area) };
            format!("{name} area. Load it like /start {area}, skip the brief and go straight to this.")
        };
        let mut l = vec![
            head,
            String::new(),
            "Help me get this reminder from my notch done.".into(),
            format!("Reminder, {}", it.what),
            format!("Due {}", it.date.map(Date::iso).unwrap_or_default()),
        ];
        if !it.ctx.is_empty() {
            l.push(format!("Context, {}", it.ctx));
        }
        let short: String = it.what.replace('"', "").chars().take(80).collect();
        l.extend([
            format!("Brain line in 01 Brain/{}", files::name(self.path(it.file))),
            it.line.clone(),
            String::new(),
            "Do the work, or draft what I need to send (I send it myself). Ask only what you must.".into(),
            "Leave the reminder open. It stays in the notch until I tick it there, or until I show you".into(),
            "a screenshot that it is done. Then close it with".into(),
            format!("{} -I \"{done_script}\" \"{short}\"", if cfg!(windows) { "python" } else { "python3" }),
        ]);
        l.join("\n")
    }
}

/// The task's own area when it names one, else a guess from its words.
pub fn item_area<'a>(it: &'a Item, cfg: &'a Config) -> &'a str {
    if cfg.has(&it.area) { &it.area } else { cfg.guess(&format!("{} {}", it.what, it.ctx)) }
}

#[cfg(test)]
mod plain_form {
    use super::*;

    #[test]
    fn the_plain_form_shows_moves_and_ticks() {
        let day = |s| Date::parse(s).unwrap();
        let today = day("2026-12-31");
        let rem = "- [ ] Call the bank (2026-12-31)\n- [ ] Pay rent at 5 pm (2027-01-02)\n- [ ] no date\n- [x] old (2026-12-01)\n";
        let tasks = "## School\n- [ ] Read ch 2 (School, 2026-12-30)\n- [ ] Later (School, 2027-02-01)\n- [ ] Mail Al (School, due Wed Dec 30)\n";
        let l = collect(rem, tasks, "", "", today, &HashSet::new());
        let whats = |v: &[Item]| v.iter().map(|i| i.what.clone()).collect::<Vec<_>>();
        assert_eq!((whats(&l.today), whats(&l.coming)), (vec!["Call the bank".to_string()], vec!["Pay rent at 5 pm".to_string()]));
        assert_eq!((whats(&l.tasks), l.past.len(), l.count), (vec!["Read ch 2".to_string(), "Mail Al".to_string()], 0, 3));
        assert_eq!(snoozed("- [ ] Call the bank (2026-12-31)", today), "- [ ] Call the bank (2027-01-01)");
        assert_eq!(snoozed_task("- [ ] Read (School, 2026-12-30, via notch Dec 1)", today), "- [ ] Read (School, 2027-01-01, via notch Dec 1)");
    }
}
