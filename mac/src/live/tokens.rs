//! Token counter. Adds up every Claude Code token from the chat logs in
//! ~/.claude/projects and what they would cost at API prices. Port of notch/tokens.py,
//! same ledger file (tokens2.json).
//!
//! The ledger is read once and kept. Windows names the logs that changed, and only their
//! new bytes are read. All folders are walked at the start, when a list of names ran over,
//! and every ten minutes to be safe.
use super::{Hub, story};
use crate::data::changes::Changes;
use crate::data::claude::epoch;
use crate::data::clock::{Date, Local, unix};
use crate::data::files::{self, Read, Store, f};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read as _, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const EVERY: f64 = 15.0; // at most one look this often, so the counter moves while a chat works
const ANYWAY: f64 = 120.0; // and one look this often even when nothing was reported
const WALK: f64 = 600.0; // and every log this often, whatever was reported
const ROOM: usize = 128 * 1024; // bytes for the names of 15 seconds, about 500 changes
const PRICED: &str = "prices"; // which price list the ledger is on, see `reprice`
const CHATS: usize = 4; // the biggest chats of the week on the card
const SAVE: f64 = 60.0; // at most one write this often, a lost one is just counted again

/// Claude Code's folders. CLAUDE_CONFIG_DIR (one or more, comma separated), then ~/.claude.
pub fn claude_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let own = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let mut out: Vec<PathBuf> = Vec::new();
    let named = own.split(',').map(str::trim).filter(|d| !d.is_empty()).map(|d| match d.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
        None => d.into(),
    });
    // the accounts of this PC too, so their chats count and have names without that variable
    let known = super::usage::logins().into_iter().map(|l| l.1);
    for d in named.chain(known).chain([home.join(".claude")]) {
        let low = |p: &PathBuf| p.to_string_lossy().to_lowercase();
        if !out.iter().any(|o| low(o) == low(&d)) {
            out.push(d);
        }
    }
    out
}

/// List prices per million tokens, input, output and cache read. Unknown models price as
/// Opus. From platform.claude.com/docs/en/about-claude/pricing, Dec 29 2026, the models
/// he has used since October. notch/tokens.py has the same list.
fn rates(model: &str) -> (f64, f64, f64) {
    let m = model.to_lowercase();
    match () {
        _ if m.contains("fable") || m.contains("mythos") => (8.0, 40.0, 0.20),
        _ if m.contains("sonnet") => (2.0, 10.0, 0.10),
        _ if m.contains("haiku") => (0.10, 0.50, 0.01),
        _ => (4.0, 20.0, 0.20),
    }
}

/// The name of a model on the card.
fn family(model: &str) -> &'static str {
    let m = model.to_lowercase();
    ["Fable", "Mythos", "Opus", "Sonnet", "Haiku"].into_iter().find(|f| m.contains(&f.to_lowercase())).unwrap_or("Other")
}

/// What a reply costs. A cache write is 1.25x input for 5 minutes and 2x for an hour.
fn price(model: &str, u: &Used) -> f64 {
    let n = |v: Option<u64>| v.unwrap_or(0) as f64;
    let (i, o, read) = rates(model);
    let (fresh, wrote, again) = (n(u.input_tokens), n(u.cache_creation_input_tokens), n(u.cache_read_input_tokens));
    let hour = n(u.cache_creation.as_ref().and_then(|c| c.ephemeral_1h_input_tokens)).min(wrote);
    let cost = fresh * i + n(u.output_tokens) * o + (wrote - hour) * i * 1.25 + hour * i * 2.0 + again * read;
    // Haiku with over 100K in the prompt costs five times as much
    let long = model.to_lowercase().contains("haiku") && fresh + wrote + again > 100_000.0;
    cost * if long { 5.0 } else { 1.0 } / 1e6
}

