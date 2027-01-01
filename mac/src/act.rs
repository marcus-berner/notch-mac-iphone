//! What the buttons do, on a thread of their own, so a slow disk or a slow program
//! never holds up the notch. A run that only looks refuses every change and says so.
use crate::apps;
use crate::capture::filing::{Book, take_back};
use crate::capture::{Order, sort};
use crate::cards::{Btn, Card, Change, Tap, Todo, order};
use crate::center::Gone;
use crate::clips::{self, What};
use crate::data::areas::Config;
use crate::data::clock::{Date, Local, unix};
use crate::data::files::{self, Read, Store, s};
use crate::data::reminders::{Act, Notes, item_area};
use crate::data::{OFF, Places, claude, handoffs, shelf, week, words};
use crate::focus::{self, Timer};
use crate::glow::SWITCHES;
use crate::grabtext;
use crate::live::{self, Hub, Say, letters, story, tokens, weather};
use crate::prompter;
use crate::reply::{self, Pc, Went};
use crate::shell;
use crate::ui::Icon;
use serde_json::{Value, json};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

const LOOK_ONLY: &str = "Look only until the switch";
const KEPT: &str = "You would lose what you copied, copy a text first";
const OUTLOOK: &str = "Microsoft Outlook";

/// What this run may change. The files of the notch are in `Store`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct May {
    pub brain: bool,
    pub settings: bool,
    pub mail: bool,    // archive his email
    pub windows: bool, // the start up entry and what reaches into other apps, only the one real notch
}

pub enum Job {
    Press(Btn),
    Ring { sound: bool, buzz: bool },
    Partied(u64),
}

struct Hands {
    hub: Arc<Hub>,
    store: Store,
    cfg: Config,
    notes: Notes,
    app: PathBuf,
    may: May,
    book: Arc<Book>,
    later: Sender<Job>, // to this same thread
    mail: Option<Sender<letters::Ask>>, // once he opened the inbox
}

/// The thread behind the buttons.
pub fn start(hub: &Arc<Hub>, at: &Places, book: Arc<Book>) -> Sender<Job> {
    let (tx, rx) = channel();
    let mut notes = Notes::new(&at.cfg, &at.brain, at.store.at("reminders_hidden.json"));
    notes.write = at.may.brain;
    let mut h = Hands {
        hub: hub.clone(),
        store: at.store.clone(),
        cfg: at.cfg.clone(),
        notes,
        app: at.app.clone(),
        may: at.may,
        book,
        later: tx.clone(),
        mail: None,
    };
    crate::threads::spawn("buttons", move || {
        for job in rx {
            match job {
                Job::Press(b) => h.press(b),
                Job::Ring { sound, buzz } => h.ring(sound, buzz),
                Job::Partied(b) => {
                    let _ = h.partied(b);
                }
            }
        }
    });
    tx
}

/// Runs on when the thread should not wait for it.
fn aside(what: impl FnOnce() + Send + 'static) {
    crate::threads::spawn("aside", what);
}

/// In the app it came from, whatever the switch for new chats says.
fn open_chat(store: &Store, id: &str) {
    if !id.is_empty() {
        let thread = claude::t3_thread(store, id);
        let environment = thread.as_ref().map_or_else(String::new, |_| t3_environment());
        let _ = shell::open(&apps::chat(id, thread.as_deref(), &environment));
    }
}

/// Read at each click, T3 owns it. Empty when it is not there.
fn t3_environment() -> String {
    std::fs::read_to_string(crate::sys::home().join(".t3/userdata/environment-id")).unwrap_or_default()
}

impl Hands {
    fn toast(&self, text: impl Into<String>, icon: Icon) {
        self.hub.say(Say::Toast(text.into(), icon));
    }

    /// Which app a new chat starts in, true is T3.
    fn t3(&self) -> bool {
        self.hub.look(|d| d.settings.t3_default)
    }

    fn new_chat(&self, prompt: &str) -> bool {
        shell::open(&apps::new_chat(self.t3(), prompt)).is_ok()
    }

    /// Tells him when something did not work.
    fn tried(&self, r: io::Result<()>, what: &str) -> bool {
        match r {
            Ok(()) => return true,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && !self.store.write => {
                self.toast(LOOK_ONLY, Icon::Warn);
            }
            Err(e) => {
                eprintln!("{what}: {e}");
                self.toast(format!("Could not {what}"), Icon::Warn);
            }
        }
        false
    }

    /// Onto the teleprompter. It only reads, so every run may.
    fn script(&self, text: String) {
        if text.chars().nth(prompter::MOST).is_some() {
            self.toast("Very long, the end is cut off", Icon::Warn);
        }
        self.hub.say(Say::Prompt(text));
    }

