//! The Alt+Space card, the pill it turns into after Enter, and the inbox.
//! Port of notch/cards/capture.py and notch/cards/inbox.py.
use super::cards::Pen;
use super::*;
use crate::capture::inbox::{Letter, when};
use crate::capture::{Capture, Key, WORDS};
use crate::ui::Line;

impl Painter {
    pub(super) fn capture(&self, ui: &Ui, f: &Fonts, r: Rect, th: &'static Theme, now: f64) -> Result<()> {
        Pen { p: self, ui, f, th, r, now }.line_card(&ui.cap)
    }

    pub(super) fn inbox(&self, ui: &Ui, f: &Fonts, side: usize, r: Rect, th: &'static Theme, now: f64) -> Result<()> {
        Pen { p: self, ui, f, th, r, now }.swipe(side)
    }

    /// Filed. A green tick and where it went.
    pub(super) fn filed(&self, f: &Fonts, said: &str, r: Rect, th: &Theme) -> Result<()> {
        let w = f.width(said, 12.0);
        let (x, y) = (r.cx() - (w + 22.0) / 2.0, r.cy());
        self.curve(&[vec![(x + 1.0, y), (x + 5.0, y + 4.0), (x + 13.0, y - 5.0)]], th.green, 2.4)?;
        self.text(f, said, 12.0, Face::Bold, Rect::new(x + 22.0, r.y, w + 4.0, r.h), th.white)
    }
}

impl Fonts {
    /// The text cut with dots so that on one line it would be `w` wide.
    pub(super) fn elide(&self, s: &str, size: f32, face: Face, w: f32) -> String {
        if self.wide(s, size, face) <= w {
            return s.into();
        }
        let all: Vec<char> = s.chars().collect();
        let cut = |n: usize| all[..n].iter().collect::<String>().trim_end().to_string() + "…";
        let (mut fits, mut not) = (0, all.len());
        while not - fits > 1 {
            let mid = (fits + not) / 2;
            if self.wide(&cut(mid), size, face) <= w { fits = mid } else { not = mid }
        }
        cut(fits)
    }
}

