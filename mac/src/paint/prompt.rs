//! The teleprompter: the script right under the camera, its buttons below it.
use super::cards::Pen;
use super::*;
use crate::live::song::Press;
use crate::prompter::{Prompter, Push, WIDE};

impl Pen<'_> {
    pub fn prompt(&self, b: &Prompter) -> Result<()> {
        let (p, th, r) = (self.p, self.th, self.r);
        let page = Rect::new(r.x + PAD, r.y + PROMPT_TOP, WIDE, PROMPT_ROWS * PROMPT_LINE);
        let foot = Rect::new(r.x + PAD, page.bottom() + 10.0, WIDE, 26.0);
        if b.empty() {
            for (i, s) in ["Copy your script, then Alt+Space, prompt", "or drop a .txt or .md file here"].into_iter().enumerate() {
                self.mid(s, 13.0, Face::Semi, Rect::new(page.x, page.cy() - 20.0 + i as f32 * 20.0, page.w, 20.0), th.muted)?;
            }
        } else {
            p.clip(page);
            let done = self.script(b, page);
            p.unclip();
            done?;
            let at = |i: f32| Rect::new(foot.x + i * 34.0, foot.y, 26.0, 26.0);
            for (what, r) in [(Push::Slower, at(0.0)), (Push::Play, at(1.0)), (Push::Faster, at(2.0))] {
                p.round(r, 13.0, self.tint(if self.over(r) { 46.0 } else { 22.0 }), None);
                let c = (r.cx(), r.cy());
                if what == Push::Play {
                    p.control(Press::PlayPause, r.grow(-7.0), b.runs, th.white)?;
                } else {
                    p.line((c.0 - 4.5, c.1), (c.0 + 4.5, c.1), th.white, 1.8);
                }
                if what == Push::Faster {
                    p.line((c.0, c.1 - 4.5), (c.0, c.1 + 4.5), th.white, 1.8);
                }
                self.hit(Btn::Prompt(what), r);
            }
            self.hit(Btn::Prompt(Push::Play), page); // easy to find in the middle of a call
        }
        let x = Rect::new(foot.right() - 22.0, foot.y + 2.0, 22.0, 22.0);
        self.hit(Btn::Prompt(Push::Close), x);
        self.cross((x.cx(), x.cy()), self.over(x));
        // the pill is under this card, so what it would say is said here
        let mut words = Rect::new(foot.x + 108.0, foot.y, x.x - foot.x - 116.0, foot.h);
        if self.ui.model.muted() {
            p.mic_off(Rect::new(words.right() - 14.0, foot.y + 5.0, 14.0, 16.0), th)?;
            words.w -= 20.0;
        }
        match &self.ui.toast {
            _ if self.ui.seen => self.text("Screen shares can see this", 12.0, Face::Semi, words, ORANGE),
            _ if self.ui.drop_in => self.text("Drop it to read it", 12.0, Face::Semi, words, th.white),
            Some(t) => self.text(&t.text, 12.0, Face::Semi, words, th.white),
            None if b.empty() => Ok(()),
            None => self.text(&format!("{} words a minute", b.speed), 12.0, Face::Semi, words, th.muted),
        }
    }

    /// Only the lines on show, each fades as it leaves the top or comes in below.
    fn script(&self, b: &Prompter, page: Rect) -> Result<()> {
        let first = (b.at / PROMPT_LINE) as usize;
        for (i, l) in b.lines.iter().enumerate().skip(first).take(PROMPT_ROWS as usize + 1) {
            let y = i as f32 * PROMPT_LINE - b.at;
            let fade = (1.0 + y / PROMPT_LINE).min(PROMPT_ROWS - y / PROMPT_LINE).clamp(0.0, 1.0);
            let at = Rect::new(page.x, page.y + y, page.w + 8.0, PROMPT_LINE);
            self.p.text_at(self.f, l, PROMPT_TEXT, Face::Semi, at, self.th.white.alpha(fade), false)?;
        }
        Ok(())
    }
}
