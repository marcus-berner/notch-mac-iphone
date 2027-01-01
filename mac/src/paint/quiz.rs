//! What a chat asks: a permission, or multiple choice questions one at a time.
use super::cards::Pen;
use super::*;
use crate::cards::Btn;
use crate::data::claude::{Ask, Question};
use crate::quiz::{HEAD, Sheet, Tap};

impl Painter {
    /// Claude needs his OK. Allow, Deny, or send it back to VS Code.
    pub(super) fn ask(&self, ui: &Ui, f: &Fonts, r: Rect, th: &'static Theme) -> Result<()> {
        let q = &Pen { p: self, ui, f, th, r, now: 0.0 };
        let Some(a) = ui.asked() else { return Ok(()) };
        let s = ui.sheet(f);
        match ui.question() {
            Some(one) => q.question(a, one, &s)?,
            None => q.permission(a, &s)?,
        }
        let rows = ui.others(s.h);
        if !rows.is_empty() {
            q.rule(r.x + PAD, r.y + s.h - 4.0, ASK_W - PAD * 2.0, th.line);
        }
        for (i, t) in rows.into_iter().enumerate() {
            let y = r.y + s.h + 8.0 + i as f32 * LIST_ROW;
            self.row(ui, f, t, (r.x + PAD, r.x + ASK_W - PAD, y), th, &|b, r| q.hit(b, r))?;
            q.hit(Btn::Chat(t.id.clone()), Rect::new(r.x + 8.0, y - 4.0, ASK_W - 16.0, LIST_ROW));
        }
        Ok(())
    }
}

impl Pen<'_> {
    fn asker(&self, a: &Ask, does: &str, c: Rgba, w: f32) -> Result<()> {
        let (x, y) = (self.r.x + PAD, self.r.y + PAD);
        self.p.dot((x + 4.0, y + 9.0), 4.0, c);
        let more = match self.ui.model.data.asks.len() {
            0 | 1 => String::new(),
            n => format!("  +{}", n - 1),
        };
        let who = if a.area.is_empty() { "Claude" } else { &a.area };
        self.text(&format!("{who} {does}{more}"), 13.0, Face::Bold, Rect::new(x + 16.0, y - 2.0, w - 16.0, 22.0), self.th.white)
    }

    fn vscode(&self, a: &Ask, y: f32) -> Result<()> {
        let b = Rect::new(self.r.x + ASK_W - PAD - 70.0, y, 70.0, 28.0);
        self.hit(Btn::Answer(a.id.clone(), "vscode"), b);
        self.right(&format!("{} ›", crate::apps::name(a.t3)), 11.0, Face::Semi, b, self.th.muted)
    }

    fn permission(&self, a: &Ask, s: &Sheet) -> Result<()> {
        let (th, x, w) = (self.th, self.r.x + PAD, ASK_W - PAD * 2.0);
        self.asker(a, "needs your OK", th.red, w)?;
        self.wrapped(&a.detail, 11.0, Face::Mono, Rect::new(x, self.r.y + PAD + 25.0, w, s.code), 0.0, th.muted)?;
        let by = self.r.y + ASK_H - 18.0 + s.code - PAD - 28.0;
        for (i, (word, keys, back, ink, say)) in [
            ("Allow", "Ctrl+Opt+Y", th.white, th.black, "allow"),
            ("Deny", "Ctrl+Opt+N", th.line, th.white, "deny"),
        ]
        .into_iter()
        .enumerate()
        {
            let b = Rect::new(x + i as f32 * 136.0, by, 128.0, 28.0);
            self.hit(Btn::Answer(a.id.clone(), say), b);
            self.p.pill(b, back, None);
            let keys = if self.ui.answers { keys } else { "" }; // they are not ours while hands works
            let (lw, kw) = (self.f.width(word, 12.0), self.f.wide(keys, 10.0, Face::Semi));
            let sx = b.x + (b.w - lw - if kw > 0.0 { 8.0 + kw } else { 0.0 }) / 2.0;
            self.text(word, 12.0, Face::Bold, Rect::new(sx, by, lw + 2.0, 28.0), ink)?;
            self.text(keys, 10.0, Face::Semi, Rect::new(sx + lw + 8.0, by, kw + 2.0, 28.0), ink.alpha(0.55))?;
        }
        self.vscode(a, by)?;
        let Some(c) = self.ui.cover().filter(|_| s.head > 0.0) else { return Ok(()) };
        self.pills(x, by + 38.0, vec![(&format!("Always allow {} for this chat", c.name), Btn::Always(a.id.clone()), th.white)])?;
        self.wrapped(&c.risk, 10.5, Face::Semi, Rect::new(x, by + 70.0, w, s.head), 0.0, th.second)
    }

    fn question(&self, a: &Ask, q: &Question, s: &Sheet) -> Result<()> {
        let (p, th, z) = (self.p, self.th, &self.ui.quiz);
        let (x, y, w) = (self.r.x + PAD, self.r.y, ASK_W - PAD * 2.0);
        let tap = |t| Btn::Quiz(a.id.clone(), z.at, t);
        self.asker(a, "asks you", th.blue, w - 90.0)?;
        if a.questions.len() > 1 {
            let count = format!("{} of {}", z.at + 1, a.questions.len());
            let at = Rect::new(x + w - 90.0, y + PAD - 2.0, 90.0, 22.0);
            let back = z.at > 0;
            self.right(&if back { format!("‹ {count}") } else { count }, 11.0, Face::Semi, at, if back && self.over(at) { th.blue } else { th.second })?;
            if back {
                self.hit(tap(Tap::Back), at);
            }
        }
        self.wrapped(&q.text, 13.0, Face::Bold, Rect::new(x, y + HEAD, w, s.head + 1.0), 0.0, th.white)?;
        for (i, ((label, more), (top, h, lh))) in q.options.iter().zip(&s.rows).enumerate() {
            let (b, on) = (Rect::new(x, y + top, w, *h), z.picked.contains(&i));
            self.hit(tap(Tap::Pick(i)), b);
            let back = if on { th.blue.alpha(0.22) } else { self.tint(if self.over(b) { 34.0 } else { 16.0 }) };
            p.round(b, 12.0, back, None);
            let mark = Rect::new(b.x + 10.0, b.cy() - 9.0, 18.0, 18.0);
            p.round(mark, if q.multi { 5.0 } else { 9.0 }, if on { th.blue } else { self.tint(26.0) }, None);
            if on {
                let tick = vec![(mark.x + 5.0, mark.y + 9.5), (mark.x + 8.0, mark.y + 12.5), (mark.x + 13.0, mark.y + 6.0)];
                p.curve(&[tick], PURE_W, 1.8)?;
            } else if !q.multi {
                self.mid(&(i + 1).to_string(), 10.0, Face::Bold, mark, th.second)?;
            }
            let line = |dy: f32, h: f32| Rect::new(b.x + 36.0, b.y + 7.0 + dy, w - 44.0, h);
            self.wrapped(label, 12.0, Face::Bold, line(0.0, lh + 1.0), 0.0, th.white)?;
            if !more.is_empty() {
                self.wrapped(more, 11.0, Face::Semi, line(lh + 2.0, h - lh - 16.0 + 1.0), 0.0, th.second)?;
            }
        }
        let by = y + s.h - PAD - 28.0;
        let mut list = vec![];
        if !z.picked.is_empty() {
            list.push((if z.at + 1 < a.questions.len() { "Next" } else { "Send" }, tap(Tap::Next), th.blue));
        }
        list.push(("Type an answer", tap(Tap::Type), th.white));
        self.pills(x, by + 1.0, list)?;
        self.vscode(a, by)
    }
}
