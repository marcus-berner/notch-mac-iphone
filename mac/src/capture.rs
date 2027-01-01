//! The Alt+Space card: the typed line, what it means and what Enter does. Nothing here
//! draws, reads the keyboard or writes a file, so all of it can be tested.
//! Port of notch/capture/controller.py.
use crate::clips::Clip;
use crate::data::clock::{Date, Local, unix};
use crate::data::words;
use crate::focus::{self, Ask, Timer};
use filing::{Book, Filed, Row, duplicate};
use inbox::{Inbox, Letter};
use parse::{Kind, Plan, day, parse, pull_date, tidy};
use std::path::PathBuf;
use std::sync::Arc;

pub mod filing;
pub mod inbox;
pub mod parse;
pub mod sort;
#[cfg(test)]
mod tests;

const FLASH: f64 = 1.5; // seconds "Filed to Tasks, Work" stays

/// A key he pressed while the card is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Tab,
    Back,
    Del,
    Left,
    Right,
    Home,
    End,
    All,
    Copy,
    Cut,
    Paste,
    Clear,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub shift: bool,
    pub ctrl: bool,
}

/// Work for the button thread, it answers with a `Say`.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    File(Plan),
    Sort(String, Option<String>), // the raw line, and the area he picked with Tab
    Sorted(Plan),                 // Haiku is done
    Countdown(String, Date),
    City(String, usize), // which of the two
    Word(String, String),
    Snippet(String, Option<String>), // the phrase, and its text or else what he copied last
    Grab, // text from the screen
    Prompt, // what he copied, on the teleprompter
    Clip(u64), // copy it again
    Focus(Ask),
    TakeBack(Filed),
    Line(PathBuf, usize),
    Mail,             // load the inbox
    Move(u64, bool),  // out of the inbox, or back in
    Reply(u64, Plan),  // a task to answer this one
    Unreply(u64, Filed), // the task goes and the email comes back
    Link(String),
    Chat(String, String), // the words for a finished chat
}

/// What the window does for the card.
#[derive(Debug, PartialEq)]
pub enum Then {
    Copy(String),
    Paste,
    Order(Order),
    Press(crate::cards::Btn),
}

/// "countdown Trip dec 16", "city Vancouver" and "word Boombox" change a setting,
/// "snippet sign off" saves a whole text for dictation, "clip invoice" looks through what he copied, "focus 25" starts the timer,
/// "grab" reads text from the screen, "prompt" is the teleprompter.
#[derive(Debug, PartialEq)]
enum Setting {
    Countdown(String, Option<Date>),
    City(String),
    Word(String, String),
    Snippet(String, Option<String>),
    Grab,
    Prompt,
    Clip(String),
    Focus(Ask),
}

#[derive(Default)]
pub struct Capture {
    pub on: bool,
    pub book: Arc<Book>,
    pub text: Vec<char>,
    pub cursor: usize,
    pub anchor: Option<usize>, // where the selection began, the cursor is its other end
    area: Option<String>,      // picked with Tab
    pub plan: Plan,
    pub same: Option<Row>, // an open task that says the same
    open: Vec<Row>,
    today: Date,
    flash: Option<(String, f64)>,
    pub error: String,
    busy: bool,              // waits for the button thread
    pub last: Option<Filed>, // for undo
    slot: usize,
    pub to: Option<(String, String)>, // the chat this is a reply to, and its name
    pub asks: bool,                   // it is a question instead, and this its answer
    pub inbox: Option<Inbox>, // open instead of the line
    pub clips: Vec<Clip>,
    pub focus: Option<Timer>,
    pub grab: bool, // Screen text is on in Settings
    pub prompt: bool, // and the Teleprompter
    pub snippets: bool, // and Snippets
    pick: usize, // which of the found ones, Tab goes on
}

impl Capture {
    pub fn open(&mut self) {
        let (book, last) = (std::mem::take(&mut self.book), self.last.take());
        let (open, today) = (book.open_tasks(), Local::now().date());
        *self = Capture { on: true, book, last, open, today, slot: 1, ..Default::default() };
    }

    /// Open with words already there, for the Settings card.
    pub fn open_with(&mut self, text: &str, slot: usize) {
        self.open();
        self.slot = slot;
        self.insert(text);
    }

    /// Open to type a reply to a finished chat.
    pub fn reply(&mut self, id: &str, name: &str) {
        self.open();
        self.to = Some((id.into(), name.into()));
    }

