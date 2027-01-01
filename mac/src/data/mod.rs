//! Everything the notch reads from files. One thread sleeps until Windows says a
//! folder changed, reads only what that touches, and hands over a new picture of
//! the facts when something is really different.
pub mod agenda;
pub mod areas;
pub mod changes;
pub mod chat;
pub mod claude;
pub mod clock;
pub mod files;
pub mod handoffs;
pub mod pace;
pub mod reminders;
pub mod shelf;
#[cfg(test)]
mod tests;
pub mod today;
pub mod week;
pub mod words;

use crate::always::Rules;
use crate::cards::Card;
use crate::glow::SWITCHES;
use areas::{Area, Config};
use changes::{Changes, Names};
use claude::{Account, Again, Ask, Status, Terminal, Usage};
use clock::{Date, Local, unix};
use crate::sys::{Bell, FOREVER, wait_any};
use files::Store;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use crate::live::{self, Hub, Live, weather};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub light: bool,
    pub pill_black: bool,
    pub glass: bool,
    pub hide_after: Option<f64>, // None never hides
    pub cities: Vec<weather::City>,
    pub theme: &'static str, // dark, light or auto
    pub cards: Vec<Card>,    // the pages that are on, without the song
    pub countdowns: Vec<(String, Date)>, // the ones ahead, in the order of the file
    pub screen: String,
    pub sound: bool, // when Claude needs him
    pub buzz: bool,
    pub any_app: bool, // dictation
    pub paste: bool,
    pub startup: bool,
    pub chat_rows: bool, // a chat opens in place, off goes straight to VS Code
    pub lights: [bool; SWITCHES.len()], // the light on the screen edge, each use
    pub notes: bool, // the notification center
    pub note_apps: Vec<String>, // the apps it takes from Windows
    pub clips: bool, // remember what he copies
    pub batteries: bool, // of the mouse and the headphones
    pub focus_pause: bool, // the song stops in the break of the focus timer
    pub answer_questions: bool, // Claude's multiple choice questions come up here
    pub stuck_chats: bool, // a chat that failed or went quiet says so
    pub always_allow: bool, // the permission card may offer it
    pub voice_control: bool, // hands runs and has its key
    pub grab: bool, // text from the screen
    pub prompter: bool, // the teleprompter
    pub snippets: bool, // a short phrase alone pastes a whole text
    pub health: bool, // name a program that keeps the processor busy
    pub both_accounts: bool, // the usage of both Claude accounts, off is the last one used
    pub pc_stats: bool, // processor, memory and disk on the chats card
    pub t3_default: bool, // new chats start in T3 Code, off is VS Code
    pub quiet_in_t3: bool, // T3 chats do not ask here while T3 is in front
    pub needs_first: bool, // a chat that needs him is on top, with its button
    pub app_volumes: bool, // a slider for each program under the outputs
    pub keep_awake: bool, // its row on the Today card
}

/// The switches that stay off until he turns them on, besides the ones of the light.
pub const OFF: [&str; 6] = ["dictate_anywhere", "notes", "focus_pause", "always_allow", "voice_control", "t3_default"];
/// From Windows only these two, "note_apps" in config.json changes the list.
const NOTE_APPS: [&str; 2] = ["WhatsApp", "Teams"];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            light: false,
            pill_black: true,
            glass: true,
            hide_after: Some(10.0),
            cities: vec![],
            theme: "dark",
            cards: Card::PAGES.into(),
            countdowns: vec![],
            screen: "main".into(),
            sound: true,
            buzz: true,
            any_app: false,
            paste: true,
            startup: false,
            chat_rows: true,
            lights: SWITCHES.map(|s| s.2),
            notes: false,
            note_apps: NOTE_APPS.map(String::from).into(),
            clips: true,
            batteries: true,
            focus_pause: false,
            answer_questions: true,
            stuck_chats: true,
            always_allow: false,
            voice_control: false,
            grab: true,
            prompter: true,
            snippets: true,
            health: true,
            both_accounts: true,
            pc_stats: true,
            t3_default: false,
            quiet_in_t3: true,
            needs_first: true,
            app_volumes: true,
            keep_awake: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub settings: Settings,
    pub areas: Arc<[Area]>, // fixed at the start
    pub terminals: Vec<Terminal>,
    pub usage: Usage, // of the main account
    pub accounts: Vec<Account>, // the main one first, empty until they are read
    pub asks: Vec<Ask>,
    pub handoffs: Vec<handoffs::Blurb>,
    pub notes: reminders::Lists,
    pub shelf: Vec<shelf::Item>,
    pub next: Option<agenda::Event>,
    pub today: today::Today,
    pub week: week::Week,
    pub live: Live, // from the other threads, empty in the file reader
}

