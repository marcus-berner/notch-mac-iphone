//! The "Doing it" pill, one line of what hands does and a button to stop it.
use super::*;
use crate::hands::{Doing, State};

impl cards::Pen<'_> {
    pub(super) fn hands(&self, d: &Doing) -> Result<()> {
        let (p, th, r) = (self.p, self.th, self.r);
        let c = match d.state {
            State::Runs => th.green,
            State::Done => th.blue,
            State::Stopped => th.second,
            State::Error => th.red,
        };
        let at = (r.x + 19.0, r.cy());
        let k = d.glow(self.now);
        if k > 0.0 {
            p.dot(at, 3.5 + 4.0 * k, c.alpha(0.35 * k));
        }
        p.dot(at, 3.5, c);
        // a toast has no other place to go meanwhile
        let line = self.ui.toast.as_ref().map_or(&d.line, |t| &t.text);
        let (x, w) = (r.x + HANDS_X, r.w - HANDS_X * 2.0);
        let word = d.word();
        if word.is_empty() || line.is_empty() {
            let one = if line.is_empty() { word } else { line };
            self.text(one, 13.0, Face::Bold, Rect::new(x, r.y, w, r.h), th.white)?;
        } else {
            self.text(word, 10.5, Face::Semi, Rect::new(x, r.y + 7.0, w, 14.0), th.second)?;
            self.text(line, 13.0, Face::Bold, Rect::new(x, r.y + 21.0, w, 19.0), th.white)?;
        }
        let b = Rect::new(r.right() - HANDS_X + 6.0, r.cy() - 14.0, 28.0, 28.0);
        match d.state {
            State::Runs => {
                p.dot((b.cx(), b.cy()), 11.0, if self.over(b) { th.red } else { th.line });
                p.round(Rect::new(b.cx() - 4.0, b.cy() - 4.0, 8.0, 8.0), 2.0, if self.over(b) { PURE_W } else { th.white }, None);
                self.hit(Btn::HandsStop, b);
            }
            State::Error => {
                self.cross((b.cx(), b.cy()), self.over(b));
                self.hit(Btn::HandsClose, b);
            }
            State::Done | State::Stopped => {}
        }
        Ok(())
    }
}
