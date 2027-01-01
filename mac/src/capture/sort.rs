//! Sorts a dumped line into the right list. Claude Haiku does it on his own plan, about
//! 2 seconds, on a thread. The word rules take over when it is slow, off or makes no
//! sense. Port of notch/capture/sort.py.
use super::filing::Book;
use super::parse::{Found, Kind, Plan, rules, tidy};
use crate::data::clock::Date;
use serde_json::Value;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(25);
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn prompt(raw: &str, book: &Book, today: Date) -> String {
    let one = |(k, w): &(String, Vec<String>)| format!("- {k}: {}", w[..w.len().min(10)].join(", "));
    let areas: Vec<String> = book.words.iter().map(one).collect();
    format!(
        r#"Sort one line typed into a quick capture box. Today is {} {}.

Kinds
- now: a small thing to do today or in the next few hours
- task: bigger open work, more than one sitting, or due weeks away
- reminder: something to be told about on a set date (give the date)
- free: someday, when bored or free, learning, exploring, no urgency
- idea: a thought or idea, not a to do
- log: something that already happened

Rules
- A small action tied to a date (check in, follow up, call, email on a day) is a reminder, not a task.
- A task is only for work that takes more than one sitting, like a deck, a guide or a module.
- Someday, when free, when bored, one day, eventually, after exams: always free, even if it sounds like an idea.
- No date and doable today in under an hour: now.

Areas, pick the best one by these words
{}

Answer with one JSON object and nothing else.
{{"kind": "...", "area": "...", "text": "the line in his own words, tidied, without the date words", "date": "YYYY-MM-DD or null"}}

Line: {}"#,
        DAYS[today.weekday() as usize],
        today.iso(),
        areas.join("\n"),
        raw.trim()
    )
}

/// What Haiku said, "" when anything went wrong.
pub fn haiku(prompt: &str) -> String {
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    if set("NOTCH_SORTER").is_some_and(|v| v.eq_ignore_ascii_case("off")) {
        return String::new();
    }
    // an app that starts by itself on a Mac does not get the PATH of his terminal
    let near = [crate::sys::home().join(".local/bin/claude"), "/opt/homebrew/bin/claude".into(), "/usr/local/bin/claude".into()];
    let exe = near.into_iter().find(|p| p.exists()).unwrap_or_else(|| "claude".into());
    let model = set("NOTCH_SORT_MODEL").unwrap_or_else(|| "claude-haiku-5-5".into());
    let child = Command::new(exe)
        .args(["-p", "--model", &model, "--tools", "", "--no-session-persistence", "--output-format", "text"])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return String::new() };
    let (Some(mut to), Some(mut from)) = (child.stdin.take(), child.stdout.take()) else { return String::new() };
    let _ = to.write_all(prompt.as_bytes());
    drop(to); // the end of the question
    let (tx, rx) = channel();
    crate::threads::spawn("haiku", move || {
        let mut said = vec![];
        let _ = from.read_to_end(&mut said);
        let _ = tx.send(said);
    });
    let said = rx.recv_timeout(LIMIT);
    if said.is_err() {
        let _ = child.kill();
    }
    match (said, child.wait()) {
        (Ok(s), Ok(end)) if end.success() => String::from_utf8_lossy(&s).trim().into(),
        _ => String::new(),
    }
}

/// Haiku's json as a plan, None when it makes no sense.
fn read(answer: &str, raw: &str, book: &Book, today: Date) -> Option<Plan> {
    let v: Value = serde_json::from_str(answer.get(answer.find('{')?..=answer.rfind('}')?)?).ok()?;
    let word = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim();
    let kind = match word("kind").to_lowercase().as_str() {
        "now" => Kind::Now,
        "task" => Kind::Task,
        "reminder" => Kind::Reminder,
        "free" => Kind::Free,
        "idea" => Kind::Idea,
        "log" => Kind::Log,
        _ => return None,
    };
    let text = Some(tidy(word("text"))).filter(|t| !t.is_empty())?;
    // his own area words win, Haiku picks only when none fit
    let guess = rules(raw, book, today);
    let picked = Some(word("area").to_lowercase()).filter(|a| book.words.iter().any(|(k, _)| k == a));
    let area = guess.area.or(picked);
    let due = Date::parse(word("date")).filter(|d| *d >= today);
    let (due, time) = match kind {
        Kind::Reminder => (due.or(guess.due).or(Some(today.plus(1))), guess.time),
        Kind::Task => (due, None),
        _ => (None, None),
    };
    let found = if area.is_some() { Found::Guessed } else { Found::No };
    Some(Plan { kind, text, area, found, due, time, dump: true })
}

/// Haiku first, the word rules when it gives nothing usable.
pub fn sort(raw: &str, book: &Book, today: Date, ask: impl Fn(&str) -> String) -> Plan {
    read(&ask(&prompt(raw, book, today)), raw, book, today).unwrap_or_else(|| rules(raw, book, today))
}