    fn press(&mut self, b: Btn) {
        let today = Local::now().date();
        match b {
            Btn::PromptFile(p) => match prompter::read(p.as_ref()) {
                Ok(text) => self.script(text),
                Err(why) => self.toast(why, Icon::Warn),
            },
            Btn::Spotify => drop(shell::open("spotify:")),
            Btn::Copy(id) => self.blurb(&id, false),
            Btn::Start(id) => self.blurb(&id, true),
            Btn::Undo(id) => drop(self.tried(handoffs::undo(&self.store, &id), "put it back")),
            Btn::PasteBack => match handoffs::paste_back(&self.store, &self.cfg, &shell::pasted()) {
                Ok(m) if m.is_empty() => self.toast("Clipboard is not a handoff", Icon::Warn),
                Ok(m) => self.toast(m, Icon::Ok),
                Err(e) => drop(self.tried(Err(e), "paste it back")),
            },
            Btn::NewChat(p) => {
                if !self.new_chat(&p) {
                    self.toast(format!("{} did not open", apps::name(self.t3())), Icon::Warn);
                }
            }
            Btn::Open(p) => {
                if shell::open(&p.to_string_lossy()).is_err() {
                    self.toast("File not found", Icon::Warn);
                }
            }
            Btn::Todo(Todo::Start, i) => {
                let area = item_area(&i, &self.cfg);
                let script = self.app.join("hooks").join("reminder_done.py").to_string_lossy().replace('\\', "/");
                let prompt = self.notes.starter_prompt(&i, area, &script);
                let ok = shell::copy(&prompt) && self.new_chat(&prompt);
                let on = if area.is_empty() { String::new() } else { format!(" on {area}") };
                let said = if ok { format!("Prompt copied, chat opening{on}") } else { "Prompt failed, try again".into() };
                self.hub.say(Say::Item(said));
            }
            Btn::Todo(..) | Btn::UndoTodo if !self.notes.write => self.toast(LOOK_ONLY, Icon::Warn),
            Btn::Todo(what, i) => {
                let what = if what == Todo::Tick { Act::Tick } else { Act::Snooze };
                let said = self.notes.act(what, &i, today);
                self.hub.say(Say::Item(said));
            }
            Btn::UndoTodo => {
                let said = self.notes.undo(today);
                self.hub.say(Say::Item(said));
            }
            Btn::Shelve(paths) => {
                let mut items = shelf::load(&self.store.at("shelf.json"));
                let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
                let said = shelf::add(&mut items, &paths, unix());
                if self.tried(shelf::save(&self.store, &items), "save the shelf") {
                    let bad = said.contains("full") || said.contains("fit");
                    self.toast(said, if bad { Icon::Warn } else { Icon::Ok });
                }
            }
            Btn::Unshelve(p) => {
                let mut items = shelf::load(&self.store.at("shelf.json"));
                shelf::remove(&mut items, &p);
                self.tried(shelf::save(&self.store, &items), "save the shelf");
            }
            Btn::Set(Change::Startup) if !self.may.windows => self.toast(LOOK_ONLY, Icon::Warn),
            Btn::Set(Change::Startup) => {
                let r = startup(!shell::startup_link().exists());
                self.tried(r, "change the start up entry");
                self.hub.nudge();
            }
            Btn::Set(c) => {
                if let Err(e) = self.set(&c, today) {
                    self.toast(e, Icon::Warn);
                }
            }
            Btn::Order(o) => self.order(*o, today),
            Btn::Chat(id) => open_chat(&self.store, &id),
            Btn::Compact(id) => {
                let (hub, store) = (self.hub.clone(), self.store.clone());
                aside(move || {
                    if !compact(&store, &id, &hub) {
                        hub.say(Say::Toast("Not done, you would lose your copy".into(), Icon::Warn));
                    }
                });
            }
            Btn::Answer(id, choice) => {
                let ask = self.hub.look(|d| d.asks.iter().find(|a| a.id == id).cloned());
                let Some(a) = ask else { return };
                self.tried(claude::answer(&self.store, &a, choice), "answer");
                if choice == "vscode" {
                    open_chat(&self.store, &a.sid);
                }
            }
            Btn::Always(id) => {
                let ask = self.hub.look(|d| d.asks.iter().find(|a| a.id == id).cloned().map(|a| (a, d.settings.always_allow)));
                let Some((a, on)) = ask else { return };
                if on && self.store.write {
                    self.hub.always().add(&a); // refuses what may never be covered
                }
                self.tried(claude::answer(&self.store, &a, "allow"), "answer");
            }
            Btn::Answers(id, said) => {
                let ask = self.hub.look(|d| d.asks.iter().find(|a| a.id == id).cloned());
                if let Some(a) = ask {
                    self.tried(claude::answers(&self.store, &a, &said), "answer");
                }
            }
            Btn::OpenMail(id) => {
                if shell::open_app(OUTLOOK).is_err() {
                    let _ = shell::open_app("Mail");
                }
                self.dismiss(&id);
            }
            Btn::Dismiss(id) => self.dismiss(&id),
            Btn::Clear(gone) => self.clear(&gone),
            Btn::OpenApp(id, gone) => {
                if shell::open_app(&id).is_err() {
                    return self.toast("The app did not open", Icon::Warn);
                }
                self.clear(&gone);
            }
            Btn::Clip(Tap::Copy, id) => match self.copy_again(id) {
                true => self.toast("Copied", Icon::Ok),
                false => self.toast("Did not work, try again", Icon::Warn),
            },
            Btn::Clip(Tap::Pin, id) => self.hub.live(|l| clips::pin(&mut l.clips, id)),
            Btn::Clip(Tap::Drop, id) => self.hub.live(|l| l.clips.retain(|c| c.id != id)),
            Btn::NoClips => self.hub.live(|l| l.clips.retain(|c| c.pinned)),
            // the card or the window does the others
            _ => {}
        }
    }

