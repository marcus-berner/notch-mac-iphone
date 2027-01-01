//! The card under the pill: which page is up, what is open on it, how tall it is
//! and what its buttons do. No Windows calls, so all of it can be tested.
//! Port of the layout and click halves of notch/cards.
use crate::capture::{Key, Order};
use crate::center::Gone;
use crate::data::areas::Area;
use crate::data::clock::Date;
use crate::data::handoffs::Blurb;
use crate::data::reminders::{File, Item};
use crate::live::song::Press;
use crate::live::weather::City;
use crate::glow::SWITCHES;
use crate::look::*;
use crate::quiz::CHAT_SWITCHES;
use crate::prompter::Push;
use crate::ui::Ui;
use std::cell::Cell;
use std::path::PathBuf;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Song,
    Hand,
    Tasks,
    Today,
    Week, // a page of the bubble, here for its switch
    Shelf,
    Center, // has its own switch, it is not one of PAGES
    Clips,  // the same
    Settings,
}

impl Card {
    /// The pages that can be turned off in Settings. The song always comes first.
    pub const PAGES: [Card; 5] = [Card::Hand, Card::Tasks, Card::Today, Card::Week, Card::Shelf];

    /// The name config.json uses.
    pub fn key(self) -> &'static str {
        match self {
            Card::Song => "song",
            Card::Hand => "hand",
            Card::Tasks => "rem",
            Card::Today => "today",
            Card::Week => "week",
            Card::Shelf => "shelf",
            Card::Center => "center",
            Card::Clips => "clips",
            Card::Settings => "set",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Card::Song => "Song",
            Card::Hand => "Handoffs",
            Card::Tasks => "Tasks",
            Card::Today => "Today",
            Card::Week => "Screen time",
            Card::Shelf => "Shelf",
            Card::Center => "Notifications",
            Card::Clips => "Clipboard",
            Card::Settings => "Settings",
        }
    }
}

/// A page inside Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    Cities,
    Countdowns,
    Cards,
    Light,
}

/// One change of the settings, saved in config.json.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Theme(&'static str),
    Flip(&'static str), // a switch by its name in config.json
    Startup,
    HideAfter,
    Page(Card),
    NoCountdown(String, String), // its words and day
    Screen(String),
    Countdown(String, Date),
    City(usize, City),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Todo {
    Tick,
    Tomorrow,
    Start,
}

/// What a tap on something he copied does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Copy,
    Pin,
    Drop,
}