/// What the notch said a reply cost until Dec 29 2026, for `reprice`.
fn old_price(model: &str, u: &Used) -> f64 {
    let n = |v: Option<u64>| v.unwrap_or(0) as f64;
    let (i, o, _) = rates(model);
    let cache = n(u.cache_creation_input_tokens) * i * 1.25 + n(u.cache_read_input_tokens) * i * 0.05;
    (n(u.input_tokens) * i + n(u.output_tokens) * o + cache) / 1e6
}

#[derive(Deserialize)]
struct Row {
    #[serde(rename = "type")]
    kind: Option<String>,
    message: Option<Message>,
    #[serde(rename = "requestId")]
    request: Option<String>,
    #[serde(rename = "sessionId")]
    chat: Option<String>,
    timestamp: Option<String>,
}
#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Used>,
}
#[derive(Deserialize)]
struct Used {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation: Option<Split>,
}
#[derive(Deserialize)]
struct Split {
    ephemeral_1h_input_tokens: Option<u64>,
}

/// One reply in a log.
struct Reply {
    id: u64,
    day: Date,
    hour: u32,
    chat: String,
    model: String,
    used: Used,
}

impl Reply {
    fn tokens(&self) -> u64 {
        let u = &self.used;
        [u.input_tokens, u.output_tokens, u.cache_creation_input_tokens, u.cache_read_input_tokens].iter().flatten().sum()
    }
}

fn reply(line: &[u8]) -> Option<Reply> {
    memchr::memmem::find(line, b"\"usage\"")?;
    let row = serde_json::from_slice::<Row>(line).ok().filter(|r| r.kind.as_deref() == Some("assistant"))?;
    let m = row.message?;
    let none = || "None".to_string(); // how Python spelled a missing id
    let id = short_md5(&format!("{}:{}", m.id.unwrap_or_else(none), row.request.unwrap_or_else(none)));
    let when = row.timestamp.and_then(|t| epoch(&Value::String(t))).and_then(Local::from_unix);
    let when = when.unwrap_or_else(Local::now);
    let (day, hour, chat) = (when.date(), when.hm().0 as u32, row.chat.unwrap_or_default());
    Some(Reply { id, day, hour, chat, model: m.model.unwrap_or_default(), used: m.usage? })
}

type Sums = BTreeMap<String, (u64, f64)>;

/// Who used one day's tokens. The day itself may hold more, replies from before Dec 29 2026
/// whose logs Claude has deleted.
#[derive(Clone, Default)]
struct Parts {
    models: Sums,
    chats: Sums,
    hours: BTreeMap<u32, u64>,
}

impl Parts {
    fn add(&mut self, r: &Reply) {
        let (n, cost) = (r.tokens(), price(&r.model, &r.used));
        if n == 0 {
            return; // Claude Code's own notes, no model behind them
        }
        for (sums, key) in [(&mut self.models, family(&r.model)), (&mut self.chats, &r.chat)] {
            let s = sums.entry(key.into()).or_default();
            *s = (s.0 + n, ((s.1 + cost) * 1e6).round() / 1e6);
        }
        *self.hours.entry(r.hour).or_default() += n;
    }
    fn read(v: &Value) -> Parts {
        let obj = |k: &str| v.get(k).and_then(Value::as_object).into_iter().flatten();
        let sums = |k| obj(k).filter_map(|(n, s)| Some((n.clone(), (s.get(0)?.as_u64()?, s.get(1)?.as_f64()?)))).collect();
        let hours = obj("h").filter_map(|(h, n)| Some((h.parse().ok()?, n.as_u64()?))).collect();
        Parts { models: sums("m"), chats: sums("s"), hours }
    }
    fn json(&self) -> Value {
        json!({"m": self.models, "s": self.chats, "h": self.hours})
    }
}

/// One row of a list on the card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    pub name: String,
    pub tokens: u64,
    pub cost: f64,
}

/// Who used the tokens. Models and areas each add up to the all time number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Splits {
    pub models: Vec<Share>,
    pub areas: Vec<Share>,
    pub chats: Vec<Share>, // the biggest of this week
    pub hour: Option<u32>, // the busiest one of the day
    pub hours: [u64; 24],  // tokens in each hour of the day
}

