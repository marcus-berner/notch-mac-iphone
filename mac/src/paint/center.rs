//! The notification center: a header with its picture for each app, its rows under it,
//! a cross on the row under the mouse and a word to clear the whole group or everything.
use super::cards::Pen;
use super::*;
use crate::center::{Gone, Group, Logo, ago};
use crate::data::clock::unix;

/// Windows shows this page itself, so he does the switching.
const PRIVACY: &str = "ms-settings:privacy-notifications";

impl Pen<'_> {
    /// A grey word on the right that clears something.
    fn clear(&self, word: &str, gone: Vec<Gone>, r: Rect) -> Result<()> {
        if gone.is_empty() {
            return Ok(());
        }
        let w = self.f.wide(word, 11.0, Face::Semi);
        let at = Rect::new(r.right() - w - 6.0, r.y, w + 12.0, r.h);
        self.hit(Btn::Clear(gone), at);
        self.right(word, 11.0, Face::Semi, r, if self.over(at) { self.th.red } else { self.th.second })
    }

    /// The cross at the end of a row, red under the mouse.
    pub(super) fn cross(&self, c: P2, hot: bool) {
        self.p.dot(c, 7.0, if hot { self.th.red } else { self.th.line });
        for k in [3.0, -3.0] {
            self.p.line((c.0 - 3.0, c.1 - k), (c.0 + 3.0, c.1 + k), if hot { PURE_W } else { self.th.white }, 1.6);
        }
    }

    pub fn center(&self) -> Result<()> {
        let (p, th, ui) = (self.p, self.th, self.ui);
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, SET_W - PAD * 2.0);
        self.title("Notifications")?;
        let all = ui.center();
        let live = &ui.model.data.live;
        if live.blocked {
            let at = Rect::new(x + w - 120.0, y - 4.0, 120.0, 22.0);
            self.hit(Btn::Open(PRIVACY.into()), at);
            self.right("Windows blocks it  ›", 11.0, Face::Semi, at, if self.over(at) { th.white } else { th.yellow })?;
        } else {
            self.clear("Clear all", all.iter().flat_map(Group::gone).collect(), Rect::new(x + w - 60.0, y - 4.0, 60.0, 22.0))?;
        }
        if all.is_empty() {
            return self.mid("Nothing new", 12.0, Face::Semi, Rect::new(x, y + 28.0, w, 44.0), th.muted);
        }
        for (g, row, top, h) in ui.center_lay(&all) {
            let (g, r) = (&all[g], Rect::new(x - 6.0, self.r.y + top, w + 12.0, h));
            if r.bottom() > self.r.bottom() - FOOT {
                break; // still growing
            }
            let Some(row) = row.map(|i| &g.rows[i]) else {
                p.logo(self.f, Rect::new(x, r.cy() - 8.0, 16.0, 16.0), Logo::of(&g.app))?;
                self.text(&g.app, 12.0, Face::Bold, Rect::new(x + 24.0, r.y, 150.0, h), th.white)?;
                self.badge(x + 32.0 + self.f.width(&g.app, 12.0), r.cy(), g.count(), true)?;
                self.clear("Clear", g.gone(), Rect::new(x + w - 40.0, r.y, 40.0, h))?;
                continue;
            };
            let on = self.over(r);
            if on {
                p.round(r, 8.0, self.tint(22.0), None);
            }
            let end = x + w - 2.0;
            let cross = Rect::new(end - 16.0, r.cy() - 8.0, 16.0, 16.0).grow(3.0);
            let mut room = 6.0;
            if on && !row.gone.is_empty() {
                self.hit(Btn::Clear(row.gone.clone()), cross); // before the row, it sits inside it
                self.cross((cross.cx(), cross.cy()), self.over(cross));
                room = 26.0;
            } else if let Some(at) = row.at {
                let s = ago(unix() - at);
                self.right(&s, 11.0, Face::Semi, Rect::new(end - 40.0, r.y + 2.0, 40.0, 17.0), th.second)?;
                room = self.f.wide(&s, 11.0, Face::Semi) + 10.0;
            }
            self.hit(row.go.clone(), r);
            let tx = x + 24.0;
            let mut nw = end - room - tx;
            if row.count > 1 {
                nw = (nw - 30.0).min(self.f.width(&row.who, 12.0) + 2.0);
                self.badge(tx + nw + 6.0, r.y + 10.5, row.count, true)?;
            }
            // red only when it waits for him
            let c = if row.gone.is_empty() { th.red } else { th.white };
            self.text(&row.who, 12.0, Face::Bold, Rect::new(tx, r.y + 2.0, nw, 17.0), c)?;
            self.text(&row.text, 11.0, Face::Semi, Rect::new(tx, r.y + 18.0, end - tx - if on { room } else { 0.0 }, 15.0), th.muted)?;
        }
        Ok(())
    }
}
