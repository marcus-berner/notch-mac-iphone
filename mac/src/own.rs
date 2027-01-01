//! The real notch: only one at a time, and it comes back after a crash or a freeze.
use crate::data::clock::Local;
use crate::sys::Result;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const FROZEN: Duration = Duration::from_secs(30);
pub const BEAT: u32 = 10_000; // milliseconds, back 22 to 32 s after a freeze
/// Where the child finds the file it beats on.
const BEAT_FILE: &str = "NOTCH_BEAT";

/// Whoever holds the lock file is the real one, the other sees it and stays away. It is
/// free again when this program ends, however it ends.
pub fn lock(app: &Path) -> Option<File> {
    hold(&app.join(".notch.lock"))
}

/// The same for any file, None when it is held or can not be made.
pub fn hold(path: &Path) -> Option<File> {
    let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path).ok()?;
    f.try_lock().ok()?;
    f.set_len(0).ok()?;
    write!(f, "{}\nnotch-rs\n", std::process::id()).ok()?;
    Some(f)
}

/// The child says it is fine with this.
pub struct Beat(PathBuf, u64);

impl Beat {
    pub fn beat(&mut self) {
        self.1 += 1;
        let _ = std::fs::write(&self.0, self.1.to_string());
    }
}

/// None when nobody watches.
pub fn beat() -> Option<Beat> {
    std::env::var_os(BEAT_FILE).map(|p| Beat(p.into(), 0))
}

/// Run the notch as a child and bring it back when it crashes or freezes. More than
/// five times in two minutes and it gives up, so a broken build never loops for ever.
pub fn watch(args: &[String], app: &Path) -> Result<i32> {
    let log = app.join("notch-rs.log");
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&log, app.join("notch-rs.old.log")); // the last two are plenty
    }
    let out = || OpenOptions::new().append(true).create(true).open(&log);
    let note = |s: &str| {
        if let Ok(mut f) = out() {
            let now = Local::now();
            let (h, m) = now.hm();
            let _ = writeln!(f, "===== {} {h:02}:{m:02} {s} =====", now.date().iso());
        }
    };
    note("started");
    let exe = std::env::current_exe()?;
    let mut crashes: Vec<Instant> = vec![];
    loop {
        let mut child = Command::new(&exe);
        child.args(args).args(["--own", "--child"]).stdout(Stdio::null()).stderr(out().map_or_else(|_| Stdio::null(), Stdio::from));
        let what = match once(child, FROZEN)? {
            Some(0) => return Ok(0),
            Some(code) => format!("exit code {code}"),
            None => "froze, no beat for 30 s".into(),
        };
        crashes.retain(|t| t.elapsed() < Duration::from_secs(120));
        crashes.push(Instant::now());
        if crashes.len() > 5 {
            note(&format!("{what}, 6 crashes in 2 min, giving up"));
            return Ok(1);
        }
        note(&format!("{what}, starting again in 2 s"));
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Its exit code, or None when it froze and was ended.
fn once(mut child: Command, frozen: Duration) -> Result<Option<i32>> {
    let file = std::env::temp_dir().join(format!("notch_beat_{}", std::process::id()));
    let mut child = child.env(BEAT_FILE, &file).stdin(Stdio::null()).spawn()?;
    let (mut seen, mut since) = (std::fs::read(&file).ok(), Instant::now());
    // `Instant` stands still while a Mac sleeps, and only a change counts, so a closed lid is no freeze
    while since.elapsed() < frozen {
        if let Some(s) = child.try_wait()? {
            return Ok(Some(s.code().unwrap_or(1)));
        }
        std::thread::sleep(Duration::from_millis(500).min(frozen / 4));
        let now = std::fs::read(&file).ok();
        if now != seen {
            (seen, since) = (now, Instant::now());
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek};

    #[test]
    fn only_one_at_a_time_and_free_again_after() {
        let dir = std::env::temp_dir().join(format!("notch_rs_lock_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".notch.lock"), "999999\npythonw\nOLD-NAME-THAT-IS-LONGER\n").unwrap(); // left by a crash
        let mut held = lock(&dir).unwrap();
        assert!(lock(&dir).is_none());
        let mut text = String::new();
        held.rewind().unwrap();
        held.read_to_string(&mut text).unwrap();
        assert_eq!(text, format!("{}\nnotch-rs\n", std::process::id()));
        drop(held);
        assert!(lock(&dir).is_some());
    }

    #[test]
    fn a_child_that_ends_gives_its_code_and_one_that_never_beats_is_ended() {
        let run = |line: &str| {
            let mut c = if cfg!(windows) { Command::new("cmd") } else { Command::new("sh") };
            c.args([if cfg!(windows) { "/C" } else { "-c" }, line]).stdout(Stdio::null());
            c
        };
        assert_eq!(once(run("exit 3"), Duration::from_secs(20)).unwrap(), Some(3));
        let slow = if cfg!(windows) { "ping -n 20 127.0.0.1" } else { "sleep 20" };
        let t = Instant::now();
        assert_eq!(once(run(slow), Duration::from_millis(800)).unwrap(), None);
        assert!(t.elapsed() < Duration::from_secs(10));
    }
}
