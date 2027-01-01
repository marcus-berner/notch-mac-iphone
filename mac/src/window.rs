//! The real window: see through, on top, never takes focus, left out of screen shares where
//! macOS allows it. It sleeps until there is a reason. mac.rs does the talking with macOS.
use crate::act::Job;
use crate::cards::{Btn, Card, Change, order};
use crate::capture::Then;
use crate::data::clock::{Local, unix};
use crate::drag::Drag;
use crate::glow::{self, Light, Notice, Power, Use};
use crate::hands::{self, News, Switch};
use crate::keys::Answers;
use crate::live::{Do, Hub, Say, listen};
use crate::look::*;
use crate::mac;
use crate::own;
use crate::paint::{Canvas, Fonts, Painter};
use crate::shell;
use crate::sys::{POINT, Result};
use crate::tray::{Pick, Screen, Tray};
use crate::typing::{self, Keyboard, Typed};
use crate::ui::{self, Icon, Ui};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const MARGIN: f32 = 20.0; // room round the pieces for the shadow and the glow
const CHECK: f64 = 3.0; // seconds between checks that the window is still fine, 0.05 ms each
const COUNT: f64 = 30.0; // the countdown knows its next step, this is for when the clock is set

const SHED: f64 = 60.0; // this long after the last card the pictures and glyphs it needed go
const PULL: i32 = 10; // pixels before a press on a file turns into a drag
const MIC: i32 = 1; // hot keys
const ALLOW: i32 = 2;
const DENY: i32 = 3;
const CAPTURE: i32 = 4;

#[derive(Clone, Copy, Default, PartialEq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct How {
    pub right: bool,
    pub shift: bool,
    pub twice: bool, // a double click
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Event {
    Down(POINT, How),
    Move(POINT),       // with the left button held
    Up,
    Wheel(i32, bool), // and whether it goes sideways
    Key(i32),
    Tray,
    Drag(Drag),
    Moved, // screens or resolution changed
    Power(Notice), // the Mac goes to sleep or woke up
    Front, // another app came to the front
}

thread_local! {
    // mac.rs only notes what happened, the loop below acts on it
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn push(e: Event) {
    EVENTS.with_borrow_mut(|v| v.push(e));
}

/// He left the Mac, so T3 in front does not mean he sees it.
const AWAY: f64 = 120.0;
const CHARGER: Duration = Duration::from_secs(10); // between looks at the charger

/// Looks at the charger on a thread of its own, it takes a program to ask.
fn charger() -> Receiver<Notice> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        while glow::look().into_iter().all(|n| tx.send(n).is_ok()) {
            std::thread::sleep(CHARGER);
        }
    });
    rx
}

/// What the run cost, for the checks.
#[derive(Default)]
pub struct Stats {
    pub frames: u32,
    pub wakes: u32,
    pub paint_s: f64,
    pub draw_s: f64,
}

pub struct Options {
    pub shift: f32,          // units right of the middle, so it can sit beside the live notch
    pub seconds: Option<f64>, // close by itself
    pub mic_key: Option<(u32, u32)>, // modifiers and key, None leaves it to the live notch
    pub cap_key: Option<(u32, u32)>, // the same for Alt+Space
    pub hold: Option<Option<ui::Hover>>, // ignore the real mouse and pretend it is here, for the checks
    pub owns: bool,                      // the notch of this folder, so it rings and has the answer keys
    pub hands: Option<PathBuf>,          // the folder of the voice control program
    pub beat: Option<own::Beat>,         // now and then, so the watcher knows we are fine
}

pub struct Window {
    panel: mac::Panel,
    canvas: Canvas,
    painter: Painter,
    fonts: Fonts,
    charger: Option<Receiver<Notice>>,
    feed: Option<Arc<Hub>>, // None shows made up facts, for the checks
    jobs: Option<Sender<Job>>,
    tray: Option<Tray>,
    typing: Keyboard,
    marking: bool, // he drags over the typed line
    screens: Vec<Screen>,
    on: String,                   // the screen setting it is placed by
    pulled: Option<(String, POINT)>, // a file on the shelf is pressed, and where
    keys: Answers,                // for a permission card
    voice: Switch,                // runs hands
    at: (i32, i32), // where window units 0, 0 land on the screen
    scale: f32,
    camera: i32, // so many points above that belong to the camera of a MacBook
    visible: bool,
    looking: bool, // the song card is open
    mixing: bool, // the outputs are open and show each program
    gauging: bool, // the chats card is open and shows the PC
    told: Option<String>, // the chat whose row is open
    prompting: bool, // the teleprompter is open
    reading: bool, // the notification center is open
    power: Power,
    light: Option<Light>, // only while it runs
    opt: Options,
    pub stats: Stats,
}

