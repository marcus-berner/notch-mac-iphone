//! The dictation bar, two lines of words that roll. New words fade up into place, older
//! lines roll off the top, the last three stay grey while they can still change.
use super::Heard;
use crate::cards::Measure;
use crate::look::{TALK_LINE, TALK_WIDE};

const SHOWN_FOR: f64 = 2.5; // "Pasted, 25 words"
const WORD_EVERY: f64 = 0.26; // in the preview
const SAMPLE: &str = "so the plan for tomorrow is to send the client the tools and then book the interview prep before the weekend";

pub struct Word {
    pub text: String,
    pub born: f64,
    pub x: f32,
    pub line: usize,
}

pub struct Bar {
    pub id: u64, // of the take, 0 is the preview
    pub born: f64,
    pub locked: bool,
    pub line: String, // instead of words, "Listening" or "Pasted, 25 words"
    pub done: bool,
    pub words: Vec<Word>,
    pub scroll: f32,
    until: Option<f64>,
    fresh: bool, // the words have no place yet
}

impl Bar {
    pub fn new(id: u64, now: f64) -> Bar {
        let line = "Listening".into();
        Bar { id, born: now, locked: false, line, done: false, words: vec![], scroll: 0.0, until: None, fresh: false }
    }

    /// News about this take. False when there is nothing left to show.
    pub fn hear(&mut self, what: Heard, now: f64) -> bool {
        match what {
            Heard::Start => {}
            Heard::Lock => self.locked = true,
            Heard::Words(s) => self.say(&s, now),
            Heard::Finishing => self.only("Finishing...".into()),
            Heard::Done { words: 0, .. } => return false,
            Heard::Done { words: n, pasted } => {
                let s = if n == 1 { "" } else { "s" };
                self.only(format!("{}, {n} word{s}", if pasted { "Pasted" } else { "Copied" }));
                (self.done, self.until) = (true, Some(now + SHOWN_FOR));
            }
        }
        true
    }

    fn only(&mut self, line: String) {
        (self.line, self.locked, self.scroll) = (line, false, 0.0);
        self.words.clear();
    }

    fn say(&mut self, s: &str, now: f64) {
        self.line.clear();
        // everything after the first change is new too
        let same = self.words.iter().zip(s.split_whitespace()).take_while(|(a, b)| a.text == *b).count();
        self.words.truncate(same);
        self.words.extend(s.split_whitespace().skip(same).map(|w| Word { text: w.into(), born: now, x: 0.0, line: 0 }));
        self.fresh = true;
    }

    /// Give every word its place.
    pub fn lay(&mut self, m: &dyn Measure) {
        if !std::mem::take(&mut self.fresh) {
            return;
        }
        let gap = m.plain(" ", 14.0);
        let (mut line, mut end) = (0, None::<f32>);
        for w in &mut self.words {
            let wide = m.plain(&w.text, 14.0);
            let mut x = end.map_or(0.0, |e| e + gap);
            if x > 0.0 && x + wide > TALK_WIDE {
                (line, x) = (line + 1, 0.0);
            }
            (w.line, w.x, end) = (line, x, Some(x + wide));
        }
    }

    pub fn lines(&self) -> usize {
        self.words.last().map_or(0, |w| w.line + 1)
    }
    fn goal(&self) -> f32 {
        self.lines().saturating_sub(2) as f32 * TALK_LINE
    }

    /// Jump to where the lines come to rest.
    #[cfg(test)]
    pub fn settle(&mut self) {
        self.scroll = self.goal();
    }

    /// Moves on. False when its time is up.
    pub fn step(&mut self, dt: f32, now: f64) -> bool {
        let gap = self.goal() - self.scroll;
        self.scroll = if gap.abs() < 0.3 { self.goal() } else { self.scroll + gap * (dt * 12.0).min(1.0) };
        if self.id == 0 {
            let all = SAMPLE.split_whitespace();
            let n = ((now - self.born) / WORD_EVERY) as usize + 1;
            if n > all.clone().count() + 6 {
                return false;
            }
            if n > self.words.len() {
                let some: Vec<&str> = all.take(n).collect();
                if some.len() > self.words.len() {
                    self.say(&some.join(" "), now);
                }
            }
        }
        self.until.is_none_or(|t| now < t)
    }

    /// The bars wave while there are words, and grey and still otherwise.
    pub fn live(&self) -> bool {
        !self.words.is_empty()
    }
    pub fn moving(&self, now: f64) -> bool {
        self.scroll != self.goal() || self.words.last().is_some_and(|w| now - w.born < 0.25)
    }
}
