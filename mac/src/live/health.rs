//! Tells him when one program keeps the processor busy for a long time. It looks once a
//! minute at the processor time Windows counts for every program, and never closes one.
use super::{Hub, Say};
use crate::data::claude::{processes, program};
use crate::data::clock::unix;
use crate::talk::front_app;
use crate::ui::Icon;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
const BUSY: f64 = 0.6; // of one core, more counts
const LOOKS: u32 = 10; // in a row, so ten minutes
const AGAIN: f64 = 4.0 * 3600.0; // seconds before the same program is named again
/// These are meant to work hard: builds, and video tools that run without a window.
const HARD: [&str; 16] = [
    "cargo", "rustc", "cc1", "cc1plus", "gcc", "g++", "clang", "clang-cl", "cl", "link", "ld", "lld", "rust-lld", "lto1", "ffmpeg", "handbrakecli",
];

/// One running process. The start time tells two apart when Windows uses a number again.
struct One {
    name: String, // small letters, without .exe
    id: (u32, u64),
    secs: f64, // processor time so far
}

#[derive(Default)]
struct Watch {
    was: HashMap<(u32, u64), f64>,
    looks: HashMap<String, u32>, // how many in a row each one was busy
    told: HashMap<String, f64>,
}

impl Watch {
    /// One look, `past` seconds after the last. Gives the program to speak of, the busiest first.
    fn look(&mut self, all: &[One], front: &str, past: f64, now: f64) -> Option<String> {
        let first = self.was.is_empty();
        let mut used = HashMap::<&str, f64>::new();
        for p in all {
            // one that is new since the last look did all its work since then
            *used.entry(&p.name).or_default() += p.secs - self.was.get(&p.id).copied().unwrap_or(if first { p.secs } else { 0.0 });
        }
        used.retain(|name, secs| *secs > past * BUSY && *name != front && !quiet(name));
        self.looks = used.keys().map(|n| (n.to_string(), self.looks.get(*n).unwrap_or(&0) + 1)).collect();
        self.was = all.iter().map(|p| (p.id, p.secs)).collect();
        self.told.retain(|_, t| now - *t < AGAIN);
        let due = used.into_iter().filter(|(n, _)| self.looks[*n] >= LOOKS && !self.told.contains_key(*n));
        let name = due.max_by(|a, b| a.1.total_cmp(&b.1))?.0.to_string();
        self.told.insert(name.clone(), now);
        Some(name)
    }
}

/// Never news. The notch itself is one of them, also a copy that is being tested.
fn quiet(name: &str) -> bool {
    name.starts_with("notch") || HARD.contains(&name)
}

fn bare(exe: &str) -> String {
    let exe = exe.to_lowercase();
    exe.strip_suffix(".exe").unwrap_or(&exe).into()
}

/// "Chrome busy for 10 min"
fn line(name: &str) -> String {
    let mut rest = name.chars();
    let big = rest.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    format!("{big}{} busy for {LOOKS} min", rest.as_str())
}

/// Everything he runs. What Windows keeps to itself cannot be opened and is left out, and
/// so is number 0, the time nobody used.
fn all() -> Vec<One> {
    let Some(sys) = processes(true) else { return vec![] };
    let one = |(pid, p): (&sysinfo::Pid, &sysinfo::Process)| {
        let id = (pid.as_u32(), p.start_time());
        One { name: bare(&program(p)), id, secs: p.accumulated_cpu_time() as f64 / 1000.0 }
    };
    sys.processes().iter().filter(|p| p.0.as_u32() != 0).map(one).collect()
}