impl Window {
    pub fn new(fonts: Fonts, feed: Option<Arc<Hub>>, jobs: Option<Sender<Job>>, opt: Options) -> Result<Self> {
        mac::start();
        for (id, key) in [(MIC, opt.mic_key), (CAPTURE, opt.cap_key)] {
            if let Some((mods, key)) = key
                && !mac::take_key(id, mods, key)
            {
                eprintln!("hot key {id}: another app has it");
            }
        }
        let (mut tray, mut power) = (None, None);
        if let Some(hub) = &feed {
            hub.ready().also(mac::wake);
            tray = Tray::new(if opt.owns { "Notch" } else { "Notch (look only)" }).inspect_err(|e| eprintln!("menu bar: {e}")).ok();
            power = Some(charger());
        }
        mac::watch();
        let mut opt = opt;
        if let Some(mut b) = opt.beat.take() {
            b.beat();
            // also runs while a menu is open
            mac::every(own::BEAT as f64 / 2000.0, Box::new(move || b.beat()));
        }
        let mut win = Window {
            panel: mac::Panel::new()?,
            canvas: Canvas::new(1, 1)?,
            painter: Painter::new()?,
            fonts,
            charger: power,
            feed,
            jobs,
            tray,
            typing: Keyboard::new()?,
            marking: false,
            screens: vec![],
            on: "main".into(),
            pulled: None,
            keys: Answers::default(),
            voice: Switch,
            at: (0, 0),
            scale: 1.0,
            camera: 0,
            visible: false,
            looking: false,
            mixing: false,
            gauging: false,
            told: None,
            prompting: false,
            reading: false,
            power: Power::default(),
            light: None,
            opt,
            stats: Stats::default(),
        };
        win.place()?;
        Ok(win)
    }

    /// Top middle of the screen he picked, else the main one, at that screen's scale. Below the
    /// camera on a Mac that has one in the screen, it would cover the words.
    fn place(&mut self) -> Result<()> {
        self.screens = mac::screens();
        let Some(s) = self.screens.iter().find(|s| s.name == self.on).or(self.screens.first()) else {
            return Ok(()); // no screen at all for a moment, the next message brings one
        };
        let r = s.at;
        let (scale, camera) = mac::room(r);
        (self.scale, self.camera) = (scale, camera);
        let mid = (r.left + r.right) as f32 / 2.0;
        self.at = ((mid + self.opt.shift - WIN_W / 2.0).round() as i32, r.top + camera);
        self.panel.place(self.at.0, self.at.1, WIN_W, WIN_H);
        let size = |v: f32| (v * self.scale).ceil() as i32 + 1;
        let (cw, ch) = (size(WIN_W), size(WIN_H));
        if (self.canvas.w, self.canvas.h) != (cw, ch) {
            self.canvas = Canvas::new(cw, ch)?;
        }
        Ok(())
    }

    /// A screen point in window units, one is a point.
    fn units(&self, p: POINT) -> (f32, f32) {
        ((p.x - self.at.0) as f32, (p.y - self.at.1) as f32)
    }

    /// What Settings calls the screen it is on.
    fn screen_name(&self) -> String {
        self.screens.iter().position(|s| s.name == self.on).map_or("Main".into(), |i| format!("Screen {}", i + 1))
    }

    fn mouse(&self, ui: &Ui) -> (f32, f32) {
        let (p, b, _) = ui.rects();
        match self.opt.hold {
            Some(Some(ui::Hover::Pill)) => (p.cx(), TOP + 10.0),
            Some(Some(ui::Hover::Bubble)) => (b.cx(), TOP + 10.0),
            Some(None) => (-9999.0, -9999.0),
            None => {
                let (x, y) = self.units(mac::cursor());
                // beside the camera is as good as the very top of the notch
                (x, if y < 0.0 && y >= -self.camera as f32 { 0.0 } else { y })
            }
        }
    }