/// The biggest first, what does not fit as Other, and what no log is left for as Older.
pub fn top(all: impl Iterator<Item = (String, (u64, f64))>, most: usize, older: (u64, f64)) -> Vec<Share> {
    let row = |name: &str, (tokens, cost)| Share { name: name.into(), tokens, cost };
    let (other, mut rows): (Vec<_>, Vec<_>) = all.map(|(n, s)| row(&n, s)).partition(|r| r.name == "Other");
    rows.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| a.name.cmp(&b.name)));
    let rest = rows.split_off(most.min(rows.len()));
    let other = rest.iter().chain(&other).fold((0, 0.0), |s, r| (s.0 + r.tokens, s.1 + r.cost));
    rows.extend([row("Other", other), row("Older", older)].into_iter().filter(|r| r.tokens > 0));
    rows
}

/// Which area a chat belongs to and what it is called. From the lists of saved chats in the
/// Brain, then from the open terminals and the chat's own log.
pub struct Names {
    lists: PathBuf,
    store: Store,
    logs: Vec<PathBuf>,
    stamp: Vec<(PathBuf, Option<SystemTime>)>,
    areas: HashSet<String>,
    filed: HashMap<String, (String, String)>, // first 8 letters of the chat to area and title
    open: HashMap<String, String>,            // chat to area
    called: HashMap<String, String>,          // titles out of the logs, reading one takes a while
}

impl Names {
    pub fn new(brain: &Path, store: &Store, logs: Vec<PathBuf>) -> Names {
        Names {
            lists: brain.join("Transcripts").join("By area"),
            store: store.clone(),
            logs,
            stamp: vec![],
            areas: HashSet::new(),
            filed: HashMap::new(),
            open: HashMap::new(),
            called: HashMap::new(),
        }
    }

    /// Reads the lists again when one changed.
    fn look(&mut self) {
        let dir = fs::read_dir(&self.lists).into_iter().flatten().flatten();
        let mut stamp: Vec<_> = dir.map(|e| (e.path(), e.metadata().and_then(|m| m.modified()).ok())).collect();
        stamp.sort();
        if stamp != self.stamp {
            (self.areas, self.filed, self.called) = Default::default();
            for (path, _) in &stamp {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let Some(area) = stem.strip_suffix(" chats") else { continue };
                self.areas.insert(area.into());
                for (id, title) in files::text(path).lines().filter_map(filed) {
                    self.filed.entry(id.into()).or_insert_with(|| (area.into(), title.into()));
                }
            }
            self.stamp = stamp;
        }
        self.open.clear();
        for p in files::list(&self.store.at("terminals")) {
            let area = files::json(&p).and_then(|v| Some(v.get("area")?.as_str()?.to_string()));
            if let (Some(id), Some(a)) = (p.file_stem(), area.filter(|a| self.areas.contains(a))) {
                self.open.insert(id.to_string_lossy().into(), a);
            }
        }
    }
    fn area(&self, id: &str) -> &str {
        let filed = id.get(..8).and_then(|i| self.filed.get(i)).map(|f| &f.0);
        filed.or_else(|| self.open.get(id)).map_or("No area", String::as_str)
    }
    fn title(&mut self, id: &str) -> String {
        if let Some((_, t)) = id.get(..8).and_then(|i| self.filed.get(i)) {
            return t.clone();
        }
        let own = self.called.entry(id.into()).or_insert_with(|| story::title(&self.logs, id));
        if own.is_empty() { "A chat with no name".into() } else { own.clone() }
    }
}

