//! Turns one typed line into a plan: what kind of entry, which area, which date.
//! No files touched. Port of notch/capture/parse.py and the word rules of sort.py.
//!
//!   task finish the paper tue      a task, due Tuesday
//!   remind call the bank fri 10am  a reminder on Friday
//!   log sent the memo              a line in today's note
//!   idea a fixed address           "Maybe, ..." in today's note
//!   anything else                  a dump, sorted later by Haiku
use super::filing::Book;
use crate::data::areas::has_word;
use crate::data::clock::Date;
use fancy_regex::{Captures, Regex};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Task,
    Reminder,
    Log,
    Idea,
    Now,
    Free,
    #[default]
    Nothing, // an empty line
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Task => "Task",
            Kind::Reminder => "Reminder",
            Kind::Log => "Log",
            Kind::Idea => "Idea",
            Kind::Now => "Short term",
            Kind::Free => "When free",
            Kind::Nothing => "",
        }
    }
    fn typed(word: &str) -> Option<Kind> {
        Some(match word.to_lowercase().as_str() {
            "task" | "t" | "todo" => Kind::Task,
            "remind" | "r" | "reminder" => Kind::Reminder,
            "log" | "l" => Kind::Log,
            "idea" | "i" | "maybe" => Kind::Idea,
            "now" => Kind::Now,
            "free" | "bored" => Kind::Free,
            _ => return None,
        })
    }
}

/// How the area was found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Found {
    Typed,
    Guessed,
    #[default]
    No,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    pub text: String, // what is left once the date and the area are taken out
    pub area: Option<String>,
    pub found: Found,
    pub due: Option<Date>,
    pub time: Option<String>, // "10 am", "3:30 pm"
    pub dump: bool,           // no kind word typed, the sorter picks
}

/// "Tue Dec 8", the date style of his notes.
pub fn day(d: Date) -> String {
    format!("{} {}", d.day_name(), d.month_day())
}

fn rule(p: &str) -> Regex {
    Regex::new(&format!("(?i){p}")).expect("a pattern of ours")
}
macro_rules! rules {
    ($($name:ident = $p:expr;)*) => {
        $(static $name: LazyLock<Regex> = LazyLock::new(|| rule($p));)*
    };
}

const MONTH: &str = "jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec|sept|january|february|march|april|june|july|august|september|october|november|december";
const WEEKDAY: &str = "monday|mon|tuesday|tue|tues|wednesday|wed|thursday|thu|thur|thurs|friday|fri|saturday|sat|sunday|sun";

rules! {
    IN_DAYS = r"\bin (\d{1,2}) (day|days|week|weeks)\b";
    MONTH_DAY = &format!(r"\b({MONTH})\.? (\d{{1,2}})(?:st|nd|rd|th)?\b");
    DAY_MONTH = &format!(r"\b(\d{{1,2}})(?:st|nd|rd|th)? ({MONTH})\b");
    SLASH = r"\b(\d{1,2})/(\d{1,2})\b";
    NEXT_WEEK = r"\bnext week\b";
    NEAR = r"\b(today|tonight|tmrw|tomorrow|tmr)\b";
    ON_DAY = &format!(r"\b(?:next )?({WEEKDAY})\b");
    DANGLING = r"\b(on|by|due|for)\s*$";
    CLOCK = r"\b(?:at )?(\d{1,2}):(\d{2}) ?(am|pm|a\.m\.|p\.m\.)?\b";
    HOUR = r"\b(?:at )?(\d{1,2}) ?(am|pm|a\.m\.|p\.m\.)\b";

    FREE = r"\b(someday|some day|when (?:i'?m )?(?:free|bored)|eventually|one day|at some point|after exams|learn|explore|look into|watch|read up|try out|would be cool)\b";
    IDEA = r"^(?:idea|what if|maybe|could|thought|it would be)\b";
    LOG = r"^(?:sent|did|done|finished|met|called|talked|had|went|got|booked|paid|submitted)\b";
    REMIND = r"\b(?:remind|reminder|don'?t forget)\b";
    ME_TO = r"^\s*(?:me\s+)?(?:to\s+)?";
}

fn find<'t>(r: &Regex, s: &'t str) -> Option<Captures<'t>> {
    r.captures(s).ok().flatten()
}
fn has(r: &Regex, s: &str) -> bool {
    r.is_match(s).unwrap_or(false)
}
fn part(c: &Captures, i: usize) -> String {
    c.get(i).map_or_else(String::new, |m| m.as_str().to_lowercase())
}
fn number(c: &Captures, i: usize) -> u32 {
    part(c, i).parse().unwrap_or(99)
}
/// The line without what was matched.
fn without(s: &str, c: &Captures) -> String {
    let m = c.get(0).expect("the whole match");
    format!("{}{}", &s[..m.start()], &s[m.end()..])
}

/// The coming one, never today.
fn next(today: Date, weekday: i64) -> Date {
    today.plus((weekday - today.weekday() - 1).rem_euclid(7) + 1)
}

/// "jan 10" typed in December means next year.
fn near_year(today: Date, m: u32, d: u32) -> Option<Date> {
    let y = today.ymd().0;
    let this = Date::new(y, m, d)?;
    if this < today.plus(-30) { Date::new(y + 1, m, d) } else { Some(this) }
}

/// Which three letter word of the list this one starts with.
fn place(list: &str, word: &str) -> i64 {
    list.split(' ').position(|w| word.starts_with(w)).map_or(-1, |i| i as i64)
}
fn month(word: &str) -> u32 {
    (place("jan feb mar apr may jun jul aug sep oct nov dec", word) + 1) as u32
}