    pub fn run(&mut self, ui: &mut Ui) -> Result<()> {
        let t0 = Instant::now();
        ui.relayout(&self.fonts);
        ui.screen = self.screen_name();
        let (mut checked, mut counted, mut painted_at) = (0.0, 0.0, f64::MIN);
        let mut used = None; // when a card was last out, nothing once its memory is gone
        let mut dirty = true;
        loop {
            let now = t0.elapsed().as_secs_f64();
            if self.opt.seconds.is_some_and(|s| now >= s) {
                return Ok(());
            }
            self.stats.wakes += 1;
            let mut heard = false;
            for e in EVENTS.with_borrow_mut(std::mem::take) {
                match e {
                    Event::Moved => {
                        self.place()?;
                        ui.screen = self.screen_name();
                        dirty = true;
                    }
                    Event::Front => {
                        if self.feed.is_some() && ui.model.in_t3 != crate::apps::in_t3(&crate::talk::front_app(), ui.model.in_t3) {
                            self.news(ui.model.raw(), ui, now)?;
                            dirty = true;
                        }
                    }
                    Event::Power(n) => {
                        self.power.hear(n, now);
                        heard = true;
                    }
                    Event::Tray => {
                        if self.menu(ui, now) {
                            return Ok(());
                        }
                    }
                    e => self.input(e, ui, now),
                }
            }
            for n in self.charger.iter().flat_map(Receiver::try_iter) {
                self.power.hear(n, now);
                heard = true;
            }
            for t in typing::take() {
                match t {
                    Typed::Shut => ui.away(&self.fonts),
                    Typed::Key(k, held) => match ui.key(k, held, now, &self.fonts) {
                        Some(Then::Copy(s)) => drop(shell::copy(&s)),
                        Some(Then::Paste) => ui.type_in(&shell::pasted(), &self.fonts),
                        Some(Then::Order(o)) => self.press(order(o)),
                        Some(Then::Press(b)) => self.press(b),
                        None => {}
                    },
                }
            }
            if self.typing.left(now) {
                ui.away(&self.fonts);
            }
            if let Some(hub) = self.feed.clone() {
                for s in hub.said() {
                    if matches!(s, Say::Hands(News::Heard(_))) {
                        ui.away(&self.fonts); // the keyboard goes back to the window he meant
                    }
                    let more = ui.hear(s, now);
                    ui.relayout(&self.fonts);
                    more.into_iter().for_each(|b| self.press(b));
                }
                if let Some(d) = hub.take() {
                    self.news(d, ui, now)?;
                    dirty = true;
                }
                self.answer_keys(&hub, ui, now);
            }
            if heard && let Some(u) = self.power.due(now).filter(|u| ui.model.data.settings.lights[u.switch()]) {
                self.shine(u, self.power.pct());
            }
            if let Some(u) = ui.preview.take() {
                self.shine(u, u.pretend());
            }
            self.glow(ui, t0.elapsed().as_secs_f64()); // the menu may have been open a while
            let was = (ui.moving(), ui.hover, ui.heat_day);
            let mouse = self.mouse(ui);
            ui.step(now, mouse, &self.fonts);
            // the keyboard goes with the card, however it was opened or closed
            if ui.cap.on && ui.cap.flash().is_none() && self.opt.hold.is_none() {
                if !self.typing.is_open() {
                    self.typing.open(self.at.0, self.at.1);
                }
            } else {
                self.typing.close();
                self.marking = false;
            }
            let (moving, wait) = (ui.moving(), ui.wait());
            dirty |= ui.heat_day != was.2 || ui.stale();
            let open = ui.pill.mode == Some(Mode::Card(Card::Song));
            if open != self.looking {
                self.looking = open;
                self.act(Do::Look(open));
            }
            let open = ui.mixing();
            if open != self.mixing {
                self.mixing = open;
                self.act(Do::Apps(open));
            }
            let open = ui.gauges();
            if open != self.gauging {
                self.gauging = open;
                self.act(Do::Pc(open));
            }
            if ui.open.chat != self.told {
                self.told = ui.open.chat.clone();
                if let Some(h) = &self.feed {
                    h.open(self.told.clone());
                }
            }
            // what he read in the app itself is gone from the list by now
            let open = ui.pill.mode == Some(Mode::Card(Card::Center));
            if open != self.reading {
                self.reading = open;
                self.feed.iter().filter(|_| open).for_each(|f| f.ring());
            }
            self.panel.through(!self.touched(ui));
            // before its first picture, then with the other checks
            let open = self.feed.is_some() && ui.prompt.is_some();
            if open && (!self.prompting || now - checked >= CHECK) {
                let seen = !self.panel.hidden();
                dirty |= seen != ui.seen;
                ui.seen = seen;
            }
            self.prompting = open;

            if self.feed.is_some() && (unix() >= ui.model.ticks_at || now - counted >= COUNT) {
                counted = now;
                if ui.model.count_down(Local::now()) {
                    ui.relayout(&self.fonts);
                    dirty = true;
                }
            }
            let pulse = ui.pulsing() && now - painted_at >= ui::GLOW * 0.9;
            if dirty || moving || was.0 || pulse {
                self.show(ui, now)?;
                ui.drawn();
                (dirty, painted_at) = (false, now);
            }
            if ui.busy() {
                used = Some(now);
            } else if !moving && used.is_some_and(|t| now - t >= SHED) {
                used = None;
                if let Err(e) = self.fresh() {
                    eprintln!("the old painter stays: {e}");
                }
            }
            if now - checked >= CHECK {
                checked = now;
                self.panel.show(self.visible); // still there?
            }
            // its own beat, the notch does not paint more often for it
            let wait = if self.light.is_some() { wait.min(ui::FAST) } else { wait };
            mac::pump((wait - (t0.elapsed().as_secs_f64() - now)).max(0.001));
        }
    }