    /// The text for a phrase, typed or else what he copied and whether that is private.
    /// Only a typed "=" with nothing after it forgets one.
    fn snippet(&self, phrase: &str, typed: Option<String>, copied: impl FnOnce() -> (bool, String)) -> std::result::Result<String, String> {
        let text = match typed {
            Some(t) => t,
            None => match copied() {
                (true, _) => return Err("Not saved, that copy is marked private".into()),
                (_, t) if t.trim().is_empty() => return Err("Not saved, copy a text first".into()),
                (_, t) => t,
            },
        };
        words::add_snippet(&self.store, phrase, &text).map_err(|e| format!("Not saved, {e}"))
    }

    /// Off the notification center, and out of the list behind it.
    fn clear(&self, gone: &[Gone]) {
        let mut ids = vec![];
        for g in gone {
            match g {
                Gone::Note(id) => ids.push(*id),
                Gone::Mail(id) => self.dismiss(id),
                Gone::Chat(_) => {} // the window did that
            }
        }
        self.hub.clear(&ids);
    }

    /// Something from the list, back on the clipboard the way it was.
    fn copy_again(&self, id: u64) -> bool {
        match self.hub.look(|d| d.live.clips.iter().find(|c| c.id == id).map(|c| c.what.clone())) {
            Some(What::Text(t)) => shell::copy(&t),
            Some(What::Picture(p)) => shell::put(&[(shell::DIB, &p.dib)]),
            None => false,
        }
    }

    fn dismiss(&self, id: &str) {
        self.hub.live(|l| l.mails.retain(|m| m.id != id));
    }

    /// Copy a handoff whole, or start a chat with it. Then it leaves the card.
    fn blurb(&self, id: &str, start: bool) {
        let Some(b) = self.hub.look(|d| d.handoffs.iter().find(|h| h.id == id).cloned()) else { return };
        if !shell::copy(&b.text) || (start && !self.new_chat(&b.text)) {
            return self.toast("Did not work, try again", Icon::Warn); // it stays on the card
        }
        let word = if start { "Started" } else { "Copied" };
        if !self.store.write {
            return self.toast(format!("{word}, stays here until the switch"), Icon::Ok);
        }
        if self.tried(handoffs::take(&self.store, id), "take it off the card") {
            let text = format!("{word} {}, {}", self.cfg.name_of(&b.area), b.title);
            self.hub.say(Say::Undo { id: id.into(), text });
        }
    }

    fn ring(&self, sound: bool, buzz: bool) {
        if sound {
            shell::chime();
        }
        // the Logi plugin watches this file and buzzes the mouse
        if buzz && self.store.write {
            let _ = files::save(&self.store.at("buzz.signal"), unix().to_string().as_bytes());
        }
    }

    fn partied(&self, b: u64) -> io::Result<()> {
        self.store.may_write()?;
        files::save(&self.store.at("confetti.json"), json!({"b": b, "at": unix()}).to_string().as_bytes())
    }