/// Where everything is. The config files stay the ones of the Python notch.
pub struct Places {
    pub store: Store,
    pub app: PathBuf, // the Python notch folder, for config.json and scripts
    pub cfg: Config,
    pub notes: reminders::Notes,
    pub brain: PathBuf,
    pub may: crate::act::May, // nothing until main says so
}

impl Places {
    pub fn new(store: Store, app: PathBuf) -> Places {
        let own = std::env::var_os("NOTCH_CAPTURE_CONFIG").map_or_else(|| app.join("capture_config.json"), PathBuf::from);
        let cfg = Config::load(&if own.exists() { own } else { app.join("capture_config.example.json") });
        let home = crate::sys::home();
        let brain = cfg.path("brain_dir").unwrap_or_else(|| home.join("Notes"));
        let notes = reminders::Notes::new(&cfg, &brain, store.at("reminders_hidden.json"));
        Places { store, app, cfg, notes, brain, may: Default::default() }
    }
}

// which facts a change can touch
const TERMINALS: u16 = 1;
const ASKS: u16 = 2;
const HANDOFFS: u16 = 4;
const ROOT: u16 = 8; // session.json, accounts.json, shelf.json
const NOTES: u16 = 16; // and reminders_hidden.json
const CALENDAR: u16 = 32;
const JOURNAL: u16 = 64;
const WORK: u16 = 128;
const WEEK: u16 = 256;
const SETTINGS: u16 = 512;
const SLOW: u16 = 1024; // countdowns and the night job, no file to watch
const ALL: u16 = 2047;

const TICK: f64 = 10.0; // things that change by the clock alone
const MINUTE: f64 = 60.0;
const BEAT: f64 = 6.0; // how often the owner says it is up and looks at the open window, after 15 the hook takes it for off

/// The reader and what it remembers between rounds.
pub struct Reader {
    pub at: Places,
    pub data: Data,
    events: Vec<agenda::Event>,
    chats: Vec<Terminal>, // before hiding them when no Claude is open
    running: bool,
    day: Date,
    tracker: Option<week::Tracker>,
    work_at: Option<Instant>,
    paces: [pace::Pace; 2],
    logs: Vec<PathBuf>, // where Claude Code keeps its chats
    logins: Vec<(String, PathBuf)>, // his accounts and the folder of each, the main one first
    login: usize, // the one in use
    granted: Vec<(String, String, f64)>, // asks always.rs answered: chat, ask, when
}

impl Reader {
    pub fn new(at: Places) -> Reader {
        let day = Local::now().date();
        // only one notch may add up the week, the one that owns the folder
        let tracker = at.store.write.then(|| week::Tracker::new(&at.cfg, &at.store.at("week"), day, unix()));
        let data = Data { areas: at.cfg.areas.clone().into(), ..Default::default() };
        let paces = [false, true].map(|second| pace::Pace::of(&at.store, second));
        let logs = live::tokens::log_dirs();
        Reader { at, paces, data, events: vec![], chats: vec![], running: true, day, tracker, work_at: None, logs, logins: live::usage::logins(), login: 0, granted: vec![] }
    }

