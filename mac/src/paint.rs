//! Draws the notch into a picture in memory, on the processor. No graphics device,
//! the notch is small and this keeps memory low. The pen itself is in paint/ink.rs.
use crate::cards::{Btn, Card, Measure};
use crate::center::Logo;
use crate::data::claude::{Account, Status, Terminal};
use crate::data::pace::{self, Lasts};
use crate::data::clock::{Date, Local, MONTHS, unix};
use crate::live::pc::Pc;
use crate::live::song::Cover;
use crate::look::*;
use crate::ui::{Icon, Model, Ui};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
mod capture;
mod cards;
mod center;
mod chat;
mod clips;
mod icons;
mod ink;
mod pages;
mod prompt;
mod quiz;
mod stats;
mod hands;
mod talk;

pub use ink::{Canvas, Face, Fonts};
use ink::{Path2, Result, Sheet};

type P2 = (f32, f32);

/// Scale then move, all the notch ever needs. A point p lands on p * s + d.
#[derive(Clone, Copy)]
pub struct Map {
    pub s: f32,
    pub d: (f32, f32),
}

impl Map {
    pub const NONE: Map = Map { s: 1.0, d: (0.0, 0.0) };
    /// This map first, then `o`.
    fn then(self, o: Map) -> Map {
        Map { s: self.s * o.s, d: (self.d.0 * o.s + o.d.0, self.d.1 * o.s + o.d.1) }
    }
    fn m(self) -> tiny_skia::Transform {
        tiny_skia::Transform::from_row(self.s, 0.0, 0.0, self.s, self.d.0, self.d.1)
    }
}

pub struct Painter {
    sheet: RefCell<Sheet>,
    alpha: f32,
    zoom: f32, // screen pixels per window unit
    covers: RefCell<Covers>, // by picture and size, kept alive so no two share an address
    files: RefCell<HashMap<String, Option<Arc<Cover>>>>, // icons of the files on the shelf
    #[cfg(test)]
    pub said: RefCell<Vec<(String, f32, f32)>>, // every line drawn and its two ends
    #[cfg(test)]
    pub tops: RefCell<Vec<(f32, f32)>>, // the top and the size of each of them
    real: Cell<bool>, // false while the old card fades out, its buttons are gone already
}

type Covers = HashMap<(usize, u32), (Arc<Cover>, tiny_skia::Pixmap)>;

impl Painter {
    pub fn new() -> Result<Self> {
        Ok(Painter {
            sheet: RefCell::default(),
            alpha: 1.0,
            zoom: 1.0,
            covers: RefCell::default(),
            files: RefCell::default(),
            #[cfg(test)]
            said: RefCell::default(),
            #[cfg(test)]
            tops: RefCell::default(),
            real: Cell::new(true),
        })
    }

    /// Draw the whole notch. `view` is the part of the window that lands on the
    /// canvas from its top left corner, `scale` the screen zoom (1.5 is 150%).
    pub fn paint(&mut self, cv: &mut Canvas, ui: &Ui, fonts: &Fonts, view: Rect, scale: f32, now: f64) -> Result<()> {
        self.zoom = scale;
        ui.buttons.borrow_mut().clear();
        ui.slider.set(None);
        ui.sliders.borrow_mut().clear();
        let base = Map { s: scale, d: (-view.x * scale, -view.y * scale) };
        std::mem::swap(&mut self.sheet.get_mut().map, &mut cv.map);
        self.sheet.get_mut().map.fill(tiny_skia::Color::TRANSPARENT);
        let drawn = self.pieces(ui, fonts, base, now);
        std::mem::swap(&mut self.sheet.get_mut().map, &mut cv.map);
        drawn
    }