    /// What he asked for on the Alt+Space card or in the inbox.
    fn order(&mut self, o: Order, today: Date) {
        let no = |on: bool| if on { Ok(()) } else { Err(LOOK_ONLY.to_string()) };
        let book = self.book.clone();
        let said = match o {
            Order::File(p) => no(self.may.brain).and_then(|()| book.file(&p, today)).map(|(said, f)| {
                self.hub.say(Say::Filed(Some(f)));
                said
            }),
            Order::Sort(raw, area) => no(self.may.brain).map(|()| {
                let later = self.later.clone();
                aside(move || {
                    let mut p = sort::sort(&raw, &book, today, sort::haiku);
                    if area.is_some() {
                        p.area = area; // he picked it with Tab, that wins
                    }
                    let _ = later.send(Job::Press(order(Order::Sorted(p))));
                });
                "Got it, sorting".into()
            }),
            Order::Sorted(p) => {
                match no(self.may.brain).and_then(|()| book.file(&p, today)) {
                    Ok((said, f)) => {
                        self.hub.say(Say::Filed(Some(f)));
                        self.hub.say(Say::Item(said));
                    }
                    Err(e) => {
                        eprintln!("a sorted line was not filed: {e}");
                        self.toast(e, Icon::Warn);
                    }
                }
                return;
            }
            Order::Countdown(label, day) => {
                self.set(&Change::Countdown(label.clone(), day), today).map(|()| format!("Countdown added, {label}"))
            }
            Order::City(name, slot) => no(self.may.settings).and_then(|()| match weather::find(&name) {
                Err(_) => Err("No answer from the weather site".into()),
                Ok(None) => Err("Could not find that city".into()),
                Ok(Some(c)) => {
                    let said = format!("Weather city set to {}", c.name);
                    self.set(&Change::City(slot, c), today).map(|()| said)
                }
            }),
            Order::Word(word, heard) => no(self.store.write)
                .and_then(|()| words::add(&self.store, &word, &heard).map_err(|e| format!("Could not save it, {e}"))),
            Order::Snippet(phrase, text) => no(self.store.write).and_then(|()| self.snippet(&phrase, text, shell::copied)),
            Order::TakeBack(f) => no(self.may.brain).and_then(|()| match take_back(&f) {
                Ok(true) => {
                    self.hub.say(Say::Filed(None));
                    Ok("Took it back".into())
                }
                Ok(false) => Err("That line changed since, open the file to fix it".into()),
                Err(e) => Err(format!("Could not take it back, {e}")),
            }),
            Order::Line(path, n) => {
                let path = shell::quote(&path.to_string_lossy().replace('\\', "/")).replace("%3A", ":");
                if shell::open(&format!("vscode://file/{}:{n}", path.trim_start_matches('/'))).is_err() {
                    self.toast("VS Code did not open", Icon::Warn);
                }
                return;
            }
            Order::Grab if !self.may.windows => return self.toast(LOOK_ONLY, Icon::Warn),
            // it darkens the screen hands is working on, and takes Esc
            Order::Grab if self.hub.busy() => return self.toast("Hands is working, try after", Icon::Warn),
            Order::Grab => return grabtext::start(self.hub.clone()),
            Order::Prompt => return self.script(shell::pasted()),
            Order::Chat(..) if !self.may.windows => Err(LOOK_ONLY.into()),
            Order::Chat(id, text) => {
                let (hub, store) = (self.hub.clone(), self.store.clone());
                return aside(move || {
                    let open = hub.look(|d| d.terminals.iter().map(|t| t.id.clone()).filter(|t| *t != id).collect::<Vec<_>>());
                    let name = |id: &str| story::title(&tokens::log_dirs(), id);
                    let others: Vec<_> = open.iter().map(|o| name(o)).collect();
                    let by_hand = claude::t3_thread(&store, &id).is_some(); // never pasted into T3
                    let show = || {
                        hub.say(Say::Card(Ok("Opening the chat".into()))); // the card lets go of the keyboard
                        open_chat(&store, &id);
                    };
                    hub.say(match reply::put(&mut Pc(show, &hub), &text, &name(&id), &others, by_hand) {
                        Went::Pasted => Say::Toast("Pasted, check the box, then Enter".into(), Icon::Ok),
                        Went::Copied => Say::Toast("Copied, paste it in the chat".into(), Icon::Warn),
                        Went::Lost => Say::Card(Err("The clipboard is busy, try again".into())),
                        Went::Kept => Say::Card(Err(KEPT.into())),
                    });
                });
            }
            Order::Link(url) => {
                if shell::open(&url).is_err() {
                    self.toast("The browser did not open", Icon::Warn);
                }
                return;
            }
            Order::Focus(focus::Ask::Start(mins)) => {
                live::focus::start(&self.hub, Timer::new(mins, unix()));
                Ok(format!("Focus, {mins} min"))
            }
            Order::Focus(focus::Ask::Stop) => {
                if live::focus::stop(&self.hub) { Ok("Focus stopped".into()) } else { Err("No focus timer is running".into()) }
            }
            Order::Clip(id) => if self.copy_again(id) { Ok("Copied".into()) } else { Err("Did not work, try again".into()) },
            Order::Mail => return self.post(letters::Ask::Load),
            Order::Move(id, back) => {
                if self.may.mail {
                    self.post(letters::Ask::Move(id, back));
                }
                return;
            }
            Order::Reply(id, p) => {
                let done = no(self.may.brain).and_then(|()| book.file(&p, today));
                self.hub.say(Say::Replied(id, done));
                return;
            }
            Order::Unreply(id, f) => {
                if self.may.brain && !take_back(&f).is_ok_and(|done| done) {
                    self.toast("The task changed since, it is still there", Icon::Warn);
                }
                return self.order(Order::Move(id, true), today);
            }
        };
        self.hub.say(Say::Card(said));
    }