    /// Read what `what` says may have changed. Gives back what must be read again soon.
    pub fn read(&mut self, what: u16) -> u16 {
        let (now, local) = (unix(), Local::now());
        let today = local.date();
        let what = if today == self.day { what } else { ALL };
        let what = if what & SETTINGS != 0 { what | TERMINALS | ASKS | ROOT } else { what }; // switches hide some of them
        self.day = today;
        let (at, d) = (&self.at, &mut self.data);
        let (store, on) = (&at.store, |bit| what & bit != 0);
        let mut again = 0;
        let mut keep = |bit| again |= bit; // caught halfway through a write, the old facts stay
        if on(SETTINGS) || on(SLOW) {
            // one that can not be read changes nothing, the last good settings stay
            let raw = match files::read(&at.app.join("config.json")) {
                files::Read::Json(v) => Some(v).filter(Value::is_object),
                files::Read::Missing => Some(Value::Null),
                files::Read::Broken => None,
            };
            if on(SETTINGS) && let Some(raw) = &raw {
                d.settings = settings(raw, today);
            }
            if on(SLOW) {
                if let Some(raw) = &raw {
                    d.today.countdowns = today::countdowns(raw, today);
                }
                let has_job = at.app.join("scripts/night_jobs.ps1").exists();
                d.today.night_row = has_job;
                d.today.night_on = if has_job { today::task_on("Notch Nightly") } else { None };
            }
        }
        if on(TERMINALS) {
            let stuck = d.settings.stuck_chats;
            match claude::terminals(store, now, |id| live::story::heard(&self.logs, id).filter(|_| stuck)) {
                Ok(t) => self.chats = t,
                Err(Again) => keep(TERMINALS),
            }
            self.running = self.chats.is_empty() || claude::running(store, now);
            d.terminals = if self.running { self.chats.clone() } else { vec![] };
            for t in d.terminals.iter_mut().filter(|t| t.status == Status::Failed && !stuck) {
                t.status = Status::Done;
            }
        }
        if on(ASKS) {
            match claude::asks(store, now) {
                Ok(mut a) => {
                    a.retain(|a| a.questions.is_empty() || d.settings.answer_questions);
                    d.asks = a;
                }
                Err(Again) => keep(ASKS),
            }
        }
        if on(HANDOFFS) {
            match handoffs::read(store, &at.cfg, now) {
                Ok(h) => d.handoffs = h,
                Err(Again) => keep(HANDOFFS),
            }
        }
        if on(ROOT) {
            let both = d.settings.both_accounts;
            match if both { claude::accounts(&store.at("accounts.json"), now) } else { Ok(vec![]) } {
                Ok(mut all) => {
                    for (a, p) in all.iter_mut().zip(&mut self.paces) {
                        p.tell(&mut a.usage, store, now);
                        a.line = p.line(&a.usage);
                    }
                    d.accounts = all;
                }
                Err(Again) => keep(ROOT),
            }
            // the hook writes session.json from the account that ran last, so it is only the second choice
            if d.accounts.is_empty() {
                match claude::usage(&store.at("session.json"), now) {
                    Ok(mut u) => {
                        self.paces[0].tell(&mut u, store, now);
                        d.usage = u;
                    }
                    Err(Again) => keep(ROOT),
                }
            }
            d.shelf = shelf::load(&store.at("shelf.json"));
        }
        if on(TERMINALS | ROOT) && !d.accounts.is_empty() {
            match claude::in_use(&self.logins, &self.chats, now) {
                Ok(i) => self.login = i.unwrap_or(self.login), // all closed, it stays
                Err(Again) => keep(TERMINALS),
            }
            let name = &self.logins[self.login].0;
            if let Some(a) = d.accounts.iter().find(|a| a.name == *name).or(d.accounts.first()) {
                d.usage = a.usage;
            }
        }
        if on(NOTES) {
            match at.notes.read(today) {
                Ok(n) => d.notes = n,
                Err(_) => keep(NOTES),
            }
        }
        if on(CALENDAR) {
            let file = at.cfg.path("calendar_file");
            self.events = file.as_ref().map_or(vec![], |p| agenda::parse(&files::text(p), today));
            d.today.calendar = file.filter(|p| p.exists());
        }
        d.next = agenda::next(&self.events, local).cloned();
        if on(JOURNAL) {
            d.today.journal = at.cfg.path("journal_dir").map(|p| today::journal(&p, today));
        }
        if on(WORK) {
            // walks a few thousand files, so at most once a minute
            if self.work_at.is_none_or(|t| t.elapsed().as_secs_f64() > MINUTE - 5.0) {
                d.today.files = at.cfg.path("work_dir").map_or(vec![], |p| today::recent(&p, now));
                self.work_at = Some(Instant::now());
            } else {
                keep(WORK);
            }
        }
        if on(WEEK) {
            d.week = week::summary(&store.at("week"), today, self.tracker.as_ref());
        }
        again
    }