    /// Open to type the answer to a question.
    pub fn say(&mut self, id: &str, name: &str) {
        self.reply(id, if name.is_empty() { "Claude" } else { name });
        self.asks = true;
    }

    /// It could not be done, his words stay.
    pub fn refuse(&mut self, why: &str) {
        (self.busy, self.error) = (false, why.into());
    }

    pub fn close(&mut self) {
        (self.on, self.flash, self.busy, self.inbox) = (false, None, false, None);
        self.clips = vec![]; // what he clears is gone from here too
    }

    /// The line it shows after Enter. The card is a small pill then.
    pub fn flash(&self) -> Option<&str> {
        self.flash.as_ref().map(|f| f.0.as_str())
    }
    /// True when the line was up long enough.
    pub fn faded(&self, now: f64) -> bool {
        self.flash.as_ref().is_some_and(|f| now >= f.1)
    }

    /// What the button thread answered. False when the card is not waiting for it.
    pub fn answer(&mut self, said: &Result<String, String>, now: f64) -> bool {
        if !self.on || !std::mem::take(&mut self.busy) {
            return false;
        }
        match said {
            Ok(m) => self.flash = Some((m.clone(), now + FLASH)),
            Err(e) => self.error = e.clone(),
        }
        true
    }

    fn line(&self) -> String {
        self.text.iter().collect()
    }

