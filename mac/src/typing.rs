//! The keyboard for the Alt+Space card. The notch itself never takes focus, so while
//! the card is open a tiny see through window has it and notes every key. Another
//! window getting the keyboard closes the card.
use crate::capture::{Held, Key};
use crate::mac::Keys;
use crate::sys::Result;
use std::cell::RefCell;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Typed {
    Key(Key, Held),
    Shut, // Cmd+W or Cmd+Q
}

thread_local! {
    static TYPED: RefCell<Vec<Typed>> = const { RefCell::new(Vec::new()) };
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn push(t: Typed) {
    TYPED.with_borrow_mut(|v| v.push(t));
}

/// What was typed since the last call.
pub fn take() -> Vec<Typed> {
    TYPED.with_borrow_mut(std::mem::take)
}

/// Did he go to another window? The keyboard may come twice, or late, or not
/// at all, so this looks at who has it instead of at the messages.
#[derive(Default)]
struct Watch {
    had: bool,          // we got it at least once
    since: Option<f64>, // when it was first seen gone
}

const GONE: f64 = 0.12; // seconds without it before the card closes

impl Watch {
    fn left(&mut self, ours: bool, now: f64) -> bool {
        self.had |= ours;
        if ours || !self.had {
            self.since = None;
            return false;
        }
        now - *self.since.get_or_insert(now) >= GONE
    }
}

pub struct Keyboard {
    keys: Keys,
    open: bool,
    watch: Watch,
}

impl Keyboard {
    pub fn new() -> Result<Keyboard> {
        Ok(Keyboard { keys: Keys::new()?, open: false, watch: Watch::default() })
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// He is in another window now, so the card can go. Asked on every turn while it is open.
    pub fn left(&mut self, now: f64) -> bool {
        self.open && self.watch.left(self.keys.has(), now)
    }

    /// Take the keyboard. The window sits at this spot.
    pub fn open(&mut self, x: i32, y: i32) {
        take(); // nothing old
        self.watch = Watch::default();
        self.open = true;
        self.keys.open(x, y);
    }

    /// The app in front has it again by itself.
    pub fn close(&mut self) {
        if std::mem::take(&mut self.open) {
            self.keys.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_handed_over_twice_does_not_close_the_card() {
        let mut w = Watch::default();
        let seen = [(false, 0.0), (true, 0.02), (false, 0.04), (true, 0.06), (true, 9.0), (false, 9.1), (true, 9.15)];
        assert!(seen.iter().all(|&(ours, now)| !w.left(ours, now)));
    }

    #[test]
    fn going_to_another_window_closes_it() {
        let mut w = Watch::default();
        assert!(!w.left(true, 1.0) && !w.left(false, 2.0) && !w.left(false, 2.05));
        assert!(w.left(false, 2.13));
        // never got the keyboard, then it stays until he presses the key again
        let mut w = Watch::default();
        assert!(!w.left(false, 1.0) && !w.left(false, 5.0));
    }
}