/// Id and title out of "- 2026-12-29 [[file name (78c58531)|title]]".
fn filed(line: &str) -> Option<(&str, &str)> {
    let (file, title) = line.strip_prefix("- ")?.split_once(")|")?;
    let id = file.get(file.len().checked_sub(8)?..)?;
    let own = id.bytes().all(|b| b.is_ascii_hexdigit()) && file[..file.len() - 8].ends_with('(');
    own.then_some((id, title.rsplit_once("]]").map_or(title, |t| t.0)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Day {
    pub tokens: u64,
    pub cost: f64,
    pub out: u64,
}

/// What the notch shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub all: u64,
    pub month: u64,
    pub week: u64,
    pub last_week_so_far: u64, // last week up to the same weekday
    pub today: u64,
    pub written: u64, // what Claude wrote, the rest is mostly the chat read again
    pub cost: f64,
    pub cost_month: f64,
    pub cost_week: f64,
    pub cost_today: f64,
    pub average: u64, // a day, from the first one to yesterday
    pub streak: i64,  // days in a row, today only once it has some
    pub since: Option<Date>,
    pub daily: BTreeMap<Date, u64>,
    pub splits: Splits,
}

#[derive(Default)]
pub struct Ledger {
    days: BTreeMap<Date, Day>,
    files: HashMap<String, u64>, // log to how far it was read
    seen: HashSet<u64>,          // replies already counted, streaming and resumed chats repeat them
    split: Option<BTreeMap<Date, Parts>>, // None in a ledger from before there was one, see `fill`
    rest: Map<String, Value>,    // what someone else keeps in the file, saved as it was
    shut: Vec<PathBuf>,          // logs that could not be opened, for the next look
}

impl Ledger {
    /// None when the file is there but unreadable. Starting over would lose the
    /// days whose logs Claude has already deleted.
    pub fn load(store: &Store) -> Option<Ledger> {
        let v = match files::read(&store.at("tokens2.json")) {
            Read::Json(v) => v,
            Read::Missing => {
                let (files, split) = ([(PRICED.to_string(), 2)].into(), Some(BTreeMap::new()));
                return Some(Ledger { files, split, ..Default::default() });
            }
            Read::Broken => return None,
        };
        let obj = |k: &str| v.get(k).and_then(Value::as_object).into_iter().flatten();
        let day = |d: &Value| Day { tokens: f(d, "t") as u64, cost: f(d, "c"), out: f(d, "o") as u64 };
        let hash = |h: &Value| u64::from_str_radix(h.as_str()?, 16).ok();
        let split = v.get("split").and_then(Value::as_object);
        let mut rest = v.as_object().cloned().unwrap_or_default();
        rest.retain(|k, _| !["days", "files", "seen", "split", "t"].contains(&k.as_str()));
        Some(Ledger {
            split: split.map(|s| s.iter().filter_map(|(k, p)| Some((Date::parse(k)?, Parts::read(p)))).collect()),
            rest,
            days: obj("days").filter_map(|(k, d)| Some((Date::parse(k)?, day(d)))).collect(),
            files: obj("files").filter_map(|(k, n)| Some((k.clone(), n.as_u64()?))).collect(),
            seen: v.get("seen").and_then(Value::as_array).into_iter().flatten().filter_map(hash).collect(),
            shut: vec![],
        })
    }

    pub fn save(&self, store: &Store) -> std::io::Result<()> {
        store.may_write()?;
        let days: Map<String, Value> =
            self.days.iter().map(|(d, v)| (d.iso(), json!({"t": v.tokens, "c": v.cost, "o": v.out}))).collect();
        let seen: Vec<String> = self.seen.iter().map(|h| format!("{h:012x}")).collect();
        let mut all = json!({"days": days, "files": self.files, "seen": seen, "t": unix()});
        if let Some(m) = all.as_object_mut() {
            m.extend(self.rest.clone());
            if let Some(s) = &self.split {
                m.insert("split".into(), s.iter().map(|(d, p)| (d.iso(), p.json())).collect::<Map<_, _>>().into());
            }
        }
        files::save(&store.at("tokens2.json"), all.to_string().as_bytes())
    }

    /// Reads the new lines of every log. True when something was read.
    pub fn scan(&mut self, dirs: &[PathBuf]) -> bool {
        self.look(logs(dirs))
    }

    /// Reads the new lines of these logs.
    fn look(&mut self, logs: Vec<(PathBuf, u64)>) -> bool {
        let mut changed = false;
        for (path, size) in logs {
            let key = path.to_string_lossy().into_owned();
            // a shorter file was rewritten, read it again, the repeats are skipped
            let start = self.files.get(&key).copied().filter(|s| *s <= size).unwrap_or(0);
            if size == start {
                continue;
            }
            let mut new = Vec::new();
            let read = fs::File::open(&path)
                .and_then(|mut h| h.seek(SeekFrom::Start(start)).and_then(|_| h.read_to_end(&mut new)));
            if read.is_err() {
                self.shut.push(path);
                continue;
            }
            let end = memchr::memrchr(b'\n', &new).map_or(0, |i| i + 1); // stop at the last full line
            for line in new[..end].split(|b| *b == b'\n') {
                self.count(line);
            }
            changed |= self.files.insert(key, start + end as u64) != Some(start + end as u64);
        }
        changed
    }

    fn count(&mut self, line: &[u8]) {
        let Some(r) = reply(line).filter(|r| self.seen.insert(r.id)) else { return };
        if let Some(s) = &mut self.split {
            s.entry(r.day).or_default().add(&r);
        }
        let (u, day) = (&r.used, self.days.entry(r.day).or_default());
        day.tokens += r.tokens();
        day.out += u.output_tokens.unwrap_or(0);
        let cost = day.cost + price(&r.model, u);
        day.cost = format!("{cost:.4}").parse().unwrap_or(cost);
    }

    /// Until Dec 29 2026 the notch priced hour long cache writes, Haiku and Fable wrong. Adds the
    /// difference for every counted reply still in a log, once. The rest keep what they had.
    /// The mark sits in the list of logs because older notches and Python keep that list whole,
    /// so going back and forth never does it twice.
    pub fn reprice(&mut self, dirs: &[PathBuf]) -> bool {
        if self.files.get(PRICED) == Some(&2) {
            return false;
        }
        let (mut done, mut more) = (HashSet::new(), BTreeMap::<Date, f64>::new());
        for (path, _) in logs(dirs) {
            let Ok(text) = fs::read(&path) else { return false }; // all or nothing, the next start tries again
            for r in text.split(|b| *b == b'\n').filter_map(reply) {
                if self.seen.contains(&r.id) && done.insert(r.id) {
                    *more.entry(r.day).or_default() += price(&r.model, &r.used) - old_price(&r.model, &r.used);
                }
            }
        }
        for (d, add) in more {
            // he may have been in another time zone then, so the day can be the one before
            if let Some((_, day)) = self.days.range_mut(..=d).next_back() {
                day.cost += add;
            }
        }
        self.files.insert(PRICED.into(), 2);
        true
    }

    /// Splits the replies counted before there were splits, once, from the logs still there.
    pub fn fill(&mut self, dirs: &[PathBuf]) -> bool {
        if self.split.is_some() {
            return false;
        }
        let (mut done, mut split) = (HashSet::new(), BTreeMap::<Date, Parts>::new());
        for (path, _) in logs(dirs) {
            let Ok(text) = fs::read(&path) else { return false }; // all or nothing, the next start tries again
            for r in text.split(|b| *b == b'\n').filter_map(reply) {
                if self.seen.contains(&r.id) && done.insert(r.id) {
                    split.entry(r.day).or_default().add(&r);
                }
            }
        }
        self.split = Some(split);
        true
    }

    pub fn splits(&self, today: Date, names: &mut Names) -> Splits {
        let Some(split) = &self.split else { return Splits::default() };
        names.look();
        let (mut models, mut areas, mut week) = (Sums::new(), Sums::new(), Sums::new());
        let mut hours = BTreeMap::<u32, u64>::new();
        let add = |to: &mut Sums, key: &str, (n, cost): (u64, f64)| {
            let s = to.entry(key.into()).or_default();
            *s = (s.0 + n, s.1 + cost);
        };
        let monday = today.plus(-today.weekday());
        for (day, p) in split {
            p.models.iter().for_each(|(m, s)| add(&mut models, m, *s));
            p.hours.iter().for_each(|(h, n)| *hours.entry(*h).or_default() += n);
            for (id, s) in &p.chats {
                add(&mut areas, names.area(id), *s);
                if *day >= monday {
                    add(&mut week, id, *s);
                }
            }
        }
        let known = models.values().fold((0, 0.0), |s, v| (s.0 + v.0, s.1 + v.1));
        let all = self.days.values().fold((0, 0.0), |s, d| (s.0 + d.tokens, s.1 + d.cost));
        let older = (all.0.saturating_sub(known.0), f64::max(all.1 - known.1, 0.0));
        let mut chats = top(week.into_iter(), CHATS, (0, 0.0));
        chats.truncate(CHATS); // the rest of the week is no chat
        chats.iter_mut().for_each(|c| c.name = names.title(&c.name));
        let mut by_hour = [0; 24];
        hours.iter().filter(|h| *h.0 < 24).for_each(|(h, n)| by_hour[*h as usize] = *n);
        Splits {
            hours: by_hour,
            models: top(models.into_iter(), 4, older),
            areas: top(areas.into_iter(), 12, older),
            chats,
            hour: hours.into_iter().rev().max_by_key(|h| h.1).map(|h| h.0),
        }
    }

    pub fn totals(&self, today: Date) -> Totals {
        let sum = |a: Date, b: Date| {
            self.days.range(a..).take_while(|(d, _)| **d <= b).fold(Day::default(), |s, (_, v)| Day {
                tokens: s.tokens + v.tokens,
                cost: s.cost + v.cost,
                out: s.out + v.out,
            })
        };
        let (first, last) = (Date(i64::MIN), Date(i64::MAX));
        let (y, m, _) = today.ymd();
        let monday = today.plus(-today.weekday());
        let (all, month, week) = (sum(first, last), sum(Date::new(y, m, 1).unwrap_or(today), last), sum(monday, last));
        let (now, since) = (sum(today, today), self.days.keys().next().copied());
        let past = since.map_or(0, |d| (today.0 - d.0).max(0) as u64);
        let on = |d: Date| self.days.get(&d).is_some_and(|v| v.tokens > 0);
        let end = if on(today) { today } else { today.plus(-1) };
        Totals {
            all: all.tokens,
            month: month.tokens,
            week: week.tokens,
            last_week_so_far: sum(monday.plus(-7), today.plus(-7)).tokens,
            today: now.tokens,
            written: all.out,
            cost: all.cost,
            cost_month: month.cost,
            cost_week: week.cost,
            cost_today: now.cost,
            average: sum(first, today.plus(-1)).tokens.checked_div(past).unwrap_or(0),
            streak: (0i64..).take_while(|i| on(end.plus(-i))).count() as i64,
            since,
            daily: self.days.iter().map(|(d, v)| (*d, v.tokens)).collect(),
            splits: Splits::default(), // they need the names of the chats, see `splits`
        }
    }
}

/// The first 12 hex letters of the md5, as a number.
fn short_md5(s: &str) -> u64 {
    use md5::{Digest, Md5};
    Md5::digest(s.as_bytes())[..6].iter().fold(0, |n, b| n << 8 | *b as u64)
}

/// The folders with the logs, and what Windows says about them.
pub struct Logs {
    dirs: Vec<PathBuf>,
    told: Vec<Option<Changes>>, // one for each folder, None while it is not there
    walked: Option<Instant>,
    pub walks: u32,
    room: usize,
}

impl Logs {
    pub fn new(dirs: Vec<PathBuf>, room: usize) -> Logs {
        Logs { told: dirs.iter().map(|_| None).collect(), dirs, walked: None, walks: 0, room }
    }

    /// Reads what is new into the ledger. True when something was read.
    pub fn read(&mut self, led: &mut Ledger) -> bool {
        let mut all = self.walked.is_none_or(|t| t.elapsed().as_secs_f64() >= WALK);
        let mut some: Vec<_> = std::mem::take(&mut led.shut).into_iter().filter_map(sized).collect();
        for (dir, told) in self.dirs.iter().zip(&mut self.told) {
            match told.as_mut().map(Changes::take) {
                None => {}
                Some(Ok(Some(names))) => {
                    for (name, new) in names {
                        let path = dir.join(&name);
                        if name.ends_with(".jsonl") {
                            some.extend(sized(path));
                        } else if new && path.is_dir() {
                            some.extend(logs(&[path])); // moved in, its files are not named
                        }
                    }
                }
                Some(Ok(None)) => all = true,
                Some(Err(_)) => (*told, all) = (None, true),
            }
            if told.is_none() && dir.is_dir() {
                *told = Changes::open(dir, true, self.room).ok();
                all = true; // it may have changed before
            }
        }
        if !all {
            return led.look(some);
        }
        (self.walked, self.walks) = (Some(Instant::now()), self.walks + 1);
        led.scan(&self.dirs)
    }

    /// Sleep until a log changes, `secs` at most.
    pub fn wait(&self, secs: f64) {
        let bells: Vec<_> = self.told.iter().flatten().map(Changes::bell).collect();
        if bells.is_empty() {
            return std::thread::sleep(Duration::from_secs_f64(secs));
        }
        crate::sys::wait_any(&bells, if secs.is_finite() { (secs * 1000.0) as u32 } else { crate::sys::FOREVER });
    }
}

/// A log with its size, None for one that is gone.
fn sized(path: PathBuf) -> Option<(PathBuf, u64)> {
    let m = fs::metadata(&path).ok().filter(|m| m.is_file())?;
    Some((path, m.len()))
}

/// Every chat log with its size. Windows gives the size with the folder listing.
fn logs(dirs: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let (mut out, mut todo) = (Vec::new(), dirs.to_vec());
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                todo.push(e.path());
            } else if e.file_name().to_string_lossy().ends_with(".jsonl") {
                out.push((e.path(), m.len()));
            }
        }
    }
    out
}