    /// Answers the asks he allowed for the whole chat, so no card comes up for them.
    fn settle(&mut self, rules: &mut Rules, now: f64) {
        let (d, store) = (&mut self.data, &self.at.store);
        if !d.settings.always_allow || !store.write {
            return rules.clear();
        }
        rules.keep(|sid| self.chats.iter().any(|t| t.id == sid)); // it ends with the chat
        self.granted.retain(|g| now - g.2 < 60.0);
        let granted = &mut self.granted;
        d.asks.retain(|a| {
            if granted.iter().any(|g| g.1 == a.id) {
                return false; // its hook has not read the answer yet
            }
            let ok = rules.allows(a) && claude::answer(store, a, "allow").is_ok();
            if ok {
                granted.push((a.sid.clone(), a.id.clone(), now));
            }
            !ok
        });
        // the hook said that the chat waits a moment before it got its answer
        for t in d.terminals.iter_mut().filter(|t| t.status == Status::Needs) {
            if granted.iter().any(|g| g.0 == t.id && now - g.2 < 3.0) && !d.asks.iter().any(|a| a.sid == t.id) {
                t.status = Status::Working;
            }
        }
    }
}

fn settings(raw: &Value, today: Date) -> Settings {
    let flag = |k: &str| raw.get(k).and_then(Value::as_bool).unwrap_or(true);
    let asked = |k: &str| raw.get(k).and_then(Value::as_bool) == Some(true); // off until he turns it on
    let theme = match files::s(raw, "theme") {
        "light" => "light",
        "auto" => "auto",
        _ => "dark",
    };
    let list = |k: &str| raw.get(k).and_then(Value::as_array);
    let on = list("faces").map(|l| l.iter().filter_map(Value::as_str).collect::<Vec<_>>());
    let ahead = |c: &Value| Some((files::s(c, "label").to_string(), Date::parse(files::s(c, "date"))?));
    Settings {
        light: theme == "light" || (theme == "auto" && windows_light()),
        pill_black: flag("pill_black"),
        glass: flag("glass"),
        hide_after: flag("auto_hide").then(|| raw.get("hide_after").and_then(Value::as_f64).unwrap_or(10.0)),
        cities: weather::cities(raw.get("cities")),
        theme,
        cards: Card::PAGES.into_iter().filter(|c| on.as_ref().is_none_or(|l| l.contains(&c.key()))).collect(),
        countdowns: list("countdowns").into_iter().flatten().filter_map(ahead).filter(|c| c.1 >= today).collect(),
        screen: Some(files::s(raw, "screen")).filter(|s| !s.is_empty()).unwrap_or("main").into(),
        sound: flag("alert_sound"),
        buzz: flag("alert_buzz"),
        any_app: asked("dictate_anywhere"),
        paste: flag("paste"),
        startup: crate::shell::startup_link().exists(),
        chat_rows: flag("chat_rows"),
        notes: asked("notes"),
        clips: flag("clips"),
        batteries: flag("batteries"),
        focus_pause: asked("focus_pause"),
        answer_questions: flag("answer_questions"),
        stuck_chats: flag("stuck_chats"),
        always_allow: asked("always_allow"),
        voice_control: asked("voice_control"),
        grab: flag("screen_text"),
        prompter: flag("prompter"),
        snippets: flag("snippets"),
        health: flag("pc_health"),
        both_accounts: flag("both_accounts"),
        pc_stats: flag("pc_stats"),
        t3_default: asked("t3_default"),
        quiet_in_t3: flag("quiet_in_t3"),
        needs_first: flag("needs_first"),
        app_volumes: flag("app_volumes"),
        keep_awake: flag("keep_awake"),
        note_apps: match list("note_apps") {
            Some(l) => l.iter().filter_map(Value::as_str).map(String::from).collect(),
            None => NOTE_APPS.map(String::from).into(),
        },
        lights: SWITCHES.map(|(k, _, on)| raw.get(k).and_then(Value::as_bool).unwrap_or(on)),
    }
}

