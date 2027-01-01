//! The notch lights up for the charger, a low battery and, when he wants it, for the chats.
//! On the PC a light also runs along the edge of the laptop screen, a Mac has none of that.
use crate::look::{DARK, ORANGE, Rgba};
use crate::ui::Icon;

// ---- what it is used for

/// The switches in Settings: name in config.json, label, on by default.
pub const SWITCHES: [(&str, &str, bool); 5] = [
    ("light_plug", "Plugged in", true),
    ("light_unplug", "Unplugged", true),
    ("light_low", "Low battery", true),
    ("light_done", "Chat finished", false),
    ("light_ask", "Claude asks", false),
];

/// What the notch says, and the picture next to it.
pub type Words = (String, Icon);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Plugged,
    Unplugged,
    Low,
    VeryLow,
    Done,
    Ask,
}

/// How one use looks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Style {
    colour: Rgba,
    strength: f32,
    fade: bool, // only a goodbye, the notch does not light up
}

impl Use {
    pub const ALL: [Use; 6] = [Use::Plugged, Use::Unplugged, Use::Low, Use::VeryLow, Use::Done, Use::Ask];

    /// In the tray menu, and for --show.
    pub fn name(self) -> &'static str {
        match self {
            Use::Plugged => "Light, plugged in",
            Use::Unplugged => "Light, unplugged",
            Use::Low => "Light, battery at 20%",
            Use::VeryLow => "Light, battery at 10%",
            Use::Done => "Light, chat finished",
            Use::Ask => "Light, Claude asks",
        }
    }

    /// Its place in SWITCHES.
    pub fn switch(self) -> usize {
        match self {
            Use::Plugged => 0,
            Use::Unplugged => 1,
            Use::Low | Use::VeryLow => 2,
            Use::Done => 3,
            Use::Ask => 4,
        }
    }

    /// The chats never cut off a light about the battery.
    pub fn power(self) -> bool {
        !matches!(self, Use::Done | Use::Ask)
    }

    fn style(self) -> Style {
        let run = |colour, strength| Style { colour, strength, fade: false };
        match self {
            Use::Plugged => run(DARK.green, 1.0),
            Use::Unplugged => Style { fade: true, ..run(DARK.green, 0.6) },
            Use::Low => run(ORANGE, 1.0),
            Use::VeryLow => run(DARK.red, 1.0),
            Use::Done => run(DARK.blue, 0.5),
            Use::Ask => run(DARK.red, 0.5),
        }
    }

    /// What the notch says once the light is there. The chats already have their own dot
    /// and glow, and unplugged is only a goodbye.
    pub fn pill(self, pct: Option<u32>) -> Option<Words> {
        let icon = match self {
            Use::Plugged => Icon::Charge,
            Use::Low => Icon::Low,
            Use::VeryLow => Icon::Empty,
            _ => return None,
        };
        Some((pct.map_or("Plugged in".into(), |p| format!("{p}%")), icon))
    }

    /// A number for the preview, where no battery stands behind it.
    pub fn pretend(self) -> Option<u32> {
        Some(match self {
            Use::Low => 20,
            Use::VeryLow => 10,
            _ => 82,
        })
    }
}

// ---- when it plays

const LEVELS: [u32; 2] = [20, 10]; // orange, red
const GAP: u32 = 5; // this far above a level before it counts again
const AGAIN: f64 = 3.0; // the same light not twice in this time, a charger may flicker while it settles
const AWAKE: f64 = 2.0; // after sleep, what changed meanwhile only counts as known

/// One notice about the power.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Mains(bool),
    Battery(u32),
    Sleep,
    Wake,
}

/// Turns the notices into at most one light. Many at once count as one change.
#[derive(Default)]
pub struct Power {
    mains: Option<bool>, // what the Mac said last
    pct: Option<u32>,
    known: Option<bool>, // what we acted on last, None before the first notice
    low: Option<usize>,  // how many levels he was told about, None before the first notice
    asleep: bool,
    quiet: f64, // until then only take note
    played: Vec<(Use, f64)>, // the last few seconds
}

impl Power {
    pub fn pct(&self) -> Option<u32> {
        self.pct
    }

    pub fn hear(&mut self, n: Notice, now: f64) {
        match n {
            Notice::Mains(on) => self.mains = Some(on),
            Notice::Battery(p) if p <= 100 => self.pct = Some(p),
            Notice::Battery(_) => {} // not known
            Notice::Sleep => self.asleep = true,
            Notice::Wake => (self.asleep, self.quiet) = (false, now + AWAKE),
        }
    }

