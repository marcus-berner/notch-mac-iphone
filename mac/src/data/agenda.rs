//! Next event from the markdown calendar. Port of notch/agenda.py, same patterns.
//! A line it does not understand is skipped, never an error.
use super::clock::{DAY, Date, Local};
use fancy_regex::{Captures, Regex};
use std::sync::LazyLock;

const WEEKDAY: &str = r"(?:mon|tue|wed|thu|fri|sat|sun)[a-z]*\.?,?\s+";
const MONTH: &str = r"(jan|feb|mar|apr|may|jun|jul|aug|sept?|oct|nov|dec)[a-z]*\.?";
const LEAD: &str = r"^(?:[a-z]+,\s+)?(?:(?:around|on|by)\s+)?";
const CLOCK: &str = r"(\d{1,2})(?::(\d{2}))?\s*(am\b|pm\b|a\.m\.|p\.m\.)?";

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a fixed pattern")
}
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"(?i){LEAD}(?:{WEEKDAY})?{MONTH}\s+(\d{{1,2}})(?:st|[nr]d|th)?\b(?:,?\s+(\d{{4}})\b)?"))
});
static ISO: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i){LEAD}(\d{{4}})-(\d{{2}})-(\d{{2}})\b")));
static TIME: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"(?i)^(?:(?:at|from|after|starting)\s+)?{CLOCK}(?:\s*(?:to|until|-|–|—)\s*{CLOCK})?(?![\d:])"))
});
static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)^(?:to|through|until|-|–)\s+(?:{WEEKDAY})?(?:{MONTH}\s+)?\d{{1,2}}\b(?:,?\s+\d{{4}}\b)?"
    ))
});
static ZONE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:[A-Z][a-z]+ time|[A-Z]{2,4}|UTC[+-]?\d*)$"));
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| re(r"(?<=[.!?])\s+(?=[A-Z0-9])"));
static BULLET: LazyLock<Regex> = LazyLock::new(|| re(r"^[-*+]\s+(?:\[[ xX]\]\s+)?"));
static TITLE_END: LazyLock<Regex> = LazyLock::new(|| re(r"\s+\(|,|;|\.\s|\.$"));

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub start: Local, // midnight for an all day event
    pub title: String,
    pub all_day: bool,
    pub end: Option<Local>,
}

type Hm = (u32, u32);

fn group<'a>(c: &Captures<'a>, i: usize) -> Option<&'a str> {
    c.get(i).map(|m| m.as_str())
}
fn drop_range(s: &str) -> &str {
    match RANGE.find(s) {
        Ok(Some(m)) => &s[m.end()..],
        _ => s,
    }
}

fn hour(h: &str, m: Option<&str>, ampm: Option<&str>) -> Option<Hm> {
    let h: u32 = h.parse().ok()?;
    let m: u32 = m.map_or(Some(0), |m| m.parse().ok())?;
    if m > 59 {
        return None;
    }
    match ampm {
        Some(a) if (1..=12).contains(&h) => Some((h % 12 + if is_pm(a) { 12 } else { 0 }, m)),
        Some(_) => None,
        None => (h <= 23).then_some((h, m)),
    }
}
fn is_pm(a: &str) -> bool {
    a.starts_with(['p', 'P'])
}

/// Start, end and the rest, for a time at the start of `s`.
pub fn parse_time(s: &str) -> Option<(Hm, Option<Hm>, &str)> {
    let c = TIME.captures(s).ok()??;
    let g = |i| group(&c, i);
    let (h1, m1, a1, h2, m2, a2) = (g(1)?, g(2), g(3), g(4), g(5), g(6));
    // no am or pm, only a 24 hour clock with minutes counts, never "8 to 10 min"
    if a1.is_none() && a2.is_none() && (m1.is_none() || (h2.is_some() && m2.is_none())) {
        return None;
    }
    let mut start = hour(h1, m1, a1.or(a2))?;
    let end = match h2 {
        Some(h2) => Some(hour(h2, m2, a2.or(a1))?),
        None => None,
    };
    if let (Some(e), None, Some(a2)) = (end, a1, a2)
        && start > e
    {
        start = hour(h1, m1, Some(if is_pm(a2) { "am" } else { "pm" }))?; // "11 to 1 pm" starts at 11 am
    }
    Some((start, end, &s[c.get(0)?.end()..]))
}

