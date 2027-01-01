//! The song, Handoffs and Tasks cards, the permission question and the confetti.
//! The rest is in pages.rs. Port of the draw halves of notch/cards.
use super::*;
use crate::cards::{HandRow, TaskRow, Todo, body, rolls_over};
use crate::data::reminders::File;
use crate::mine::{self, OUTPUTS};
use crate::live::battery::{LOW, MOUSE};
use crate::live::song::Press;

/// What every part of a card needs to draw itself.
pub(super) struct Pen<'a> {
    pub p: &'a Painter,
    pub ui: &'a Ui,
    pub f: &'a Fonts,
    pub th: &'static Theme,
    pub r: Rect,
    pub now: f64,
}

impl Pen<'_> {
    pub fn over(&self, r: Rect) -> bool {
        r.contains(self.ui.mouse)
    }
    /// The first button added at a spot wins the click.
    pub fn hit(&self, b: Btn, r: Rect) {
        if self.p.real.get() {
            self.ui.buttons.borrow_mut().push((b, r));
        }
    }
    pub fn text(&self, s: &str, size: f32, face: Face, r: Rect, c: Rgba) -> Result<()> {
        self.p.text(self.f, s, size, face, r, c)
    }
    pub fn mid(&self, s: &str, size: f32, face: Face, r: Rect, c: Rgba) -> Result<()> {
        self.p.mid(self.f, s, size, face, r, c)
    }
    /// Words that end at the right side of `r`.
    pub fn right(&self, s: &str, size: f32, face: Face, r: Rect, c: Rgba) -> Result<()> {
        let w = self.f.wide(s, size, face).min(r.w);
        self.text(s, size, face, Rect::new(r.right() - w, r.y, w + 0.5, r.h), c)
    }
    /// Wrapped words, only what fits in `r`, moved up by `scroll`.
    pub fn wrapped(&self, s: &str, size: f32, face: Face, r: Rect, scroll: f32, c: Rgba) -> Result<()> {
        let l = self.f.wrapped(s, size, face, r.w);
        self.p.clip(r);
        self.p.write(self.f, &l, (r.x, r.y - scroll), c, true);
        self.p.unclip();
        Ok(())
    }
    /// Small grey count. It ends at x, or starts there with `left`.
    pub fn badge(&self, x: f32, cy: f32, n: usize, left: bool) -> Result<()> {
        let s = n.to_string();
        let w = (self.f.width(&s, 11.0) + 12.0).max(18.0);
        let b = Rect::new(if left { x } else { x - w }, cy - 8.0, w, 16.0);
        self.p.pill(b, self.th.line, None);
        self.mid(&s, 11.0, Face::Bold, b, self.th.muted)
    }
    pub fn title(&self, s: &str) -> Result<()> {
        self.text(s, 14.0, Face::Bold, Rect::new(self.r.x + PAD, self.r.y + PAD - 4.0, 140.0, 22.0), self.th.white)
    }
    /// A word that is a button, blue under the mouse.
    fn link(&self, s: &str, r: Rect, b: Btn) -> Result<()> {
        self.hit(b, r);
        self.mid(s, 11.0, Face::Bold, r, if self.over(r) { self.th.blue } else { self.th.second })
    }
    /// Round buttons in a row.
    pub fn pills(&self, mut x: f32, y: f32, list: Vec<(&str, Btn, Rgba)>) -> Result<()> {
        for (s, b, c) in list {
            let r = Rect::new(x, y, self.f.width(s, 12.0) + 22.0, 26.0);
            self.p.pill(r, self.tint(if self.over(r) { 46.0 } else { 22.0 }), None);
            self.mid(s, 12.0, Face::Bold, r, c)?;
            self.hit(b, r);
            x += r.w + 8.0;
        }
        Ok(())
    }
    /// See through overlay in the text colour.
    pub fn tint(&self, a: f32) -> Rgba {
        self.th.white.alpha(a / 255.0)
    }
    pub fn rule(&self, x: f32, y: f32, w: f32, c: Rgba) {
        self.p.round(Rect::new(x, y, w, 1.0), 0.0, c, None);
    }
}

fn inset(r: Rect, dy: f32) -> Rect {
    Rect::new(r.x, r.y + dy, r.w, r.h - 2.0 * dy)
}