    fn pieces(&mut self, ui: &Ui, fonts: &Fonts, base: Map, now: f64) -> Result<()> {
        let (pr, br, on) = ui.rects();
        let k = ui.shown.v.clamp(0.0, 1.0);
        if k > 0.01 {
            // the pill hides by shrinking up into the top edge and fading
            let s = 0.55 + 0.45 * k;
            let tuck = Map { s, d: (pr.cx() * (1.0 - s), TOP - (TOP + (1.0 - k) * 30.0) * s) };
            let full = Rect::new(pr.cx() - ui.pill.w.v / 2.0, pr.y, ui.pill.w.v, pr.h);
            self.halo(ui, base, tuck, full, ui.pill.r.v, k, now)?;
            self.piece(ui, fonts, base, tuck, &ui.pill, full, k, now)?;
        }
        if on > 0.01 && br.w > 1.0 {
            let glow = match ui.bub.mode {
                Some(Mode::Alert | Mode::Ask) => Some(DARK.red),
                Some(Mode::Mail) => Some(DARK.blue),
                _ => None,
            };
            if let Some(c) = glow {
                self.to(base, Map::NONE, 1.0);
                self.glow(br, ui.bub.r.v, c, crate::ui::pulse(ui.breath(now)))?;
            }
            self.halo(ui, base, Map::NONE, br, ui.bub.r.v, on, now)?;
            self.piece(ui, fonts, base, Map::NONE, &ui.bub, br, on, now)?;
        }
        if ui.party.on() {
            self.party(ui, fonts, base, now)?;
        }
        Ok(())
    }

    fn to(&mut self, base: Map, at: Map, alpha: f32) {
        self.alpha = alpha;
        self.sheet.get_mut().turn = at.then(base).m();
    }

    #[allow(clippy::too_many_arguments)]
    fn piece(&mut self, ui: &Ui, fonts: &Fonts, base: Map, at: Map, s: &Shape, r: Rect, alpha: f32, now: f64) -> Result<()> {
        self.to(base, at, alpha);
        let Some(path) = self.path(&[(r, s.r.v)])? else { return Ok(()) };
        let t = ui.lightness(s, false);
        self.fill(&path, DARK.black.mix(LIGHT.black, t));
        self.stroke(&path, if t > 0.5 { LIGHT.edge } else { DARK.edge }, 1.0);
        // the light that hit the notch, inside it and on its edge
        if let Some((b, k)) = self.wash(ui, now)? {
            self.lit(&path, b, 0.34 * k, None);
            if let Some(rim) = self.path(&[(r.grow(-1.0), s.r.v - 1.0)])? {
                for w in [4.0, 6.0, 8.0, 10.0, 12.0] {
                    self.lit(&rim, b, 0.05 * k, Some(w));
                }
                self.lit(&rim, b, 0.65 * k, Some(2.0));
            }
        }
        // the words can be wider than the shape only while it moves
        let clip = s.busy() || alpha < 1.0;
        if clip {
            self.only(Some(&path), false);
        }
        let f = s.fade;
        let (out, dx) = (1.0 - (1.0 - f).powi(3), 36.0 * s.slide); // ease out, like paging on a phone
        let mut done = Ok(());
        if let Some(old) = s.old.filter(|_| f < 1.0) {
            self.to(base, Map { s: at.s, d: (at.d.0 - dx * out * at.s, at.d.1) }, alpha * (1.0 - f / 0.4).max(0.0));
            self.real.set(false);
            done = self.content(ui, fonts, old, r, now);
            self.real.set(true);
        }
        if let Some(m) = s.mode {
            let late = if s.slide != 0.0 { 0.15 } else { 0.25 };
            let place = Map { s: at.s, d: (at.d.0 + dx * (1.0 - out) * at.s, at.d.1) };
            self.to(base, place, alpha * ((f - late) / 0.75).clamp(0.0, 1.0));
            done = done.and(self.content(ui, fonts, m, r, now));
        }
        self.to(base, at, alpha);
        if clip {
            self.unclip();
        }
        done
    }

    /// The light that hit the notch: where it begins, where it is full, its colour, and how bright.
    fn wash(&self, ui: &Ui, now: f64) -> Result<Option<((f32, f32, Rgba), f32)>> {
        let Some(f) = ui.flare else { return Ok(None) };
        let (far, k) = f.at(now);
        let (p, b, on) = ui.rects();
        let r = if on > 0.01 && b.w > 1.0 { p.union(&b) } else { p };
        let soft = 60.0;
        let x = r.right() + 12.0 - (r.w + 24.0 + soft) * far; // dark left of it
        let c = f.colour.mix(PURE_W, 0.18);
        Ok(Some(((x, x + soft, c), k)))
    }