    // ---- what the card shows ------------------------------------------------
    fn setting(&self) -> Option<Setting> {
        if self.to.is_some() {
            return None;
        }
        let line = self.line();
        let (first, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        match first.to_lowercase().as_str() {
            "countdown" => {
                let (d, label) = pull_date(rest, self.today);
                Some(Setting::Countdown(tidy(&label), d))
            }
            "city" => Some(Setting::City(rest.trim().into())),
            "word" => words::parse(rest).map(|(w, h)| Setting::Word(w, h)),
            "snippet" if self.snippets => words::parse_snippet(rest).map(|(p, t)| Setting::Snippet(p, t)),
            "grab" | "ocr" if self.grab && rest.is_empty() => Some(Setting::Grab),
            "prompt" | "teleprompter" if self.prompt && rest.is_empty() => Some(Setting::Prompt),
            "clip" if !self.clips.is_empty() => Some(Setting::Clip(rest.trim().to_lowercase())),
            "focus" => focus::parse(rest, self.focus.is_some()).map(Setting::Focus),
            _ => None,
        }
    }

    /// The one of his copied things that Enter takes, and how many have these words.
    fn found(&self, q: &str) -> (Option<&Clip>, usize) {
        let all: Vec<&Clip> = self.clips.iter().filter(|c| c.has(q)).collect();
        (all.get(self.pick % all.len().max(1)).copied(), all.len())
    }

    /// The badge, and how many letters of the line it stands for. A guess gets a "?"
    /// and the whole line stays, a typed kind word becomes the badge.
    pub fn badge(&self) -> Option<(String, u32, usize)> {
        if let Some((_, name)) = &self.to {
            let short: String = name.chars().take(18).collect();
            return Some((short.trim().into(), colour(Kind::Idea), 0));
        }
        let first = self.text.iter().position(|c| *c == ' ').filter(|i| *i > 0)? + 1;
        let label = match self.setting() {
            Some(Setting::Countdown(..)) => "Countdown",
            Some(Setting::City(_)) => "Weather",
            Some(Setting::Word(..)) => "Dictation word",
            Some(Setting::Snippet(..)) => "Dictation snippet",
            Some(Setting::Grab) => "Screen text",
            Some(Setting::Prompt) => "Teleprompter",
            Some(Setting::Clip(_)) => "Clipboard",
            Some(Setting::Focus(_)) => "Focus timer",
            None => {
                let (label, colour) = (self.plan.kind.label(), colour(self.plan.kind));
                return match (self.plan.kind, self.plan.dump) {
                    (Kind::Nothing, _) => None,
                    (_, true) => Some((format!("{label}?"), colour, 0)),
                    _ => Some((label.into(), colour, first)),
                };
            }
        };
        Some((label.into(), colour(Kind::Idea), first))
    }

    /// The area, the date and the file it lands in.
    pub fn chips(&self) -> Vec<String> {
        let p = &self.plan;
        match self.setting() {
            Some(Setting::Countdown(_, d)) => d.map(day).into_iter().collect(),
            Some(Setting::Word(w, _) | Setting::Snippet(w, _)) => vec![w],
            Some(Setting::City(_) | Setting::Focus(_) | Setting::Grab | Setting::Prompt) => vec![],
            Some(Setting::Clip(q)) => match self.found(&q).1 {
                0 => vec![],
                n => vec![format!("{} of {n}", self.pick % n + 1)],
            },
            None if p.kind == Kind::Nothing => vec![],
            None => {
                let mut out = if p.kind == Kind::Idea { vec![] } else { vec![self.book.chip(p)] };
                out.extend(p.due.map(|d| day(d) + &p.time.as_ref().map(|t| format!(", {t}")).unwrap_or_default()));
                let (_, place) = self.book.render(p, self.today);
                out.extend(place.split(',').next().map(String::from));
                out
            }
        }
    }

    /// The exact line it will write, or the copied one it found.
    pub fn preview(&self) -> String {
        let set = self.setting();
        if let Some(Setting::Clip(q)) = &set {
            return self.found(q).0.map_or(String::new(), Clip::line);
        }
        if set.is_some() || self.plan.text.is_empty() {
            return String::new();
        }
        self.book.render(&self.plan, self.today).0
    }

    /// The task that is there already.
    pub fn row(&self) -> Option<&Row> {
        self.same.as_ref().filter(|_| self.setting().is_none())
    }

    pub fn hint(&self) -> String {
        let line = self.line().trim().to_lowercase();
        if self.busy {
            return "One moment".into();
        }
        if !self.error.is_empty() {
            return self.error.clone();
        }
        if self.asks {
            return "Enter answers Claude".into();
        }
        if self.to.is_some() {
            return "Enter puts it in the chat, you send it there".into();
        }
        match (self.setting(), line.as_str()) {
            (Some(Setting::Countdown(l, _)), _) if l.is_empty() => "Type a name and a date, like Flight home dec 16".into(),
            (Some(Setting::Countdown(_, None)), _) => "Add a date, like dec 16 or fri".into(),
            (Some(Setting::Countdown(l, Some(d))), _) => format!("Enter adds the countdown {l}, {}", day(d)),
            (Some(Setting::City(n)), _) if n.is_empty() => "Type a city, like Vancouver".into(),
            (Some(Setting::City(n)), _) => format!("Enter sets weather city {} to {n}", self.slot + 1),
            (Some(Setting::Word(w, _)), _) => format!("Enter teaches dictation to spell {w}"),
            (Some(Setting::Snippet(p, None)), _) => format!("Enter saves the text you copied last, say {p} to paste it"),
            (Some(Setting::Snippet(p, Some(t))), _) if t.is_empty() => format!("Type its text, or Enter forgets {p}"),
            (Some(Setting::Snippet(p, _)), _) => format!("Enter saves it, say {p} alone to paste it"),
            (Some(Setting::Grab), _) => "Enter, then drag a box, its text is copied · Esc stops it".into(),
            (Some(Setting::Prompt), _) => "Enter shows what you copied under the camera, only you see it".into(),
            (Some(Setting::Clip(q)), _) => match self.found(&q).1 {
                0 => "Nothing you copied has that".into(),
                1 => "Enter copies it again".into(),
                _ => "Enter copies it again · Tab shows the next".into(),
            },
            (Some(Setting::Focus(Ask::Start(n))), _) => format!("Enter starts {n} minutes of focus, then a break"),
            (Some(Setting::Focus(Ask::Stop)), _) => match &self.focus {
                Some(t) => format!("{} min left{} · Enter stops it", t.left(unix()), if t.rest { " of the break" } else { "" }),
                None => "No focus timer is running".into(),
            },
            (_, "undo") => match &self.last {
                Some(f) => format!("Enter takes back {}", f.line.chars().take(60).collect::<String>()),
                None => "Nothing filed yet to take back".into(),
            },
            (_, "inbox" | "mail" | "email") => "Enter opens your Gmail inbox, one email at a time".into(),
            _ if self.same.is_some() => "Already in Tasks. Enter opens it, Shift+Enter adds anyway".into(),
            _ if self.plan.dump => "Enter files it, Haiku picks the list".into(),
            _ => "Enter files it · Tab changes the area".into(),
        }
    }

    // ---- typing -------------------------------------------------------------
    fn changed(&mut self) {
        self.error.clear();
        if self.to.is_some() {
            return; // no task, a reply goes as it is
        }
        self.plan = parse(&self.line(), &self.book, self.today);
        if self.area.is_some() && self.plan.kind != Kind::Nothing {
            (self.plan.area, self.plan.found) = (self.area.clone(), parse::Found::Typed);
        }
        self.same = duplicate(&self.plan, &self.open).cloned();
    }
    fn edited(&mut self) {
        (self.area, self.pick) = (None, 0);
        self.changed();
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor.filter(|a| *a != self.cursor)?;
        Some((a.min(self.cursor), a.max(self.cursor)))
    }
    fn selected(&self) -> String {
        self.selection().map_or(String::new(), |(a, b)| self.text[a..b].iter().collect())
    }

    /// Take the selected words out. True when there were any.
    fn cut(&mut self) -> bool {
        let s = self.selection();
        self.anchor = None;
        if let Some((a, b)) = s {
            self.text.drain(a..b);
            self.cursor = a;
        }
        s.is_some()
    }

    pub fn insert(&mut self, s: &str) {
        self.cut();
        let new: Vec<char> = s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        let n = new.len();
        self.text.splice(self.cursor..self.cursor, new);
        self.cursor += n;
        self.edited();
    }

    /// Where the word before, or after, this spot begins or ends.
    fn word(&self, mut i: usize, left: bool) -> usize {
        for space in [true, false] {
            if left {
                while i > 0 && (self.text[i - 1] == ' ') == space {
                    i -= 1;
                }
            } else {
                while i < self.text.len() && (self.text[i] == ' ') == space {
                    i += 1;
                }
            }
        }
        i
    }

    /// The spot one letter, or one word, to a side.
    fn beside(&self, left: bool, word: bool) -> usize {
        match (word, left) {
            (true, _) => self.word(self.cursor, left),
            (_, true) => self.cursor.saturating_sub(1),
            _ => (self.cursor + 1).min(self.text.len()),
        }
    }

    fn remove(&mut self, left: bool, word: bool) {
        if !self.cut() {
            let to = self.beside(left, word);
            self.text.drain(to.min(self.cursor)..to.max(self.cursor));
            self.cursor = to.min(self.cursor);
        }
        self.edited();
    }

    /// Without Shift, a plain arrow lands on the edge of what was selected.
    fn arrow(&mut self, left: bool, held: Held) {
        let to = match self.selection() {
            Some((a, b)) if !held.shift && !held.ctrl => if left { a } else { b },
            _ => self.beside(left, held.ctrl),
        };
        self.place(to, held.shift);
    }

    /// Put the cursor here, or stretch the selection to here.
    pub fn place(&mut self, i: usize, select: bool) {
        self.anchor = if select { self.anchor.or(Some(self.cursor)) } else { None };
        self.cursor = i.min(self.text.len());
    }

    /// The word under a double click.
    pub fn pick_word(&mut self, i: usize) {
        let i = i.min(self.text.len());
        let end = |c: &char| *c == ' ';
        if self.text.get(i).is_some_and(end) {
            return self.place(i, false);
        }
        self.anchor = Some(self.text[..i].iter().rposition(end).map_or(0, |k| k + 1));
        self.cursor = self.text[i..].iter().position(end).map_or(self.text.len(), |k| i + k);
    }

    fn next_area(&mut self) {
        let all = &self.book.words;
        if matches!(self.plan.kind, Kind::Nothing | Kind::Idea) || all.is_empty() {
            return;
        }
        let now = self.plan.area.as_ref().unwrap_or(&self.book.home);
        let i = all.iter().position(|(k, _)| k == now).map_or(0, |i| i + 1);
        self.area = Some(all[i % all.len()].0.clone());
        self.changed();
    }

    /// One key. `moves` is whether this run may change his mail.
    pub fn key(&mut self, k: Key, held: Held, now: f64, moves: bool) -> Option<Then> {
        if self.flash.is_some() {
            return None;
        }
        if k == Key::Esc {
            self.close();
            return None;
        }
        if self.busy {
            return None;
        }
        if let Some(b) = &mut self.inbox {
            if k == Key::Back {
                self.open(); // back to the line
                return None;
            }
            let order = b.key(k, now, moves, &self.book);
            if matches!(order, Some(Order::Link(_))) {
                self.close();
            }
            return order.map(Then::Order);
        }
        match k {
            Key::Char(c) => self.insert(c.encode_utf8(&mut [0; 4])),
            Key::Enter => return self.submit(held.shift).map(Then::Order),
            Key::Tab if matches!(self.setting(), Some(Setting::Clip(_))) => self.pick += 1,
            Key::Tab => self.next_area(),
            Key::Back => self.remove(true, held.ctrl),
            Key::Del => self.remove(false, held.ctrl),
            Key::Left => self.arrow(true, held),
            Key::Right => self.arrow(false, held),
            Key::Home => self.place(0, held.shift),
            Key::End => self.place(self.text.len(), held.shift),
            Key::All => (self.anchor, self.cursor) = (Some(0), self.text.len()),
            Key::Copy | Key::Cut => {
                let s = self.selected();
                if k == Key::Cut && self.cut() {
                    self.edited();
                }
                return Some(s).filter(|s| !s.is_empty()).map(Then::Copy);
            }
            Key::Paste => return Some(Then::Paste),
            Key::Clear => {
                self.text.clear();
                self.place(0, false);
                self.edited();
            }
            Key::Esc => {}
        }
        None
    }

    fn submit(&mut self, force: bool) -> Option<Order> {
        let line = self.line();
        if let Some((id, _)) = self.to.clone() {
            if line.trim().is_empty() {
                return None;
            }
            // open until the chat comes up, so his words stay when it can not be done
            self.busy = true;
            self.error.clear();
            return Some(Order::Chat(id, line.trim().into()));
        }
        let order = match self.setting() {
            Some(Setting::Countdown(l, Some(d))) if !l.is_empty() => Order::Countdown(l, d),
            Some(Setting::City(n)) if !n.is_empty() => Order::City(n, self.slot),
            Some(Setting::Word(w, h)) => Order::Word(w, h),
            Some(Setting::Snippet(p, t)) => Order::Snippet(p, t),
            Some(Setting::Grab) => {
                self.close(); // he needs to see the screen
                return Some(Order::Grab);
            }
            Some(Setting::Prompt) => {
                self.close(); // it takes the place of this card
                return Some(Order::Prompt);
            }
            Some(Setting::Clip(q)) => Order::Clip(self.found(&q).0?.id),
            Some(Setting::Focus(a)) if a != Ask::Stop || self.focus.is_some() => Order::Focus(a),
            Some(_) => return None, // not finished, the hint says what is missing
            None => match line.trim().to_lowercase().as_str() {
                "" => return None,
                "undo" => Order::TakeBack(self.last.clone()?),
                "inbox" | "mail" | "email" => {
                    self.inbox = Some(Inbox::loading());
                    return Some(Order::Mail);
                }
                _ if self.same.is_some() && !force => return self.open_row(),
                _ if self.plan.dump => Order::Sort(line, self.area.clone()),
                _ => Order::File(self.plan.clone()),
            },
        };
        self.busy = true;
        self.error.clear();
        Some(order)
    }

    /// The task that is there already, in VS Code.
    pub fn open_row(&mut self) -> Option<Order> {
        let r = self.same.take()?;
        self.close();
        Some(Order::Line(r.path, r.number))
    }

    /// The inbox was read, or Gmail did not answer.
    pub fn letters(&mut self, got: Result<Vec<Letter>, String>, now: f64) {
        if let Some(b) = &mut self.inbox {
            b.take(got, now);
        }
    }

    /// The task for this email is in his notes, so the email can go.
    pub fn replied(&mut self, id: u64, got: Result<(String, Filed), String>, now: f64) -> Option<Order> {
        self.inbox.as_mut()?.replied(id, got, now)
    }
}

fn colour(k: Kind) -> u32 {
    match k {
        Kind::Task => 0x0A84FF,
        Kind::Reminder => 0xFF9F0A,
        Kind::Log => 0x30D158,
        Kind::Idea => 0xBF5AF2,
        Kind::Now => 0xFFD60A,
        Kind::Free => 0x64D2FF,
        Kind::Nothing => 0x8E8E93,
    }
}

/// The kind words on an empty card, each in its colour.
pub const WORDS: [(&str, u32); 4] = [("task", 0x0A84FF), ("remind", 0xFF9F0A), ("log", 0x30D158), ("idea", 0xBF5AF2)];