/// Everything that can be clicked.
#[derive(Clone, Debug, PartialEq)]
pub enum Btn {
    // these only change what is on show
    Page(Card),
    Chats(crate::ui::Face),
    Sub(Sub),
    Back,
    Outputs,
    Section(String),
    OpenAll,
    OpenBlurb(String),
    OpenItem(String),
    OpenChat(String),
    // the window does these
    Song(Press),
    Device(&'static str),
    Awake(u64), // keep the PC awake for this many hours, 0 is off
    NextScreen,
    Type(&'static str, usize), // opens Alt+Space with this typed, for one of the two cities
    Reply(String), // to a finished chat, typed on the Alt+Space card
    SameTask,                  // on the Alt+Space card
    Prompt(Push),              // on the teleprompter
    HandsStop,
    HandsClose, // its error pill
    Swipe(Key),                // a word on the inbox is also a button
    // and these go to the button thread, see act.rs
    Spotify,
    Copy(String),
    Start(String),
    PasteBack,
    Undo(String),
    NewChat(String), // with this typed
    Night(bool),
    Open(PathBuf),
    Todo(Todo, Box<Item>),
    UndoTodo,
    Shelve(Vec<String>),
    Unshelve(String),
    Set(Change),
    Order(Box<Order>),
    Chat(String), // to the chat in VS Code
    Compact(String),
    Answer(String, &'static str),
    Always(String),                         // yes, and for the rest of this chat
    Quiz(String, usize, crate::quiz::Tap),  // on question number so and so
    Answers(String, Vec<(String, String)>), // every question and what he said
    OpenMail(String),
    Dismiss(String),
    Clear(Vec<Gone>),
    OpenApp(String, Vec<Gone>), // its app id, and the row it clears
    Clip(Tap, u64),
    NoClips, // all but the pinned ones
    PromptFile(String), // read this one
    // a click opens it, a pull drags it out
    ShelfFile(String),
}

impl Btn {
    /// Room round it that still counts. Rows sit close, they get none.
    fn slack(&self) -> f32 {
        match self {
            Btn::Song(_) | Btn::Spotify | Btn::Outputs | Btn::OpenAll | Btn::PasteBack | Btn::Night(_) | Btn::UndoTodo => 6.0,
            Btn::Page(Card::Settings) | Btn::Dismiss(_) => 6.0,
            Btn::Answer(..) | Btn::Always(_) | Btn::Compact(_) => 4.0,
            _ => 0.0,
        }
    }
    pub fn hit(&self, r: &Rect, p: (f32, f32)) -> bool {
        r.grow(self.slack()).contains(p)
    }
}

/// A line that goes away by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub id: String,
    pub until: f64,
}

/// What is open on the card.
#[derive(Default)]
pub struct Open {
    pub card: Option<Card>, // None is the song
    pub area: Option<String>,
    pub all: bool,
    pub blurb: Option<String>,
    pub chat: Option<String>, // the row of a Claude chat
    pub scroll: f32,
    pub scroll_to: f32,
    pub scroll_max: Cell<f32>, // the painter knows how long the text is
    pub item: Option<String>,  // the line of an open task
    pub sub: Option<Sub>,
    pub outputs: bool,
    pub undo: Option<Line>, // a handoff was copied
    pub said: Option<Line>, // a task was ticked
}

/// Measures text. The painter does it for real, a plain width function will do for tests.
pub trait Measure {
    /// Width of a bold line.
    fn width(&self, s: &str, size: f32) -> f32;
    /// Width of a plain line.
    fn plain(&self, s: &str, size: f32) -> f32 {
        self.width(s, size)
    }
    /// Height of text wrapped to `w`, at most `lines` lines.
    fn height(&self, s: &str, size: f32, bold: bool, w: f32, lines: usize) -> f32;
    /// Height of all of a command.
    fn code(&self, s: &str, size: f32, w: f32) -> f32 {
        self.height(s, size, false, w, usize::MAX)
    }
}

impl<F: Fn(&str, f32) -> f32> Measure for F {
    fn width(&self, s: &str, size: f32) -> f32 {
        self(s, size)
    }
    fn height(&self, s: &str, size: f32, _bold: bool, w: f32, lines: usize) -> f32 {
        let n: usize = s.split('\n').map(|l| (self(l, size) / w).ceil().max(1.0) as usize).sum();
        n.min(lines) as f32 * size * 1.21
    }
}

pub enum HandRow<'a> {
    Area(&'a Area, usize),
    Blurb(&'a Blurb),
    Open(&'a Blurb, f32), // and its height
}
pub struct Hand<'a> {
    pub h: f32,
    pub sec: f32, // height of an area row
    pub rows: Vec<(HandRow<'a>, f32)>,
}

pub enum TaskRow<'a> {
    Empty,
    Cap(String),
    More(usize),
    Item(&'a Item),
    Open(&'a Item),
}
pub struct Tasks<'a> {
    pub h: f32,
    pub rows: Vec<(TaskRow<'a>, f32, f32)>, // where and how tall
}

/// The words of a handoff without its /start line, the title says that.
pub fn body(b: &Blurb) -> String {
    let mut lines: Vec<&str> = b.text.lines().collect();
    if let Some(l) = lines.first_mut().filter(|l| l.starts_with("/start")) {
        *l = l.split_once('.').map_or("", |(_, rest)| rest.trim());
    }
    lines.retain(|l| !l.trim().is_empty());
    lines.join("\n")
}

impl Ui {
    pub fn card(&self) -> Card {
        self.open.card.unwrap_or(Card::Song)
    }

    /// The output icons, a bit higher when a battery stands under them.
    pub fn sound_row(&self) -> f32 {
        let d = &self.model.data;
        SOUND_ROW + if d.settings.batteries && !d.live.batteries.is_empty() { 8.0 } else { 0.0 }
    }

    /// The volume of each program, under the outputs.
    pub fn apps_h(&self) -> f32 {
        let d = &self.model.data;
        if d.settings.app_volumes && !d.live.apps.is_empty() { d.live.apps.len() as f32 * APP_ROW + 8.0 } else { 0.0 }
    }

    /// The song and every page that is on. The screen time is on the bubble.
    pub fn cards(&self) -> Vec<Card> {
        let s = &self.model.data.settings;
        [Card::Song].into_iter().chain(s.cards.iter().copied().filter(|c| *c != Card::Week)).chain(s.notes.then_some(Card::Center)).chain(s.clips.then_some(Card::Clips)).collect()
    }

    /// Go to a card, it slides in from the side it lives on.
    pub fn flip(&mut self, to: Card) {
        let from = self.card();
        let order: Vec<Card> = self.cards().into_iter().chain([Card::Settings]).collect();
        let at = |c| order.iter().position(|x| *x == c).unwrap_or(0);
        if to != from {
            self.pill.next_slide = if at(to) > at(from) { 1.0 } else { -1.0 };
        }
        self.open.card = Some(to);
        self.open.sub = None;
        if to == Card::Clips {
            (self.open.scroll, self.open.scroll_to) = (0.0, 0.0);
        }
        let groups = self.groups();
        if to == Card::Hand && self.open.area.is_none() && groups.len() == 1 {
            self.open.area = Some(groups[0].0.key.clone()); // only one area waits, open it
        }
    }

    /// The next or last page, round and round. From Settings it goes to the song.
    pub fn flip_by(&mut self, step: isize) {
        let all = self.cards();
        let to = match all.iter().position(|c| *c == self.card()) {
            Some(i) => all[(i as isize + step).rem_euclid(all.len() as isize) as usize],
            None => Card::Song,
        };
        self.flip(to);
    }

    /// The closed card starts on the song again. Open all and an open task stay.
    pub fn forget_card(&mut self) {
        let o = &mut self.open;
        (o.card, o.area, o.blurb, o.sub, o.outputs) = (None, None, None, None, false);
    }

    /// Things that were open but are not there any more.
    pub fn tidy_card(&mut self) {
        let chats: Vec<String> = self.model.rows().iter().map(|t| t.id.clone()).collect();
        let d = &self.model.data;
        let o = &mut self.open;
        o.area = o.area.take().filter(|a| d.handoffs.iter().any(|h| h.area == *a));
        let shown = |h: &Blurb| o.all || o.area.as_ref() == Some(&h.area);
        o.blurb = o.blurb.take().filter(|b| d.handoffs.iter().any(|h| h.id == *b && shown(h)));
        let n = &d.notes;
        let lists = [&n.now, &n.past, &n.today, &n.tasks, &n.coming];
        let there = |c: &String| d.settings.chat_rows && chats.contains(c);
        o.chat = o.chat.take().filter(there);
        o.item = o.item.take().filter(|l| lists.iter().any(|v| v.iter().any(|i| i.line == *l)));
    }

    pub fn card_size(&self, m: &dyn Measure) -> (f32, f32) {
        let d = &self.model.data;
        match self.card() {
            Card::Song => {
                let h = if self.model.title.is_some() { SONG_H } else { NO_SONG_H };
                (OPEN_W, h + FOOT + if self.open.outputs { self.sound_row() + self.apps_h() } else { 0.0 })
            }
            Card::Hand => (self.hand_w(), self.hand(m).h),
            Card::Tasks => (self.tasks_w(), self.tasks(m).h),
            Card::Today => {
                let t = &d.today;
                let row = |on: bool, h: f32| if on { h } else { 0.0 };
                let files = t.files.len().min(3) as f32;
                let days = t.countdowns.len().div_ceil(3).max(1) as f32;
                let mid = row(t.journal.is_some(), 36.0) + row(t.night_row, 36.0) + row(d.settings.keep_awake, 36.0) + row(d.next.is_some(), AGENDA_ROW);
                (OPEN_W, PAD + 28.0 + days * DAYS_ROW + 6.0 + mid + row(files > 0.0, 22.0 + files * 24.0) + FOOT + 12.0)
            }
            Card::Week => (OPEN_W, WEEK_H),
            Card::Shelf => {
                let n = d.shelf.len() as f32;
                (SHELF_W, PAD + 30.0 + if n > 0.0 { n * SHELF_ROW } else { 44.0 } + 6.0 + FOOT + 12.0)
            }
            Card::Center => (SET_W, self.center_rows(&self.center()).0),
            Card::Clips => {
                let n = d.live.clips.len().min(CLIP_ROWS) as f32;
                (SET_W, PAD + 28.0 + if n > 0.0 { n * CLIP_ROW } else { 44.0 } + 6.0 + FOOT + 12.0)
            }
            Card::Settings => {
                let h = match self.open.sub {
                    Some(Sub::Cities) => 34.0 + 2.0 * SET_ROW + 30.0 + PAD,
                    Some(Sub::Countdowns) => 34.0 + (d.settings.countdowns.len() + 1) as f32 * SET_ROW + 8.0 + PAD,
                    Some(Sub::Light) => 34.0 + SWITCHES.len() as f32 * SET_ROW + 8.0 + PAD,
                    Some(Sub::Cards) => 34.0 + (Card::PAGES.len() + CHAT_SWITCHES.len()) as f32 * SET_ROW + 12.0 + 8.0 + PAD,
                    None => return (SET_W, SET_GRID + set_tile(SET_TILES - 1, SET_TILES).bottom() + SET_UNDER),
                };
                (SET_W, PAD + h)
            }
        }
    }

    /// The areas with something waiting, in his order, each oldest first.
    pub fn groups(&self) -> Vec<(&Area, Vec<&Blurb>)> {
        let d = &self.model.data;
        let of = |a: &Area| d.handoffs.iter().filter(|h| h.area == a.key).collect::<Vec<_>>();
        d.areas.iter().map(|a| (a, of(a))).filter(|(_, v)| !v.is_empty()).collect()
    }

    pub fn hand_w(&self) -> f32 {
        if self.open.all || self.open.area.is_some() { HAND_WIDE } else { OPEN_W }
    }

    /// Height of an open handoff: title, up to 10 lines, the buttons.
    fn blurb_h(&self, b: &Blurb, m: &dyn Measure) -> f32 {
        6.0 + 20.0 + 4.0 + m.height(&body(b), 11.0, false, self.hand_w() - PAD * 2.0 - 17.0, 10) + 10.0 + 26.0 + 8.0
    }

    /// The Handoffs rows, kept inside the window height.
    pub fn hand(&self, m: &dyn Measure) -> Hand<'_> {
        let groups = self.groups();
        if groups.is_empty() {
            return Hand { h: PAD + HAND_HEAD + 40.0 + FOOT + 8.0, sec: HAND_SEC, rows: vec![] };
        }
        let o = &self.open;
        let chosen = |a: &Area| o.area.as_ref() == Some(&a.key);
        let is_open = |a: &Area| o.all || chosen(a);
        let opened = |b: &Blurb| o.blurb.as_ref() == Some(&b.id);
        let big = groups.iter().filter(|g| is_open(g.0)).flat_map(|g| &g.1).find(|b| opened(b)).copied();
        let big_h = big.map_or(HAND_ROW, |b| self.blurb_h(b, m));
        // the open handoff takes its extra height first, the rest is shared
        let room = WIN_H - TOP - 4.0 - (PAD + HAND_HEAD + FOOT + 12.0) - (big_h - HAND_ROW);
        let n = groups.len() as f32;
        let need: f32 = groups.iter().filter(|g| is_open(g.0)).map(|g| g.1.len() as f32 * HAND_ROW + 4.0).sum();
        // the area rows shrink to make room for every blurb
        let sec = ((room - need) / n).floor().clamp(22.0, HAND_SEC);
        let mut left = room - n * sec;
        // one blurb for each open area per round, newest first
        let mut take: Vec<usize> = vec![0; groups.len()];
        loop {
            let mut grew = false;
            for (t, (a, items)) in take.iter_mut().zip(&groups) {
                let cost = HAND_ROW + if *t == 0 { 4.0 } else { 0.0 };
                if is_open(a) && *t < items.len() && left >= cost {
                    *t += 1;
                    left -= cost;
                    grew = true;
                }
            }
            if !grew || left < HAND_ROW + 4.0 {
                break;
            }
        }
        let (mut rows, mut y) = (vec![], PAD + HAND_HEAD);
        for (t, (a, items)) in take.iter().zip(groups) {
            rows.push((HandRow::Area(a, items.len()), y));
            y += sec;
            if !is_open(a) {
                continue;
            }
            let t = if chosen(a) { (*t).max(1) } else { *t };
            let mut shown: Vec<&Blurb> = items.iter().rev().take(t).copied().collect();
            if let (Some(b), Some(last)) = (big.filter(|b| b.area == a.key), shown.len().checked_sub(1))
                && !shown.iter().any(|s| s.id == b.id)
            {
                shown[last] = b; // keep the open one in view
            }
            for b in shown {
                let h = if opened(b) { big_h } else { HAND_ROW };
                rows.push((if opened(b) { HandRow::Open(b, h) } else { HandRow::Blurb(b) }, y));
                y += h;
            }
            if t > 0 {
                y += 4.0;
            }
        }
        Hand { h: y + FOOT + 12.0, sec, rows }
    }

    pub fn tasks_w(&self) -> f32 {
        if self.open.item.is_some() { TASKS_WIDE } else { TASKS_W }
    }

    /// Height of an open task: the whole line, its context, the buttons.
    fn item_h(&self, i: &Item, m: &dyn Measure) -> f32 {
        let w = self.tasks_w() - PAD * 2.0 - 15.0;
        let ctx = if i.ctx.is_empty() { 0.0 } else { 4.0 + m.height(&i.ctx, 11.0, false, w, 4) };
        8.0 + m.height(&i.what, 12.0, true, w, 5) + ctx + 10.0 + 26.0 + 8.0
    }

    /// Short term on top, then reminders and tasks due, then what is coming.
    pub fn tasks(&self, m: &dyn Measure) -> Tasks<'_> {
        let n = &self.model.data.notes;
        let mut due: Vec<&Item> = n.past.iter().chain(&n.today).chain(&n.tasks).collect();
        due.sort_by_key(|i| i.date);
        let lists = [("", n.now.iter().collect()), ("Reminders", due), ("Coming up", n.coming.iter().collect::<Vec<_>>())];
        let open = |i: &Item| self.open.item.as_ref() == Some(&i.line);
        let build = |caps: &[usize; 3]| {
            let (mut rows, mut y) = (vec![], PAD + 30.0);
            let mut push = |row, gap: f32, h| {
                y += gap;
                rows.push((row, y, h));
                y += h;
            };
            if lists[0].1.is_empty() && lists[1].1.is_empty() {
                push(TaskRow::Empty, 0.0, 34.0);
            }
            for ((cap, all), most) in lists.iter().zip(caps).filter(|((_, all), _)| !all.is_empty()) {
                let mut shown: Vec<&Item> = all.iter().take(*most).copied().collect();
                if let Some(i) = all.iter().find(|i| open(i)).filter(|i| !shown.iter().any(|s| s.line == i.line)) {
                    shown.pop();
                    shown.push(i); // keep the open one in view
                }
                if !cap.is_empty() {
                    let count = if all.len() > shown.len() { format!("{cap}  {}", all.len()) } else { cap.to_string() };
                    push(TaskRow::Cap(count), 4.0, TASK_CAP);
                }
                let more = all.len() - shown.len();
                for i in shown {
                    if open(i) { push(TaskRow::Open(i), 0.0, self.item_h(i, m)) } else { push(TaskRow::Item(i), 0.0, TASK_ROW) }
                }
                if cap.is_empty() && more > 0 {
                    push(TaskRow::More(more), 0.0, 18.0);
                }
            }
            Tasks { h: y + 6.0 + FOOT + 12.0, rows }
        };
        // too tall for the window, take one row at a time, never from the open row's list first
        let mut caps = [6, 5, 2];
        let home = lists.iter().position(|(_, all)| all.iter().any(|i| open(i)));
        let mut t = build(&caps);
        for floor in [1, 0] {
            for k in [2, 1, 0] {
                while t.h > WIN_H - 10.0 && Some(k) != home && caps[k] > floor {
                    caps[k] -= 1;
                    t = build(&caps);
                }
            }
        }
        if let Some(k) = home.filter(|_| t.h > WIN_H - 10.0) {
            caps[k] = 1;
            t = build(&caps);
        }
        t
    }

    /// What a button does here. The rest is handed back for the window and the button thread.
    pub fn press(&mut self, b: Btn) -> Option<Btn> {
        let o = &mut self.open;
        match b {
            Btn::Page(c) => self.flip(c),
            Btn::Chats(p) => self.chats(p),
            Btn::OpenChat(id) => o.chat = Some(id).filter(|id| o.chat.as_ref() != Some(id)),
            Btn::Sub(s) => o.sub = Some(s),
            Btn::Back => o.sub = None,
            Btn::Outputs => o.outputs = !o.outputs,
            Btn::Section(a) if o.all => (o.all, o.area) = (false, Some(a)), // from open all, keep just that one
            Btn::Section(a) => o.area = Some(a).filter(|a| o.area.as_ref() != Some(a)),
            Btn::OpenAll => (o.all, o.area) = (!o.all, o.area.take().filter(|_| !o.all)),
            Btn::OpenBlurb(id) => {
                o.blurb = Some(id).filter(|id| o.blurb.as_ref() != Some(id));
                (o.scroll, o.scroll_to) = (0.0, 0.0);
            }
            Btn::Type(text, slot) => self.cap.open_with(text, slot),
            Btn::Reply(id) => {
                let t = self.model.data.terminals.iter().find(|t| t.id == id)?;
                self.cap.reply(&id, &t.area);
            }
            Btn::Quiz(id, at, t) => return self.tap(&id, at, t),
            Btn::Prompt(what) => {
                let b = self.prompt.as_mut()?;
                let stays = b.push(what);
                self.prompt_speed = b.speed;
                if !stays {
                    self.prompt = None;
                }
            }
            Btn::HandsClose => self.hands = None,
            Btn::SameTask => return self.cap.open_row().map(order),
            Btn::OpenItem(l) => o.item = Some(l).filter(|l| o.item.as_ref() != Some(l)),
            b => {
                match &b {
                    Btn::Copy(_) | Btn::Start(_) => o.blurb = None,
                    Btn::Undo(_) => o.undo = None,
                    Btn::UndoTodo => o.said = None,
                    // the answer shows right away, the hook takes the question off
                    Btn::Answer(id, _) | Btn::Always(id) if self.owns => self.model.answered(id),
                    Btn::Clear(gone) => self.model.seen(gone),
                    _ => {}
                }
                return Some(b);
            }
        }
        None
    }
}

/// Settings, how far down the switches start, and all that comes under them.
pub const SET_GRID: f32 = PAD + 24.0 + 28.0 + 10.0;
const SET_UNDER: f32 = 10.0 + 6.0 * SET_ROW + 8.0;

/// Where switch `i` of `n` sits in its grid, three in a row. With five or six rows
/// they are lower, so the card still fits the window.
pub fn set_tile(i: usize, n: usize) -> Rect {
    let rows = n.div_ceil(3) as f32;
    let room = WIN_H - TOP - 4.0 - SET_GRID - SET_UNDER;
    let h = SET_TILE.min(((room + 8.0) / rows - 8.0).floor());
    let w = (SET_W - PAD * 2.0 - 16.0) / 3.0;
    Rect::new((i % 3) as f32 * (w + 8.0), (i / 3) as f32 * (h + 8.0), w, h)
}

pub fn order(o: Order) -> Btn {
    Btn::Order(Box::new(o))
}

/// Short term lines roll over on their own, so they have no Tomorrow.
pub fn rolls_over(i: &Item) -> bool {
    i.file == File::Now
}