/// Short title from the text after the date or time.
fn title(s: &str, after: &[&str]) -> String {
    let s = s.trim().trim_start_matches([',', ':', ';', '-', '–', '—', ' ']).trim();
    let s = drop_range(s).trim_start_matches([',', ':', ';', '-', ' ']).trim();
    for part in std::iter::once(s).chain(after.iter().copied()) {
        let part = part.trim();
        let cut = TITLE_END.find(part).ok().flatten().map_or(part.len(), |m| m.start());
        let t = part[..cut].replace("[[", "").replace("]]", "").replace("**", "");
        let mut t = t.trim_matches([' ', '.', ':', '-']);
        if t.is_empty() || ZONE.is_match(t).unwrap_or(false) {
            continue;
        }
        if let Some((i, _)) = t.char_indices().nth(60) {
            t = &t[..i]; // whole words, the card trims the rest
            t = t.rsplit_once(' ').map_or(t, |(a, _)| a);
        }
        let mut ch = t.chars();
        return ch.next().map(|c| c.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default();
    }
    String::new()
}

/// The date a sentence opens with, and what follows it.
fn date_at(s: &str, today: Date) -> Option<(Date, &str)> {
    if let Ok(Some(c)) = DATE.captures(s) {
        let mon = group(&c, 1)?.to_lowercase();
        let m = super::clock::MONTHS.iter().position(|n| mon.starts_with(&n.to_lowercase()))? as u32 + 1;
        let d: u32 = group(&c, 2)?.parse().ok()?;
        let day = match group(&c, 3) {
            Some(y) => Date::new(y.parse().ok()?, m, d),
            None => Date::nearest(m, d, today),
        };
        return Some((day?, &s[c.get(0)?.end()..]));
    }
    let c = ISO.captures(s).ok()??;
    let n = |i| group(&c, i).and_then(|v| v.parse::<u32>().ok());
    Some((Date::new(n(1)? as i64, n(2)?, n(3)?)?, &s[c.get(0)?.end()..]))
}

fn sentences(s: &str) -> Vec<&str> {
    let (mut out, mut at) = (Vec::new(), 0);
    for m in SENTENCE.find_iter(s).flatten() {
        out.push(&s[at..m.start()]);
        at = m.end();
    }
    out.push(&s[at..]);
    out
}

/// Every event in the calendar text, soonest first.
pub fn parse(text: &str, today: Date) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    for raw in super::files::lines(text) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(['#', '>', '|']) {
            continue;
        }
        let line = BULLET.replace(line, "").replace("**", "");
        let mut cur: Option<Date> = None; // last date seen on this line
        for sent in sentences(&line) {
            let pieces: Vec<&str> = if let Some((d, rest)) = date_at(sent, today) {
                cur = Some(d);
                let rest = drop_range(rest.trim()).trim();
                let pieces: Vec<&str> = rest.split(',').collect();
                let lead = pieces.iter().map(|p| p.trim()).find(|p| !p.is_empty()).unwrap_or("");
                if parse_time(lead).is_none() {
                    // no time right after the date, all day
                    let t = title(rest, &pieces[1..]);
                    if !t.is_empty() {
                        out.push(Event { start: Local::at(d, 0, 0), title: t, all_day: true, end: None });
                    }
                }
                pieces
            } else {
                sent.split(',').collect()
            };
            let Some(d) = cur else { continue };
            for (i, p) in pieces.iter().enumerate() {
                let Some((s, e, rest)) = parse_time(p.trim()) else { continue };
                let t = title(rest, &pieces[i + 1..]);
                if t.is_empty() {
                    continue;
                }
                let start = Local::at(d, s.0, s.1);
                let end = e.map(|e| Local::at(d, e.0, e.1)).map(|e| if e <= start { Local(e.0 + DAY) } else { e });
                out.push(Event { start, title: t, all_day: false, end });
            }
        }
    }
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    let mut seen = std::collections::HashSet::new();
    out.retain(|e| seen.insert((e.start.0, e.title.to_lowercase())));
    out
}

/// The event on now or next. All day ones only count when no timed one is ahead.
pub fn next(ev: &[Event], now: Local) -> Option<&Event> {
    let live = ev.iter().find(|e| !e.all_day && e.start <= now && e.end.is_some_and(|x| now < x));
    live.or_else(|| ev.iter().filter(|e| !e.all_day && e.start > now).min_by_key(|e| e.start))
        .or_else(|| ev.iter().filter(|e| e.all_day && e.start.date() >= now.date()).min_by_key(|e| e.start))
}

/// "10 am", "10:30 am"
pub fn clock(t: Local) -> String {
    let (h, m) = t.hm();
    let mins = if m == 0 { String::new() } else { format!(":{m:02}") };
    format!("{}{mins} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" })
}

/// "in 2h 10m", "now", or "today" and "tomorrow" for all day events.
pub fn countdown(e: &Event, now: Local) -> String {
    if e.all_day {
        return match e.start.date().0 - now.date().0 {
            ..=0 => "today".into(),
            1 => "tomorrow".into(),
            d => format!("in {d}d"),
        };
    }
    if e.start <= now {
        return "now".into();
    }
    let mins = (e.start.0 - now.0 + 59) / 60;
    let two = |a: i64, x: &str, b: i64, y: &str| {
        if b > 0 { format!("in {a}{x} {b}{y}") } else { format!("in {a}{x}") }
    };
    match mins {
        ..60 => format!("in {mins}m"),
        60..1440 => two(mins / 60, "h", mins % 60, "m"),
        _ => two(mins / 1440, "d", mins / 60 % 24, "h"),
    }
}

/// Seconds until the closed pill has other words, for an event `left` seconds away that it
/// counts down for the last `most` minutes. None when it began.
pub fn ticks_in(left: i64, most: i64) -> Option<i64> {
    (left > 0).then(|| if left > most * 60 { left - most * 60 } else { (left - 1) % 60 + 1 })
}

/// Second line on the card, "Thu 10 am, in 1d 2h".
pub fn when(e: &Event, now: Local) -> String {
    let cd = countdown(e, now);
    let same = e.start.date() == now.date();
    let day = e.start.date();
    if e.all_day {
        return if same { "Today, all day".into() } else { format!("{} {}, {cd}", day.day_name(), day.month_day()) };
    }
    if cd == "now" {
        return e.end.map_or("Now".into(), |x| format!("Now, until {}", clock(x)));
    }
    let lead = if same { String::new() } else { format!("{} ", day.day_name()) };
    format!("{lead}{}, {cd}", clock(e.start))
}