/// The Mac is in its light look.
fn windows_light() -> bool {
    // the setting is only there in the dark look
    cfg!(target_os = "macos") && crate::sys::ask("/usr/bin/defaults", &["read", "-g", "AppleInterfaceStyle"]).is_none()
}

/// Folder watches. Each one says which facts to read again.
#[derive(Default)]
pub struct Watches {
    list: Vec<(Changes, PathBuf, u16)>,
    pub nudge: Option<Bell>, // rings when a button changed something no folder tells about
    root: Option<(PathBuf, Option<Changes>)>, // the notch's own folder, where the name says what to read
}

/// What a change in the notch's own folder touches. Its beat and its other own files touch nothing.
fn facts(names: Option<Names>) -> u16 {
    let one = |name: &String| match name.as_str() {
        "session.json" | "accounts.json" | "shelf.json" => ROOT,
        "reminders_hidden.json" => NOTES,
        _ => 0,
    };
    names.map_or(ROOT | NOTES, |n| n.keys().map(one).fold(0, |a, b| a | b))
}

impl Watches {
    pub fn new(nudge: Bell) -> Watches {
        Watches { list: Vec::new(), nudge: Some(nudge), root: None }
    }

    /// Watch every wanted folder that exists and is not watched yet.
    pub fn open(&mut self, want: &[(PathBuf, u16, bool)]) -> u16 {
        let mut fresh = 0;
        self.list.retain(|w| w.1.is_dir()); // one that went away is watched again once it is back
        for (dir, bits, deep) in want {
            if self.list.iter().any(|(_, d, b)| d == dir && b == bits) || !dir.is_dir() {
                continue;
            }
            if let Ok(c) = Changes::open(dir, *deep, usize::MAX) {
                self.list.push((c, dir.clone(), *bits));
                fresh |= bits; // it may have changed before we watched
            }
        }
        if let Some((dir, told @ None)) = &mut self.root {
            *told = Changes::open(dir, false, 16 * 1024).ok();
            fresh |= if told.is_some() { ROOT | NOTES } else { 0 };
        }
        fresh
    }

    /// What changed in the notch's own folder since the last look.
    fn own(&mut self) -> u16 {
        let Some((_, told)) = &mut self.root else { return 0 };
        match told.as_mut().map(Changes::take) {
            None => 0,
            Some(Ok(names)) => facts(names),
            Some(Err(_)) => {
                *told = None; // the folder went away, open looks for it again
                ROOT | NOTES
            }
        }
    }

    /// Sleep up to `secs`. Gives the facts to read again, 0 when only time passed.
    pub fn wait(&mut self, secs: f64) -> u16 {
        let root = self.root.as_ref().and_then(|r| r.1.as_ref()).map(Changes::bell);
        let list: Vec<Bell> = self.list.iter().map(|w| w.0.bell()).chain(self.nudge.clone()).chain(root.clone()).collect();
        let mut ms = if secs.is_finite() { (secs.max(0.0) * 1000.0) as u32 } else { FOREVER };
        let end = (ms != FOREVER).then(|| Instant::now() + Duration::from_millis(ms as u64));
        let mut bits = 0;
        if list.is_empty() {
            std::thread::sleep(Duration::from_millis(ms as u64));
        }
        while !list.is_empty() {
            let Some(i) = wait_any(&list, ms) else { break };
            if i == self.list.len() && self.nudge.is_some() {
                return bits | SETTINGS | SLOW;
            }
            if root.is_some() && i == list.len() - 1 {
                let b = self.own();
                if b == 0 && bits == 0 {
                    ms = end.map_or(FOREVER, |e| e.saturating_duration_since(Instant::now()).as_millis() as u32);
                    continue;
                }
                if b == 0 || bits & b != 0 {
                    bits |= b;
                    break;
                }
                bits |= b;
                ms = 25;
                continue;
            }
            // ask again before reading, so a change during the read is not missed
            let (told, _, b) = &mut self.list[i];
            let (b, gone) = (*b, told.take().is_err());
            let again = bits & b != 0;
            bits |= b;
            if gone {
                self.list.swap_remove(i);
            }
            if gone || again {
                break; // a busy folder, read now and look at the rest next round
            }
            ms = 25; // writes come in twos and threes, take them together
        }
        bits
    }
}

