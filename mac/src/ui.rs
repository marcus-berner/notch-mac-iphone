//! What the notch shows and how it moves. Port of the layout, hover, hide and
//! frame timing in notch/ui.py. No calls to macOS, so all of it can be tested.
use crate::talk::{Heard, show::Bar};
use crate::capture::{Capture, Held, Key, Order, Then};
use crate::center::{Gone, Logo};
use crate::cards::{self, Btn, Card, Measure, Open, order};
use crate::data::Data;
use crate::data::agenda;
use crate::data::chat::{self, Row};
use crate::data::claude::{Account, Status, Terminal, Usage};
use crate::data::clock::{Date, Local, unix};
use crate::data::pace::{Lasts, SESSION_LEN, WEEK_LEN};
use crate::live::audio::Sound;
use crate::live::song::{Cover, Song};
use crate::hands::{Doing, LATE};
use crate::live::Say;
use crate::live::tokens::Totals;
use crate::glow::{Flare, Use};
use crate::look::*;
use crate::party::Party;
use crate::prompter::{self, Prompter};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hover {
    Pill,
    Bubble,
}

/// Seconds between frames in each state.
pub const FAST: f64 = 1.0 / 60.0; // something moves
pub const HOVER: f64 = 1.0 / 30.0; // mouse is on it, nothing moves
pub const GLOW: f64 = 0.050; // only the alert glow pulses
/// About 30 s, 15 and a quarter breaths, so it stops at its brightest and nothing jumps.
const CALM: f64 = 30.5 * std::f64::consts::PI / BREATH;
const BREATH: f64 = 3.2;
pub const REST: f64 = 0.120; // nothing moves, just watch the mouse

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Ok,
    MicOff,
    MicOn,
    Warn,
    Charge, // a bolt, the charger is in
    Low,    // the same in orange and red, the battery runs out
    Empty,
    App(Logo), // a message came in
}

impl Icon {
    /// For the words when they stand without it, in an open card.
    pub fn colour(self, th: &Theme) -> Rgba {
        match self {
            Icon::Warn => th.yellow,
            Icon::Low => ORANGE,
            Icon::Empty => th.red,
            Icon::App(_) => th.white,
            _ => th.green,
        }
    }
}

/// A short line on the closed pill, until some moment.
pub struct Toast {
    pub text: String,
    pub icon: Icon,
    until: f64,
}

/// The pages of the open bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
pub enum Face {
    List,
    Stats,
    Week, // his screen time, the switch of Card::Week turns it off
}

impl Face {
    fn mode(self) -> Mode {
        match self {
            Face::List => Mode::List,
            Face::Stats => Mode::Stats,
            Face::Week => Mode::Week,
        }
    }
}

/// Where the days of the heatmap are.
pub struct Heat {
    pub start: Date, // a Monday
    pub x: f32,
    pub y: f32,
}

impl Heat {
    /// Starts on his first week. It rolls only once today is HEAT_AHEAD weeks from the right edge.
    pub fn new(card: Rect, t: &Totals, today: Date) -> Heat {
        let monday = |d: Date| d.plus(-d.weekday());
        let first = monday(t.since.unwrap_or(today));
        let wide = 14.0 + HEAT_COLS as f32 * (HEAT_CELL + HEAT_GAP) - HEAT_GAP; // day letters and days
        Heat {
            start: first.max(monday(today).plus(-7 * (HEAT_COLS - 1 - HEAT_AHEAD))),
            x: card.x + (STATS_W - wide) / 2.0 + 14.0,
            y: card.y + 90.0,
        }
    }
    pub fn cell(&self, col: i64, row: i64) -> Rect {
        let step = HEAT_CELL + HEAT_GAP;
        Rect::new(self.x + col as f32 * step, self.y + row as f32 * step, HEAT_CELL, HEAT_CELL)
    }
    pub fn day(&self, p: (f32, f32)) -> Option<Date> {
        let step = HEAT_CELL + HEAT_GAP;
        let (col, row) = (((p.0 - self.x + 1.0) / step).floor() as i64, ((p.1 - self.y + 1.0) / step).floor() as i64);
        ((0..HEAT_COLS).contains(&col) && (0..7).contains(&row)).then(|| self.start.plus(col * 7 + row))
    }
}

/// "2:20 am"
pub fn clock(t: Local) -> String {
    let (h, m) = t.hm();
    format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" })
}

/// The facts on show. `take` fills it from the files.
pub struct Model {
    pub title: Option<String>, // the song
    pub soon: String,          // "in 12m" when an event is close
    pub ring: Option<(u8, bool)>, // the focus timer, how much of 60 is left, and in the break
    pub ticks_at: f64,         // unix time when one of the two changes next
    pub pct: Option<f32>,
    pub working: usize,
    pub done: usize,
    pub alert: Option<String>,
    pub mail: Option<String>, // "Pat replied"
    pub light: bool,
    pub pill_black: bool,
    pub hide_after: Option<f64>,
    pub data: Arc<Data>,
    raw: Arc<Data>,  // as it came, with what is hidden while he is in T3
    pub in_t3: bool, // T3 is the front window
    pub gone: bool,  // he has not touched the PC for a while
    chats: HashMap<String, (Status, bool)>, // last status, and whether a finished one was looked at
    answered: HashSet<String>,              // asks he answered, until the hook takes them away
    pub pretend: Option<Vec<Terminal>>,     // made up chats from the tray menu
    rang: Option<HashSet<String>>,          // who was waiting last time, None before the first look
    ended: Option<HashSet<String>>,         // who was finished last time, the same
}

impl Default for Model {
    fn default() -> Self {
        let mut m = Model {
            title: None,
            soon: String::new(),
            ring: None,
            ticks_at: f64::INFINITY,
            pct: None,
            working: 0,
            done: 0,
            alert: None,
            mail: None,
            light: false,
            pill_black: true,
            hide_after: None,
            data: Arc::default(),
            raw: Arc::default(),
            in_t3: false,
            gone: false,
            chats: HashMap::new(),
            answered: HashSet::new(),
            pretend: None,
            rang: None,
            ended: None,
        };
        m.take(Arc::default());
        m
    }
}