    /// The glow outside a piece while the notch is lit.
    #[allow(clippy::too_many_arguments)]
    fn halo(&mut self, ui: &Ui, base: Map, at: Map, r: Rect, rad: f32, alpha: f32, now: f64) -> Result<()> {
        let Some((b, k)) = self.wash(ui, now)? else { return Ok(()) };
        self.to(base, at, alpha);
        if let Some(p) = self.path(&[(r, rad)])? {
            for i in 1..=12 {
                self.lit(&p, b, 0.034 * k, Some(i as f32 * 2.0));
            }
        }
        Ok(())
    }

    /// The glow round a waiting alert.
    fn glow(&self, r: Rect, rad: f32, c: Rgba, pulse: f32) -> Result<()> {
        if let Some(p) = self.path(&[(r, rad)])? {
            for i in (1..=10).rev() {
                self.stroke(&p, c.alpha(0.05 * pulse * (11 - i) as f32 / 10.0), i as f32 * 2.2);
            }
        }
        if let Some(p) = self.path(&[(r.grow(1.0), rad + 1.0)])? {
            self.stroke(&p, c.alpha(0.95), 2.0);
        }
        Ok(())
    }

    // ---- what is inside each piece -------------------------------------
    fn content(&self, ui: &Ui, fonts: &Fonts, mode: Mode, r: Rect, now: f64) -> Result<()> {
        let m = &ui.model;
        let hit = |b: Btn, r: Rect| {
            if self.real.get() {
                ui.buttons.borrow_mut().push((b, r));
            }
        };
        let th = ui.theme(mode, false);
        let row = |x: f32, w: f32| Rect::new(r.x + x, r.y, w, 36.0);
        match mode {
            Mode::Rest => {
                match &m.title {
                    None => self.spotify(Rect::new(r.x + 7.0, r.y + 7.0, 22.0, 22.0))?,
                    Some(t) => {
                        self.art(m.cover(), Rect::new(r.x + 8.0, r.y + 7.0, 22.0, 22.0), 7.0)?;
                        let w = r.w - 52.0 - m.extra(fonts);
                        self.text(fonts, t, 12.0, Face::Bold, row(38.0, w), th.white)?;
                    }
                }
                let mut end = r.w - 10.0;
                if m.muted() {
                    self.mic_off(Rect::new(r.x + end - 16.0, r.y + 10.0, 16.0, 16.0), th)?;
                    end -= 22.0;
                }
                if let Some((left, rest)) = m.ring {
                    self.focus(Rect::new(r.x + end - 16.0, r.y + 10.0, 16.0, 16.0), left, rest, th)?;
                    end -= 24.0;
                }
                let w = fonts.width(&m.soon, 12.0);
                self.text(fonts, &m.soon, 12.0, Face::Bold, row(end - w + 2.0, w + 2.0), th.yellow)?;
            }
            Mode::Toast => {
                let Some(t) = &ui.toast else { return Ok(()) };
                let w = fonts.width(&t.text, 12.0);
                let x = r.cx() - (w + 22.0) / 2.0;
                let icon = Rect::new(x, r.y + 10.0, 14.0, 16.0);
                match t.icon {
                    Icon::Ok => {
                        let (at, y) = (|dx: f32, dy: f32| (x + dx, r.cy() + dy), th.green);
                        self.curve(&[vec![at(1.0, 0.0), at(5.0, 4.0), at(13.0, -5.0)]], y, 2.4)?;
                    }
                    Icon::MicOff => self.mic_off(icon, th)?,
                    Icon::MicOn => self.mic(Rect::new(x + 2.0, icon.y, 10.0, 16.0), th.green)?,
                    Icon::Charge | Icon::Low | Icon::Empty => {
                        self.bolt(Rect::new(x + 1.0, r.cy() - 8.0, 12.0, 16.0), t.icon.colour(th))?;
                    }
                    Icon::App(l) => self.logo(fonts, Rect::new(x, r.cy() - 8.0, 16.0, 16.0), l)?,
                    Icon::Warn => {
                        self.line((x + 6.0, r.y + 12.0), (x + 6.0, r.y + 19.0), th.yellow, 2.4);
                        self.dot((x + 6.0, r.y + 23.0), 1.2, th.yellow);
                    }
                }
                self.text(fonts, &t.text, 12.0, Face::Bold, Rect::new(x + 22.0, r.y, w + 4.0, r.h), th.white)?;
            }
            Mode::Cover => match &m.title {
                None => self.spotify(Rect::new(r.x + 7.0, r.y + 7.0, 22.0, 22.0))?,
                Some(_) => self.art(m.cover(), Rect::new(r.x + 7.0, r.y + 7.0, 22.0, 22.0), 7.0)?,
            },
            Mode::Dots => {
                let txt = m.pct_text();
                let tw = fonts.width(&txt, 13.0);
                let x = (r.w - m.dots_w() - m.pct_gap() - tw) / 2.0;
                for i in 0..m.working + m.done {
                    let c = if i < m.working { th.green } else { th.blue };
                    self.dot((r.x + x + i as f32 * 12.0 + 3.5, r.y + 18.0), 3.5, c);
                }
                let c = match m.pct.unwrap_or(0.0) {
                    v if v >= 90.0 => th.red,
                    v if v >= 80.0 => th.yellow,
                    _ => th.green,
                };
                self.text(fonts, &txt, 13.0, Face::Bold, row(x + m.dots_w() + m.pct_gap(), tw + 2.0), c)?;
            }
            Mode::Alert => {
                if let Some(t) = m.needs() {
                    hit(Btn::Chat(t.id.clone()), r);
                }
                self.dot((r.x + 17.5, r.y + 18.0), 3.5, th.red);
                let t = m.alert.as_deref().unwrap_or_default();
                self.text(fonts, t, 12.0, Face::Bold, row(29.0, r.w - 41.0), th.white)?;
            }
            Mode::Card(c) => self.card(ui, fonts, c, r, th, now)?,
            Mode::Line => self.capture(ui, fonts, r, th, now)?,
            Mode::Inbox(side) => self.inbox(ui, fonts, side, r, th, now)?,
            Mode::Talk => {
                if let Some(b) = &ui.talk {
                    self.talk(fonts, b, r, th, now)?;
                }
            }
            Mode::Prompt => {
                if let Some(b) = &ui.prompt {
                    cards::Pen { p: self, ui, f: fonts, th, r, now }.prompt(b)?;
                }
            }
            Mode::Hands => {
                if let Some(d) = &ui.hands {
                    cards::Pen { p: self, ui, f: fonts, th, r, now }.hands(d)?;
                }
            }
            Mode::Filed => self.filed(fonts, ui.cap.flash().unwrap_or_default(), r, th)?,
            Mode::Ask => self.ask(ui, fonts, r, th)?,
            Mode::Mail => {
                self.dot((r.x + 17.5, r.y + 18.0), 3.5, th.blue);
                let t = m.mail.as_deref().unwrap_or_default();
                self.text(fonts, t, 12.0, Face::Bold, row(29.0, r.w - 41.0 - MAIL_X), th.white)?;
                // x or right click dismisses, anywhere else opens Outlook
                let c = Rect::new(r.right() - 12.0 - MAIL_X / 2.0 - 4.0, r.y + 10.0, 16.0, 16.0);
                if let Some(a) = m.data.live.mails.first() {
                    hit(Btn::Dismiss(a.id.clone()), c);
                    hit(Btn::OpenMail(a.id.clone()), r);
                }
                for k in [4.0, -4.0] {
                    self.line((c.cx() - 4.0, c.cy() - k), (c.cx() + 4.0, c.cy() + k), th.second, 1.6);
                }
            }
            Mode::List => {
                self.list(ui, fonts, r, th, now, &hit)?;
                if ui.open.chat.is_none() {
                    if let Some(t) = m.tokens() {
                        self.strip(fonts, r, r.y + ui.head() + ui.rows_h() + 4.0, th, t)?;
                    }
                    self.pages(ui, r, th, crate::ui::Face::List);
                }
            }
            Mode::Stats => {
                if let Some(t) = m.tokens() {
                    self.stats(ui, fonts, r, th, t)?;
                    self.pages(ui, r, th, crate::ui::Face::Stats);
                }
            }
            Mode::Week => {
                cards::Pen { p: self, ui, f: fonts, th, r, now }.week()?;
                self.pages(ui, r, th, crate::ui::Face::Week);
            }
        }
        Ok(())
    }