/// Start every thread. The window takes the facts from the hub.
pub fn start(at: Places, hub: &Arc<Hub>) {
    live::start(hub, &at.store, at.app.clone(), at.brain.clone());
    watch(at, hub);
}

/// Only the files.
fn watch(at: Places, hub: &Arc<Hub>) {
    let h = hub.clone();
    crate::threads::spawn("files", move || run(Reader::new(at), &h));
}

fn run(mut r: Reader, hub: &Hub) {
    let at = &r.at;
    let mut want = vec![
        (at.store.at("terminals"), TERMINALS, false),
        (at.store.at("asks"), ASKS, false),
        (at.store.at("handoffs"), HANDOFFS, false),
        (at.store.at("week"), WEEK, false),
        (at.brain.clone(), NOTES | CALENDAR, false),
    ];
    let parent = |p: PathBuf| p.parent().map(Path::to_path_buf);
    want.extend(at.cfg.path("calendar_file").and_then(parent).filter(|p| *p != at.brain).map(|p| (p, CALENDAR, false)));
    want.extend(at.cfg.path("journal_dir").map(|p| (p, JOURNAL, false)));
    want.extend(at.cfg.path("work_dir").map(|p| (p, WORK, true)));

    let note = [&at.notes.reminders, &at.notes.tasks, &at.notes.short, &at.notes.free];
    for dir in note.into_iter().filter_map(|p| parent(p.clone())).filter(|p| *p != at.brain) {
        if !want.iter().any(|w| w.0 == dir && w.1 == NOTES) {
            want.push((dir, NOTES, false)); // a file set to live somewhere else
        }
    }

    let mut watch = Watches::new(hub.nudged());
    watch.root = Some((at.store.dir.clone(), None));
    watch.open(&want);
    let owns = r.at.store.write;
    let (mut last, mut what) = (None, ALL);
    let (mut tick, mut minute, mut swept) = (Instant::now(), Instant::now(), None::<Instant>);
    let mut beat = None::<Instant>;
    loop {
        let again = r.read(what);
        r.settle(&mut hub.always(), unix());
        if last.as_ref() != Some(&r.data) {
            hub.files(&r.data);
            last = Some(r.data.clone());
        }
        // the work folder may wait for its minute, a shut note a second, the rest is read again right away
        let rest = if owns { beat.map_or(0.0, |b| BEAT - b.elapsed().as_secs_f64()) } else { TICK };
        let soon = if again & !(WORK | NOTES) != 0 { 0.2 } else if again & NOTES != 0 { 1.0 } else { TICK };
        what = watch.wait(rest.min(soon)) | again;
        if tick.elapsed().as_secs_f64() >= TICK - 0.5 {
            tick = Instant::now();
            what |= TERMINALS | ASKS | ROOT | watch.open(&want);
        }
        if minute.elapsed().as_secs_f64() >= MINUTE {
            minute = Instant::now();
            what |= SETTINGS | SLOW | NOTES;
        }
        // the beat writes in a watched folder, so on every wake it would wake itself for ever
        if owns && beat.is_none_or(|b| b.elapsed().as_secs_f64() >= BEAT - 0.1) {
            beat = Some(Instant::now());
            let now = unix();
            let _ = claude::alive(&r.at.store, now);
            what |= watch.own(); // its own write is no news
            if let Some(t) = &mut r.tracker
                && t.look(&r.at.store, Local::now().date(), now)
            {
                what |= WEEK;
            }
            if swept.is_none_or(|t| t.elapsed().as_secs() > 86_400) {
                swept = Some(Instant::now());
                let _ = claude::sweep(&r.at.store, now);
            }
        }
    }
}