    fn post(&mut self, what: letters::Ask) {
        let (hub, app) = (&self.hub, &self.app);
        let to = self.mail.get_or_insert_with(|| letters::start(hub.clone(), app.clone()));
        if to.send(what).is_err() {
            self.mail = None; // that thread crashed, the next try starts a new one
            self.hub.say(Say::Letters(Err("Gmail did not answer, try again".into())));
        }
    }

    /// Change one setting in config.json, everything else in it stays.
    fn set(&self, c: &Change, today: Date) -> Result<(), String> {
        if !self.may.settings {
            return Err(LOOK_ONLY.into());
        }
        let path = self.app.join("config.json");
        let mut raw = match files::read(&path) {
            Read::Json(v) if v.is_object() => v,
            Read::Missing => json!({}),
            _ => return Err("Settings file is busy, try again".into()),
        };
        change(&mut raw, c, today);
        let text = serde_json::to_string_pretty(&raw).unwrap_or_default();
        files::save(&path, text.as_bytes()).map_err(|e| {
            eprintln!("save the setting: {e}");
            "Could not save the setting".to_string()
        })?;
        self.hub.nudge();
        // a test when he turns one on
        match c {
            Change::Flip("alert_sound") if raw["alert_sound"] == true => self.ring(true, false),
            Change::Flip("alert_buzz") if raw["alert_buzz"] == true => self.ring(false, true),
            _ => {}
        }
        Ok(())
    }
}

/// One change, on the json of config.json.
pub fn change(raw: &mut Value, c: &Change, today: Date) {
    match c {
        Change::Theme(t) => raw["theme"] = json!(t),
        Change::Flip(k) => {
            let on = raw.get(*k).and_then(Value::as_bool).unwrap_or_else(|| {
                // most are on until he turns them off
                SWITCHES.iter().find(|s| s.0 == *k).map_or(!OFF.contains(k), |s| s.2)
            });
            raw[*k] = json!(!on);
        }
        Change::HideAfter => {
            let cur = raw.get("hide_after").and_then(Value::as_f64).unwrap_or(10.0);
            raw["hide_after"] = json!([5, 10, 20, 30, 60].into_iter().find(|s| *s as f64 > cur).unwrap_or(5));
            raw["auto_hide"] = json!(true);
        }
        Change::Page(p) => {
            let on = raw.get("faces").and_then(Value::as_array);
            let has = |c: Card| on.is_none_or(|l| l.iter().any(|v| v == c.key()));
            let new: Vec<_> = Card::PAGES.into_iter().filter(|c| has(*c) != (c == p)).map(Card::key).collect();
            raw["faces"] = json!(new);
        }
        Change::NoCountdown(label, day) => {
            let list = raw.get("countdowns").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut gone = false;
            let keep = |v: &Value| -> bool {
                let hit = !gone && s(v, "label") == label && s(v, "date") == day;
                gone |= hit;
                !hit && s(v, "date") >= today.iso().as_str()
            };
            raw["countdowns"] = list.into_iter().filter(keep).collect();
        }
        Change::Countdown(label, day) => {
            let list = raw.get("countdowns").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut list: Vec<Value> = list.into_iter().filter(|v| s(v, "date") >= today.iso().as_str()).collect();
            list.push(json!({"label": label, "date": day.iso()}));
            list.sort_by(|a, b| s(a, "date").cmp(s(b, "date")));
            raw["countdowns"] = list.into();
        }
        Change::City(slot, c) => {
            let mut all = weather::cities(raw.get("cities"));
            let i = (*slot).min(all.len() - 1);
            all[i] = c.clone();
            raw["cities"] = all.iter().map(|c| json!([c.name, c.lat, c.lon])).collect();
        }
        Change::Screen(n) => raw["screen"] = json!(n),
        Change::Startup => {}
    }
}

