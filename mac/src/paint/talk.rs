//! The dictation bar. Port of notch/cards/talk.py.
use super::*;
use crate::talk::show::Bar;

impl Painter {
    pub(super) fn talk(&self, f: &Fonts, b: &Bar, r: Rect, th: &Theme, now: f64) -> Result<()> {
        // five bars that move while words come in
        let t = (now - b.born) as f32;
        let red = if b.live() { th.red } else { th.second };
        for (i, (speed, shift)) in [(7.0, 0.0), (8.3, 1.3), (6.4, 2.6), (9.0, 0.7), (7.3, 3.6)].into_iter().enumerate() {
            let h = if b.live() { 4.0 + 12.0 * (0.5 + 0.5 * (t * speed + shift).sin()) } else { 4.0 };
            self.round(Rect::new(r.x + 16.0 + i as f32 * 5.0, r.cy() - h / 2.0, 3.0, h), 1.5, red, None);
        }
        self.padlock(Rect::new(r.right() - 30.0, r.cy() - 9.0, 16.0, 18.0), b.locked, th)?;

        let a = Rect::new(r.x + 44.0, r.y + 11.0, r.w - 82.0, r.h - 22.0);
        if !b.line.is_empty() {
            let c = if b.done { th.green } else { th.second };
            return self.text(f, &b.line, 14.0, Face::Semi, a, c);
        }
        let clip = Rect::new(a.x, a.y - 4.0, a.w, a.h + 8.0);
        self.clip(clip);
        let done = self.said_words(f, b, a, th, now);
        self.unclip();
        done
    }

    fn said_words(&self, f: &Fonts, b: &Bar, a: Rect, th: &Theme, now: f64) -> Result<()> {
        let top = if b.lines() > 1 { a.y } else { a.cy() - TALK_LINE / 2.0 };
        let grey_from = b.words.len().saturating_sub(3);
        for (i, w) in b.words.iter().enumerate() {
            let y = top + w.line as f32 * TALK_LINE - b.scroll;
            if y < a.y - TALK_LINE || y > a.bottom() {
                continue;
            }
            let fade = ((y - a.y + TALK_LINE) / TALK_LINE).clamp(0.0, 1.0); // the line that rolls off
            let k = (((now - w.born) / 0.2) as f32).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - k).powi(3);
            let c = th.white.alpha(fade * e * if i >= grey_from { 0.5 } else { 1.0 });
            self.text(f, &w.text, 14.0, Face::Semi, Rect::new(a.x + w.x, y + (1.0 - e) * 5.0, a.w, TALK_LINE), c)?;
        }
        Ok(())
    }

    /// Open while he holds the keys, closed once the take is locked on.
    fn padlock(&self, r: Rect, closed: bool, th: &Theme) -> Result<()> {
        let c = if closed { th.white } else { th.muted };
        let w = r.w * 0.87;
        let body = Rect::new(r.cx() - w / 2.0, r.y + r.h * 0.45, w, r.h * 0.55);
        self.round(body, 3.0, c, None);
        let half = w * 0.34;
        let (lift, foot) = if closed { (0.0, body.y) } else { (r.h * 0.14, body.y - r.h * 0.12) };
        let mut bow = vec![(r.cx() - half, foot)];
        bow.extend(icons::arc((r.cx(), r.y + 1.0 - lift + half), half, half, 180.0, 180.0));
        bow.push((r.cx() + half, body.y));
        self.curve(&[bow], c, 2.0)
    }
}