impl Painter {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn card(&self, ui: &Ui, f: &Fonts, c: Card, r: Rect, th: &'static Theme, now: f64) -> Result<()> {
        let q = &Pen { p: self, ui, f, th, r, now };
        match c {
            Card::Song => q.song()?,
            Card::Hand => q.hand()?,
            Card::Tasks => q.tasks()?,
            Card::Today => q.today()?,
            Card::Week => {} // on the bubble
            Card::Shelf => q.shelf()?,
            Card::Center => q.center()?,
            Card::Clips => q.clips()?,
            Card::Settings => return q.settings(),
        }
        q.foot(c)
    }

    pub(super) fn party(&mut self, ui: &Ui, fonts: &Fonts, base: Map, now: f64) -> Result<()> {
        for b in ui.party.bits.iter().filter(|b| now >= b.born) {
            let (s, c) = b.angle.to_radians().sin_cos();
            let o = Map { s: base.s, d: (b.x * base.s + base.d.0, b.y * base.s + base.d.1) };
            self.sheet.get_mut().turn = tiny_skia::Transform::from_row(c * o.s, s * o.s, -s * o.s, c * o.s, o.d.0, o.d.1);
            self.alpha = b.fade(now);
            let thin = (b.angle * 1.7).to_radians().cos().abs(); // paper turning over
            let (w, h) = if b.round { (6.0, 6.0 * thin + 1.0) } else { (b.w, b.h * thin + 1.0) };
            self.round(Rect::new(-w / 2.0, -h / 2.0, w, h), if b.round { 3.0 } else { 0.0 }, b.color, None);
        }
        let Some((text, at)) = &ui.party.banner else { return Ok(()) };
        let age = now - at;
        let k = (age / 0.35).min((crate::party::BANNER - age) / 0.5).clamp(0.0, 1.0) as f32;
        let e = 1.0 - (1.0 - k).powi(3);
        self.to(base, Map::NONE, e);
        let w = fonts.width(text, 15.0) + 36.0;
        let r = Rect::new((WIN_W - w) / 2.0, ui.rects().0.bottom() + 12.0 - (1.0 - e) * 14.0, w, 34.0);
        self.pill(r, PURE_K, None);
        self.pill(r, DARK.yellow.alpha(200.0 / 255.0), Some(1.5));
        self.mid(fonts, text, 15.0, Face::Bold, r, DARK.yellow)
    }
}