    /// The week of both accounts as lines against an even pace. The words stand over it, never in it.
    fn weeks(&self, fonts: &Fonts, r: Rect, th: &Theme, both: &[Account]) -> Result<()> {
        const TALL: f32 = 48.0;
        let (w, foot) = (r.w - 36.0, r.y + 22.0 + TALL);
        let at = |p: (f32, f32)| (r.x + p.0.clamp(0.0, 1.0) * w, foot - p.1.clamp(0.0, 100.0) / 100.0 * TALL);
        let small = |s: &str, right: f32, y: f32| {
            let sw = fonts.wide(s, 10.0, Face::Semi);
            self.text(fonts, s, 10.0, Face::Semi, Rect::new(right - sw, y, sw + 2.0, 14.0), th.second)
        };
        for v in [0.0, 50.0, 100.0] {
            let (a, b) = (at((0.0, v)), at((1.0, v)));
            self.line(a, b, th.line, 0.6);
            small(&format!("{v}%"), r.right(), a.1 - 7.0)?;
        }
        // steps along the way from a to b, the share of each that is drawn
        let steps = |a: P2, b: P2, step: f32, draw: &dyn Fn(P2, P2)| {
            let long = (b.0 - a.0).hypot(b.1 - a.1);
            let on = |d: f32| (a.0 + (b.0 - a.0) * d / long, a.1 + (b.1 - a.1) * d / long);
            (0..(long / step) as usize).for_each(|i| draw(on(i as f32 * step), on((i as f32 + 0.5) * step)));
        };
        steps(at((0.0, 0.0)), at((1.0, 100.0)), 7.0, &|a, b| self.line(a, b, th.second, 0.8));
        self.text(fonts, "Week so far", 10.0, Face::Semi, Rect::new(r.x, r.y, 80.0, 14.0), th.second)?;
        small("even pace", r.x + w, r.y)?;
        let (right, y) = (r.x + w - fonts.wide("even pace", 10.0, Face::Semi) - 5.0, r.y + 7.5);
        steps((right - 18.0, y), (right + 3.0, y), 7.0, &|a, b| self.line(a, b, th.second, 0.8));
        for (a, c) in both.iter().zip(ACCOUNTS) {
            let Some(last) = a.line.last().map(|p| at(*p)) else { continue };
            // a week begins at 0%, so a line that was recorded later starts there too
            let start = (a.line[0].0 > 0.0).then_some((0.0, 0.0));
            let v: Vec<P2> = start.iter().chain(&a.line).map(|p| at(*p)).collect();
            let under = [vec![(v[0].0, foot)], v.clone(), vec![(last.0, foot)]].concat();
            self.solid(&[under], c.alpha(0.12))?;
            if let Some(to) = a.line.last().and_then(|l| pace::ahead(&a.usage, *l)) {
                steps(last, at(to), 4.0, &|a, _| self.dot(a, 0.8, c));
            }
            self.curve(std::slice::from_ref(&v), c, 1.3)?;
            self.dot(last, 4.0, th.black);
            self.dot(last, 2.8, c);
        }
        Ok(())
    }

