//! Where did my week go. Port of notch/week.py. Seconds per area and per app for
//! each day, never window titles, all on this laptop.
use super::areas::{Config, word_rule};
use super::clock::Date;
use super::files::{self, Read, Store, f, s};
use crate::apps::is_t3;
use fancy_regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

pub const EVERY: f64 = 5.0; // seconds between looks
const IDLE_AFTER: f64 = 120.0;
const BACK_WITHIN: f64 = 600.0; // quiet for less, he read or watched, longer and he was gone
const ASLEEP: f64 = 60.0; // no look for this long, the laptop slept
const CHAT_FOR: f64 = 8.0 * 3600.0; // a chat file untouched for longer is left over
const SAVE_EVERY: f64 = 30.0;
const SKIP: [&str; 4] = ["lockapp.exe", "searchhost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe"];
const COMMS: [&str; 7] =
    ["outlook.exe", "olk.exe", "ms-teams.exe", "teams.exe", "slack.exe", "whatsapp.exe", "granola.exe"];

pub type Times = BTreeMap<String, f64>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    pub days: Vec<Times>, // Monday to Sunday
    pub total: Times,
    pub last_total: f64,
    pub now: Option<String>,
}

pub fn week_start(d: Date) -> Date {
    d.plus(-d.weekday())
}

fn times(v: &Value, k: &str) -> Times {
    let m = v.get(k).and_then(Value::as_object);
    m.into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect()
}

fn day_file(dir: &Path, d: Date) -> Value {
    files::json(&dir.join(format!("{}.json", d.iso()))).unwrap_or_default()
}

/// This week and last from the day files. `live` is today when this run keeps it.
pub fn summary(dir: &Path, today: Date, live: Option<&Tracker>) -> Week {
    let start = week_start(today);
    let mut w = Week { now: live.and_then(|t| t.now.clone()), ..Default::default() };
    for d in (0..7).map(|i| start.plus(i)) {
        let day = match live {
            Some(t) if t.day == d => t.areas.clone(),
            _ if d <= today => times(&day_file(dir, d), "areas"),
            _ => Times::new(),
        };
        for (k, v) in &day {
            *w.total.entry(k.clone()).or_default() += v;
        }
        w.days.push(day);
    }
    w.last_total = (1..=7).flat_map(|i| times(&day_file(dir, start.plus(-i)), "areas").into_values()).sum();
    w
}

/// Which area a window belongs to. His own title rules first, then breaks and
/// messages, then the words of each area, then the app.
pub struct Rules {
    words: Vec<(Regex, String)>,
    names: Vec<(String, String)>, // the area's name in small letters and its key
}

impl Rules {
    pub fn new(cfg: &Config) -> Rules {
        let fixed = [
            (r"youtube|netflix|instagram|tiktok|reddit|disney\+|crave|twitch|x\.com", "break"),
            (r"outlook|gmail|inbox|teams|slack|whatsapp|messenger|imessage", "comms"),
        ];
        let own = cfg.title_rules().into_iter().chain(fixed.map(|(p, a)| (p.to_string(), a.to_string())));
        // a broken rule in the config is skipped
        let mut v: Vec<_> = own.filter_map(|(p, a)| Some((Regex::new(&p).ok()?, a))).collect();
        for (area, words) in cfg.area_words() {
            v.extend(words.iter().filter_map(|w| Some((word_rule(w)?, area.clone()))));
        }
        let names = cfg.areas.iter().flat_map(|a| [(a.name.to_lowercase(), a.key.clone()), (a.key.clone(), a.key.clone())]);
        Rules { words: v, names: names.collect() }
    }

    /// Like classify, but a chat in T3 counts for its area. Its title may not name the chat,
    /// and a chat about a mail or a video is no mail and no break.
    pub fn window(&self, exe: &str, title: &str, store: &Store, now: f64) -> Option<String> {
        let area = self.classify(exe, title)?;
        if !is_t3(exe) {
            return Some(area.into());
        }
        let read = |p: &std::path::PathBuf| match files::read(p) {
            Read::Json(d) if s(&d, "app") == "t3" && now - f(&d, "t") < CHAT_FOR => Some(d),
            _ => None,
        };
        let mut chats: Vec<_> = files::list(&store.at("terminals")).iter().filter_map(read).collect();
        chats.sort_by(|a, b| f(b, "t").total_cmp(&f(a, "t")));
        // the chat the title names, else what the title says, else the chat that moved last
        let named = chats.iter().filter(|d| !s(d, "title").is_empty() && title.contains(s(d, "title"))).find_map(|d| self.chat(d));
        let said = || Some(area).filter(|a| Rules::own(a)).map(String::from);
        Some(named.or_else(said).or_else(|| chats.iter().find_map(|d| self.chat(d))).unwrap_or_else(|| "other".into()))
    }