    /// After all notices that came together. What to play, if anything.
    pub fn due(&mut self, now: f64) -> Option<Use> {
        let quiet = self.asleep || now < self.quiet;
        let turned = self.mains != self.known && self.known.is_some();
        self.known = self.mains;
        let mut fell = false;
        if let Some(p) = self.pct {
            let under = LEVELS.iter().filter(|l| p <= **l).count();
            let held = LEVELS.iter().filter(|l| p < **l + GAP).count(); // still too close to count again
            let told = self.low.unwrap_or(under).min(held);
            // while it charges a level is not news. It stays open, so it counts once he unplugs
            fell = self.mains == Some(false) && under > told && !quiet;
            self.low = Some(if fell || quiet { under.max(told) } else { told });
        }
        if quiet {
            return None;
        }
        let what = match (fell, self.low, turned, self.mains) {
            (true, Some(1), ..) => Use::Low,
            (true, ..) => Use::VeryLow,
            (_, _, true, Some(true)) => Use::Plugged,
            (_, _, true, _) => Use::Unplugged,
            _ => return None,
        };
        self.played.retain(|p| now - p.1 < AGAIN);
        if self.played.iter().any(|p| p.0 == what) {
            return None;
        }
        self.played.push((what, now));
        Some(what)
    }
}

/// What `pmset -g batt` prints, nothing on a Mac without a battery.
pub fn read(said: &str) -> Vec<Notice> {
    let Some(pct) = said.split('%').next().and_then(|s| s.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).filter(|_| said.contains('%')) else { return vec![] };
    vec![Notice::Mains(said.contains("'AC Power'")), Notice::Battery(pct)]
}

/// Asks the Mac for the charger and the battery. Takes a moment, never from the window thread.
pub fn look() -> Vec<Notice> {
    crate::sys::ask("/usr/bin/pmset", &["-g", "batt"]).map(|s| read(&s)).unwrap_or_default()
}

// ---- how it looks

fn smooth(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// The notch itself lights up, from the side where the light hits it. Then it glows out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flare {
    pub colour: Rgba,
    pub strength: f32,
    since: f64,
}

impl Flare {
    const WASH: f64 = 0.26; // seconds from the right end to the left
    const HOLDS: f64 = 0.45;
    const LASTS: f64 = 1.5;

    pub fn new(colour: Rgba, strength: f32, since: f64) -> Flare {
        Flare { colour, strength, since }
    }

    pub fn over(&self, now: f64) -> bool {
        now - self.since >= Flare::LASTS
    }

    /// How far across the notch it is, 0 to 1, and how bright.
    pub fn at(&self, now: f64) -> (f32, f32) {
        let t = now - self.since;
        let out = smooth(((t - Flare::HOLDS) / (Flare::LASTS - Flare::HOLDS)) as f32);
        (smooth((t / Flare::WASH) as f32), self.strength * smooth((t / 0.07) as f32) * (1.0 - out))
    }
}

/// One light while it runs.
pub struct Light {
    pub what: Use,
    pill: Option<Words>,
    hit: bool, // the notch was told
}

impl Light {
    pub fn new(what: Use, pct: Option<u32>) -> Light {
        Light { what, pill: what.pill(pct), hit: false }
    }

    /// Once: how the notch lights up, and the words for it. Then the light is done.
    pub fn arrived(&mut self, now: f64) -> Option<(Option<Flare>, Option<Words>)> {
        if std::mem::replace(&mut self.hit, true) {
            return None;
        }
        let st = self.what.style();
        Some(((!st.fade).then(|| Flare::new(st.colour, st.strength, now)), self.pill.take()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_of_a_mac_is_read() {
        let on = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=123)\t82%; charging; 1:02 remaining present: true\n";
        assert_eq!(read(on), [Notice::Mains(true), Notice::Battery(82)]);
        let off = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=123)\t9%; discharging; (no estimate) present: true\n";
        assert_eq!(read(off), [Notice::Mains(false), Notice::Battery(9)]);
        assert!(read("Now drawing from 'AC Power'\n").is_empty() && read("").is_empty());
    }

    #[test]
    fn each_change_counts_once() {
        let mut p = Power::default();
        let mut go = |mains, pct, now| {
            p.hear(Notice::Mains(mains), now);
            p.hear(Notice::Battery(pct), now);
            p.due(now)
        };
        assert_eq!(go(false, 50, 0.0), None, "the first look is not news");
        assert_eq!(go(true, 50, 10.0), Some(Use::Plugged));
        assert_eq!(go(true, 51, 20.0), None);
        assert_eq!(go(false, 51, 30.0), Some(Use::Unplugged));
        assert_eq!(go(false, 20, 40.0), Some(Use::Low));
        assert_eq!(go(false, 19, 50.0), None);
        assert_eq!(go(false, 10, 60.0), Some(Use::VeryLow));
    }

    #[test]
    fn a_light_comes_once() {
        let mut l = Light::new(Use::Low, Some(20));
        let (flare, pill) = l.arrived(1.0).unwrap();
        assert!(flare.is_some() && pill.unwrap().0 == "20%" && l.arrived(1.1).is_none());
        assert!(Light::new(Use::Unplugged, None).arrived(1.0).unwrap().0.is_none());
    }
}
