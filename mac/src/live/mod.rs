//! What does not come from the notch files: tokens, Claude usage, weather, Gmail,
//! the song, the sound and the mic.
//! Each has its own thread that sleeps until there is a reason, and every network
//! call has a time limit.
pub mod audio;
mod awake;
pub mod battery;
mod checks;
mod clip;
pub mod focus;
mod health;
pub mod http;
pub mod letters;
pub mod listen;
pub mod mail;
pub mod pc;
pub mod song;
pub mod story;
#[cfg(test)]
mod tests;
pub mod tokens;
pub mod usage;
pub mod weather;

use crate::always::Rules;
use crate::capture::filing::Filed;
use crate::capture::inbox::Letter;
use crate::cards::Card;
use crate::center::{Keeper, Note};
use crate::clips::Clip;
use crate::focus::Timer;
use crate::hands::News;
use crate::talk::Heard;
use crate::data::Data;
use crate::data::chat::Story;
use crate::data::clock::unix;
use crate::data::files::Store;
use crate::sys::{Bell, Result};
use crate::ui::Icon;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Off, // no login in .env
    Trying,
    On,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub tokens: Option<Arc<tokens::Totals>>, // None hides the token strip
    pub story: Option<Arc<Story>>, // the chat whose row is open
    pub weather: Vec<weather::Now>,
    pub mails: Vec<mail::Alert>, // newest first
    pub mail: Link,
    pub song: Option<song::Song>, // None when Spotify is not open
    pub volume: Option<f32>,      // Spotify's own, as the card was last open
    pub sound: audio::Sound,
    pub apps: Vec<audio::App>, // other programs that make a sound, while the outputs are open
    pub awake: Option<f64>,    // the PC does not sleep until then
    pub center: Vec<Note>, // from the apps of his list, newest first
    pub blocked: bool,     // Windows does not let the notch read them
    pub clips: Vec<Clip>,  // what he copied, in memory only
    pub batteries: Vec<battery::Battery>,
    pub focus: Option<Timer>,
    pub pc: Option<pc::Pc>, // as the chats card was last open
    pub mic_muted: Option<bool>,      // None without a mic
    pub pressed: (u32, Option<bool>), // how often the mic key was used here, and what it did
}

/// What a button or a key asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Look(bool), // the song card opened or closed
    Pc(bool),   // the same for the chats card
    Song(song::Press),
    Volume(f32),
    Apps(bool), // the outputs opened or closed
    App(String, f32), // the volume of one program
    Awake(u64), // hours, 0 is off
    Output(&'static str), // a name from mine::OUTPUTS
    Mic,
}

/// What came of it, or a line that says why not.
type Answer<T> = std::result::Result<T, String>;

/// What the button thread answers, for the window to show.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Toast(String, Icon),
    Undo { id: String, text: String }, // a handoff left the card
    Item(String),                      // a tick or a move, "" when it failed
    Card(Answer<String>),              // for the Alt+Space card, done or why not
    Filed(Option<Filed>),              // the line that undo takes back
    Letters(Answer<Vec<Letter>>),
    Replied(u64, Answer<(String, Filed)>), // a task was made from this email
    Talk(u64, Heard),                  // which take, and what of it
    Prompt(String),                    // the script for the teleprompter
    Hands(News),
}

/// The newest facts from every thread, for the window to take.
pub struct Hub {
    now: Mutex<(Data, bool)>, // and whether the window has not seen them yet
    changed: Condvar,         // the weather cities or the PC health switch
    ready: Bell,
    nudge: Bell,              // a button changed something the file reader must look at
    opened: Bell,             // another chat's row is open
    chat: Mutex<Option<String>>, // which one
    bell: Bell,               // for the thread that reads the notifications
    center: Mutex<(Keeper, Vec<u32>)>, // and what it still has to take out of Windows
    said: Mutex<Vec<Say>>,
    always: Mutex<Rules>, // what he allowed for the rest of a chat
    busy: AtomicBool,     // hands runs an order, so the keys and the mouse are not ours
    to: OnceLock<(Sender<song::Msg>, Sender<audio::Msg>)>,
    pc: OnceLock<Sender<bool>>,
    awake: OnceLock<Sender<awake::Order>>,
}