    /// Session and week of each account, one under the other, with a tick at an even pace.
    fn used(&self, fonts: &Fonts, r: Rect, th: &Theme, m: &Model, both: &[Account]) -> Result<()> {
        const GAP: f32 = 16.0;
        let w = (r.w - GAP) / 2.0;
        for (i, (a, c)) in both.iter().zip(ACCOUNTS).enumerate() {
            let x = r.x + i as f32 * (w + GAP);
            self.dot((x + 4.0, r.y + 8.0), 4.0, c);
            let meters = m.bars(&a.usage, unix());
            let by = pace::over(&a.usage, unix()).map(|v: f64| match v {
                0.0 => "on pace".into(),
                v => format!("{}% {}", v.abs(), if v > 0.0 { "over" } else { "under" }),
            });
            let tag = by.as_deref().unwrap_or_default();
            let tw = fonts.wide(tag, 10.0, Face::Bold);
            self.text(fonts, &a.name, 12.0, Face::Bold, Rect::new(x + 13.0, r.y, w - 19.0 - tw, 16.0), th.white)?;
            // never green over a week that runs out
            let ink = if tag.ends_with("over") || meters[1].4 { th.yellow } else { th.green };
            self.text(fonts, tag, 10.0, Face::Bold, Rect::new(x + w - tw, r.y + 1.0, tw + 2.0, 14.0), ink)?;
            for (k, (name, pct, gone, words, warn)) in meters.into_iter().enumerate() {
                let y = r.y + 20.0 + k as f32 * 31.0;
                let ink = match pct {
                    _ if a.usage.old => th.grey,
                    Some(v) if v >= 80.0 => th.yellow,
                    Some(_) => th.white,
                    None => th.muted,
                };
                let label = pct.map_or(name.to_string(), |v| format!("{name} {}%", v.round_ties_even()));
                self.text(fonts, &label, 11.0, Face::Bold, Rect::new(x, y, w, 15.0), ink)?;
                let (lw, mut words, mut sw) = (fonts.wide(&label, 11.0, Face::Bold), &words[..], fonts.wide(&words, 10.0, Face::Semi));
                if lw + 4.0 + sw > w {
                    words = words.trim_start_matches("resets "); // the day and the time say it too
                    sw = fonts.wide(words, 10.0, Face::Semi);
                }
                self.text(fonts, words, 10.0, Face::Semi, Rect::new(x + w - sw, y + 1.0, sw + 2.0, 14.0), if warn { th.yellow } else { th.second })?;
                let bar = Rect::new(x, y + 17.0, w, 6.0);
                self.pill(bar, th.line, None);
                if let Some(v) = pct.filter(|v| *v > 0.0) {
                    let c = if a.usage.old { c.alpha(0.45) } else { c };
                    self.pill(Rect { w: (w * v.min(100.0) as f32 / 100.0).max(6.0), ..bar }, c, None);
                }
                if let Some(g) = gone {
                    self.round(Rect::new(bar.x + (w - 2.0) * g as f32, bar.y - 3.0, 2.0, 12.0), 1.0, th.white, None);
                }
            }
        }
        Ok(())
    }

