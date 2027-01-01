//! The Clipboard page: a row for each thing he copied, a tap copies it again.
use super::cards::Pen;
use super::*;
use crate::center::ago;
use crate::clips::What;
use crate::cards::Tap;
use crate::data::clock::unix;

impl Pen<'_> {
    pub fn clips(&self) -> Result<()> {
        let (p, th) = (self.p, self.th);
        let all = &self.ui.model.data.live.clips;
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, SET_W - PAD * 2.0);
        self.title("Clipboard")?;
        self.ui.open.scroll_max.set((all.len().saturating_sub(CLIP_ROWS)) as f32 * CLIP_ROW);
        if all.is_empty() {
            return self.mid("What you copy shows here, never saved", 12.0, Face::Semi, Rect::new(x, y + 28.0, w, 44.0), th.muted);
        }
        let find = Rect::new(x + self.f.width("Clipboard", 14.0) + 8.0, y - 4.0, 22.0, 22.0);
        self.hit(Btn::Type("clip ", 1), find);
        let c = if self.over(find) { th.white } else { th.second };
        p.circle((find.cx() - 1.5, find.cy() - 1.5), 4.5, c, 1.6);
        p.line((find.cx() + 2.0, find.cy() + 2.0), (find.cx() + 5.5, find.cy() + 5.5), c, 1.6);
        if all.iter().any(|c| !c.pinned) {
            let at = Rect::new(x + w - 40.0, y - 4.0, 46.0, 22.0);
            self.hit(Btn::NoClips, at);
            self.right("Clear", 11.0, Face::Semi, Rect { w: 40.0, ..at }, if self.over(at) { th.red } else { th.second })?;
        }
        // whole rows, so none is ever cut in half
        let first = ((self.ui.open.scroll / CLIP_ROW).round() as usize).min(all.len().saturating_sub(CLIP_ROWS));
        for (i, clip) in all.iter().skip(first).take(CLIP_ROWS).enumerate() {
            let r = Rect::new(x - 6.0, y + 28.0 + i as f32 * CLIP_ROW, w + 12.0, CLIP_ROW);
            if r.bottom() > self.r.bottom() - FOOT {
                break; // still growing
            }
            let on = self.over(r);
            if on {
                p.round(r, 8.0, self.tint(22.0), None);
            }
            let tap = |what, k: f32| (Btn::Clip(what, clip.id), Rect::new(r.right() - 8.0 - k * 22.0, r.cy() - 11.0, 22.0, 22.0));
            let ((drop, cross), (pin, tack)) = (tap(Tap::Drop, 1.0), tap(Tap::Pin, if on { 2.0 } else { 1.0 }));
            let mut end = r.right() - 8.0;
            if on || clip.pinned {
                self.hit(pin, tack); // before the row, it sits inside it
                let c = if clip.pinned { th.yellow } else if self.over(tack) { th.white } else { th.second };
                let head = (tack.cx(), tack.cy() - 2.5);
                if clip.pinned { p.dot(head, 4.0, c) } else { p.circle(head, 3.4, c, 1.4) }
                p.line((head.0, head.1 + 4.0), (head.0, head.1 + 9.0), c, 1.6);
                end = tack.x - 4.0;
            }
            if on {
                self.hit(drop, cross);
                self.cross((cross.cx(), cross.cy()), self.over(cross));
            } else if !clip.pinned {
                let s = ago(unix() - clip.at);
                self.right(&s, 11.0, Face::Semi, Rect::new(end - 40.0, r.y, 40.0, r.h), th.second)?;
                end -= self.f.wide(&s, 11.0, Face::Semi) + 8.0;
            }
            self.hit(Btn::Clip(Tap::Copy, clip.id), r);
            match &clip.what {
                What::Text(_) => p.setting(Rect::new(x + 4.0, r.cy() - 6.0, 12.0, 12.0), "text", th.second)?,
                What::Picture(pic) => p.art(Some(&pic.small), Rect::new(x, r.cy() - 11.0, 22.0, 22.0), 5.0)?,
            }
            let at = Rect::new(x + 30.0, r.y, end - x - 30.0, r.h);
            self.text(&clip.line(), 12.0, Face::Semi, at, if on { th.white } else { th.muted })?;
        }
        Ok(())
    }
}
