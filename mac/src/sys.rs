//! What every file needs from the machine, the same on a Mac and on a PC. Only mac.rs talks
//! to macOS itself. On a PC this crate builds for the tests and the sample pictures.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub type Result<T> = std::io::Result<T>;

pub fn no(why: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(why.to_string())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The home folder.
pub fn home() -> PathBuf {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    PathBuf::from(std::env::var_os(name).unwrap_or_default())
}

/// Where programs keep their own files.
pub fn support() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
    } else {
        home().join("Library/Application Support")
    }
}

/// What a command prints, None when it is not there or fails.
pub fn ask(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').into())
}

/// The name of a Mac app or program as the rules know it from the PC, so there is one list
/// of names for both. "Google Chrome" is "chrome.exe".
pub fn exe(name: &str) -> String {
    let low = name.trim().to_lowercase();
    let low = low.strip_suffix(".app").unwrap_or(&low);
    if low.is_empty() || low.ends_with(".exe") {
        return low.into();
    }
    let short = match low {
        "visual studio code" | "code" => "code",
        "google chrome" => "chrome",
        "microsoft edge" => "msedge",
        "microsoft outlook" => "outlook",
        "microsoft teams" | "msteams" | "teams" => "ms-teams",
        "microsoft word" => "winword",
        "microsoft excel" => "excel",
        "microsoft powerpoint" => "powerpnt",
        "loginwindow" | "screensaverengine" => "lockapp",
        "finder" => "explorer",
        other => other,
    };
    format!("{short}.exe")
}

// ---- bells -----------------------------------------------------------------
static RUNG: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// One thread rings it, another sleeps until it does. It is quiet again once heard.
#[derive(Clone, Default)]
pub struct Bell {
    on: Arc<AtomicBool>,
    also: Arc<OnceLock<fn()>>, // for the window, which sleeps in the run loop of the Mac
}

impl Bell {
    pub fn ring(&self) {
        let g = RUNG.0.lock().unwrap_or_else(|e| e.into_inner());
        self.on.store(true, SeqCst);
        RUNG.1.notify_all();
        drop(g);
        if let Some(f) = self.also.get() {
            f();
        }
    }
    /// True when it rang since the last time.
    pub fn heard(&self) -> bool {
        self.on.swap(false, SeqCst)
    }
    pub fn also(&self, f: fn()) {
        let _ = self.also.set(f);
    }
}

pub const FOREVER: u32 = u32::MAX;

/// Sleeps until one of them rings and says which, None when the time is up.
pub fn wait_any(bells: &[Bell], ms: u32) -> Option<usize> {
    let end = (ms != FOREVER).then(|| Instant::now() + Duration::from_millis(ms.into()));
    let mut g = RUNG.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(i) = bells.iter().position(Bell::heard) {
            return Some(i);
        }
        g = match end {
            None => RUNG.1.wait(g).unwrap_or_else(|e| e.into_inner()),
            Some(end) => {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return None;
                }
                RUNG.1.wait_timeout(g, left).unwrap_or_else(|e| e.into_inner()).0
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bell_wakes_the_one_who_waits_and_is_quiet_after() {
        let (a, b) = (Bell::default(), Bell::default());
        let t = { let b = b.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(50)); b.ring() }) };
        assert_eq!(wait_any(&[a.clone(), b.clone()], 5000), Some(1));
        t.join().unwrap();
        assert_eq!(wait_any(&[a, b], 20), None);
    }

    #[test]
    fn mac_names_become_the_names_of_the_rules() {
        assert_eq!(["Code", "Google Chrome", "Spotify", "T3 Code (Alpha)", "code.exe", ""].map(exe), ["code.exe", "chrome.exe", "spotify.exe", "t3 code (alpha).exe", "code.exe", ""]);
    }
}