/// "1.2M"
pub fn short(n: u64) -> String {
    for (size, unit) in [(1e9, "B"), (1e6, "M"), (1e3, "K")] {
        if n as f64 >= size {
            let v = n as f64 / size;
            let places = if v < 10.0 && unit == "B" { 2 } else { (v < 100.0) as usize };
            return format!("{v:.places$}{unit}");
        }
    }
    n.to_string()
}

/// "$1,234" or "$12.3K"
pub fn money(x: f64) -> String {
    if x >= 10_000.0 { format!("${:.1}K", x / 1000.0) } else { format!("${}", commas(x.round_ties_even() as u64)) }
}

/// "1,234,567"
pub fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn log_dirs() -> Vec<PathBuf> {
    claude_dirs().iter().map(|d| d.join("projects")).collect()
}

pub fn run(hub: &Hub, store: &Store, brain: &Path) {
    let mut names = Names::new(brain, store, log_dirs());
    let mut logs = Logs::new(log_dirs(), ROOM);
    let mut led = loop {
        match Ledger::load(store) {
            Some(l) => break l,
            None => std::thread::sleep(Duration::from_secs(5)), // caught halfway through a write
        }
    };
    let (mut unsaved, mut saved) = (led.reprice(&log_dirs()) | led.fill(&log_dirs()), None::<Instant>);
    loop {
        let looked = Instant::now();
        unsaved |= logs.read(&mut led);
        let today = Local::now().date();
        let t = Totals { splits: led.splits(today, &mut names), ..led.totals(today) };
        // no Claude Code tokens yet, the strip and the card stay hidden
        hub.live(|l| l.tokens = (t.all > 0).then(|| Arc::new(t)));
        if unsaved && store.write && saved.is_none_or(|s| s.elapsed().as_secs_f64() >= SAVE) && led.save(store).is_ok() {
            (unsaved, saved) = (false, Some(Instant::now()));
        }
        logs.wait(if unsaved && store.write { SAVE } else { ANYWAY });
        let rest = EVERY - looked.elapsed().as_secs_f64();
        std::thread::sleep(Duration::from_secs_f64(rest.max(0.025))); // writes come in twos and threes
    }
}