pub fn run(hub: &Hub) {
    let (mut watch, mut last) = (Watch::default(), Instant::now());
    loop {
        if hub.wait_health() {
            watch = Watch::default(); // it was off, so count from here
        }
        let past = last.elapsed().as_secs_f64();
        last = Instant::now();
        if let Some(name) = watch.look(&all(), &bare(&front_app()), past, unix()) {
            hub.say(Say::Toast(line(&name), Icon::Warn));
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minute each, with how much of a core every program takes. What it said, by minute.
    fn minutes(w: &mut Watch, from: u32, to: u32, front: &str, load: &[(&str, u32, f64)]) -> Vec<(u32, String)> {
        let one = |m: u32| load.iter().map(move |(n, pid, share)| One { name: n.to_string(), id: (*pid, 1), secs: m as f64 * 60.0 * share }).collect::<Vec<_>>();
        (from..=to).filter_map(|m| Some((m, w.look(&one(m), front, 60.0, m as f64 * 60.0)?))).collect()
    }

    #[test]
    fn a_busy_program_is_named_once_after_ten_minutes_and_again_hours_later() {
        let mut w = Watch::default();
        let said = minutes(&mut w, 0, 300, "code", &[("chrome", 1, 0.8), ("word", 2, 0.5)]);
        assert_eq!(said, [(10, "chrome".into()), (250, "chrome".into())]);
        assert_eq!(line("chrome"), "Chrome busy for 10 min");
    }

    #[test]
    fn the_processes_of_one_program_count_together() {
        let load = [("chrome", 1, 0.25), ("chrome", 2, 0.25), ("chrome", 3, 0.25), ("teams", 4, 0.3), ("teams", 5, 0.25)];
        assert_eq!(minutes(&mut Watch::default(), 0, 12, "", &load), [(10, "chrome".into())]);
    }

    #[test]
    fn a_quiet_minute_starts_the_count_again() {
        let mut w = Watch::default();
        assert!(minutes(&mut w, 0, 9, "", &[("chrome", 1, 0.9)]).is_empty());
        let still = [One { name: "chrome".into(), id: (1, 1), secs: 9.0 * 54.0 }];
        assert_eq!(w.look(&still, "", 60.0, 600.0), None);
        // a jump in its time now would be news only after ten more
        assert!(minutes(&mut w, 11, 19, "", &[("chrome", 1, 0.9)]).is_empty());
        assert_eq!(minutes(&mut w, 20, 20, "", &[("chrome", 1, 0.9)]), [(20, "chrome".into())]);
    }

    #[test]
    fn builds_the_notch_and_what_he_has_in_front_are_not_news() {
        let load = [("rustc", 1, 8.0), ("cargo", 2, 1.0), ("cc1plus", 3, 3.0), ("notch-rs", 4, 1.0), ("notch_rs-12ab", 5, 1.0), ("game", 6, 4.0)];
        assert!(minutes(&mut Watch::default(), 0, 60, "game", &load).is_empty());
        // behind something else for ten minutes, it is
        assert_eq!(minutes(&mut Watch::default(), 0, 60, "code", &load), [(10, "game".into())]);
    }

    #[test]
    fn two_busy_ones_come_one_after_the_other() {
        let load = [("teams", 1, 0.7), ("chrome", 2, 2.0)];
        assert_eq!(minutes(&mut Watch::default(), 0, 30, "", &load), [(10, "chrome".into()), (11, "teams".into())]);
    }

    /// A program that was open for days has a lot of old time, that is not from this minute.
    /// One that starts over and over has only new time.
    #[test]
    fn old_time_does_not_count_and_short_lives_do() {
        let mut w = Watch::default();
        let one = |pid, secs| [One { name: "sync".into(), id: (pid, 1), secs }];
        w.look(&one(1, 90_000.0), "", 60.0, 0.0);
        assert!(w.looks.is_empty());
        for m in 1..10 {
            assert_eq!(w.look(&one(1 + m, 50.0), "", 60.0, m as f64), None);
        }
        assert_eq!(w.look(&one(20, 50.0), "", 60.0, 10.0).as_deref(), Some("sync"));
    }

    #[test]
    fn windows_says_how_long_this_test_ran() {
        let me = std::process::id();
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(120) {
            std::hint::spin_loop();
        }
        let now = all().into_iter().find(|p| p.id.0 == me).unwrap();
        assert!(quiet(&now.name) && now.secs > 0.0, "{} {}", now.name, now.secs);
        assert_eq!((bare("Code.EXE"), bare("System")), ("code".into(), "system".into()));
    }

    #[test]
    fn it_sleeps_until_the_card_is_switched_on() {
        let hub = Hub::new().unwrap();
        let set = |on: bool| {
            let mut d = crate::data::Data::default();
            d.settings.health = on;
            hub.files(&d);
        };
        assert!(!hub.wait_health(), "on, so no wait");
        set(false);
        let (tell, told) = std::sync::mpsc::channel();
        let h = hub.clone();
        std::thread::spawn(move || tell.send(h.wait_health()));
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err(), "off, so it does not come back");
        set(false); // another setting changed
        assert!(told.recv_timeout(Duration::from_millis(100)).is_err());
        set(true);
        assert_eq!(told.recv_timeout(Duration::from_secs(5)), Ok(true));
    }
}