    /// How busy the PC is: processor, memory and disk side by side.
    fn gauges(&self, fonts: &Fonts, r: Rect, th: &Theme, pc: &Pc) -> Result<()> {
        const GAP: f32 = 16.0;
        let w = (r.w - 2.0 * GAP) / 3.0;
        let of = |(used, all): (u32, u32)| (all > 0).then(|| (used as f32 / all as f32, format!("{used}/{all} GB")));
        let cpu = pc.cpu.map(|v| (v as f32 / 100.0, format!("{v}%")));
        for (i, (name, got)) in [("CPU", cpu), ("Memory", of(pc.memory)), ("Disk", of(pc.disk))].into_iter().enumerate() {
            let bar = Rect::new(r.x + i as f32 * (w + GAP), r.y + 19.0, w, 4.0);
            self.text(fonts, name, 10.0, Face::Semi, Rect::new(bar.x, r.y + 2.0, w, 14.0), th.second)?;
            self.pill(bar, th.line, None);
            let Some((share, words)) = got else { continue };
            let full = share >= 0.9;
            let sw = fonts.wide(&words, 10.0, Face::Bold);
            self.text(fonts, &words, 10.0, Face::Bold, Rect::new(bar.right() - sw, r.y + 2.0, sw + 2.0, 14.0), if full { th.yellow } else { th.white })?;
            if share > 0.0 {
                self.pill(Rect { w: (w * share.min(1.0)).max(4.0), ..bar }, if full { th.yellow } else { th.muted }, None);
            }
        }
        Ok(())
    }