impl Hub {
    pub fn new() -> Result<Arc<Hub>> {
        let (ready, nudge, opened, bell) = Default::default();
        let (now, changed, said) = (Mutex::default(), Condvar::new(), Mutex::default());
        let (chat, center) = (Mutex::default(), Mutex::default());
        Ok(Arc::new(Hub { now, changed, ready, nudge, opened, chat, bell, center, said, always: Mutex::default(), busy: AtomicBool::new(false), to: OnceLock::new(), pc: OnceLock::new(), awake: OnceLock::new() }))
    }

    /// The rules of "Always allow", in memory only.
    pub fn always(&self) -> MutexGuard<'_, Rules> {
        self.always.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Have the settings and the night jobs read again now.
    pub fn nudge(&self) {
        self.nudged().ring();
    }
    pub fn nudged(&self) -> Bell {
        self.nudge.clone()
    }

    /// The chat whose row is open now, its log is only read as long as it is.
    pub fn open(&self, chat: Option<String>) {
        *self.chat.lock().unwrap_or_else(|e| e.into_inner()) = chat;
        self.opened().ring();
    }
    fn open_chat(&self) -> Option<String> {
        self.chat.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn opened(&self) -> Bell {
        self.opened.clone()
    }

    /// Have the notifications read again now.
    pub fn ring(&self) {
        self.bell().ring();
    }
    fn bell(&self) -> Bell {
        self.bell.clone()
    }
    fn center(&self) -> MutexGuard<'_, (Keeper, Vec<u32>)> {
        self.center.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take these notifications away, here right now and in Windows a moment later.
    pub fn clear(&self, ids: &[u32]) {
        if ids.is_empty() {
            return;
        }
        let mut c = self.center();
        c.1.extend(ids);
        let left = c.0.clear(ids);
        self.live(|l| l.center = left);
        drop(c);
        self.ring();
    }

    /// A line for the card, from the button thread.
    pub fn say(&self, what: Say) {
        self.said.lock().unwrap_or_else(|e| e.into_inner()).push(what);
        self.ready().ring();
    }
    /// News from hands. Who asks `busy` knows it before the window does.
    pub fn hands(&self, n: News) {
        self.busy.store(n.runs(), Relaxed);
        self.say(Say::Hands(n));
    }
    /// While this is true the notch sends no keys.
    pub fn busy(&self) -> bool {
        self.busy.load(Relaxed)
    }
    pub fn said(&self) -> Vec<Say> {
        std::mem::take(&mut *self.said.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Set when there is something new to take.
    pub fn ready(&self) -> Bell {
        self.ready.clone()
    }

    fn lock(&self) -> MutexGuard<'_, (Data, bool)> {
        // a thread that crashed while holding it left whole facts behind
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tell(&self, mut g: MutexGuard<'_, (Data, bool)>) {
        g.1 = true;
        drop(g);
        self.ready().ring();
    }

    /// New facts from the files, the live ones stay.
    pub fn files(&self, d: &Data) {
        let mut g = self.lock();
        let mut live = std::mem::take(&mut g.0.live);
        if !d.settings.clips {
            live.clips.clear(); // switched off, so nothing of it stays
        }
        let (was, new) = (&g.0.settings, &d.settings);
        let moved = was.cities != new.cities || was.health != new.health;
        let apps = was.notes != new.notes || was.note_apps != new.note_apps;
        let stuck = live.awake.is_some() && !(new.keep_awake && new.cards.contains(&Card::Today));
        g.0 = Data { live, ..d.clone() };
        self.tell(g);
        if moved {
            self.changed.notify_all();
        }
        if apps {
            self.ring();
        }
        if stuck && let Some(t) = self.awake.get() {
            let _ = t.send(awake::Order::Until(0.0)); // its Off button is gone, so the PC may sleep again
        }
    }

    /// Change the live facts, the window wakes only when something is different.
    pub fn live(&self, change: impl FnOnce(&mut Live)) {
        let mut g = self.lock();
        let was = g.0.live.clone();
        change(&mut g.0.live);
        if g.0.live != was {
            self.tell(g);
        }
    }

    /// One thing out of the facts as they are now.
    pub fn look<T>(&self, what: impl FnOnce(&Data) -> T) -> T {
        what(&self.lock().0)
    }

    pub fn take(&self) -> Option<Arc<Data>> {
        let mut g = self.lock();
        std::mem::take(&mut g.1).then(|| Arc::new(g.0.clone()))
    }

    /// Hand it to the thread that can, the answer comes back as new facts.
    pub fn act(&self, what: Do) {
        let Some((song, audio)) = self.to.get() else { return };
        // they only fail when a thread crashed, then its facts just stay as they were
        let _ = match what {
            Do::Look(on) => song.send(song::Msg::Look(on)).is_ok() & audio.send(audio::Msg::Look(on)).is_ok(),
            Do::Pc(on) => self.pc.get().is_some_and(|t| t.send(on).is_ok()),
            Do::Song(p) => song.send(song::Msg::Press(p)).is_ok(),
            Do::Apps(on) => audio.send(audio::Msg::Apps(on)).is_ok(),
            Do::App(exe, v) => audio.send(audio::Msg::App(exe, v)).is_ok(),
            Do::Awake(hours) => self.awake.get().is_some_and(|t| t.send(awake::Order::Until(unix() + hours as f64 * 3600.0)).is_ok()),
            Do::Volume(v) => audio.send(audio::Msg::Volume(v)).is_ok(),
            Do::Output(name) => audio.send(audio::Msg::Pick(name)).is_ok(),
            Do::Mic => audio.send(audio::Msg::Mute).is_ok(),
        };
    }

    /// Sleeps for as long as PC health is off in Settings. True when it was off.
    fn wait_health(&self) -> bool {
        let mut g = self.lock();
        let off = !g.0.settings.health;
        while !g.0.settings.health {
            g = self.changed.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        off
    }

    /// The cities to show, and a wait that ends early when they change.
    fn cities(&self) -> Vec<weather::City> {
        self.lock().0.settings.cities.clone()
    }
    fn wait_cities(&self, had: &[weather::City], secs: u64) {
        let g = self.lock();
        let _ = self.changed.wait_timeout_while(g, Duration::from_secs(secs), |d| d.0.settings.cities == had);
    }
}

/// The song and the sound. `player` is part of the app id, `exe` its program.
pub fn controls(hub: &Arc<Hub>, player: &'static str, exe: &'static str) {
    let ((song, from_song), (sound, from_sound)) = (channel(), channel());
    if hub.to.set((song.clone(), sound.clone())).is_err() {
        return; // already running
    }
    let h = hub.clone();
    crate::threads::spawn("song", move || song::run(&h, from_song, song, player, exe));
    let h = hub.clone();
    crate::threads::spawn("sound", move || audio::run(&h, from_sound, sound, exe));
}

/// Start every thread. `app` is the Python notch folder, its .env has the Gmail login.
pub fn start(hub: &Arc<Hub>, store: &Store, app: PathBuf, brain: PathBuf) {
    controls(hub, "spotify", "spotify.exe");
    let (tell, orders) = channel();
    if hub.pc.set(tell).is_ok() {
        let h = hub.clone();
        crate::threads::spawn("pc", move || pc::run(&h, orders));
    }
    let (tell, orders) = channel();
    if hub.awake.set(tell.clone()).is_ok() {
        let h = hub.clone();
        crate::threads::spawn("awake", move || awake::run(&h, orders, tell));
    }
    let (h, s, b) = (hub.clone(), store.clone(), brain.clone());
    crate::threads::spawn("tokens", move || tokens::run(&h, &s, &b));
    let h = hub.clone();
    crate::threads::spawn("story", move || story::run(&h, &tokens::log_dirs()));
    let h = hub.clone();
    crate::threads::spawn("weather", move || weather::run(&h));
    let (h, s) = (hub.clone(), store.clone());
    crate::threads::spawn("mail", move || mail::run(&h, &s, &app, &brain));
    // only the notch that owns the folder asks for the usage, two would hit the limit.
    // A run that looks reads what the live notch wrote to session.json
    if store.write {
        let s = store.clone();
        crate::threads::spawn("usage", move || usage::run(&s));
        // the same for the notifications, what one clears is gone for both
        let h = hub.clone();
        crate::threads::spawn("notes", move || listen::run(&h));
        let h = hub.clone();
        crate::threads::spawn("clips", move || clip::run(&h));
        let h = hub.clone();
        crate::threads::spawn("battery", move || battery::run(&h));
        let h = hub.clone();
        crate::threads::spawn("health", move || health::run(&h));
    }
}