impl Pen<'_> {
    /// The page dots, or a line about what a button just did.
    fn foot(&self, c: Card) -> Result<()> {
        let (r, th) = (self.r, self.th);
        let cy = r.bottom() - 13.0;
        let o = &self.ui.open;
        let left = Rect::new(r.x + PAD, cy - 10.0, r.w - PAD * 2.0 - 48.0, 20.0);
        let undo = |b: Btn| {
            let u = Rect::new(r.right() - PAD - 40.0, cy - 10.0, 40.0, 20.0);
            self.hit(b, u);
            self.right("Undo", 12.0, Face::Bold, u, th.blue)
        };
        if let (Card::Tasks, Some(l)) = (c, &o.said) {
            if l.text.is_empty() {
                return self.text("Line changed in the Brain, try again", 11.0, Face::Semi, left, th.red);
            }
            if l.text != "Undone" && !l.text.starts_with("Already") && !l.text.starts_with("Prompt") {
                undo(Btn::UndoTodo)?;
            }
            return self.text(&l.text, 11.0, Face::Semi, left, th.muted);
        }
        if let (Card::Hand, Some(l)) = (c, &o.undo) {
            undo(Btn::Undo(l.id.clone()))?;
            return self.text(&l.text, 11.0, Face::Semi, left, th.muted);
        }
        // the Shelf shows its line at the top
        if let Some(t) = self.ui.toast.as_ref().filter(|_| c != Card::Shelf) {
            let wide = Rect::new(r.x + PAD, cy - 10.0, r.w - PAD * 2.0, 20.0);
            return self.mid(&t.text, 11.0, Face::Semi, wide, t.icon.colour(th));
        }
        let all = self.ui.cards();
        for (i, k) in all.iter().enumerate() {
            let x = r.cx() - (all.len() - 1) as f32 * 6.0 + i as f32 * 12.0;
            self.p.dot((x, cy), 3.0, if *k == c { th.white } else { th.grey });
            self.hit(Btn::Page(*k), Rect::new(x - 6.0, cy - 11.0, 12.0, 22.0));
        }
        Ok(())
    }

    /// Song row, controls, volume, then the weather. With nothing playing only the
    /// logo, the words and the weather.
    fn song(&self) -> Result<()> {
        let (p, th, m) = (self.p, self.th, &self.ui.model);
        let l = &m.data.live;
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, OPEN_W - PAD * 2.0);
        let art = Rect::new(x, y, 52.0, 52.0);
        let on = m.title.is_some();
        if on {
            p.art(m.cover(), art, 14.0)?;
        } else if let Some(path) = p.path(&[(art, 14.0)])? {
            p.fill(&path, Rgba::hex(0x121212));
            p.spotify(art.grow(-52.0 * 0.16))?;
        }
        let tw = w - 66.0 - if on { 22.0 } else { 26.0 }; // room for the gear
        let song = l.song.as_ref();
        let title = m.title.as_deref().unwrap_or("Nothing playing");
        self.text(title, 14.0, Face::Bold, Rect::new(x + 66.0, y + 4.0, tw, 22.0), th.white)?;
        let artist = song.filter(|_| on).map_or("Spotify", |s| &s.artist);
        self.text(artist, 12.0, Face::Semi, Rect::new(x + 66.0, y + 26.0, tw, 18.0), th.muted)?;
        let gear = Rect::new(x + w - 15.0, y - 3.0, 15.0, 15.0);
        p.gear(gear, if self.over(gear.grow(3.0)) { th.white } else { th.second });
        let out = if on { Rect::new(x + w - 20.0, y + 91.0, 18.0, 18.0) } else { Rect::new(x + w - 20.0, y + 17.0, 18.0, 18.0) };
        p.output(out, if self.ui.open.outputs { th.green } else { th.muted })?;
        self.hit(Btn::Spotify, art);
        self.hit(Btn::Page(Card::Settings), gear.grow(3.0));
        self.hit(Btn::Outputs, out);
        let mut line = self.r.y + if on { 138.0 } else { 78.0 };
        if let Some(s) = song.filter(|_| on) {
            let (cy, cx) = (self.r.y + 88.0, self.r.x + OPEN_W / 2.0);
            let at = |x: f32, side: f32| Rect::new(x, cy - side / 2.0, side, side);
            let (mix, again) = (at(x + 8.0, 18.0), at(x + w - 28.0, 18.0));
            for (b, r) in [(Press::Prev, at(cx - 44.0, 16.0)), (Press::PlayPause, at(cx - 10.0, 20.0)), (Press::Next, at(cx + 28.0, 16.0))] {
                p.control(b, r, s.playing, th.white)?;
                self.hit(Btn::Song(b), r);
            }
            p.shuffle(mix, s.shuffle, s.can_shuffle, th)?;
            p.repeat(self.f, again, s.repeat, s.can_repeat, th)?;
            self.hit(Btn::Song(Press::Shuffle), mix);
            self.hit(Btn::Song(Press::Repeat), again);
            let vy = self.r.y + 118.0;
            p.speaker(Rect::new(x + 8.0, vy - 8.0, 16.0, 16.0), th.muted)?;
            let bar = Rect::new(x + 34.0, vy - 2.0, w - 74.0, 4.0);
            let v = self.ui.volume.or(l.volume);
            p.round(bar, 2.0, if v.is_some() { th.line } else { th.line.alpha(th.line.3.min(120.0 / 255.0)) }, None);
            if let Some(v) = v {
                p.round(Rect { w: bar.w * v, ..bar }, 2.0, th.white, None);
                p.dot((bar.x + bar.w * v, vy), 6.0, th.white);
            }
            if p.real.get() {
                self.ui.slider.set(Some(bar));
            }
        }
        if self.ui.open.outputs {
            self.outputs(line)?;
            line += self.ui.sound_row();
            self.apps(line)?;
            line += self.ui.apps_h();
        }
        self.rule(x, line, w, th.line);
        let (col, wy) = (w / 2.0, line + 12.0);
        for (i, c) in l.weather.iter().take(2).enumerate() {
            let cx = x + i as f32 * col;
            self.mid(&c.name, 12.0, Face::Semi, Rect::new(cx, wy, col, 16.0), th.muted)?;
            let tw = self.f.width(&c.temp, 20.0);
            let sx = cx + (col - tw - 26.0) / 2.0;
            p.weather(Rect::new(sx, wy + 22.0, 22.0, 22.0), c.icon, c.day, th.white == LIGHT.white)?;
            self.text(&c.temp, 20.0, Face::Bold, Rect::new(sx + 26.0, wy + 19.0, tw + 4.0, 28.0), th.white)?;
            self.mid(c.desc, 12.0, Face::Semi, Rect::new(cx, wy + 48.0, col, 16.0), th.muted)?;
        }
        Ok(())
    }

    /// Green plays now, a pulsing ring is connecting, red could not connect. Under the name
    /// its battery when Windows knows it, and at the end the mouse, that one is no button.
    fn outputs(&self, top: f32) -> Result<()> {
        let (th, s) = (self.th, self.ui.model.data.live.sound);
        let d = &self.ui.model.data;
        let battery = |n: &str| d.live.batteries.iter().find(|b| b.name == n && d.settings.batteries).map(|b| b.pct);
        let mouse = battery(MOUSE);
        let col = (OPEN_W - PAD * 2.0) / (OUTPUTS.len() + mouse.is_some() as usize).max(1) as f32;
        let number = |cx: f32, pct: u8| {
            let c = if pct < LOW { ORANGE } else { th.second };
            self.mid(&format!("{pct}%"), 9.0, Face::Semi, Rect::new(cx - 34.0, top + 49.0, 68.0, 11.0), c)
        };
        if let Some(pct) = mouse {
            let cx = self.r.right() - PAD - col * 0.5;
            self.p.device(Rect::new(cx - 8.0, top + 13.0, 16.0, 16.0), 4, th.muted)?;
            self.mid(MOUSE, 10.0, Face::Semi, Rect::new(cx - 34.0, top + 38.0, 68.0, 12.1), th.muted)?;
            number(cx, pct)?;
        }
        for (i, (name, windows)) in OUTPUTS.iter().enumerate() {
            let is = |o: Option<&str>| o == Some(*name);
            let cx = self.r.x + PAD + col * (i as f32 + 0.5);
            let c = (cx, top + 21.0);
            let (lit, failed) = (is(s.current), is(s.failed));
            self.p.dot(c, 15.0, if lit { th.green } else { th.fill });
            if is(s.busy) {
                let pulse = 0.4 + 0.6 * (self.now * 4.0).sin().abs() as f32;
                self.p.circle(c, 16.0, th.white.alpha(pulse), 2.0);
            } else if failed {
                self.p.circle(c, 16.0, th.red, 2.0);
            }
            self.p.device(Rect::new(cx - 8.0, top + 13.0, 16.0, 16.0), mine::picture(name, windows), if lit { PURE_K } else { th.white })?;
            let face = if lit { Face::Bold } else { Face::Semi };
            let at = |dy: f32, h: f32| Rect::new(cx - 34.0, top + dy, 68.0, h);
            if failed {
                self.mid("Could not", 9.0, face, at(38.0, 11.0), th.red)?;
                self.mid("connect", 9.0, face, at(49.0, 11.0), th.red)?;
            } else {
                self.mid(name, 10.0, face, at(38.0, 12.1), if lit { th.white } else { th.muted })?;
                if let Some(pct) = battery(name) {
                    number(cx, pct)?;
                }
            }
            self.hit(Btn::Device(name), Rect::new(cx - col / 2.0, top + 2.0, col, SOUND_ROW - 4.0));
        }
        Ok(())
    }

    /// A slider for every other program that makes a sound now.
    fn apps(&self, top: f32) -> Result<()> {
        let (p, th, d) = (self.p, self.th, &self.ui.model.data);
        for (i, a) in d.live.apps.iter().enumerate().filter(|_| d.settings.app_volumes) {
            let (x, cy) = (self.r.x + PAD, top + 4.0 + (i as f32 + 0.5) * APP_ROW);
            self.text(&a.name(), 12.0, Face::Semi, Rect::new(x, cy - 9.0, 84.0, 18.0), th.muted)?;
            let bar = Rect::new(x + 92.0, cy - 2.0, OPEN_W - PAD * 2.0 - 98.0, 4.0);
            let v = self.ui.app.as_ref().filter(|(exe, _)| *exe == a.exe).map_or(a.volume, |(_, v)| *v);
            p.round(bar, 2.0, th.line, None);
            p.round(Rect { w: bar.w * v, ..bar }, 2.0, th.white, None);
            p.dot((bar.x + bar.w * v, cy), 6.0, th.white);
            if p.real.get() {
                self.ui.sliders.borrow_mut().push((a.exe.clone(), bar));
            }
        }
        Ok(())
    }

    /// Areas fold. A click on a handoff opens it, the word copy copies it right away.
    fn hand(&self) -> Result<()> {
        let (p, th, ui) = (self.p, self.th, self.ui);
        let Rect { x, y, w, .. } = self.r;
        let end = x + w - PAD;
        self.title("Handoffs")?;
        let tw = self.f.width("Handoffs", 14.0);
        let pw = self.f.width("Paste back", 11.0) + 8.0;
        self.link("Paste back", Rect::new(x + PAD + tw + 10.0, y + PAD - 4.0, pw, 22.0), Btn::PasteBack)?;
        let n = ui.model.data.handoffs.len();
        if n > 0 {
            self.badge(end, y + PAD + 7.0, n, false)?;
        }
        p.head(self.f, "New chat", Rect::new(x + PAD, y + PAD + 22.0, 120.0, 14.0), th.second)?;
        let mut label_end = end;
        if ui.groups().len() > 1 {
            let s = if ui.open.all { "Close all" } else { "Open all" };
            let lw = self.f.width(s, 11.0);
            let b = Rect::new(end - lw - 4.0, y + PAD + 19.0, lw + 8.0, 20.0);
            self.link(s, b, Btn::OpenAll)?;
            label_end = b.x - 10.0; // the Start label ends before it
        }
        self.start_row(y + PAD + 40.0, label_end)?;
        let hand = ui.hand(self.f);
        if hand.rows.is_empty() {
            let at = Rect::new(x + PAD, y + PAD + HAND_HEAD, w - PAD * 2.0, 36.0);
            return self.mid("Nothing waiting", 12.0, Face::Semi, at, th.muted);
        }
        for (row, dy) in &hand.rows {
            let ry = y + dy;
            if ry + 20.0 > self.r.bottom() - FOOT {
                break; // still growing
            }
            let wide = |h: f32| Rect::new(x + PAD - 6.0, ry, w - PAD * 2.0 + 12.0, h);
            match row {
                HandRow::Area(a, count) => {
                    let r = wide(hand.sec);
                    self.hit(Btn::Section(a.key.clone()), r);
                    self.rule(x + PAD, ry, w - PAD * 2.0, th.fill);
                    if self.over(r) {
                        p.round(inset(r, 2.0), 8.0, th.fill, None);
                    }
                    let cy = ry + hand.sec / 2.0;
                    p.dot((x + PAD + 5.5, cy), 3.5, Rgba::parse(&a.color));
                    self.text(&a.name, 13.0, Face::Bold, Rect::new(x + PAD + 17.0, ry, 120.0, hand.sec), th.white)?;
                    self.badge(x + PAD + 25.0 + self.f.width(&a.name, 13.0), cy, *count, true)?;
                    p.chevron((end - 6.0, cy), ui.open.all || ui.open.area.as_ref() == Some(&a.key), th.muted)?;
                }
                HandRow::Open(b, h) => {
                    let r = wide(*h);
                    p.round(inset(r, 1.0), 10.0, th.fill, None);
                    let (tx, tw) = (x + PAD + 17.0, w - PAD * 2.0 - 17.0);
                    self.text(&b.title, 12.0, Face::Bold, Rect::new(tx, ry + 6.0, tw, 20.0), th.white)?;
                    let words = body(b);
                    let th_ = self.f.height(&words, 11.0, false, tw, 10);
                    let full = self.f.height(&words, 11.0, false, tw, usize::MAX);
                    let most = (full - th_).max(0.0);
                    ui.open.scroll_max.set(most);
                    let scroll = ui.open.scroll.clamp(0.0, most);
                    self.wrapped(&words, 11.0, Face::Semi, Rect::new(tx, ry + 30.0, tw, th_), scroll, th.second)?;
                    if most > 0.5 {
                        let bar = (th_ * th_ / full).max(18.0);
                        let top = ry + 30.0 + (th_ - bar) * scroll / most;
                        p.round(Rect::new(end + 1.0, top, 3.0, bar), 1.5, th.grey, None);
                    }
                    let by = ry + 40.0 + th_;
                    let id = || b.id.clone();
                    self.pills(tx, by, vec![("Start", Btn::Start(id()), th.white), ("Copy", Btn::Copy(id()), th.blue)])?;
                    self.hit(Btn::OpenBlurb(id()), Rect::new(r.x, r.y, r.w, by - r.y - 2.0));
                }
                HandRow::Blurb(b) => {
                    let r = wide(HAND_ROW);
                    let on = self.over(r);
                    if on {
                        p.round(inset(r, 1.0), 8.0, th.fill, None);
                    }
                    let cw = self.f.wide("copy", 11.0, Face::Semi);
                    let copy = Rect::new(end - cw - 6.0, ry, cw + 12.0, HAND_ROW);
                    self.hit(Btn::Copy(b.id.clone()), copy);
                    self.hit(Btn::OpenBlurb(b.id.clone()), r);
                    let c = if !on { th.grey } else if self.over(copy) { th.blue } else { th.green };
                    self.text("copy", 11.0, Face::Semi, Rect::new(end - cw, ry, cw + 2.0, HAND_ROW), c)?;
                    let title = if b.title.is_empty() { "Handoff" } else { &b.title };
                    let at = Rect::new(x + PAD + 17.0, ry, w - PAD * 2.0 - 25.0 - cw, HAND_ROW);
                    self.text(title, 12.0, Face::Semi, at, if on { th.white } else { th.muted })?;
                }
            }
        }
        Ok(())
    }

    /// One tap starts a chat on an area, /start already typed.
    fn start_row(&self, y: f32, label_end: f32) -> Result<()> {
        let th = self.th;
        let areas = &self.ui.model.data.areas;
        let step = (self.r.w - PAD * 2.0) / areas.len().max(1) as f32;
        for (i, a) in areas.iter().enumerate() {
            let c = (self.r.x + PAD + step * (i as f32 + 0.5), y + 13.0);
            let r = Rect::new(c.0 - 12.0, c.1 - 12.0, 24.0, 24.0);
            let (on, col) = (self.over(r.grow(2.0)), Rgba::parse(&a.color));
            self.p.dot(c, 12.0, if on { col } else { col.alpha(0.22) });
            self.mid(&a.letter, 9.0, Face::Bold, r, if on { PURE_K } else { col })?;
            if on {
                let x = self.r.x + PAD + 90.0;
                let at = Rect::new(x, y - 18.0, (label_end - x).max(0.0), 14.0);
                self.right(&format!("Start {}", a.name), 11.0, Face::Semi, at, th.green)?;
            }
            self.hit(Btn::NewChat(format!("/start {}", a.key)), r);
        }
        Ok(())
    }

    /// Dot colour, the word at the right, and whether it is late.
    fn mark(&self, i: &crate::data::reminders::Item) -> (Rgba, String, bool) {
        let th = self.th;
        let area = self.ui.model.data.areas.iter().find(|a| a.key == i.area);
        let col = area.map_or(Rgba::hex(0xFFD60A), |a| Rgba::parse(&a.color));
        if rolls_over(i) {
            return (col, i.since.clone(), !i.since.is_empty());
        }
        let today = Local::now().date();
        let Some(d) = i.date else { return (col, String::new(), false) };
        let late = d < today;
        let c = match () {
            _ if late => th.red,
            _ if d > today => th.grey,
            _ if i.file == File::Tasks => col,
            _ => th.yellow,
        };
        let day = if late { d.month_day() } else if d == today { "today".into() } else { d.day_name().into() };
        (c, day, late)
    }

    /// Click a row to open it, or use the quick words that show under the mouse.
    fn tasks(&self) -> Result<()> {
        let (p, th) = (self.p, self.th);
        let Rect { x, y, w, .. } = self.r;
        let end = x + w - PAD;
        self.title("Tasks")?;
        let n = self.ui.model.data.notes.count;
        if n > 0 {
            self.badge(end, y + PAD + 7.0, n, false)?;
        }
        for (row, dy, h) in self.ui.tasks(self.f).rows {
            let ry = y + dy;
            if ry + 18.0 > self.r.bottom() - FOOT {
                break; // still growing
            }
            let r = Rect::new(x + PAD - 6.0, ry, w - PAD * 2.0 + 12.0, h);
            let todo = |t, i: &crate::data::reminders::Item| Btn::Todo(t, Box::new(i.clone()));
            match row {
                TaskRow::Empty => {
                    let at = Rect::new(x + PAD, ry, w - PAD * 2.0, 28.0);
                    self.text("Nothing to do right now, Alt+Space to add", 12.0, Face::Semi, at, th.muted)?;
                }
                TaskRow::Cap(s) => p.head(self.f, &s, Rect::new(x + PAD, ry + 2.0, 160.0, 16.0), th.second)?,
                TaskRow::More(n) => {
                    let at = Rect::new(x + PAD + 15.0, ry, 160.0, 16.0);
                    self.text(&format!("{n} more"), 11.0, Face::Semi, at, th.second)?;
                }
                TaskRow::Open(i) => {
                    let (col, day, late) = self.mark(i);
                    p.round(inset(r, 1.0), 10.0, th.fill, None);
                    p.dot((x + PAD + 5.0, ry + 16.0), 3.0, col);
                    let (tx, tw) = (x + PAD + 15.0, w - PAD * 2.0 - 15.0);
                    let mut by = ry + 8.0;
                    let wh = self.f.height(&i.what, 12.0, true, tw, 5);
                    self.wrapped(&i.what, 12.0, Face::Bold, Rect::new(tx, by, tw, wh), 0.0, th.white)?;
                    by += wh;
                    if !i.ctx.is_empty() {
                        let ch = self.f.height(&i.ctx, 11.0, false, tw, 4);
                        self.wrapped(&i.ctx, 11.0, Face::Semi, Rect::new(tx, by + 4.0, tw, ch), 0.0, th.second)?;
                        by += 4.0 + ch;
                    }
                    by += 10.0;
                    let mut acts = vec![("Start", todo(Todo::Start, i), th.white), ("Done", todo(Todo::Tick, i), th.green)];
                    if !rolls_over(i) {
                        acts.push(("Tomorrow", todo(Todo::Tomorrow, i), th.blue));
                    }
                    self.pills(tx, by, acts)?;
                    self.right(&day, 11.0, Face::Semi, Rect::new(end - 90.0, by, 90.0, 26.0), if late { th.red } else { th.second })?;
                    self.hit(Btn::OpenItem(i.line.clone()), Rect::new(r.x, r.y, r.w, by - r.y - 2.0));
                }
                TaskRow::Item(i) => {
                    let (col, day, late) = self.mark(i);
                    let on = self.over(r);
                    if on {
                        p.round(inset(r, 1.0), 8.0, th.fill, None);
                    }
                    p.dot((x + PAD + 5.0, ry + TASK_ROW / 2.0), 3.0, col);
                    let mut ax = end;
                    if on {
                        let acts = [("done", Todo::Tick, th.green), ("tmrw", Todo::Tomorrow, th.blue)];
                        for (s, t, c) in acts.into_iter().take(if rolls_over(i) { 1 } else { 2 }) {
                            let aw = self.f.wide(s, 11.0, Face::Semi);
                            let ar = Rect::new(ax - aw - 4.0, ry, aw + 8.0, TASK_ROW);
                            self.hit(todo(t, i), ar);
                            let c = if self.over(ar) { c } else { th.muted };
                            self.text(s, 11.0, Face::Semi, Rect::new(ax - aw, ry, aw + 2.0, TASK_ROW), c)?;
                            ax -= aw + 12.0;
                        }
                        ax -= 4.0;
                    } else {
                        let at = Rect::new(end - 120.0, ry, 120.0, TASK_ROW);
                        self.right(&day, 11.0, Face::Semi, at, if late { th.red } else { th.second })?;
                        ax -= self.f.wide(&day, 11.0, Face::Semi) + 8.0;
                    }
                    self.hit(Btn::OpenItem(i.line.clone()), r); // after the quick words, so they win
                    let c = if on { th.white } else if i.done { th.second } else { th.muted };
                    let tx = x + PAD + 15.0;
                    self.text(&i.what, 12.0, Face::Semi, Rect::new(tx, ry, ax - tx, TASK_ROW), c)?;
                }
            }
        }
        Ok(())
    }
}
