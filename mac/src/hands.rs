//! Voice control. It is a Windows program, so on a Mac it is always off. The pill for its
//! news stays, the sample pictures show it.
use crate::live::Hub;
use crate::look::TOAST_FOR;
use std::path::Path;
use std::sync::Arc;

pub const OFF: &str = "Hands is off";
const DONE_FOR: f64 = 5.0; // seconds the last line stays
pub const LATE: f64 = 3.0; // seconds after an order in which Ctrl+Alt+Y may still be meant for hands, its GUARD

/// What hands tells about the order it runs.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Heard(String),
    Doing, // only a sign of life
    Say(String),
    Done(String),
    Stopped,
    Error(String),
    Gone, // the pipe closed, so whatever ran has ended
}

impl News {
    /// An order runs after this.
    pub fn runs(&self) -> bool {
        matches!(self, News::Heard(_) | News::Doing | News::Say(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Runs,
    Done,
    Stopped,
    Error, // stays until he closes it
}

/// What the pill shows of an order.
pub struct Doing {
    pub state: State,
    pub line: String,
    beat: f64,          // the last sign of life
    until: Option<f64>, // then the pill closes
}

impl Doing {
    /// What the pill is after this news. A closed pipe says nothing when nothing ran.
    pub fn after(was: Option<Doing>, n: News, now: f64) -> Option<Doing> {
        let ran = was.as_ref().is_some_and(Doing::runs);
        let new = |state, line: String, stays: Option<f64>| Some(Doing { state, line, beat: now, until: stays.map(|s| now + s) });
        match n {
            News::Heard(s) | News::Say(s) => new(State::Runs, s, None),
            News::Doing => new(State::Runs, was.filter(Doing::runs).map_or(String::new(), |d| d.line), None),
            News::Done(s) => new(State::Done, s, Some(DONE_FOR)),
            News::Stopped => new(State::Stopped, "Stopped".into(), Some(TOAST_FOR)),
            News::Error(s) => new(State::Error, s, None),
            News::Gone if ran => new(State::Stopped, OFF.into(), Some(DONE_FOR)),
            News::Gone => was,
        }
    }
    pub fn runs(&self) -> bool {
        self.state == State::Runs
    }
    pub fn over(&self, now: f64) -> bool {
        self.until.is_some_and(|t| now >= t)
    }
    /// The small word over the line.
    pub fn word(&self) -> &'static str {
        match self.state {
            State::Runs => "Doing it",
            State::Done => "Done",
            State::Stopped => "",
            State::Error => "Not done",
        }
    }
    /// 1 at a sign of life, then it fades.
    pub fn glow(&self, now: f64) -> f32 {
        if self.runs() { (1.0 - (now - self.beat) / 0.8).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
}

pub fn stop() -> bool {
    false
}

/// Voice control on or off. Only the window has one.
#[derive(Default)]
pub struct Switch;

impl Switch {
    pub fn set(&mut self, _on: bool, _dir: &Path, _hub: &Arc<Hub>) {}
}