/// The name, the percent, how much of the time is gone, the words at the end, whether they warn.
pub type Meter = (&'static str, Option<f64>, Option<f64>, String, bool);

impl Model {
    /// New facts from the files.
    pub fn take(&mut self, mut d: Arc<Data>) {
        self.answered.retain(|id| d.asks.iter().any(|a| a.id == *id));
        self.raw = d.clone();
        if let Some(t) = &self.pretend {
            Arc::make_mut(&mut d).terminals = t.clone();
        }
        if !self.answered.is_empty() {
            Arc::make_mut(&mut d).asks.retain(|a| !self.answered.contains(&a.id));
        }
        // T3 shows these itself
        if self.in_t3 && d.settings.quiet_in_t3 && d.asks.iter().any(|a| a.t3) {
            Arc::make_mut(&mut d).asks.retain(|a| !a.t3);
        }
        let s = &d.settings;
        (self.light, self.pill_black, self.hide_after) = (s.light, s.pill_black, s.hide_after);
        self.pct = d.usage.pct.map(|v| v as f32);
        for t in &d.terminals {
            let c = self.chats.entry(t.id.clone()).or_insert((Status::Idle, true));
            if t.status == Status::Done && c.0 != Status::Done {
                c.1 = false; // just finished, blue until he looks
            }
            c.0 = t.status;
        }
        self.mail = d.live.mails.first().map(|m| {
            let who = m.who.split_whitespace().next().unwrap_or("Someone").trim_end_matches(',');
            let more = d.live.mails.len() - 1;
            format!("{who} replied{}", if more > 0 { format!("  +{more}") } else { String::new() })
        });
        self.title = d.live.song.as_ref().map(|s| s.title.clone()).filter(|t| !t.is_empty());
        self.data = d;
        self.alert = self.needs().map(|t| format!("{} needs you", t.area));
        self.count();
    }

    /// The same facts again, after another window came to the front.
    pub fn raw(&self) -> Arc<Data> {
        self.raw.clone()
    }

    /// A chat in T3 while he looks at T3, it already tells him there.
    fn quiet(&self, t3: bool) -> bool {
        t3 && self.in_t3 && self.data.settings.quiet_in_t3
    }

    /// The chat the pill names.
    pub fn needs(&self) -> Option<&Terminal> {
        self.data.terminals.iter().find(|t| t.status == Status::Needs && !self.quiet(t.t3))
    }

    fn first(&self, t: &Terminal) -> bool {
        self.data.settings.needs_first && t.status == Status::Needs && !self.quiet(t.t3)
    }

    /// The chats on the card, the ones that need him on top.
    pub fn rows(&self) -> Vec<&Terminal> {
        let mut all: Vec<_> = self.data.terminals.iter().collect();
        all.sort_by_key(|t| !self.first(t));
        all.truncate(LIST_MAX);
        all
    }

    /// Pretend the first chat waits for him, from the tray menu.
    pub fn show_needs(&mut self) {
        let mut t = self.data.terminals.clone();
        if t.is_empty() {
            t = sample();
            t.truncate(1);
        }
        (t[0].status, t[0].task) = (Status::Needs, "Permission to edit a file".into());
        self.pretend = Some(t);
    }

    pub fn answered(&mut self, id: &str) {
        self.answered.insert(id.into());
        self.take(self.raw.clone());
    }

    /// True when a chat or a question started waiting since the last look. Not for
    /// the ones that already waited when the notch came up. One that came while he was
    /// in T3 counts as told, unless he had left the PC.
    pub fn rings(&mut self) -> bool {
        let chats = self.data.terminals.iter().filter(|t| t.status == Status::Needs).map(|t| (format!("t:{}", t.id), t.t3));
        let now: Vec<(String, bool)> = chats.chain(self.raw.asks.iter().map(|a| (format!("a:{}", a.id), a.t3))).collect();
        let new = self.rang.as_ref().is_some_and(|old| now.iter().any(|(k, t3)| !old.contains(k) && self.told(*t3)));
        self.rang = Some(now.into_iter().map(|n| n.0).collect());
        new
    }

    /// Whether a new one makes a sound.
    fn told(&self, t3: bool) -> bool {
        self.gone || !self.quiet(t3)
    }

    /// True when a chat finished since the last look, by the same rule.
    pub fn finished(&mut self) -> bool {
        let done = || self.data.terminals.iter().filter(|t| t.status == Status::Done);
        let new = self.ended.as_ref().is_some_and(|old| done().any(|t| !old.contains(&t.id) && self.told(t.t3)));
        self.ended = Some(done().map(|t| t.id.clone()).collect());
        new
    }

    /// The countdown and the focus ring for the closed pill. True when one changed.
    pub fn count_down(&mut self, now: Local) -> bool {
        let near = |e: &&agenda::Event| !e.all_day && (1..=SOON_MIN * 60).contains(&(e.start.0 - now.0));
        let soon = self.data.next.as_ref().filter(near).map(|e| agenda::countdown(e, now)).unwrap_or_default();
        let t = unix();
        let ring = self.data.live.focus.map(|f| (f.ring(t), f.rest));
        let event = self.data.next.as_ref().filter(|e| !e.all_day).and_then(|e| agenda::ticks_in(e.start.0 - now.0, SOON_MIN));
        let focus = self.data.live.focus.map(|f| f.ticks_at(t));
        // the clock above has whole seconds only, and it is up to 16 ms behind this one
        self.ticks_at = event.map_or(f64::INFINITY, |s| t.floor() + s as f64 + 0.02).min(focus.unwrap_or(f64::INFINITY));
        let new = soon != self.soon || ring != self.ring;
        (self.soon, self.ring) = (soon, ring);
        new
    }

    pub fn cover(&self) -> Option<&Arc<Cover>> {
        self.data.live.song.as_ref()?.cover.as_ref()
    }
    pub fn muted(&self) -> bool {
        self.data.live.mic_muted == Some(true)
    }

    pub fn tokens(&self) -> Option<&Totals> {
        self.data.live.tokens.as_deref()
    }

    /// Something waits for him, so the notch stays up and glows.
    pub fn waiting(&self) -> bool {
        self.alert.is_some() || self.mail.is_some() || !self.data.asks.is_empty()
    }

    /// Finished and he has not looked yet.
    pub fn fresh(&self, t: &Terminal) -> bool {
        t.status == Status::Done && self.chats.get(&t.id).is_some_and(|c| !c.1)
    }

    /// He cleared these from the notification center. Not the ones that wait for him.
    pub fn seen(&mut self, gone: &[Gone]) {
        for g in gone {
            if let Gone::Chat(id) = g && let Some(c) = self.chats.get_mut(id) {
                c.1 |= c.0 == Status::Done;
            }
        }
        self.count();
    }

    /// He opened the list, so the finished chats count as seen.
    fn looked(&mut self) {
        for t in &self.data.terminals {
            if let Some(c) = self.chats.get_mut(&t.id) {
                c.1 |= t.status == Status::Done;
            }
        }
        self.count();
    }

    fn count(&mut self) {
        let has = |st, t: &&Terminal| t.status == st;
        self.working = self.data.terminals.iter().filter(|t| has(Status::Working, t)).count();
        self.done = self.data.terminals.iter().filter(|t| self.fresh(t)).count();
    }

    /// Both Claude accounts, None with one or with the switch off.
    pub fn both(&self) -> Option<&[Account]> {
        self.data.accounts.get(..ACCOUNTS.len())
    }

    /// How long the session and the week last at this pace, None with too little to go on.
    pub fn lasts(&self, u: &Usage) -> Option<(String, String)> {
        if u.pct.is_none() || !self.data.settings.chat_rows || (u.lasts, u.week_lasts) == (None, None) {
            return None;
        }
        let ses = match u.lasts {
            Some(Lasts::Until(t)) => Local::from_unix(t).map(|t| format!("At this pace it lasts until {}", clock(t))),
            Some(Lasts::Whole) => Some("At this pace it lasts to the reset".into()),
            None => None,
        };
        let week = match u.week_lasts {
            Some(Lasts::Until(t)) => Local::from_unix(t).map(|t| format!("until {} {}", t.date().day_name(), clock(t).replace(":00", ""))),
            Some(Lasts::Whole) => Some("lasts the week".into()),
            None => None,
        };
        Some((ses.unwrap_or_default(), week.unwrap_or_default()))
    }

    /// "resets 2:20 am", or "resets Sat" on another day. An old reading says from when it is.
    pub fn reset_texts(&self, u: &Usage) -> (String, String) {
        let at = |word: &str, t: f64| {
            let Some(t) = Local::from_unix(t) else { return String::new() };
            let day = t.date();
            if day == Local::now().date() { format!("{word} {}", clock(t)) } else { format!("{word} {}", &day.day_name()[..3]) }
        };
        let resets = |t: Option<f64>| t.map(|t| at("resets", t)).unwrap_or_default();
        let ses = match u.old {
            true => at("from", u.t),
            // a session is never longer than 5 hours, so the time alone is clear past midnight too
            false => u.reset.and_then(Local::from_unix).map(|t| format!("resets {}", clock(t))).unwrap_or_default(),
        };
        (ses, resets(u.week_reset))
    }

    /// Session then week of one account: the percent, how much of the time is gone, the words
    /// at the right end and whether they warn.
    pub fn bars(&self, u: &Usage, now: f64) -> [Meter; 2] {
        let when = |t: f64, day: bool| {
            let Some(t) = Local::from_unix(t) else { return String::new() };
            let far = day && t.date() != Local::now().date();
            let day = if far { format!("{} ", &t.date().day_name()[..3]) } else { String::new() };
            day + &clock(t).replace(":00", "")
        };
        let one = |name, pct: Option<f64>, reset: Option<f64>, len: f64, lasts, day| {
            let gone = reset.map(|r| (1.0 - (r - now) / len).clamp(0.0, 1.0));
            let (words, warn) = match (pct, lasts) {
                (None, _) => ("has reset".into(), false),
                _ if u.old => (format!("from {}", when(u.t, true)), false),
                (_, Some(Lasts::Until(t))) => (format!("out {}", when(t, day)), true),
                _ => (reset.map(|r| format!("resets {}", when(r, day))).unwrap_or_default(), false),
            };
            (name, pct, gone, words, warn)
        };
        [
            one("Session", u.pct, u.reset, SESSION_LEN, u.lasts, false),
            one("Week", u.week, u.week_reset, WEEK_LEN, u.week_lasts, true),
        ]
    }

    /// The song, the sound and the mic in words, for --do.
    pub fn facts(&self) -> [(&'static str, String); 3] {
        let l = &self.data.live;
        [
            ("Song", l.song.as_ref().map_or("Spotify is not open".into(), song_words)),
            ("Sound", sound_words(l.sound, l.volume)),
            ("Mic", l.mic_muted.map_or("none found", |m| if m { "muted" } else { "on" }).into()),
        ]
    }

    /// Room at the right end of the closed pill for the countdown, the focus ring and the muted mic.
    pub fn extra(&self, measure: &dyn Measure) -> f32 {
        let soon = if self.soon.is_empty() { 0.0 } else { measure.width(&self.soon, 12.0) + 10.0 };
        soon + if self.muted() { MIC_W } else { 0.0 } + if self.ring.is_some() { RING_W } else { 0.0 }
    }

    pub fn pct_text(&self) -> String {
        self.pct.map(|v| format!("{}%", v.round_ties_even() as i32)).unwrap_or_default()
    }
    pub fn dots_w(&self) -> f32 {
        let n = (self.working + self.done) as f32;
        if n > 0.0 { n * 7.0 + (n - 1.0) * 5.0 } else { 0.0 }
    }
    pub fn pct_gap(&self) -> f32 {
        if self.pct.is_some() && self.working + self.done > 0 { 8.0 } else { 0.0 }
    }
}

/// Made up chats, for the tray menu and the checks.
pub fn sample() -> Vec<Terminal> {
    let chat = |id: &str, area: &str, task: &str, status, size| Terminal {
        id: id.into(),
        area: area.into(),
        task: task.into(),
        status,
        size,
        t3: false,
        since: 0.0,
    };
    vec![
        chat("a", "Work", "Updating the project plan template", Status::Working, 81_519),
        chat("b", "Club", "Cutting the sponsor deck from 78 slides down to about 25", Status::Working, 152_000),
        chat("c", "School", "Practice exam notes", Status::Done, 0),
    ]
}

/// "Midnight City, M83, paused, shuffle on"
fn song_words(s: &Song) -> String {
    if s.title.is_empty() {
        return "nothing playing".into();
    }
    let mut out = vec![s.title.as_str(), s.artist.as_str()];
    out.push(if s.playing { "" } else { "paused" });
    out.push(["", "shuffle on", "Smart Shuffle on"][s.shuffle.min(2) as usize]);
    out.push(["", "repeats this song", "repeats the list"][s.repeat.min(2) as usize]);
    out.retain(|w| !w.is_empty());
    out.join(", ")
}

/// "AirPods, Spotify at 60%"
fn sound_words(s: Sound, volume: Option<f32>) -> String {
    let mut out = s.current.unwrap_or("another output").to_string();
    if let Some(v) = volume {
        out += &format!(", Spotify at {:.0}%", v * 100.0);
    }
    match (s.busy, s.failed) {
        (Some(n), _) => out + &format!(", connecting {n}"),
        (_, Some(n)) => out + &format!(", could not connect {n}"),
        _ => out,
    }
}

/// Where the letters of the typed line are, the painter notes it for the mouse.
pub struct Line {
    pub area: Rect,
    pub stops: Vec<f32>, // the left edge of each letter, and the end
    pub first: usize,    // which letter the first one is
}

pub struct Ui {
    pub model: Model,
    pub cap: Capture, // Alt+Space, wins over everything while it is open
    pub quiz: crate::quiz::Quiz, // what he picked for a question so far
    pub line: RefCell<Option<Line>>,
    pub talk: Option<Bar>, // while he dictates
    pub prompt: Option<Prompter>, // the teleprompter, until he closes it
    pub prompt_speed: u32,        // his last one
    pub hands: Option<Doing>,     // the order that runs, or how it ended
    pub answers: bool,            // Ctrl+Alt+Y and N may answer a permission card
    ran_at: f64,                  // when the last order was over
    pub seen: bool,               // macOS does not hide us from screen shares, the teleprompter says so
    pub caret: bool,  // it blinks
    pub mail: bool,   // this run may archive his email
    pub pill: Shape,
    pub bub: Shape,
    pub bub_on: Spring,
    pub shown: Spring,
    pub lightk: Spring,
    pub hover: Option<Hover>,
    pub page: Face,             // chats or token stats
    pub heat_day: Option<Date>, // the day under the mouse
    pub toast: Option<Toast>,
    pub preview: Option<Use>, // a light from the tray menu or a check, the window plays it
    pub flare: Option<Flare>,  // the light hit the notch, it glows
    pub open: Open,             // what is open on the card
    pub buttons: RefCell<Vec<(Btn, Rect)>>, // what can be clicked, the painter fills it
    pub slider: Cell<Option<Rect>>,
    pub volume: Option<f32>,    // while he drags it
    pub sliders: RefCell<Vec<(String, Rect)>>, // the same for each program
    pub app: Option<(String, f32)>,
    pub drop_in: bool,          // files are held over the notch
    pub mouse: (f32, f32),
    pub party: Party,
    pub owns: bool,             // this run may change things
    pub screen: String,         // the one it is on, for Settings
    hot: u128,                  // the buttons under the mouse when it was last drawn
    changed: bool,              // something went away by itself, draw again
    pressed: u32,               // mic key presses already shown
    odo: Option<f64>,           // the total on show, rolls up to the real one
    wheel: (f64, f32, bool),    // last turn, how far, and whether it may still flip
    left_at: Option<f64>,
    last_near: f64,
    last: f64,
    lit: (String, f64), // what waits for him, and since when
    hold_h: f32,
}

/// How bright the glow is, this long after it came on.
pub fn pulse(t: f64) -> f32 {
    0.65 + 0.35 * (t * BREATH).sin() as f32
}

impl Ui {
    pub fn new(model: Model, now: f64) -> Self {
        Ui {
            model,
            cap: Capture::default(),
            quiz: Default::default(),
            line: RefCell::default(),
            talk: None,
            prompt: None,
            prompt_speed: prompter::SPEED,
            hands: None,
            answers: true,
            ran_at: f64::MIN,
            seen: false,
            caret: true,
            mail: false,
            pill: Shape::new(150.0, 36.0, 18.0),
            bub: Shape::new(0.0, 36.0, 18.0),
            bub_on: Spring::new(0.0),
            shown: Spring::with(1.0, 200.0, 1.0),
            lightk: Spring::with(0.0, 200.0, 1.0),
            hover: None,
            page: Face::List,
            heat_day: None,
            toast: None,
            preview: None,
            flare: None,
            open: Open::default(),
            buttons: RefCell::default(),
            slider: Cell::new(None),
            volume: None,
            sliders: RefCell::default(),
            app: None,
            drop_in: false,
            mouse: (-9999.0, -9999.0),
            party: Party::default(),
            owns: false,
            screen: "Main".into(),
            hot: 0,
            changed: false,
            pressed: 0,
            odo: None,
            wheel: (f64::MIN, 0.0, true),
            left_at: None,
            last_near: now,
            last: now,
            lit: (String::new(), now),
            hold_h: 0.0,
        }
    }

    /// New facts. The mic key also gets a line on the pill.
    pub fn news(&mut self, d: Arc<Data>, now: f64) {
        let (n, muted) = d.live.pressed;
        if n != self.pressed {
            self.pressed = n;
            let (text, icon) = match muted {
                Some(true) => ("Mic muted", Icon::MicOff),
                Some(false) => ("Mic on", Icon::MicOn),
                None => ("No microphone found", Icon::Warn),
            };
            self.tell(text, icon, now);
        }
        if d.settings.voice_control && !self.model.data.settings.voice_control {
            // the notch may have come back from a crash in the middle of an order
            (self.answers, self.ran_at) = (false, now);
        }
        self.model.take(d);
        self.tidy_card();
        let all = self.model.tokens().map_or(0, |t| t.all);
        if self.owns && self.party.due(all) {
            self.last_near = now; // bring the notch back if it was hidden
            self.party.start(all / 1_000_000_000, now);
        }
    }

    /// A short line on the closed pill, or at the foot of an open card.
    pub fn tell(&mut self, text: impl Into<String>, icon: Icon, now: f64) {
        self.toast = Some(Toast { text: text.into(), icon, until: now + TOAST_FOR });
        self.last_near = now;
    }

    /// What the button thread answered. What comes back is for that thread again.
    pub fn hear(&mut self, s: Say, now: f64) -> Option<Btn> {
        self.changed = true;
        match s {
            Say::Card(said) => {
                if !self.cap.answer(&said, now) {
                    // he closed the card meanwhile
                    let icon = if said.is_ok() { Icon::Ok } else { Icon::Warn };
                    self.tell(said.unwrap_or_else(|e| e), icon, now);
                }
            }
            Say::Filed(f) => self.cap.last = f,
            Say::Letters(got) => self.cap.letters(got, now),
            Say::Replied(id, got) => return self.cap.replied(id, got, now).map(order),
            Say::Talk(id, what) => {
                if what == Heard::Start {
                    self.talk = Some(Bar::new(id, now));
                }
                // an older take may still finish while he talks again
                if self.talk.as_mut().is_some_and(|b| b.id == id && !b.hear(what, now)) {
                    self.talk = None;
                }
            }
            Say::Prompt(text) => {
                self.prompt = Some(Prompter::new(&text, self.prompt_speed));
                self.hover = None; // the card he came from is closed
            }
            Say::Hands(n) => {
                if n.runs() {
                    self.answers = false;
                } else if self.working() {
                    self.ran_at = now;
                }
                self.hands = Doing::after(self.hands.take(), n, now);
            }
            Say::Toast(text, icon) => self.tell(text, icon, now),
            Say::Undo { id, text } => self.open.undo = Some(cards::Line { text, id, until: now + UNDO_FOR }),
            Say::Item(text) => self.open.said = Some(cards::Line { text, id: String::new(), until: now + SAID_FOR }),
        }
        None
    }

    /// Hands runs an order.
    pub fn working(&self) -> bool {
        self.hands.as_ref().is_some_and(Doing::runs)
    }

    /// Alt+Space opens the card and closes it again.
    pub fn capture(&mut self, measure: &dyn Measure) {
        if self.cap.on && self.cap.flash().is_none() { self.cap.close() } else { self.cap.open() }
        self.changed = true;
        self.relayout(measure);
    }

    /// Another window has the keyboard now.
    pub fn away(&mut self, measure: &dyn Measure) {
        if self.cap.on && self.cap.flash().is_none() {
            self.cap.close();
            self.changed = true;
            self.relayout(measure);
        }
    }

    pub fn key(&mut self, k: Key, held: Held, now: f64, measure: &dyn Measure) -> Option<Then> {
        if k == Key::Esc && self.working() {
            return None; // that one is for hands
        }
        let then = self.cap.key(k, held, now, self.mail);
        let then = if self.cap.asks { self.answer_typed(then) } else { then };
        self.changed = true;
        self.relayout(measure);
        then
    }

    /// Enter on a typed answer. His words stay when the question is gone.
    fn answer_typed(&mut self, then: Option<Then>) -> Option<Then> {
        let Some(Then::Order(Order::Chat(id, text))) = then else { return then };
        match self.typed(&id, text) {
            Ok(b) => {
                self.cap.close();
                b.map(Then::Press)
            }
            Err(()) => {
                self.cap.refuse("That question is closed already");
                None
            }
        }
    }

    pub fn type_in(&mut self, text: &str, measure: &dyn Measure) {
        self.cap.insert(text);
        self.changed = true;
        self.relayout(measure);
    }

    /// The mouse on the typed line. A click puts the caret there, a drag or Shift selects,
    /// a double click takes the word. False when it is not on the line.
    pub fn point(&mut self, p: (f32, f32), select: bool, word: bool, dragging: bool) -> bool {
        if !self.cap.on || self.cap.inbox.is_some() || self.cap.flash().is_some() {
            return false;
        }
        let Some(l) = &*self.line.borrow() else { return false };
        if !dragging && !l.area.contains(p) {
            return false;
        }
        let far = |i: &usize| (l.stops[*i] - p.0).abs();
        let i = (0..l.stops.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0) + l.first;
        if word { self.cap.pick_word(i) } else { self.cap.place(i, select) }
        self.changed = true;
        true
    }

    /// What is told about the opened chat.
    pub fn story(&self) -> Vec<Row> {
        let s = self.model.data.live.story.as_deref();
        chat::rows(s.filter(|s| Some(&s.id) == self.open.chat.as_ref()))
    }
    /// How much taller the opened chat makes its row.
    pub fn story_h(&self) -> f32 {
        if self.open.chat.is_none() { 0.0 } else { self.story().len() as f32 * STORY_ROW + STORY_FOOT + STORY_GAP * 2.0 }
    }

    /// How much taller this chat's row is: opened, or on top because it needs him.
    pub fn more(&self, t: &Terminal) -> f32 {
        match &self.open.chat {
            Some(id) if *id == t.id => self.story_h(),
            None if self.model.first(t) && self.model.rows()[0].id == t.id => NEED_H,
            _ => 0.0,
        }
    }

    /// How tall all the chats are together.
    pub fn rows_h(&self) -> f32 {
        let rows = self.model.rows();
        rows.len().max(1) as f32 * LIST_ROW + rows.iter().map(|t| self.more(t)).sum::<f32>()
    }

    /// The token strip and the page dots, an opened chat takes their place.
    fn tokens_h(&self) -> f32 {
        if self.open.chat.is_some() || self.faces().len() < 2 {
            return 0.0;
        }
        FOOT + 4.0 + if self.model.tokens().is_some() { TOKENS_H } else { 0.0 }
    }

    /// The other chats under a permission while the mouse is on it, as many as fit. The
    /// question stays where it is, so its buttons do not move away from the mouse.
    pub fn others(&self, sheet: f32) -> Vec<&Terminal> {
        let Some(a) = self.asked().filter(|a| a.questions.is_empty()) else { return vec![] };
        if self.hover != Some(Hover::Bubble) || !self.model.data.settings.needs_first {
            return vec![];
        }
        let room = ((WIN_H - 4.0 - TOP - sheet - UNDER) / LIST_ROW).max(0.0) as usize;
        self.model.rows().into_iter().filter(|t| t.id != a.sid).take(room).collect()
    }

    /// Where the chats begin on the card.
    pub fn head(&self) -> f32 {
        LIST_HEAD + self.parts().iter().sum::<f32>()
    }

    /// The heights over the chats: the graph, the usage and the PC. The PC goes first when an
    /// opened chat needs the room, then the graph, so the chats never run off the window.
    pub fn parts(&self) -> [f32; 3] {
        let (m, d) = (&self.model, &self.model.data);
        let pc = if d.settings.pc_stats && d.live.pc.is_some() { PC_H } else { 0.0 };
        let (graph, used, least) = match m.both() {
            Some(_) => (GRAPH_H, BARS_H, 0.0),
            None if m.pct.is_none() => (0.0, 0.0, 0.0),
            None => {
                let line = USAGE_H + if m.lasts(&d.usage).is_some() { PACE_H } else { 0.0 };
                (0.0, line, line)
            }
        };
        let rest = self.rows_h() + 12.0 + self.tokens_h();
        let fits = |p: &[f32; 3]| TOP + LIST_HEAD + p.iter().sum::<f32>() + rest <= WIN_H - 4.0;
        let ways = [[graph, used, pc], [graph, used, 0.0], [0.0, used, pc], [0.0, used, 0.0]];
        ways.into_iter().find(fits).unwrap_or([0.0, least, 0.0])
    }

    /// The outputs are open, with the volume of each program under them.
    pub fn mixing(&self) -> bool {
        self.model.data.settings.app_volumes && self.open.outputs && self.pill.mode == Some(Mode::Card(Card::Song))
    }

    /// The chats card is open and shows how busy the PC is.
    pub fn gauges(&self) -> bool {
        self.model.data.settings.pc_stats && self.hover == Some(Hover::Bubble) && self.bub.mode == Some(Mode::List)
    }

    pub fn relayout(&mut self, measure: &dyn Measure) {
        self.sync_quiz();
        self.light_up();
        if self.cap.on {
            return self.lay_capture(measure);
        }
        if let Some(b) = &mut self.talk {
            b.lay(measure);
            self.pill.target(TALK_W, TALK_H, 24.0);
            self.pill.set_mode(Mode::Talk);
            self.bub_on.t = 0.0;
            return;
        }
        if self.hands.is_some() && self.hover == Some(Hover::Pill) {
            self.hover = None; // no card while its pill is there
        }
        if let Some(b) = self.prompt.as_mut().filter(|_| self.hands.is_none()) {
            b.lay(measure);
            self.pill.target(PROMPT_W, PROMPT_H, CARD_R);
            self.pill.set_mode(Mode::Prompt);
            self.bub_on.t = 0.0;
            return;
        }
        // a waiting mail keeps its bubble under the mouse, so a click can open it
        let open = self.hover == Some(Hover::Bubble) && (self.model.alert.is_some() || self.model.mail.is_none());
        if self.hover != Some(Hover::Pill) {
            self.forget_card();
        }
        if self.hover != Some(Hover::Bubble) || self.page != Face::List {
            self.open.chat = None;
        }
        if open {
            self.model.looked();
        }
        if self.hover != Some(Hover::Bubble) {
            self.page = Face::List;
        }
        self.page = *self.faces().iter().rfind(|f| **f <= self.page).unwrap_or(&Face::List);
        let m = &self.model;
        let asked = !m.data.asks.is_empty();
        let small = if asked {
            Some(Mode::Ask)
        } else if m.alert.is_some() {
            Some(Mode::Alert)
        } else if m.mail.is_some() {
            Some(Mode::Mail)
        } else if m.pct.is_some() || m.working + m.done > 0 {
            Some(Mode::Dots)
        } else {
            None
        };
        let (pm, bm) = match self.hover {
            Some(Hover::Bubble) if open && !asked && self.hands.is_some() => {
                (Mode::Hands, Some(self.page.mode()))
            }
            _ if self.hands.is_some() => (Mode::Hands, small),
            Some(Hover::Bubble) if open && !asked => {
                (Mode::Cover, Some(self.page.mode()))
            }
            Some(Hover::Pill) => (Mode::Card(self.card()), small),
            _ => (if self.toast.is_some() { Mode::Toast } else { Mode::Rest }, small),
        };
        let (w, h, r) = match pm {
            Mode::Card(_) => {
                let (w, h) = self.card_size(measure);
                (w, h, CARD_R)
            }
            Mode::Rest => {
                let w = m.title.as_ref().map_or(36.0, |t| (38.0 + measure.width(t, 12.0) + 16.0).clamp(96.0, 190.0));
                (w + m.extra(measure), 36.0, 18.0)
            }
            Mode::Hands => {
                let line = self.hands.as_ref().map_or("", |d| &d.line);
                let line = self.toast.as_ref().map_or(line, |t| &t.text);
                ((HANDS_X * 2.0 + measure.width(line, 13.0) + 4.0).clamp(150.0, HANDS_MOST), HANDS_H, HANDS_H / 2.0)
            }
            Mode::Toast => {
                let t = self.toast.as_ref().map_or("", |t| &t.text);
                ((29.0 + measure.width(t, 12.0) + 16.0).min(260.0) + 4.0, 36.0, 18.0)
            }
            _ => (36.0, 36.0, 18.0),
        };
        self.pill.target(w, h, r);
        self.pill.set_mode(pm);
        if !matches!(pm, Mode::Card(_)) {
            self.hold_h = 0.0;
        }
        if let Some(bm) = bm {
            let (w, h, r) = match bm {
                Mode::Alert => {
                    let t = m.alert.as_deref().unwrap_or_default();
                    ((29.0 + measure.width(t, 12.0) + 16.0).min(260.0), 36.0, 18.0)
                }
                Mode::Mail => {
                    let t = m.mail.as_deref().unwrap_or_default();
                    ((29.0 + measure.width(t, 12.0) + 16.0).min(260.0) + MAIL_X, 36.0, 18.0)
                }
                Mode::Ask => {
                    let h = self.sheet(measure).h;
                    let n = self.others(h).len() as f32;
                    (ASK_W, h + if n > 0.0 { n * LIST_ROW + UNDER } else { 0.0 }, 26.0)
                }
                Mode::Stats => (STATS_W, STATS_H, 28.0),
                Mode::Week => (STATS_W, WEEK_H, 28.0),
                Mode::List => {
                    (LIST_W, self.head() + self.rows_h() + 12.0 + self.tokens_h(), 28.0)
                }
                _ => ((28.0 + m.dots_w() + m.pct_gap() + measure.width(&m.pct_text(), 13.0)).max(52.0), 36.0, 18.0),
            };
            self.bub.target(w, h, r);
            self.bub.set_mode(bm);
        }
        self.bub_on.t = if bm.is_some() { 1.0 } else { 0.0 };
    }

    /// The card for Alt+Space takes the place of everything else.
    fn lay_capture(&mut self, measure: &dyn Measure) {
        self.bub_on.t = 0.0;
        if let Some(b) = &mut self.cap.inbox {
            if b.turned() {
                self.pill.next_slide = if matches!(self.pill.mode, Some(Mode::Inbox(_))) { b.dir } else { 0.0 };
            }
            self.pill.target(CAP_W, if b.now().is_some() { INBOX_H } else { 150.0 }, CARD_R);
            return self.pill.set_mode(Mode::Inbox(b.side));
        }
        if let Some(said) = self.cap.flash() {
            self.pill.target((29.0 + measure.width(said, 12.0) + 16.0).min(260.0) + 10.0, 40.0, 20.0);
            return self.pill.set_mode(Mode::Filed);
        }
        self.cap.clips.clone_from(&self.model.data.live.clips);
        self.cap.focus = self.model.data.live.focus;
        self.cap.grab = self.model.data.settings.grab;
        self.cap.prompt = self.model.data.settings.prompter;
        self.cap.snippets = self.model.data.settings.snippets;
        let row = |on: bool, h: f32| if on { h } else { 0.0 };
        let c = &self.cap;
        let h = row(!c.chips().is_empty(), 32.0) + row(!c.preview().is_empty(), 26.0) + row(c.row().is_some(), 14.0 + CAP_ROW);
        self.pill.target(CAP_W, PAD + 26.0 + h + 12.0 + 16.0 + PAD - 2.0, CARD_R);
        self.pill.set_mode(Mode::Line);
    }

    fn place(&self, k: f32, pw: f32, ph: f32, on: f32, bw: f32, bh: f32) -> (Rect, Rect) {
        let bw = bw * on;
        let total = pw * k + if on > 0.01 { GAP * k + bw } else { 0.0 };
        let x0 = (WIN_W - total) / 2.0;
        (Rect::new(x0, TOP, pw * k, ph), Rect::new(x0 + pw * k + GAP * k, TOP, bw, bh))
    }

    /// Pill and bubble in window units, and how far the bubble is shown.
    pub fn rects(&self) -> (Rect, Rect, f32) {
        let on = self.bub_on.v.clamp(0.0, 1.0);
        let (p, b) =
            self.place(self.shown.v.clamp(0.0, 1.0), self.pill.w.v, self.pill.h.v, on, self.bub.w.v, self.bub.h.v);
        (p, b, on)
    }

    /// Move everything on to `now`. `mouse` is in window units.
    pub fn step(&mut self, now: f64, mouse: (f32, f32), measure: &dyn Measure) {
        // cut long gaps into small steps, a spring blows up on a big one
        let mut dt = (now - self.last).clamp(0.0, 0.05) as f32;
        self.last = now;
        self.quiz.step(now);
        self.mouse = mouse;
        self.check_hover(now, mouse, measure);
        if self.toast.as_ref().is_some_and(|t| now >= t.until) {
            self.toast = None;
            self.changed = true;
            self.relayout(measure);
        }
        if self.hands.take_if(|d| d.over(now)).is_some() {
            self.changed = true;
            self.relayout(measure);
        }
        self.changed |= self.hands.as_ref().is_some_and(|d| d.glow(now) > 0.0);
        let answers = !self.working() && now >= self.ran_at + LATE;
        self.changed |= answers != self.answers;
        self.answers = answers;
        if let Some(b) = &mut self.talk {
            self.last_near = now;
            let (had, live) = (b.words.len(), b.live());
            let stays = b.step(dt, now);
            self.changed |= live || !stays;
            if !stays {
                self.talk = None;
            }
            if !stays || self.talk.as_ref().is_some_and(|b| b.words.len() != had) {
                self.relayout(measure);
            }
        }
        // it waits while Alt+Space or his dictation is over it
        if self.pill.mode == Some(Mode::Prompt) && let Some(b) = &mut self.prompt {
            self.changed |= b.step(dt);
        }
        if self.cap.on {
            self.last_near = now;
            if self.cap.faded(now) {
                self.cap.close();
                self.changed = true;
                self.relayout(measure);
            }
            let old = self.cap.inbox.as_mut().and_then(|b| b.toast.take_if(|t| now >= t.1));
            let caret = now.rem_euclid(1.0) < 0.6;
            self.changed |= old.is_some() || caret != self.caret;
            self.caret = caret;
        }
        for l in [&mut self.open.undo, &mut self.open.said] {
            self.changed |= l.take_if(|l| now >= l.until).is_some();
        }
        // a wheel notch glides, like on a phone
        let gap = self.open.scroll_to - self.open.scroll;
        self.open.scroll = if gap.abs() < 0.5 { self.open.scroll_to } else { self.open.scroll + gap * 0.25 };
        self.changed |= self.flare.take_if(|f| f.over(now)).is_some();
        if self.party.step(dt, now) {
            self.last_near = now;
        }
        let waking = mouse.0 >= 0.0 && mouse.0 < WIN_W && mouse.1 >= -2.0 && mouse.1 < WAKE_ZONE_H;
        if self.hover.is_some() || waking {
            self.last_near = now;
        }
        // a muted mic stays on screen like a recording light
        let held = self.cap.on || self.talk.is_some() || self.prompt.is_some() || self.hands.is_some() || self.model.waiting() || self.model.muted() || self.toast.is_some() || self.drop_in;
        let want = held || self.model.hide_after.is_none_or(|s| now - self.last_near < s);
        self.shown.t = if want { 1.0 } else { 0.0 };
        self.roll(dt as f64);
        let card = self.rects().1;
        self.heat_day = match self.model.tokens() {
            Some(t) if self.bub.mode == Some(Mode::Stats) => Heat::new(card, t, Local::now().date()).day(mouse),
            _ => None,
        };
        while dt > 0.0 {
            let d = dt.min(0.02);
            dt -= d;
            self.pill.step(d);
            self.bub.step(d);
            self.bub_on.step(d);
            self.shown.step(d);
        }
    }

    fn check_hover(&mut self, now: f64, mouse: (f32, f32), measure: &dyn Measure) {
        if self.cap.on || self.talk.is_some() || self.prompt.is_some() {
            return; // the card stays wherever the mouse is
        }
        let mut new = None;
        if self.shown.v >= 0.6 || self.bub_on.t > 0.0 {
            let (mut p, b, on) = self.rects();
            if matches!(self.pill.mode, Some(Mode::Card(_))) {
                self.hold_h = self.hold_h.max(p.h);
                p.h = self.hold_h;
            }
            let near = |r: Rect| Rect::new(r.x - 4.0, r.y - TOP, r.w + 8.0, r.h + TOP + 4.0).contains(mouse);
            if self.hands.is_some() && near(p) {
                // its own button, no card
            } else if near(p) {
                new = Some(Hover::Pill);
            } else if on > 0.5 && near(b) {
                new = Some(Hover::Bubble);
            }
            if (self.volume.is_some() || self.app.is_some() || self.drop_in) && self.hands.is_none() {
                new = Some(Hover::Pill); // he may drag past the edge
            }
            if new.is_none() && self.hover.is_some() {
                let left = *self.left_at.get_or_insert(now);
                if now - left < CLOSE_DELAY {
                    return;
                }
            }
        }
        self.left_at = None;
        if new != self.hover {
            self.hover = new;
            self.relayout(measure);
        }
    }

    /// The total eases up after each count.
    fn roll(&mut self, dt: f64) {
        let Some(goal) = self.model.tokens().map(|t| t.all as f64) else { return };
        let v = self.odo.filter(|v| *v <= goal).unwrap_or(goal);
        let gap = goal - v;
        let step = (gap * (dt * 1.4).min(1.0)).max(gap.min(7919.0 * dt * 60.0));
        self.odo = Some(if gap < 1.0 { goal } else { v + step });
    }
    pub fn odometer(&self, all: u64) -> u64 {
        self.odo.map_or(all, |v| v as u64)
    }
    fn rolling(&self) -> bool {
        let goal = self.model.tokens().map(|t| t.all);
        self.bub.mode == Some(Mode::Stats) && self.odo.is_some_and(|v| Some(v as u64) != goal)
    }

    /// The page dots at the bottom of the open bubble, with the area a click may hit.
    pub fn page_dots(&self, card: Rect) -> Vec<(Face, Rect)> {
        let f = self.faces();
        let x = card.cx() - 6.0 * f.len() as f32;
        f.iter().enumerate().map(|(i, p)| (*p, Rect::new(x + i as f32 * 12.0, card.bottom() - 24.0, 12.0, 22.0))).collect()
    }
    /// The pages there is something for.
    fn faces(&self) -> &'static [Face] {
        match (self.model.tokens().is_some(), self.model.data.settings.cards.contains(&Card::Week)) {
            (false, false) => &[Face::List],
            (true, false) => &[Face::List, Face::Stats],
            (false, true) => &[Face::List, Face::Week],
            (true, true) => &[Face::List, Face::Stats, Face::Week],
        }
    }
    pub fn chats(&mut self, page: Face) {
        if page != self.page {
            self.bub.next_slide = if page > self.page { 1.0 } else { -1.0 };
            self.page = page;
        }
    }

    /// The button at a spot. What comes back is for the window to do.
    pub fn click(&mut self, p: (f32, f32), right: bool, measure: &dyn Measure) -> Option<Btn> {
        let hit = self.buttons.borrow().iter().find(|(b, r)| b.hit(r, p)).map(|(b, _)| b.clone());
        let hit = match hit {
            Some(Btn::OpenMail(id)) if right => Btn::Dismiss(id),
            Some(b) => b,
            None => return None,
        };
        let out = match hit {
            Btn::Swipe(k) => match self.cap.key(k, Held::default(), self.last, self.mail) {
                Some(Then::Order(o)) => Some(order(o)),
                _ => None,
            },
            hit => self.press(hit),
        };
        self.relayout(measure);
        self.changed = true;
        out
    }

    /// Files are held over the notch, or not any more.
    pub fn hold(&mut self, on: bool, now: f64, measure: &dyn Measure) {
        self.drop_in = on;
        self.last_near = now;
        if on && self.prompt.is_none() {
            self.hover = Some(Hover::Pill);
            self.flip(Card::Shelf);
        }
        self.relayout(measure);
        self.changed = true;
    }

    /// The volume at this spot, when it is on the slider or he is dragging it.
    pub fn drag_volume(&mut self, p: (f32, f32), begin: bool) -> Option<f32> {
        let s = self.slider.get().filter(|_| self.pill.mode == Some(Mode::Card(Card::Song)))?;
        let on = Rect::new(s.x - 4.0, s.y - 10.0, s.w + 8.0, s.h + 20.0).contains(p);
        if !(self.volume.is_some() || begin && on) {
            return None;
        }
        self.changed = true;
        self.volume = Some(((p.0 - s.x) / s.w).clamp(0.0, 1.0));
        self.volume
    }

    /// The same for the slider of one program.
    pub fn drag_app(&mut self, p: (f32, f32), begin: bool) -> Option<(String, f32)> {
        if self.pill.mode != Some(Mode::Card(Card::Song)) {
            return None;
        }
        let (exe, s) = {
            let all = self.sliders.borrow();
            let on = |s: &Rect| Rect::new(s.x - 4.0, s.y - 10.0, s.w + 8.0, s.h + 20.0).contains(p);
            all.iter().find(|(exe, s)| self.app.as_ref().map_or(begin && on(s), |a| a.0 == *exe)).cloned()?
        };
        self.changed = true;
        self.app = Some((exe, ((p.0 - s.x) / s.w).clamp(0.0, 1.0)));
        self.app.clone()
    }

    /// The buttons under the mouse, a change means the highlight moved.
    fn under(&self) -> u128 {
        let on = |(i, (_, r)): (usize, &(Btn, Rect))| {
            let bits = r.contains(self.mouse) as u128 | (r.grow(2.0).contains(self.mouse) as u128) << 1;
            bits << (i * 2 % 128)
        };
        self.buttons.borrow().iter().enumerate().map(on).fold(0, |a, b| a ^ b)
    }
    /// Whether anything on show is different since the last picture.
    pub fn stale(&mut self) -> bool {
        std::mem::take(&mut self.changed) | (self.under() != self.hot)
    }
    /// It was drawn just now.
    pub fn drawn(&mut self) {
        self.hot = self.under();
    }

    /// Wheel or trackpad swipe over an open card or the open bubble, one flip per gesture.
    /// An open handoff scrolls its words instead, the clipboard its rows.
    pub fn turn(&mut self, by: f32, sideways: bool, now: f64, measure: &dyn Measure) {
        if self.pill.mode == Some(Mode::Prompt) && let Some(b) = self.prompt.as_mut().filter(|_| !sideways) {
            b.roll(-by / 120.0);
            self.changed = true;
            return;
        }
        let bubble = matches!(self.bub.mode, Some(Mode::List | Mode::Stats | Mode::Week)) && self.hover == Some(Hover::Bubble);
        let card = matches!(self.pill.mode, Some(Mode::Card(_)));
        if !card && !(bubble && self.faces().len() > 1) {
            return;
        }
        let max = self.open.scroll_max.get();
        // three lines or two rows per notch, a trackpad sends small parts of one
        let notch = match self.card() {
            Card::Hand if self.open.blurb.is_some() => 11.0 * 1.21 * 3.0,
            Card::Clips => CLIP_ROW * 2.0,
            _ => 0.0,
        };
        if card && !sideways && notch > 0.0 && max > 0.0 {
            let step = notch * by / 120.0;
            self.open.scroll_to = (self.open.scroll_to - step).clamp(0.0, max);
            self.wheel.0 = now;
            return;
        }
        let (last, sum, armed) = self.wheel;
        let (sum, armed) = if now - last > 0.3 { (by, true) } else { (sum + by, armed) };
        let flip = armed && sum.abs() >= 60.0;
        self.wheel = (now, sum, armed && !flip);
        if flip && bubble {
            let f = self.faces();
            let at = f.iter().position(|p| *p == self.page).unwrap_or(0) + if sum > 0.0 { f.len() - 1 } else { 1 };
            self.chats(f[at % f.len()]);
        } else if flip {
            self.flip_by(if sum > 0.0 { -1 } else { 1 });
        }
        if flip {
            self.relayout(measure);
        }
    }

    /// The ring round an output that is connecting.
    fn connecting(&self) -> bool {
        self.pill.mode == Some(Mode::Card(Card::Song)) && self.open.outputs && self.model.data.live.sound.busy.is_some()
    }

    /// Something bigger than the pill and the small bubble is out.
    pub fn busy(&self) -> bool {
        let big = |s: &Shape| s.mode.is_some_and(|m| !m.closed());
        let held = self.hover.is_some() || self.cap.on || self.talk.is_some() || self.prompt.is_some();
        held || big(&self.pill) || self.bub_on.t > 0.0 && big(&self.bub)
    }

    pub fn moving(&self) -> bool {
        let springs = [self.bub_on, self.shown, self.lightk].iter().any(Spring::busy);
        let scrolls = self.open.scroll != self.open.scroll_to;
        springs || self.pill.busy() || self.bub.busy() || self.rolling() || scrolls || self.party.on() || self.flare.is_some() || self.connecting() || self.talk.as_ref().is_some_and(|b| b.moving(self.last))
    }

    /// The dot of the order glows, or the mouse is on its button.
    fn doing(&self) -> bool {
        self.hands.as_ref().is_some_and(|d| d.glow(self.last) > 0.0 || self.rects().0.contains(self.mouse))
    }

    /// The script rolls, or the mouse is on its buttons.
    fn prompting(&self) -> bool {
        self.prompt.as_ref().is_some_and(|b| b.runs || self.rects().0.contains(self.mouse))
    }

    /// Something new waits, the glow moves again.
    fn light_up(&mut self) {
        let (m, asks) = (&self.model, self.model.data.asks.iter().map(|a| &a.id).collect::<Vec<_>>());
        let what = format!("{:?}{:?}{asks:?}", m.alert, m.mail);
        if what != self.lit.0 {
            self.lit = (what, self.last);
        }
    }

    /// How far the glow is, it stands still after CALM.
    pub fn breath(&self, now: f64) -> f64 {
        (now - self.lit.1).clamp(0.0, CALM)
    }

    /// The glow still moves.
    pub fn pulsing(&self) -> bool {
        self.model.waiting() && self.last - self.lit.1 < CALM
    }

    /// How long to wait before looking again.
    pub fn wait(&self) -> f64 {
        if self.moving() {
            FAST
        } else if self.hover.is_some() || self.cap.on || self.talk.is_some() || self.prompting() || self.doing() {
            HOVER
        } else if self.pulsing() {
            GLOW
        } else {
            REST
        }
    }

    /// 0 dark to 1 light for one piece. A closed black pill fades to the light card as it grows.
    pub fn lightness(&self, s: &Shape, glass: bool) -> f32 {
        let t = match (self.model.light, self.model.pill_black) {
            (false, _) => 0.0,
            (true, false) => 1.0,
            (true, true) => ((s.h.v - 44.0) / 70.0).clamp(0.0, 1.0),
        };
        if glass { t.max(self.lightk.v) } else { t }
    }

    /// Text colours for one mode.
    pub fn theme(&self, mode: Mode, glass: bool) -> &'static Theme {
        let over_bright = glass && self.lightk.v > 0.5;
        let light = over_bright || (self.model.light && !(mode.closed() && self.model.pill_black));
        match (light, glass) {
            (false, false) => &DARK,
            (false, true) => &DARK_GLASS,
            (true, false) => &LIGHT,
            (true, true) => &LIGHT_GLASS,
        }
    }
}