    /// The Claude Code chats, with the usage line and each chat's size.
    fn list(&self, ui: &Ui, fonts: &Fonts, r: Rect, th: &'static Theme, now: f64, hit: &dyn Fn(Btn, Rect)) -> Result<()> {
        let (m, d) = (&ui.model, &ui.model.data);
        let (x, y, end) = (r.x + LIST_PAD, r.y, r.x + LIST_W - LIST_PAD);
        let level = |v: f64, warn: f64, bad: f64, ok| if v >= bad { th.red } else if v >= warn { th.yellow } else { ok };
        // words that end at `right`, gives their width
        let tail = |s: &str, size, face, right: f32, y, h, c| -> Result<f32> {
            let w = fonts.wide(s, size, face);
            self.text(fonts, s, size, face, Rect::new(right - w, y, w + 2.0, h), c)?;
            Ok(w)
        };
        self.text(fonts, "Claude Code", 14.0, Face::Bold, Rect::new(x, y + 12.0, 160.0, 22.0), th.white)?;
        let n = d.terminals.len().to_string();
        let (nw, by) = (fonts.wide(&n, 11.0, Face::Bold), y + 15.0);
        let bw = (nw + 12.0).max(18.0);
        self.pill(Rect::new(end - bw, by, bw, 16.0), th.line, None);
        tail(&n, 11.0, Face::Bold, end - (bw - nw) / 2.0, by, 16.0, th.muted)?;
        let ink = |v: f64, old: bool| if old { th.grey } else { level(v, 80.0, 90.0, th.green) };
        let whole = |v: f64| v.round_ties_even() as i64;
        let [graph, used, pc] = ui.parts();
        if let Some(both) = m.both() {
            if graph > 0.0 {
                self.weeks(fonts, Rect::new(x, y + LIST_HEAD, end - x, GRAPH_H), th, both)?;
            }
            if used > 0.0 {
                self.used(fonts, Rect::new(x, y + LIST_HEAD + graph, end - x, BARS_H), th, m, both)?;
            }
        } else if let (Some(v), u) = (d.usage.pct.filter(|_| m.pct.is_some()), &d.usage) {
            let uy = y + LIST_HEAD - 6.0;
            let (at, week_at) = m.reset_texts(u);
            let ses = format!("Session {}%", whole(v));
            let sw = fonts.wide(&ses, 12.0, Face::Bold);
            self.text(fonts, &ses, 12.0, Face::Bold, Rect::new(x, uy, sw + 2.0, USAGE_H), ink(v, u.old))?;
            self.text(fonts, &at, 11.0, Face::Semi, Rect::new(x + sw + 7.0, uy, 150.0, USAGE_H), th.muted)?;
            if let Some(v) = u.week {
                let w = if week_at.is_empty() { 0.0 } else { tail(&week_at, 11.0, Face::Semi, end, uy, USAGE_H, th.muted)? + 7.0 };
                tail(&format!("Week {}%", whole(v)), 12.0, Face::Bold, end - w, uy, USAGE_H, ink(v, u.old))?;
            }
            if let Some((ses, week)) = m.lasts(u) {
                let py = uy + USAGE_H - 2.0;
                let ink = |l| if matches!(l, Some(Lasts::Until(_))) { th.yellow } else { th.muted };
                let used = tail(&week, 11.0, Face::Semi, end, py, PACE_H, ink(u.week_lasts))?;
                self.text(fonts, &ses, 11.0, Face::Semi, Rect::new(x, py, end - x - used - 8.0, PACE_H), ink(u.lasts))?;
            }
        }
        if let Some(now) = d.live.pc.filter(|_| pc > 0.0) {
            self.gauges(fonts, Rect::new(x, y + ui.head() - PC_H, end - x, PC_H), th, &now)?;
        }
        let mut ry = y + ui.head();
        for t in m.rows() {
            let more = ui.more(t);
            if more > 0.0 {
                ry += STORY_GAP;
                self.round(Rect::new(r.x + 8.0, ry - 5.0, LIST_W - 16.0, LIST_ROW + more - STORY_GAP * 2.0 - 2.0), 20.0, th.white.alpha(0.07), None);
            }
            self.row(ui, fonts, t, (x, end, ry), th, hit)?;
            let b = if d.settings.chat_rows { Btn::OpenChat } else { Btn::Chat };
            hit(b(t.id.clone()), Rect::new(r.x + 8.0, ry - 4.0, LIST_W - 16.0, LIST_ROW));
            if more > 0.0 {
                let tx = x + ROW_X;
                let at = Rect::new(tx, ry + LIST_ROW, end - tx, more);
                let pen = cards::Pen { p: self, ui, f: fonts, th, r: at, now };
                if ui.open.chat.is_some() {
                    pen.story(t)?;
                } else {
                    pen.pills(tx, ry + LIST_ROW - 1.0, vec![("Open chat", Btn::Chat(t.id.clone()), th.white)])?;
                }
            }
            ry += LIST_ROW + (more - STORY_GAP).max(0.0);
        }
        if d.terminals.is_empty() {
            let at = Rect::new(x, ry, LIST_W - LIST_PAD * 2.0, 18.0);
            self.text(fonts, "No terminals open", 12.0, Face::Semi, at, th.muted)?;
        }
        Ok(())
    }

