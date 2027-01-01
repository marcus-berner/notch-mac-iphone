//! What went on inside one Claude chat, and the lines its opened row shows.

pub const STEPS: usize = 3; // of the plan, and as many helpers

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Doing,
    #[default]
    Todo,
    Failed,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tests {
    #[default]
    None,
    Passed,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Story {
    pub id: String,
    pub missing: bool, // no log of it on this PC
    pub title: String,      // as on the tab in VS Code, empty when it has none
    pub files: Vec<String>, // changed, the latest first
    pub runs: usize,
    pub failed: usize,
    pub last: String, // the latest command, in Claude's own few words
    pub tests: Tests,
    pub late: Vec<String>, // files changed after the tests passed
    pub plan: Vec<(String, Step)>,
    pub helpers: Vec<(String, Step)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
    Bad,
}

/// One line of an opened chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Fact(&'static str, String, String, Tone), // label, words, what stands at the right
    Step(String, Step, &'static str),
}

/// "ui.rs, look.rs and 4 more"
fn names(v: &[String]) -> String {
    let some = v.iter().take(2).map(String::as_str).collect::<Vec<_>>().join(", ");
    if v.len() > 2 { format!("{some} and {} more", v.len() - 2) } else { some }
}

impl Story {
    pub fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        let fact = |l, s: String, r: String, t| Row::Fact(l, s, r, t);
        if !self.files.is_empty() {
            out.push(fact("Files", names(&self.files), self.files.len().to_string(), Tone::Plain));
        }
        if self.runs > 0 {
            let (n, bad) = (self.runs, self.failed);
            let (right, tone) = if bad > 0 { (format!("{bad} of {n} failed"), Tone::Bad) } else { (n.to_string(), Tone::Plain) };
            out.push(fact("Ran", self.last.clone(), right, tone));
        }
        match self.tests {
            Tests::None => {}
            Tests::Failed => out.push(fact("Tests", "Failed".into(), String::new(), Tone::Bad)),
            Tests::Passed if self.late.is_empty() => out.push(fact("Tests", "Passed".into(), String::new(), Tone::Good)),
            Tests::Passed => {
                let n = self.late.len();
                let right = format!("{n} file{}", if n > 1 { "s" } else { "" });
                out.push(fact("Tests", "Changed after the tests passed".into(), right, Tone::Warn));
            }
        }
        if !self.plan.is_empty() {
            let done = self.plan.iter().filter(|p| p.1 == Step::Done).count();
            out.push(fact("Plan", String::new(), format!("{done} of {}", self.plan.len()), Tone::Plain));
            // the step before the one it is on, so a tick is seen landing
            let at = self.plan.iter().position(|p| p.1 != Step::Done).unwrap_or(self.plan.len());
            let from = at.saturating_sub(1).min(self.plan.len().saturating_sub(STEPS));
            out.extend(self.plan[from..].iter().take(STEPS).map(|p| Row::Step(p.0.clone(), p.1, "")));
        }
        if !self.helpers.is_empty() {
            let on = self.helpers.iter().filter(|h| h.1 == Step::Doing).count();
            let right = if on > 0 { format!("{on} running") } else { "all finished".into() };
            out.push(fact("Helpers", String::new(), right, Tone::Plain));
            // running ones first, then the latest
            let mut v: Vec<_> = self.helpers.iter().rev().collect();
            v.sort_by_key(|h| h.1 != Step::Doing);
            out.extend(v.into_iter().take(STEPS).map(|h| {
                let word = match h.1 {
                    Step::Doing => "running",
                    Step::Todo => "no sign of it",
                    Step::Failed => "stopped",
                    Step::Done => "done",
                };
                Row::Step(h.0.clone(), h.1, word)
            }));
        }
        if self.missing {
            out.push(fact("", "No log of this chat on this PC yet".into(), String::new(), Tone::Plain));
        } else if out.is_empty() {
            out.push(fact("", "Only talk so far, nothing changed or run".into(), String::new(), Tone::Plain));
        }
        out
    }
}

/// The lines for a chat that may still be read.
pub fn rows(s: Option<&Story>) -> Vec<Row> {
    s.map_or_else(|| vec![Row::Fact("", "Reading the chat".into(), String::new(), Tone::Plain)], Story::rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(v: &[Step]) -> Vec<(String, Step)> {
        v.iter().enumerate().map(|(i, s)| (i.to_string(), *s)).collect()
    }
    fn shown(s: &Story) -> Vec<String> {
        s.rows().into_iter().filter_map(|r| if let Row::Step(s, ..) = r { Some(s) } else { None }).collect()
    }

    #[test]
    fn a_long_plan_shows_the_step_it_is_on() {
        use Step::*;
        let of = |v: &[Step]| shown(&Story { plan: steps(v), ..Default::default() });
        assert_eq!(of(&[Done, Done, Done, Doing, Todo, Todo]), ["2", "3", "4"]);
        assert_eq!(of(&[Todo; 5]), ["0", "1", "2"]);
        assert_eq!(of(&[Done; 5]), ["2", "3", "4"]);
        assert_eq!(of(&[Doing]), ["0"]);
    }

    #[test]
    fn running_helpers_come_first_then_the_latest() {
        use Step::*;
        let s = Story { helpers: steps(&[Doing, Done, Failed, Done]), ..Default::default() };
        assert_eq!(shown(&s), ["0", "3", "2"]);
    }

    #[test]
    fn the_opened_row_says_what_happened_and_never_nothing() {
        let first = |s: &Story| s.rows().remove(0);
        assert!(matches!(first(&Story::default()), Row::Fact("", ..)));
        let s = Story { files: ["a", "b", "c"].map(Into::into).into(), ..Default::default() };
        assert_eq!(first(&s), Row::Fact("Files", "a, b and 1 more".into(), "3".into(), Tone::Plain));
        let late = Story { tests: Tests::Passed, late: vec!["a".into()], ..Default::default() };
        assert!(matches!(first(&late), Row::Fact("Tests", _, r, Tone::Warn) if r == "1 file"));
        assert!(matches!(rows(None)[..], [Row::Fact(..)]));
    }
}