/// The entry that starts it with the Mac. Off takes only that file away.
fn startup(on: bool) -> io::Result<()> {
    let link = shell::startup_link();
    if on {
        return shell::shortcut(&link, &std::env::current_exe()?, "--own");
    }
    // moved, not thrown away, so it can be put back
    let kept = link.file_name().map(|n| std::env::temp_dir().join(n)).unwrap_or_default();
    std::fs::rename(&link, kept)
}

/// The Claude link ignores a prompt for a chat that is already open, so go to the
/// chat and paste /compact in its box. He presses Enter. When something else is in
/// front it stays on the clipboard for him, always so for a T3 chat. False when that
/// could not be put back.
fn compact(store: &Store, id: &str, hub: &Hub) -> bool {
    let Some(old) = shell::keep() else { return false };
    if !shell::copy_quiet("/compact") {
        return true;
    }
    open_chat(store, id);
    if claude::t3_thread(store, id).is_some() {
        hub.say(Say::Toast("Copied, paste it in the chat".into(), Icon::Warn));
        return true;
    }
    std::thread::sleep(Duration::from_millis(900));
    if week::front_window().0 != "code.exe" {
        return true;
    }
    if !shell::paste(hub) {
        return true;
    }
    std::thread::sleep(Duration::from_millis(1500));
    if shell::pasted() == "/compact" {
        shell::put_back(&old);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(mut raw: Value, c: Change) -> Value {
        change(&mut raw, &c, Date::parse("2026-12-27").unwrap());
        raw
    }

    #[test]
    fn one_setting_changes_and_the_rest_stays() {
        let v = after(json!({"theme": "dark", "own": [1, 2]}), Change::Theme("auto"));
        assert_eq!(v, json!({"theme": "auto", "own": [1, 2]}));
        assert_eq!(after(json!({}), Change::Flip("paste")), json!({"paste": false}));
        assert_eq!(after(json!({}), Change::Flip("dictate_anywhere")), json!({"dictate_anywhere": true}));
        assert_eq!(after(json!({"glass": false}), Change::Flip("glass")), json!({"glass": true}));
        assert_eq!(after(json!({}), Change::Flip("light_plug")), json!({"light_plug": false}));
        assert_eq!(after(json!({}), Change::Flip("light_done")), json!({"light_done": true}));
        assert_eq!(after(json!({}), Change::Flip("t3_default")), json!({"t3_default": true}));
    }

    #[test]
    fn hide_after_steps_round_and_turns_hiding_on() {
        for (from, to) in [(5, 10), (10, 20), (30, 60), (60, 5), (7, 10)] {
            let v = after(json!({"hide_after": from, "auto_hide": false}), Change::HideAfter);
            assert_eq!(v, json!({"hide_after": to, "auto_hide": true}));
        }
    }

    #[test]
    fn cards_keep_their_order_and_the_last_one_can_go() {
        assert_eq!(after(json!({}), Change::Page(Card::Week))["faces"], json!(["hand", "rem", "today", "shelf"]));
        assert_eq!(after(json!({"faces": ["shelf"]}), Change::Page(Card::Hand))["faces"], json!(["hand", "shelf"]));
        assert_eq!(after(json!({"faces": ["hand"]}), Change::Page(Card::Hand))["faces"], json!([]));
        assert_eq!(after(json!({"faces": []}), Change::Page(Card::Hand))["faces"], json!(["hand"]));
    }

    #[test]
    fn a_countdown_goes_alone_and_past_ones_with_it() {
        let c = |l: &str, d: &str| json!({"label": l, "date": d});
        let raw = json!({"countdowns": [c("Old", "2026-12-01"), c("Trip", "2027-01-05"), c("Trip", "2027-01-05"), c("Test", "2027-02-01")]});
        let v = after(raw, Change::NoCountdown("Trip".into(), "2027-01-05".into()));
        assert_eq!(v["countdowns"], json!([c("Trip", "2027-01-05"), c("Test", "2027-02-01")]));
    }

    fn hands(name: &str, write: bool, may: May) -> (Hands, PathBuf) {
        let dir = std::env::temp_dir().join("notch_rs_tests").join(format!("{name}-{}-{}", std::process::id(), unix()));
        for d in ["brain", "app", "handoffs/used"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let put = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        put("brain/Tasks.md", "- [ ] Draft the slides (ai, due Sun Dec 27)\n");
        put("app/config.json", r#"{"theme": "dark"}"#);
        put("handoffs/used/a.json", r#"{"area": "ai", "text": "x"}"#);
        let store = Store { dir: dir.clone(), write };
        let cfg = Config::from(json!({"areas": {"ai": {}}}));
        let mut notes = Notes::new(&cfg, &dir.join("brain"), dir.join("reminders_hidden.json"));
        notes.write = may.brain;
        let book = Arc::new(Book::new(&cfg, &dir.join("brain")));
        (Hands { hub: Hub::new().unwrap(), store, cfg, notes, app: dir.join("app"), may, book, later: channel().0, mail: None }, dir)
    }

    fn all_files(d: &std::path::Path) -> Vec<(PathBuf, Vec<u8>)> {
        let list = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path());
        let mut v: Vec<_> = list.flat_map(|p| if p.is_dir() { all_files(&p) } else { vec![(p.clone(), std::fs::read(p).unwrap())] }).collect();
        v.sort();
        v
    }

    fn changes(h: &Hands) -> Vec<Btn> {
        let task = h.notes.read(Date::parse("2026-12-27").unwrap()).unwrap().tasks.remove(0);
        vec![
            Btn::Undo("a".into()),
            Btn::Shelve(vec![r"C:\none\a.txt".into()]),
            Btn::Set(Change::Theme("light")),
            Btn::Todo(Todo::Tick, Box::new(task)),
        ]
    }

    #[test]
    fn a_run_that_only_looks_says_so_and_changes_nothing() {
        let (mut h, dir) = hands("look", false, May::default());
        let before = all_files(&dir);
        let mut list = changes(&h);
        list.push(order(Order::Grab)); // the screen stays as it is
        list.extend([Btn::UndoTodo, Btn::Unshelve("x".into()), Btn::Set(Change::Startup)]);
        for b in list {
            h.press(b.clone());
            assert_eq!(h.hub.said(), [Say::Toast(LOOK_ONLY.into(), Icon::Warn)], "{b:?}");
        }
        h.press(order(Order::Chat("a".into(), "go on".into()))); // no window, clipboard or key is touched
        assert_eq!(answer(&h), Err(LOOK_ONLY.into()));
        h.ring(false, true);
        assert!(h.partied(3).is_err());
        assert_eq!(all_files(&dir), before);
    }

    fn answer(h: &Hands) -> std::result::Result<String, String> {
        let said = h.hub.said().into_iter().find_map(|s| if let Say::Card(a) = s { Some(a) } else { None });
        said.expect("an answer for the card")
    }

    #[test]
    fn the_capture_card_writes_only_when_it_may() {
        let task = || crate::capture::parse::Plan { kind: crate::capture::parse::Kind::Task, text: "Buy milk".into(), area: Some("ai".into()), ..Default::default() };
        let day = Date::parse("2027-01-05").unwrap();
        let all = || {
            let f = crate::capture::filing::Filed { path: "x".into(), line: "x".into() };
            vec![Order::File(task()), Order::Sort("x".into(), None), Order::Countdown("Trip".into(), day), Order::City("x".into(), 1), Order::Word("Boombox".into(), "boombox".into()), Order::Snippet("bye now".into(), Some("x".into())), Order::TakeBack(f)]
        };
        let (mut h, dir) = hands("order-look", false, May::default());
        let before = all_files(&dir);
        for o in all() {
            h.press(order(o.clone()));
            assert_eq!(answer(&h), Err(LOOK_ONLY.into()), "{o:?}");
        }
        h.press(order(Order::Reply(7, task())));
        assert_eq!(h.hub.said(), [Say::Replied(7, Err(LOOK_ONLY.into()))]);
        h.press(order(Order::Move(7, false)));
        assert!(h.mail.is_none(), "his mail stays as it is");
        assert_eq!(all_files(&dir), before);

        let (mut h, dir) = hands("order-may", true, May { brain: true, settings: true, ..May::default() });
        let text = |f: &str| files::text(&dir.join(f));
        h.press(order(Order::File(task())));
        let said = h.hub.said();
        let Some(Say::Filed(Some(f))) = said.first().cloned() else { panic!("{said:?}") };
        assert!(said.contains(&Say::Card(Ok("Filed to Tasks, AI".into()))) && text("brain/Tasks.md").contains("Buy milk (ai, source"));
        h.press(order(Order::TakeBack(f.clone())));
        assert!(h.hub.said().contains(&Say::Filed(None)) && !text("brain/Tasks.md").contains("Buy milk"));
        h.press(order(Order::TakeBack(f)));
        assert!(answer(&h).unwrap_err().contains("changed since"));
        h.press(order(Order::Countdown("Trip".into(), day)));
        assert_eq!(answer(&h), Ok("Countdown added, Trip".into()));
        h.press(order(Order::Word("Boombox".into(), "boombocks".into())));
        assert_eq!(answer(&h), Ok("Dictation will spell Boombox, not boombocks".into()));
        h.press(order(Order::Snippet("sign off".into(), Some("Best,\nSam".into()))));
        assert_eq!(answer(&h), Ok("Say sign off alone to paste it".into()));
        assert!(text("app/config.json").contains("2027-01-05") && text("app/config.json").contains("\"dark\""));
        assert!(text("words.json").contains("\"boombocks\": \"Boombox\""));
        // a sorted line that cannot be filed says so
        std::fs::write(dir.join("brain/Tasks.md"), b"\xff").unwrap();
        h.press(order(Order::Sorted(task())));
        assert!(matches!(&h.hub.said()[..], [Say::Toast(t, Icon::Warn)] if t.starts_with("Could not file it")));
    }

    /// A picture, files or a busy clipboard give no text. His clipboard is not read here.
    #[test]
    fn a_snippet_is_only_forgotten_on_purpose() {
        let (h, dir) = hands("snippet", true, May::default());
        let copy = |private: bool, t: &str| h.snippet("sign off", None, || (private, t.into()));
        assert_eq!(copy(false, "Best,\nSam"), Ok("Say sign off alone to paste it".into()));
        let before = files::text(&dir.join("words.json"));
        for nothing in ["", " \n"] {
            assert_eq!(copy(false, nothing), Err("Not saved, copy a text first".into()));
        }
        assert_eq!(files::text(&dir.join("words.json")), before);
        let typed = |t: &str| h.snippet("sign off", Some(t.into()), || panic!("he typed it, so nothing is read"));
        assert_eq!(typed("Thanks"), Ok("Say sign off alone to paste it".into()));
        assert_eq!(typed(""), Ok("Forgot sign off".into()));
    }

    #[test]
    fn a_private_copy_is_never_a_snippet() {
        let (h, dir) = hands("snippet-private", true, May::default());
        for t in ["hunter2", ""] {
            assert_eq!(h.snippet("sign off", None, || (true, t.into())), Err("Not saved, that copy is marked private".into()));
        }
        assert!(!dir.join("words.json").exists());
    }

    #[test]
    fn countdowns_are_sorted_and_a_city_takes_its_place() {
        let c = |l: &str, d: &str| json!({"label": l, "date": d});
        let raw = json!({"countdowns": [c("Old", "2026-12-01"), c("Late", "2027-05-01")]});
        let v = after(raw, Change::Countdown("Soon".into(), Date::parse("2027-01-02").unwrap()));
        assert_eq!(v["countdowns"], json!([c("Soon", "2027-01-02"), c("Late", "2027-05-01")]));
        let van = || weather::City { name: "Vancouver".into(), lat: 49.2497, lon: -123.1193 };
        let v = after(json!({}), Change::City(1, van()));
        assert_eq!(v["cities"], json!([["Toronto", 43.6532, -79.3832], ["Vancouver", 49.2497, -123.1193]]));
        assert_eq!(after(v, Change::City(9, van()))["cities"][1][0], "Vancouver");
    }

    #[test]
    fn a_run_that_may_changes_only_its_own_copy() {
        let (mut h, dir) = hands("may", true, May { brain: true, settings: true, ..May::default() });
        for b in changes(&h) {
            h.press(b);
        }
        h.ring(false, true);
        h.partied(3).unwrap();
        let text = |f: &str| files::text(&dir.join(f));
        assert!(dir.join("handoffs/a.json").exists() && dir.join("buzz.signal").exists());
        assert!(text("shelf.json").contains("a.txt") && text("confetti.json").contains("\"b\":3"));
        assert!(text("app/config.json").contains("\"light\"") && text("brain/Tasks.md").starts_with("- [x] Draft"));
        let said = h.hub.said();
        assert!(said.contains(&Say::Item("Done, Draft the slides".into())), "{said:?}");
        h.press(Btn::Set(Change::Startup)); // the start up entry is only for the one real notch
        assert_eq!(h.hub.said(), [Say::Toast(LOOK_ONLY.into(), Icon::Warn)]);
    }
}