    /// The mouse is on something that is drawn, so a click is for the notch. Everywhere else
    /// it goes to what is under the window.
    fn touched(&self, ui: &Ui) -> bool {
        let (p, b, on) = ui.rects();
        let (x, y) = self.units(mac::cursor());
        let in_it = |r: Rect| x >= r.x && x < r.right() && y >= r.y - TOP && y < r.bottom();
        ui.shown.v >= 0.05 && in_it(p) || on > 0.01 && in_it(b)
    }

    /// A new painter, all the old one kept is free again.
    fn fresh(&mut self) -> Result<()> {
        self.painter = Painter::new()?;
        Ok(())
    }

    /// Paint and hand the picture to macOS.
    fn show(&mut self, ui: &Ui, now: f64) -> Result<()> {
        let t = Instant::now();
        let (p, b, on) = ui.rects();
        let mut parts = Vec::new();
        if ui.shown.v > 0.01 {
            parts.push(p);
        }
        if on > 0.01 && b.w > 1.0 {
            parts.push(b);
        }
        if ui.party.on() {
            parts.push(Rect::new(0.0, 0.0, WIN_W, WIN_H)); // confetti falls everywhere
        }
        let Some(all) = parts.into_iter().reduce(|a, b| a.union(&b)) else {
            self.set_visible(false);
            return Ok(());
        };
        let all = all.grow(MARGIN);
        // start on a whole screen pixel or the picture would blur
        let snap = |v: f32| (v.max(0.0) * self.scale).floor() / self.scale;
        let (x, y) = (snap(all.x), snap(all.y));
        let view = Rect::new(x, y, all.right().min(WIN_W) - x, all.bottom().min(WIN_H) - y);
        if let Err(e) = self.painter.paint(&mut self.canvas, ui, &self.fonts, view, self.scale, now) {
            eprintln!("paint failed, new painter: {e}");
            self.fresh()?;
            self.painter.paint(&mut self.canvas, ui, &self.fonts, view, self.scale, now)?;
        }
        self.stats.draw_s += t.elapsed().as_secs_f64();
        let size = |v: f32, max: i32| (((v * self.scale).ceil() as i32).min(max)) as usize;
        let (w, h, row) = (size(view.w, self.canvas.w), size(view.h, self.canvas.h), self.canvas.w as usize * 4);
        // only the part that is used, the canvas is as big as the notch can get
        let part: Vec<u8> = self.canvas.pixels().chunks_exact(row).take(h).flat_map(|r| &r[..w * 4]).copied().collect();
        self.panel.draw(&part, w, h, x, y, self.scale)?;
        self.set_visible(true);
        self.stats.frames += 1;
        self.stats.paint_s += t.elapsed().as_secs_f64();
        Ok(())
    }

    fn act(&self, what: Do) {
        if let Some(h) = &self.feed {
            h.act(what);
        }
    }

    fn job(&self, j: Job) {
        if let Some(t) = &self.jobs {
            let _ = t.send(j); // it only fails when the button thread crashed
        }
    }