impl Pen<'_> {
    fn line_card(&self, c: &Capture) -> Result<()> {
        let (p, th, r) = (self.p, self.th, self.r);
        let (x, w) = (r.x + PAD, r.w - PAD * 2.0);
        let row = |y: f32, h: f32| Rect::new(x, y, w, h);
        let mut y = r.y + PAD;

        // the kind, then the words with a blinking caret
        let (mut tx, mut cut) = (x, 0);
        if let Some((label, colour, n)) = c.badge() {
            let b = Rect::new(x, y + 2.0, self.f.width(&label, 12.0) + 20.0, 22.0);
            p.pill(b, Rgba::hex(colour), None);
            self.mid(&label, 12.0, Face::Bold, b, th.white)?;
            tx += b.w + 10.0;
            cut = n;
        }
        self.typed(c, Rect::new(tx, y, x + w - tx - 4.0, 26.0), cut)?;
        y += 26.0;

        let chips = c.chips();
        if !chips.is_empty() {
            y += 10.0;
            let mut cx = x;
            for t in &chips {
                let areas = &self.ui.model.data.areas;
                let dot = areas.iter().find(|a| a.key == t.trim_end_matches('?')).map(|a| Rgba::parse(&a.color));
                let room = if dot.is_some() { 12.0 } else { 0.0 };
                let b = Rect::new(cx, y, self.f.wide(t, 12.0, Face::Semi) + 20.0 + room, 22.0);
                if b.right() > x + w {
                    break;
                }
                p.pill(b, th.fill, None);
                if let Some(c) = dot {
                    p.dot((cx + 13.0, y + 11.0), 3.5, c);
                }
                let ink = if t.ends_with('?') { th.second } else { th.muted };
                self.text(t, 12.0, Face::Semi, Rect::new(cx + 10.0 + room, y, b.w, 22.0), ink)?;
                cx += b.w + 8.0;
            }
            y += 22.0;
        }

        let line = c.preview();
        if !line.is_empty() {
            y += 10.0;
            self.text(&line, 12.0, Face::Semi, row(y, 16.0), th.second)?;
            y += 16.0;
        }

        // a task that says the same, a click or Enter opens it
        if let Some(t) = c.row() {
            self.rule(x, y + 7.0, w, th.line);
            let b = Rect::new(x - 8.0, y + 14.0, w + 16.0, CAP_ROW);
            self.hit(Btn::SameTask, b);
            if let Some(shape) = p.path(&[(b, 10.0)])? {
                p.fill(&shape, th.fill);
            }
            p.dot((b.x + 14.0, b.cy()), 4.0, th.yellow);
            let file = crate::data::files::stem(&t.path);
            self.right(&file, 11.0, Face::Semi, Rect::new(b.right() - 128.0, b.y, 116.0, b.h), th.second)?;
            let words = t.text.trim_start_matches(['-', ' ']).replace("[ ] ", "").replace("**", "");
            self.text(&words, 13.0, Face::Semi, Rect::new(b.x + 26.0, b.y, b.w - 26.0 - 138.0, b.h), th.white)?;
            y = b.bottom();
        }

        y += 12.0;
        if c.to.is_some() || c.text.iter().any(|c| *c != ' ') || !c.error.is_empty() {
            let ink = if c.error.is_empty() { th.second } else { th.red };
            return self.text(&c.hint(), 12.0, Face::Semi, row(y, 16.0), ink);
        }
        let mut hx = x;
        for (word, colour) in WORDS {
            self.text(word, 12.0, Face::Semi, Rect::new(hx, y, 80.0, 16.0), Rgba::hex(colour))?;
            hx += self.f.wide(word, 12.0, Face::Semi) + 12.0;
        }
        self.text("or anything, Haiku sorts it", 12.0, Face::Semi, Rect::new(hx, y, x + w - hx, 16.0), th.second)
    }

    /// The words he types, the first `cut` letters are in the badge. Notes where every
    /// letter is, for the mouse.
    fn typed(&self, c: &Capture, r: Rect, cut: usize) -> Result<()> {
        let (p, th) = (self.p, self.th);
        let text = &c.text[cut..];
        let cursor = c.cursor.saturating_sub(cut);
        let all = self.f.stops(text, 17.0);
        // a long line shows its end, but never hides the caret
        let end = all[text.len()];
        let from = (0..cursor).find(|i| end - all[*i] <= r.w).unwrap_or(cursor);
        let stops: Vec<f32> = all[from..].iter().map(|v| r.x + v - all[from]).collect();
        if c.text.is_empty() {
            let say = if c.asks { "Type an answer" } else if c.to.is_some() { "Type a reply" } else { "Dump anything" };
            self.text(say, 17.0, Face::Bold, Rect { x: r.x + 6.0, ..r }, th.grey)?;
        } else {
            if let Some((a, b)) = c.selection() {
                let at = |i: usize| stops[i.saturating_sub(cut + from).min(stops.len() - 1)].min(r.right());
                p.round(Rect::new(at(a), r.y + 2.0, at(b) - at(a), 23.0), 0.0, th.blue.alpha(0.38), None);
            }
            let shown: String = text[from..].iter().collect();
            self.text(&shown, 17.0, Face::Bold, r, th.white)?;
        }
        if c.selection().is_none() && self.ui.caret {
            let x = stops[cursor - from] + if c.text.is_empty() { 0.0 } else { 1.0 };
            p.round(Rect::new(x, r.y + 4.0, 2.0, 19.0), 0.0, th.blue, None);
        }
        if p.real.get() {
            let area = Rect::new(r.x - 8.0, r.y - 4.0, r.w + 16.0, 34.0);
            *self.ui.line.borrow_mut() = Some(Line { area, stops, first: cut + from });
        }
        Ok(())
    }

    /// One email, with the keys along the bottom. The header stays still while the
    /// email under it slides.
    fn swipe(&self, side: usize) -> Result<()> {
        let (p, th, r) = (self.p, self.th, self.r);
        let Some(b) = &self.ui.cap.inbox else { return Ok(()) };
        let live = p.real.get();
        let x0 = r.cx() - CAP_W / 2.0;
        let (x, y, w) = (x0 + PAD, r.y, CAP_W - PAD * 2.0);
        if live {
            let s = &self.ui.pill;
            let x = x - 36.0 * s.slide * (1.0 - s.fade).powi(3); // against the slide
            p.head(self.f, "Inbox", Rect::new(x, y + PAD - 2.0, 120.0, 16.0), th.second)?;
            let at = Rect::new(x + w - 300.0, y + PAD - 2.0, 300.0, 16.0);
            let toast = b.toast.as_ref().filter(|t| self.now < t.1);
            if let Some((t, _)) = toast {
                self.right(t, 12.0, Face::Bold, at, th.green)?;
            } else {
                let more = if b.cleared > 0 { format!(" · {} cleared", b.cleared) } else { String::new() };
                let info = if b.loading { "Loading".into() } else { format!("{} left{more}", b.left()) };
                self.right(&info, 12.0, Face::Semi, at, th.second)?;
            }
            let done = w * (b.i as f32 / b.all.len().max(1) as f32).min(1.0);
            p.round(Rect::new(x, y + PAD + 20.0, w, 2.0), 0.0, th.line, None);
            p.round(Rect::new(x, y + PAD + 20.0, done, 2.0), 0.0, th.green, None);
        }
        let Some(l) = &b.faces[side] else {
            let y = y + 44.0;
            let msg = match (b.loading, b.status.as_str()) {
                (true, _) => "Loading your inbox",
                (_, "") => "Inbox zero",
                (_, s) => s,
            };
            let tick = if msg == "Inbox zero" { 30.0 } else { 0.0 };
            let tw = self.f.width(msg, 20.0);
            let sx = r.cx() - (tw + tick) / 2.0;
            if tick > 0.0 {
                let mark = vec![(sx + 2.0, y + 22.0), (sx + 8.0, y + 28.0), (sx + 20.0, y + 14.0)];
                p.curve(&[mark], th.green, 3.0)?;
            }
            self.text(msg, 20.0, Face::Bold, Rect::new(sx + tick, y + 6.0, tw + 4.0, 30.0), th.white)?;
            let sub = match b.cleared {
                0 => "R reloads · Backspace goes back to the line".to_string(),
                n => format!("{n} cleared this round · Z undoes the last one"),
            };
            return self.mid(&sub, 12.0, Face::Semi, Rect::new(x0, y + 48.0, CAP_W, 18.0), th.second);
        };
        self.letter(l, x, y + PAD + 34.0, w)?;

        let y = y + INBOX_H - PAD - 28.0;
        self.rule(x, y, w, th.line);
        let mut bx = x;
        for (sign, word, k) in [
            ("←", "Archive", Key::Left),
            ("→", "Later", Key::Right),
            ("T", "Task", Key::Char('t')),
            ("↵", "Open", Key::Enter),
            ("Z", "Undo", Key::Char('z')),
        ] {
            let (sw, ww) = (self.f.width(sign, 12.0), self.f.wide(word, 12.0, Face::Semi));
            let b = Rect::new(bx, y + 6.0, sw + 5.0 + ww + 12.0, 28.0);
            let over = self.over(b);
            self.hit(Btn::Swipe(k), b);
            p.round(b, 9.0, self.tint(if over { 40.0 } else { 16.0 }), None);
            self.text(sign, 12.0, Face::Bold, Rect::new(bx + 6.0, y + 12.0, sw + 2.0, 16.0), th.white)?;
            let ink = if over { th.white } else { th.muted };
            self.text(word, 12.0, Face::Semi, Rect::new(bx + 11.0 + sw, y + 12.0, ww + 2.0, 16.0), ink)?;
            bx += b.w + 6.0;
        }
        Ok(())
    }

    fn letter(&self, l: &Letter, x: f32, mut y: f32, w: f32) -> Result<()> {
        let th = self.th;
        let dot = if l.unread { 16.0 } else { 0.0 };
        if l.unread {
            self.p.dot((x + 4.0, y + 11.0), 4.0, th.blue);
        }
        self.text(&l.who, 15.0, Face::Bold, Rect::new(x + dot, y, w - dot - 70.0, 22.0), th.white)?;
        let at = l.when.map(|t| when(t, Local::now().date())).unwrap_or_default();
        self.right(&at, 12.0, Face::Semi, Rect::new(x + w - 70.0, y, 70.0, 22.0), th.second)?;
        y += 28.0;
        // at most two lines of subject and three of text
        let s = self.f.elide(&l.subject, 14.0, Face::Bold, w * 2.0 - 30.0);
        let h = self.f.height(&s, 14.0, true, w, 2);
        self.wrapped(&s, 14.0, Face::Bold, Rect::new(x, y, w, h), 0.0, th.white)?;
        y += h + 8.0;
        let text = if l.text.is_empty() { "No preview" } else { &l.text };
        let s = self.f.elide(text, 12.0, Face::Semi, w * 3.0 - 40.0);
        self.wrapped(&s, 12.0, Face::Semi, Rect::new(x, y, w, 52.0), 0.0, th.muted)
    }
}
