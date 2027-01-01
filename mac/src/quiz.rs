//! What a Claude chat asks him: a permission, or up to four multiple choice questions,
//! one at a time. What he picked so far, and where all of it sits on the card.
//! No Windows calls, so all of it can be tested.
use crate::always::{self, Cover};
use crate::cards::{Btn, Measure};
use crate::data::claude::{Ask, Question};
use crate::look::*;
use crate::ui::Ui;

#[cfg(test)]
mod tests;

/// A tap on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Pick(usize),
    Next, // done with one that takes several
    Back,
    Type,
}

#[derive(Default)]
pub struct Quiz {
    id: String,
    pub at: usize,
    pub picked: Vec<usize>,
    given: Vec<(String, String)>, // the question and what he said
    calm: Option<f64>,            // a double tap must not answer the next one too
    fresh: bool,                  // just moved on, the next step says until when to stay calm
}

/// Where things sit, from the top of the card.
#[derive(Default)]
pub struct Sheet {
    pub h: f32,
    pub head: f32,                  // height of the question, or of the risk line
    pub code: f32,                  // height of the command he allows
    pub rows: Vec<(f32, f32, f32)>, // where, how tall, and how tall its label is
}
pub const HEAD: f32 = PAD + 22.0;

/// The switches for all of this, under the pages on the Cards page.
pub const CHAT_SWITCHES: [(&str, &str); 9] = [
    ("answer_questions", "Answer Claude's questions"),
    ("stuck_chats", "Show stuck chats"),
    ("always_allow", "Offer always allow"),
    ("both_accounts", "Show both Claude accounts"),
    ("pc_stats", "Show CPU, memory and disk"),
    ("quiet_in_t3", "Quiet while I am in T3"),
    ("needs_first", "Chats that need me go first"),
    ("app_volumes", "Volume of each app"),
    ("keep_awake", "Keep awake on Today"),
];

impl Quiz {
    fn calm(&self) -> bool {
        self.fresh || self.calm.is_some()
    }
    pub fn step(&mut self, now: f64) {
        if std::mem::take(&mut self.fresh) {
            self.calm = Some(now + 0.35);
        } else if self.calm.is_some_and(|t| now >= t) {
            self.calm = None;
        }
    }
}

impl Ui {
    pub fn asked(&self) -> Option<&Ask> {
        self.model.data.asks.first()
    }
    pub fn question(&self) -> Option<&Question> {
        self.asked()?.questions.get(self.quiz.at)
    }
    /// What "always" would cover, None when it must ask every time.
    pub fn cover(&self) -> Option<Cover> {
        always::cover(self.asked().filter(|_| self.model.data.settings.always_allow)?)
    }

    pub fn sheet(&self, m: &dyn Measure) -> Sheet {
        let w = ASK_W - PAD * 2.0;
        let Some(q) = self.question() else {
            let head = self.cover().map_or(0.0, |c| m.height(&c.risk, 10.5, false, w, 2));
            // the whole command, he says yes to all of it
            let code = self.asked().map_or(0.0, |a| m.code(&a.detail, 11.0, w)).max(18.0);
            return Sheet { h: ASK_H - 18.0 + code + if head > 0.0 { 40.0 + head } else { 0.0 }, head, code, rows: vec![] };
        };
        let head = m.height(&q.text, 13.0, true, w, 4);
        let mut y = HEAD + head + 10.0;
        let mut rows = vec![];
        for (label, more) in &q.options {
            let l = m.height(label, 12.0, true, w - 44.0, 2);
            let d = if more.is_empty() { 0.0 } else { 2.0 + m.height(more, 11.0, false, w - 44.0, 2) };
            rows.push((y, l + d + 14.0, l));
            y += l + d + 20.0;
        }
        Sheet { h: y + 6.0 + 28.0 + PAD, head, code: 0.0, rows }
    }

    /// Another one asks now, what he picked before is not for it.
    pub fn sync_quiz(&mut self) {
        let id = self.asked().map_or("", |a| &a.id);
        if *id != self.quiz.id {
            self.quiz = Quiz { id: id.into(), ..Default::default() };
        }
    }

    /// `at` is the question he saw when he tapped. All the answers go back together.
    pub fn tap(&mut self, id: &str, at: usize, t: Tap) -> Option<Btn> {
        self.sync_quiz();
        if id != self.quiz.id || at != self.quiz.at || self.quiz.calm() {
            return None;
        }
        let q = self.question()?.clone();
        match t {
            Tap::Pick(i) if q.multi => {
                let p = &mut self.quiz.picked;
                match p.iter().position(|n| *n == i) {
                    Some(k) => drop(p.remove(k)),
                    None => p.push(i),
                }
            }
            Tap::Pick(i) => return self.say(q.options.get(i)?.0.clone()),
            Tap::Next if !self.quiz.picked.is_empty() => return self.say(String::new()),
            Tap::Next => {}
            Tap::Back => {
                self.quiz.at = at.saturating_sub(1);
                self.quiz.given.pop();
                self.quiz.picked.clear();
            }
            Tap::Type => {
                let name = self.asked()?.area.clone();
                self.cap.say(id, &name);
            }
        }
        None
    }

    /// What he typed for the question that is up. False when it is not there any more.
    pub fn typed(&mut self, id: &str, text: String) -> Result<Option<Btn>, ()> {
        self.sync_quiz();
        if id != self.quiz.id || self.question().is_none() { Err(()) } else { Ok(self.say(text)) }
    }

    /// The answer to this question, with the ones he ticked before it.
    fn say(&mut self, text: String) -> Option<Btn> {
        let (n, q) = (self.asked()?.questions.len(), self.question()?.clone());
        let ticked = q.options.iter().enumerate().filter(|(i, _)| self.quiz.picked.contains(i)).map(|(_, o)| o.0.clone());
        let all: Vec<String> = ticked.chain(Some(text).filter(|t| !t.is_empty())).collect();
        let z = &mut self.quiz;
        z.given.push((q.text, all.join(", ")));
        z.picked.clear();
        z.at += 1;
        z.fresh = true;
        if z.at < n {
            return None;
        }
        let done = std::mem::take(z);
        if self.owns {
            self.model.answered(&done.id); // it goes right away, the hook takes the question off
        }
        Some(Btn::Answers(done.id, done.given))
    }
}
