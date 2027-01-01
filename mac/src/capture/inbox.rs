//! Inbox swipe: his Gmail inbox, one email at a time. This half knows which one is up
//! and what each key does, live/letters.rs talks to Gmail.
//! Left archives, Right keeps it for later, T makes a reply task and archives, Enter
//! opens the thread, Z puts the last one back. Port of notch/inbox.py.
use super::filing::{Book, Filed};
use super::{Key, Order};
use crate::data::clock::{Date, Local};
use std::sync::Arc;

const TOAST: f64 = 2.0; // seconds a line like "Archived" stays in the header

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letter {
    pub id: u64, // Gmail's own number, the same in every folder
    pub who: String,
    pub addr: String,
    pub subject: String,
    pub text: String,
    pub when: Option<Local>,
    pub unread: bool,
    pub url: String,
}

enum Moved {
    Kept,
    Archived(u64),
    Task(u64, Filed),
}

#[derive(Default)]
pub struct Inbox {
    pub all: Vec<Arc<Letter>>,
    pub i: usize,
    pub loading: bool,
    pub status: String,
    pub cleared: usize,
    pub toast: Option<(String, f64)>,
    pub faces: [Option<Arc<Letter>>; 2], // the one sliding in and the one sliding out
    pub side: usize,
    pub dir: f32,                      // which way the next one slides
    shown: Option<(usize, usize, bool)>, // what the card was last laid out for
    undo: Vec<(Moved, usize)>,
}

impl Inbox {
    pub fn loading() -> Inbox {
        Inbox { loading: true, dir: 1.0, ..Default::default() }
    }

    pub fn now(&self) -> Option<&Arc<Letter>> {
        self.all.get(self.i)
    }
    pub fn left(&self) -> usize {
        self.all.len() - self.i.min(self.all.len())
    }

    /// Another email is up since the last look, so the card slides.
    pub fn turned(&mut self) -> bool {
        let new = Some((self.i, self.all.len(), self.loading));
        let turn = self.shown != new;
        if turn {
            self.shown = new;
            self.side ^= 1;
            self.faces[self.side] = self.now().cloned();
        }
        turn
    }

    fn say(&mut self, s: impl Into<String>, now: f64) {
        self.toast = Some((s.into(), now + TOAST));
    }

    pub fn take(&mut self, got: Result<Vec<Letter>, String>, now: f64) {
        match got {
            Ok(all) => {
                let status = if all.is_empty() { "Inbox zero" } else { "" }.into();
                *self = Inbox { all: all.into_iter().map(Arc::new).collect(), status, side: self.side, dir: 1.0, ..Default::default() };
            }
            Err(e) if self.loading => (self.loading, self.status) = (false, e),
            Err(e) => self.say(e, now),
        }
    }

    /// The email that is up goes away one way or the other.
    fn next(&mut self, what: Moved) {
        self.dir = if matches!(what, Moved::Kept) { -1.0 } else { 1.0 };
        self.cleared += !matches!(what, Moved::Kept) as usize;
        self.undo.push((what, self.i));
        self.i += 1;
    }

    pub fn key(&mut self, k: Key, now: f64, moves: bool, book: &Book) -> Option<Order> {
        if self.loading {
            return None;
        }
        let it = self.now().cloned();
        let k = if let Key::Char(c) = k { Key::Char(c.to_ascii_lowercase()) } else { k };
        match (k, it) {
            (Key::Char('r'), _) => {
                *self = Inbox { side: self.side, ..Inbox::loading() };
                Some(Order::Mail)
            }
            (Key::Char('z'), _) => self.back(now),
            (Key::Right | Key::Char(' ' | 'k'), Some(_)) => {
                self.next(Moved::Kept);
                None
            }
            (Key::Enter | Key::Char('o'), Some(l)) if !l.url.is_empty() => Some(Order::Link(l.url.clone())),
            (Key::Left | Key::Char('a' | 'e' | 't'), Some(_)) if !moves => {
                self.say("Look only until the switch", now);
                None
            }
            (Key::Left | Key::Char('a' | 'e'), Some(l)) => {
                self.next(Moved::Archived(l.id));
                self.say("Archived", now);
                Some(Order::Move(l.id, false))
            }
            (Key::Char('t'), Some(l)) => Some(Order::Reply(l.id, book.reply_task(&l.who, &l.subject, &l.addr))),
            _ => None,
        }
    }

    pub fn replied(&mut self, id: u64, got: Result<(String, Filed), String>, now: f64) -> Option<Order> {
        match got {
            Ok((said, filed)) => {
                self.say(said.replace("Filed to", "Task added,"), now);
                // he may have moved on already, then the task is there and the email stays
                self.now().filter(|l| l.id == id)?;
                self.next(Moved::Task(id, filed));
                Some(Order::Move(id, false))
            }
            Err(e) => {
                self.say(e, now);
                None
            }
        }
    }

    fn back(&mut self, now: f64) -> Option<Order> {
        let Some((what, at)) = self.undo.pop() else {
            self.say("Nothing to undo", now);
            return None;
        };
        (self.i, self.dir) = (at, -1.0);
        self.say("Undone", now);
        self.cleared -= !matches!(what, Moved::Kept) as usize;
        match what {
            Moved::Kept => None,
            Moved::Archived(id) => Some(Order::Move(id, true)),
            Moved::Task(id, f) => Some(Order::Unreply(id, f)),
        }
    }
}

/// "3:05 pm" today, "Tue" this week, else "Dec 5".
pub fn when(d: Local, today: Date) -> String {
    let (h, m) = d.hm();
    match today.0 - d.date().0 {
        0 => format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }),
        n if n < 7 => d.date().day_name().into(),
        _ => d.date().month_day(),
    }
}