    /// New facts: the card, the sound when Claude needs him, the screen and the answer keys.
    fn news(&mut self, d: Arc<crate::data::Data>, ui: &mut Ui, now: f64) -> Result<()> {
        let played = ui.party.played;
        ui.model.in_t3 = crate::apps::in_t3(&crate::talk::front_app(), ui.model.in_t3);
        ui.model.gone = mac::idle() >= AWAY;
        ui.news(d, now);
        ui.model.count_down(Local::now());
        ui.relayout(&self.fonts);
        if let Some(b) = ui.party.played.filter(|_| ui.party.played != played) {
            self.job(Job::Partied(b));
        }
        let s = ui.model.data.settings.clone();
        let (rang, ended) = (ui.model.rings(), ui.model.finished());
        if rang && self.opt.owns {
            self.job(Job::Ring { sound: s.sound, buzz: s.buzz });
        }
        for u in [(rang, Use::Ask), (ended, Use::Done)].into_iter().filter(|u| u.0 && s.lights[u.1.switch()]).take(1) {
            self.shine(u.1, None);
        }
        if s.screen != self.on {
            self.on = s.screen;
            self.place()?;
            ui.screen = self.screen_name();
        }
        if let (Some(dir), Some(hub)) = (&self.opt.hands, &self.feed) {
            self.voice.set(ui.model.data.settings.voice_control, dir, hub);
        }
        Ok(())
    }

    /// Ctrl+Alt+Y and N are ours while a permission card waits. A press that could be meant
    /// for hands is thrown away in `Event::Key`.
    fn answer_keys(&mut self, hub: &Hub, ui: &Ui, now: f64) {
        // a question has more than a yes and a no
        let card = self.opt.owns && ui.asked().is_some_and(|a| a.questions.is_empty());
        self.keys.set(card, !ui.answers || hub.busy(), now, |i, take| {
            let (id, key) = [(ALLOW, 'Y'), (DENY, 'N')][i];
            if take { mac::take_key(id, 3, key as u32) } else { mac::give_key(id) } // 3 is Ctrl and Alt
        });
    }

    /// Start a light. The newest wins, but a chat never cuts off the battery.
    fn shine(&mut self, what: Use, pct: Option<u32>) {
        if what.power() || !self.light.as_ref().is_some_and(|l| l.what.power()) {
            self.light = Some(Light::new(what, pct));
        }
    }

    /// The pill and the glow of the notch, as the light on the edge has them on the PC.
    fn glow(&mut self, ui: &mut Ui, now: f64) {
        let Some((flare, words)) = self.light.as_mut().and_then(|l| l.arrived(now)) else { return };
        self.light = None;
        ui.flare = flare;
        if let Some((text, icon)) = words {
            ui.tell(text, icon, now);
        }
    }

    /// Mouse, wheel, hot keys and files dragged over the notch.
    fn input(&mut self, e: Event, ui: &mut Ui, now: f64) {
        match e {
            Event::Down(p, How { right, shift, twice }) => {
                let at = self.units(p);
                if !right && ui.point(at, shift, twice, false) {
                    self.marking = !twice;
                    return;
                }
                if let Some(v) = ui.drag_volume(at, !right) {
                    self.volume(v);
                } else if let Some((exe, v)) = ui.drag_app(at, !right) {
                    self.app_volume(exe, v);
                } else if let Some(b) = ui.click(at, right, &self.fonts) {
                    match b {
                        Btn::ShelfFile(f) if !right => self.pulled = Some((f, p)), // a click or a drag, he shows which
                        b => self.press(b),
                    }
                }
            }
            Event::Move(p) => {
                if self.marking {
                    ui.point(self.units(p), true, false, true);
                } else if ui.volume.is_some() {
                    if let Some(v) = ui.drag_volume(self.units(p), false) {
                        self.volume(v);
                    }
                } else if ui.app.is_some() {
                    if let Some((exe, v)) = ui.drag_app(self.units(p), false) {
                        self.app_volume(exe, v);
                    }
                } else if let Some((f, _)) = self.pulled.take_if(|(_, a)| (p.x - a.x).abs() + (p.y - a.y).abs() >= PULL)
                    && let Err(e) = self.panel.out(&f)
                {
                    eprintln!("drag out: {e}");
                    ui.tell("File not found", Icon::Warn, now);
                }
            }
            Event::Up => {
                self.marking = false;
                (ui.volume, ui.app) = (None, None);
                if let Some((f, _)) = self.pulled.take() {
                    self.press(Btn::Open(f.into()));
                }
            }
            Event::Wheel(by, side) => ui.turn(by as f32, side, now, &self.fonts),
            Event::Key(MIC) => self.act(Do::Mic),
            Event::Key(CAPTURE) => ui.capture(&self.fonts),
            Event::Key(_) if !ui.answers || self.feed.as_ref().is_some_and(|h| h.busy()) => {} // pressed for hands
            Event::Key(k) => {
                let word = if k == ALLOW { "allow" } else { "deny" };
                let first = ui.asked().filter(|a| a.questions.is_empty()).map(|a| Btn::Answer(a.id.clone(), word));
                if let Some(b) = first.and_then(|b| ui.press(b)) {
                    ui.relayout(&self.fonts);
                    self.press(b);
                }
            }
            Event::Drag(d) => {
                ui.hold(matches!(d, Drag::In), now, &self.fonts);
                if let Drag::Drop(files) = d {
                    match files.first().filter(|_| ui.prompt.is_some()) {
                        Some(f) => self.press(Btn::PromptFile(f.clone())),
                        None => self.press(Btn::Shelve(files)),
                    }
                }
            }
            Event::Tray | Event::Power(_) | Event::Moved | Event::Front => {}
        }
    }