pub fn pull_date(s: &str, today: Date) -> (Option<Date>, String) {
    type Read = fn(&Captures, Date) -> Option<Date>;
    let rules: [(&Regex, Read); 7] = [
        (&IN_DAYS, |c, t| {
            let days = if part(c, 2).starts_with("week") { 7 } else { 1 };
            Some(t.plus(number(c, 1) as i64 * days))
        }),
        (&MONTH_DAY, |c, t| near_year(t, month(&part(c, 1)), number(c, 2))),
        (&DAY_MONTH, |c, t| near_year(t, month(&part(c, 2)), number(c, 1))),
        (&SLASH, |c, t| near_year(t, number(c, 1), number(c, 2))),
        (&NEXT_WEEK, |_, t| Some(next(t, 0))),
        (&NEAR, |c, t| Some(if ["today", "tonight"].contains(&part(c, 1).as_str()) { t } else { t.plus(1) })),
        (&ON_DAY, |c, t| Some(next(t, place("mon tue wed thu fri sat sun", &part(c, 1))))),
    ];
    for (r, read) in rules {
        if let Some(c) = find(r, s)
            && let Some(d) = read(&c, today)
        {
            let left = without(s, &c);
            return (Some(d), DANGLING.replace(left.trim_end(), "").into());
        }
    }
    (None, s.into())
}

fn clock(h: u32, m: u32, half: &str) -> Option<String> {
    let half = half.replace('.', "");
    let (h, half) = match half.as_str() {
        "" if h <= 23 => ((h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }),
        "am" | "pm" if (1..=12).contains(&h) => (h, half.as_str()),
        _ => return None,
    };
    match m {
        0 => Some(format!("{h} {half}")),
        1..=59 => Some(format!("{h}:{m:02} {half}")),
        _ => None,
    }
}

pub fn pull_time(s: &str) -> (Option<String>, String) {
    type Read = fn(&Captures) -> Option<String>;
    let rules: [(&Regex, Read); 2] = [
        (&CLOCK, |c| clock(number(c, 1), number(c, 2), &part(c, 3))),
        (&HOUR, |c| clock(number(c, 1), 0, &part(c, 2))),
    ];
    for (r, read) in rules {
        if let Some(c) = find(r, s)
            && let Some(t) = read(&c)
        {
            return (Some(t), without(s, &c));
        }
    }
    (None, s.into())
}

/// An area typed as #work anywhere, or as a plain word at either end of the line, wins.
/// "fix the ai prompt" keeps its words. Else the area whose words fit best.
pub fn pull_area(s: &str, book: &Book) -> (Option<String>, String, Found) {
    for (name, tag) in &book.tags {
        let Some(c) = find(tag, s) else { continue };
        let m = c.get(0).expect("the whole match");
        let after = s[m.end()..].trim_matches(|c: char| c.is_whitespace() || ",.".contains(c));
        if s[..m.start()].trim().is_empty() || after.is_empty() || m.as_str().trim_start().starts_with('#') {
            return (Some(name.clone()), without(s, &c), Found::Typed);
        }
    }
    let low = s.to_lowercase();
    let mut best = (None, 0);
    for (name, words) in &book.words {
        let n = words.iter().filter(|w| has_word(&low, w)).count();
        if n > best.1 {
            best = (Some(name.clone()), n);
        }
    }
    let found = if best.0.is_some() { Found::Guessed } else { Found::No };
    (best.0, s.into(), found)
}

/// The pattern that finds an area typed as a word of its own.
pub fn tag(name: &str) -> Regex {
    rule(&format!(r"(?:^|\s)#?{}(?=\s|$|[,.])", fancy_regex::escape(name)))
}

pub fn tidy(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut c = s.trim_matches([' ', ',', '.', '-']).chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

pub fn parse(line: &str, book: &Book, today: Date) -> Plan {
    let raw = line.trim();
    if raw.is_empty() {
        return Plan::default();
    }
    let (first, rest) = raw.split_once(' ').unwrap_or((raw, ""));
    let Some(kind) = Kind::typed(first) else { return rules(raw, book, today) };
    let mut p = Plan { kind, ..Plan::default() };
    let mut rest = rest.to_string();
    if matches!(kind, Kind::Task | Kind::Reminder) {
        (p.time, rest) = pull_time(&rest);
        (p.due, rest) = pull_date(&rest, today);
    }
    (p.area, rest, p.found) = pull_area(&rest, book);
    p.text = tidy(&rest);
    if kind == Kind::Reminder {
        p.due = p.due.or(Some(today.plus(1)));
    }
    p
}

/// The best guess for a dump from its words alone. Shown while he types, and used
/// when Haiku is slow, off or makes no sense.
pub fn rules(raw: &str, book: &Book, today: Date) -> Plan {
    let text = raw.trim();
    let (time, rest) = pull_time(text);
    let (due, rest) = pull_date(&rest, today);
    let kind = if due.is_some() || has(&REMIND, text) {
        Kind::Reminder
    } else if has(&IDEA, text) {
        Kind::Idea
    } else if has(&LOG, text) {
        Kind::Log
    } else if has(&FREE, text) {
        Kind::Free
    } else {
        Kind::Now
    };
    let mut p = Plan { kind, dump: true, ..Plan::default() };
    let mut rest = if kind == Kind::Reminder {
        (p.time, p.due) = (time, due.or(Some(today.plus(1))));
        ME_TO.replace(&REMIND.replace_all(&rest, ""), "").into_owned()
    } else {
        text.to_string()
    };
    (p.area, rest, p.found) = pull_area(&rest, book);
    p.text = tidy(&rest);
    p
}
