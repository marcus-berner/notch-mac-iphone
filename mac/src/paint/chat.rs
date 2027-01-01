//! The opened row of a Claude chat, what it did, its plan and its helpers.
use super::cards::Pen;
use super::*;
use crate::data::chat::{Row, Step, Tone};
use crate::data::claude::{Status, Terminal};

const LABEL: f32 = 54.0;

impl Pen<'_> {
    pub(super) fn story(&self, t: &Terminal) -> Result<()> {
        let (th, r) = (self.th, self.r);
        let mut y = r.y - 2.0;
        for row in self.ui.story() {
            let at = Rect::new(r.x, y, r.w, STORY_ROW);
            match row {
                Row::Fact(label, words, right, tone) => {
                    let c = match tone {
                        Tone::Plain => th.muted,
                        Tone::Good => th.green,
                        Tone::Warn => th.yellow,
                        Tone::Bad => th.red,
                    };
                    let x = if label.is_empty() { 0.0 } else { LABEL };
                    self.text(label, 11.0, Face::Bold, at, th.white)?;
                    self.right(&right, 11.0, Face::Semi, at, c)?;
                    let used = if right.is_empty() { 0.0 } else { self.f.wide(&right, 11.0, Face::Semi) + 10.0 };
                    // only what went wrong is red, not the command that ran last
                    let c = if label == "Ran" { th.muted } else { c };
                    let face = if label == "Ran" { Face::Mono } else { Face::Semi }; // a command stays in the code font
                    self.text(&words, 11.0, face, Rect::new(at.x + x, y, r.w - x - used, STORY_ROW), c)?;
                }
                Row::Step(words, step, right) => {
                    self.step(step, (r.x + 5.0, y + STORY_ROW / 2.0))?;
                    self.right(right, 11.0, Face::Semi, at, th.muted)?;
                    let used = if right.is_empty() { 0.0 } else { self.f.wide(right, 11.0, Face::Semi) + 10.0 };
                    let c = if step == Step::Doing { th.white } else { th.muted };
                    self.text(&words, 11.0, Face::Semi, Rect::new(r.x + 18.0, y, r.w - 18.0 - used, STORY_ROW), c)?;
                }
            }
            y += STORY_ROW;
        }
        let mut b = vec![("Open chat", Btn::Chat(t.id.clone()), th.white)];
        if matches!(t.status, Status::Done | Status::Idle | Status::Failed) {
            b.push(("Reply", Btn::Reply(t.id.clone()), th.white));
        }
        self.pills(r.x, y + 6.0, b)
    }

    /// A tick, a full dot, an empty one or a cross.
    fn step(&self, s: Step, (x, y): (f32, f32)) -> Result<()> {
        let th = self.th;
        match s {
            Step::Done => self.p.curve(&[vec![(x - 3.5, y + 0.5), (x - 1.0, y + 3.0), (x + 3.5, y - 2.5)]], th.green, 1.6)?,
            Step::Doing => self.p.dot((x, y), 3.5, th.green),
            Step::Todo => self.p.pill(Rect::new(x - 3.0, y - 3.0, 6.0, 6.0), th.grey, Some(1.2)),
            Step::Failed => {
                for k in [2.5, -2.5] {
                    self.p.line((x - 2.5, y - k), (x + 2.5, y + k), th.red, 1.6);
                }
            }
        }
        Ok(())
    }
}