/// All the facts as json with the Python names, for tests/py/data.py.
pub fn dump(at: Places) -> Value {
    let mut r = Reader::new(at);
    r.read(ALL);
    let (d, now) = (&r.data, Local::now());
    let st = |s: claude::Status| format!("{s:?}").to_lowercase();
    let items = |v: &[reminders::Item]| -> Value {
        v.iter()
            .map(|i| json!({"line": i.line, "date": i.date.map(Date::iso).unwrap_or_default(), "what": i.what, "ctx": i.ctx,
                "area": i.area, "since": i.since, "done": i.done, "start_area": reminders::item_area(i, &r.at.cfg)}))
            .collect()
    };
    let n = &d.notes;
    let mut led = live::tokens::Ledger::load(&r.at.store).unwrap_or_default();
    led.scan(&live::tokens::log_dirs()); // counted in memory only
    led.fill(&live::tokens::log_dirs());
    let t = led.totals(now.date());
    let who = led.splits(now.date(), &mut live::tokens::Names::new(&r.at.brain, &r.at.store, live::tokens::log_dirs()));
    let rows = |v: &[live::tokens::Share]| v.iter().map(|s| json!([s.name, s.tokens, s.cost])).collect::<Value>();
    let daily: serde_json::Map<String, Value> = t.daily.iter().map(|(d, n)| (d.iso(), json!(n))).collect();
    let ev = |e: &agenda::Event| json!([e.start.0, e.title, e.all_day, e.end.map(|x| x.0)]);
    json!({
        "terminals": d.terminals.iter().map(|t| json!([t.id, t.area, t.task, st(t.status), t.size])).collect::<Value>(),
        "usage": [d.usage.pct, d.usage.reset, d.usage.week],
        "asks": d.asks.iter().map(|a| a.id.as_str()).collect::<Value>(),
        "handoffs": d.handoffs.iter().map(|h| json!([h.id, h.area, h.title, h.text, h.t])).collect::<Value>(),
        "notes": {"today": items(&n.today), "past": items(&n.past), "coming": items(&n.coming), "tasks": items(&n.tasks),
            "now": items(&n.now), "free": items(&n.free), "count": n.count},
        "shelf": d.shelf.iter().map(|i| json!([i.path, i.name, i.missing, i.folder])).collect::<Value>(),
        "events": r.events.iter().map(ev).collect::<Value>(),
        "next": d.next.as_ref().map(|e| json!([ev(e), agenda::when(e, now)])),
        "countdowns": d.today.countdowns.iter().map(|(l, n)| json!([l, n])).collect::<Value>(),
        "journal": d.today.journal.map(|(a, p)| json!({"am": a, "pm": p})),
        "night_on": d.today.night_on,
        "files": d.today.files.iter().map(|p| p.to_string_lossy()).collect::<Value>(),
        "week": {"days": d.week.days, "total": d.week.total, "last_total": d.week.last_total},
        "waiting": live::mail::waiting(&files::text(&r.at.brain.join("Now.md"))),
        "tokens": {"all": t.all, "month": t.month, "week": t.week, "last_week_so_far": t.last_week_so_far, "today": t.today,
            "cost": t.cost, "since": t.since.map(Date::iso), "daily": daily},
        "card": {"written": t.written, "cost_today": t.cost_today, "cost_week": t.cost_week, "cost_month": t.cost_month,
            "average": t.average, "streak": t.streak, "models": rows(&who.models), "areas": rows(&who.areas),
            "chats": rows(&who.chats), "hour": who.hour},
        "areas": r.at.cfg.areas.iter().map(|a| json!([a.key, a.name, a.color, a.letter, a.section, a.words])).collect::<Value>(),
    })
}

/// Which area each [app, title] pair lands in, for tests/py/data.py.
pub fn classify_all(at: &Places, pairs: &Value) -> Value {
    let rules = week::Rules::new(&at.cfg);
    let one = |p: &Value| rules.classify(p[0].as_str().unwrap_or(""), p[1].as_str().unwrap_or("")).map(String::from);
    pairs.as_array().into_iter().flatten().map(|p| json!(one(p))).collect()
}