    /// One chat, two lines from `x` to `end`.
    fn row(&self, ui: &Ui, fonts: &Fonts, t: &Terminal, (x, end, ry): (f32, f32, f32), th: &Theme, hit: &dyn Fn(Btn, Rect)) -> Result<()> {
        let level = |v: f64, warn: f64, bad: f64, ok| if v >= bad { th.red } else if v >= warn { th.yellow } else { ok };
        let tail = |s: &str, size, face, right: f32, y, h, c| -> Result<f32> {
            let w = fonts.wide(s, size, face);
            self.text(fonts, s, size, face, Rect::new(right - w, y, w + 2.0, h), c)?;
            Ok(w)
        };
        let (c, word) = match t.status {
            Status::Working => (th.green, "Working"),
            Status::Done => (th.blue, "Done"),
            Status::Idle => (th.grey, "Idle"),
            Status::Needs => (th.red, "Needs you"),
            Status::Failed => (th.red, "Failed"),
            Status::Quiet => (th.yellow, "Quiet"),
        };
        self.dot((x + 3.5, ry + 9.5), 3.5, c);
        // on top because it needs him: how long already, and the word in red
        let top = ui.open.chat.is_none() && ui.more(t) > 0.0;
        let mut sw = 0.0;
        if top && t.since > 0.0 {
            sw = tail(&crate::center::ago(unix() - t.since), 12.0, Face::Semi, end, ry, 18.0, th.muted)? + 6.0;
        }
        sw += tail(word, 12.0, Face::Semi, end - sw, ry, 18.0, if top { th.red } else { th.muted })?;
        let tx = x + ROW_X;
        let tw = end - 10.0 - sw - tx;
        self.text(fonts, &t.area, 12.0, Face::Bold, Rect::new(tx, ry, tw, 18.0), th.white)?;
        let mut used = 0.0;
        if t.size > 0 {
            let k = format!("{}K", (t.size as f64 / 1000.0).round_ties_even());
            let c = level(t.size as f64, 120_000.0, 150_000.0, th.muted);
            used = tail(&k, 12.0, Face::Semi, end, ry + 17.0, 18.0, c)? + 10.0;
            if t.size >= 150_000 {
                let ww = fonts.wide("compact", 10.0, Face::Bold);
                let b = Rect::new(end - used - ww - 12.0, ry + 18.5, ww + 12.0, 15.0);
                hit(Btn::Compact(t.id.clone()), b);
                self.pill(b, th.red, Some(1.2));
                tail("compact", 10.0, Face::Bold, b.right() - 6.0, b.y, b.h, th.red)?;
                used += b.w + 8.0;
            }
        }
        let w = tw.min(end - used - tx);
        self.text(fonts, &t.task, 12.0, Face::Semi, Rect::new(tx, ry + 17.0, w, 18.0), th.muted)?;
        Ok(())
    }

    /// The cover of the song, or an orange square until it is here.
    fn art(&self, cover: Option<&Arc<Cover>>, r: Rect, rad: f32) -> Result<()> {
        let Some(p) = self.path(&[(r, rad)])? else { return Ok(()) };
        let Some(c) = cover else {
            self.fill(&p, Rgba::hex(0xC2410C));
            return Ok(());
        };
        self.picture(c, r, &p, 1.0)
    }
}