    /// The area of a chat, by its own and then by its words. None when it belongs nowhere.
    fn chat(&self, d: &Value) -> Option<String> {
        let area = s(d, "area").to_lowercase();
        let words = || self.classify("", &format!("{} {}", s(d, "title"), s(d, "task"))).filter(|a| Rules::own(a));
        self.names.iter().find(|n| n.0 == area).map(|n| n.1.as_str()).or_else(words).map(String::from)
    }

    fn own(area: &str) -> bool {
        !["other", "comms", "break"].contains(&area)
    }

    /// None when it should not count, like the lock screen.
    pub fn classify(&self, exe: &str, title: &str) -> Option<&str> {
        if SKIP.contains(&exe) || (exe.is_empty() && title.is_empty()) {
            return None;
        }
        let low = title.to_lowercase();
        let hit = self.words.iter().find(|(r, _)| r.is_match(&low).unwrap_or(false));
        Some(match hit {
            Some((_, a)) => a,
            None if COMMS.contains(&exe) => "comms",
            None if exe == "spotify.exe" => "break",
            None => "other",
        })
    }
}

/// Adds up today's time. Only runs when this notch owns its data folder.
pub struct Tracker {
    rules: Rules,
    day: Date,
    areas: Times,
    apps: Times,
    now: Option<String>,
    quiet: Vec<(String, String, f64)>, // area, app and seconds, they count once he is back
    last: f64,
    saved: f64,
}

impl Tracker {
    pub fn new(cfg: &Config, dir: &Path, today: Date, now: f64) -> Tracker {
        let d = day_file(dir, today);
        let (areas, apps) = (times(&d, "areas"), times(&d, "apps"));
        Tracker { rules: Rules::new(cfg), day: today, areas, apps, now: None, quiet: vec![], last: now, saved: now }
    }

    /// One look at the window in front. True when the numbers were saved.
    pub fn look(&mut self, store: &Store, today: Date, now: f64) -> bool {
        let (exe, title) = front_window();
        self.add(store, today, now, idle(), &exe, &title)
    }

    pub fn add(&mut self, store: &Store, today: Date, now: f64, idle: f64, exe: &str, title: &str) -> bool {
        let step = (now - self.last).clamp(0.0, EVERY * 3.0); // sleep or a lock does not count
        if now - self.last > ASLEEP {
            self.quiet.clear();
        }
        self.last = now;
        if today != self.day {
            let _ = self.save(store);
            (self.day, self.areas, self.apps) = (today, Times::new(), Times::new());
        }
        self.now = None;
        let area = self.rules.window(exe, title, store, now).filter(|_| idle <= BACK_WITHIN);
        let Some(area) = area else {
            self.quiet.clear(); // he locked it or he is gone
            return false;
        };
        self.quiet.push((area.clone(), exe.into(), step));
        if idle > IDLE_AFTER {
            return false;
        }
        self.now = Some(area);
        for (area, exe, step) in std::mem::take(&mut self.quiet) {
            *self.areas.entry(area).or_default() += step;
            if !exe.is_empty() {
                *self.apps.entry(exe).or_default() += step;
            }
        }
        if now - self.saved <= SAVE_EVERY {
            return false;
        }
        self.saved = now;
        self.save(store).is_ok()
    }

    pub fn save(&self, store: &Store) -> io::Result<()> {
        store.may_write()?;
        let body = json!({"areas": self.areas, "apps": self.apps}).to_string();
        files::save(&store.at("week").join(format!("{}.json", self.day.iso())), body.as_bytes())
    }
}

/// Seconds since the last key or mouse move.
fn idle() -> f64 {
    crate::mac::idle()
}

/// App file name and window title of the window in front.
pub(crate) fn front_window() -> (String, String) {
    let (app, title) = crate::mac::front();
    (crate::sys::exe(&app), title)
}

/// "45m", "1.5h", "12h"
pub fn hours(sec: f64) -> String {
    let h = sec / 3600.0;
    match h {
        10.0.. => format!("{h:.0}h"),
        1.0.. => format!("{h:.1}h").replace(".0h", "h"),
        _ => format!("{:.0}m", sec / 60.0),
    }
}