    fn app_volume(&self, exe: String, v: f32) {
        if let Some(h) = &self.feed {
            h.live(|l| l.apps.iter_mut().filter(|a| a.exe == exe).for_each(|a| a.volume = v)); // as below
        }
        self.act(Do::App(exe, v));
    }

    fn volume(&self, v: f32) {
        if let Some(h) = &self.feed {
            h.live(|l| l.volume = Some(v)); // or the knob would jump back until Spotify answers
        }
        self.act(Do::Volume(v));
    }

    /// The buttons that are not only about what the card shows.
    fn press(&self, b: Btn) {
        match b {
            Btn::Song(p) => self.act(Do::Song(p)),
            Btn::Device(name) => self.act(Do::Output(name)),
            Btn::Awake(hours) => self.act(Do::Awake(hours)),
            Btn::HandsStop => {
                if let Some(hub) = self.feed.clone() {
                    // the pipe may take a moment, the window does not wait for it
                    std::thread::spawn(move || {
                        if !hands::stop() {
                            hub.say(Say::Toast(hands::OFF.into(), Icon::Warn));
                        }
                    });
                }
            }
            Btn::NextScreen => {
                let all: Vec<&str> = ["main"].into_iter().chain(self.screens.iter().map(|s| s.name.as_str())).collect();
                let i = all.iter().position(|n| *n == self.on).unwrap_or(0);
                self.job(Job::Press(Btn::Set(Change::Screen(all[(i + 1) % all.len()].into()))));
            }
            b => {
                // only when he turns it on
                if let (Btn::Set(Change::Flip("notes")), Some(f), true) = (&b, &self.feed, self.opt.owns)
                    && !f.look(|d| d.settings.notes)
                {
                    listen::ask(f);
                }
                self.job(Job::Press(b))
            }
        }
    }

    /// The menu of the icon. True when he picked Quit.
    fn menu(&self, ui: &mut Ui, now: f64) -> bool {
        let Some(pick) = self.tray.as_ref().and_then(|t| t.menu(&ui.model.data.settings, &self.screens)) else { return false };
        let set = |c| self.press(Btn::Set(c));
        match pick {
            Pick::Quit => return true,
            Pick::Screen(n) => set(Change::Screen(n)),
            Pick::Startup => set(Change::Startup),
            Pick::Confetti => ui.party.start(3, now),
            Pick::Light(u) => ui.preview = Some(u),
            Pick::Needs => ui.model.show_needs(),
            Pick::Sample => ui.model.pretend = Some(ui::sample()),
            Pick::Capture => ui.cap.open(),
            Pick::Normal => ui.model.pretend = None,
        }
        if let Some(h) = &self.feed {
            // the real facts again, with or without the made up chats on top
            ui.model.take(Arc::new(h.look(Clone::clone)));
            ui.relayout(&self.fonts);
        }
        false
    }

    fn set_visible(&mut self, on: bool) {
        if on != self.visible {
            self.visible = on;
            self.panel.show(on);
        }
    }
}
