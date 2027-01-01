//! The last things he copied, newest first, the pinned ones on top. They live in
//! memory only: nothing here is written to a file or a log, and it is gone at a restart.
use crate::live::song::Cover;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
mod tests;

/// The pinned ones do not count.
pub const MOST: usize = 30;
/// Bytes for all of it together. A picture of a big screen takes 33 MB.
pub const ROOM: usize = 48 << 20;
/// A longer text is a file, not something to pick from a list.
const TEXT: usize = 1 << 20;
/// A search looks at this many letters of each, it runs at every key.
const LOOK: usize = 4000;

/// A picture the way Windows had it, so it goes back the same.
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub dib: Vec<u8>,
    pub small: Arc<Cover>,
}

#[derive(Clone)]
pub enum What {
    Text(Arc<str>),
    Picture(Arc<Picture>),
}

#[derive(Clone)]
pub struct Clip {
    pub id: u64,
    pub what: What,
    pub at: f64,
    pub pinned: bool,
}

/// Only what it is, never the words. The facts end up in test output and crash lines.
impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Clip {} of {} bytes", self.id, self.what.size())
    }
}

/// What is in one never changes, so this never compares megabytes.
impl PartialEq for Clip {
    fn eq(&self, o: &Clip) -> bool {
        (self.id, self.at, self.pinned) == (o.id, o.at, o.pinned)
    }
}

impl What {
    fn size(&self) -> usize {
        match self {
            What::Text(t) => t.len(),
            What::Picture(p) => p.dib.len(),
        }
    }
    fn same(&self, o: &What) -> bool {
        match (self, o) {
            (What::Text(a), What::Text(b)) => a == b,
            (What::Picture(a), What::Picture(b)) => a.dib == b.dib,
            _ => false,
        }
    }
    fn fits(&self) -> bool {
        match self {
            What::Text(t) => t.len() <= TEXT && !t.trim().is_empty(),
            What::Picture(p) => p.dib.len() <= ROOM,
        }
    }
}

impl Clip {
    /// One line for the list.
    pub fn line(&self) -> String {
        match &self.what {
            What::Text(t) => t.trim_start().chars().take(200).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "),
            What::Picture(p) => format!("Picture {} x {}", p.w, p.h),
        }
    }
    /// `q` in small letters.
    pub fn has(&self, q: &str) -> bool {
        match &self.what {
            What::Text(t) => t.chars().take(LOOK).collect::<String>().to_lowercase().contains(q),
            What::Picture(_) => self.line().to_lowercase().contains(q),
        }
    }
}

/// On the clipboard next to something no list may keep.
pub const KEEP_OUT: &str = "ExcludeClipboardContentFromMonitorProcessing";

/// Did a password manager ask to keep this one out. `has` is whether the clipboard
/// holds a format with this name, `number` what that format says.
pub fn private(has: impl Fn(&str) -> bool, number: impl Fn(&str) -> Option<u32>) -> bool {
    const HISTORY: &str = "CanIncludeInClipboardHistory";
    [KEEP_OUT, "Clipboard Viewer Ignore"].into_iter().any(&has)
        || has(HISTORY) && number(HISTORY).unwrap_or(0) == 0 // one that can not be read counts as no
}

/// How something he copied goes back after a reply. Some(true) byte for byte, Some(false)
/// Windows makes it again by itself, None is files, Office and what nobody knows here.
pub fn returns(format: u32, name: &str) -> Option<bool> {
    const SAME: [&str; 7] = ["HTML Format", "Rich Text Format", "PNG", KEEP_OUT, "Clipboard Viewer Ignore", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
    match (format, name) {
        (1 | 7 | 8 | 13 | 16 | 17, _) => Some(true), // texts, their language and plain pixels
        (2 | 9, _) => Some(false),                   // a bitmap and its colours, from the pixels
        (_, "DataObject" | "Ole Private Data") => Some(false),
        (_, n) if SAME.contains(&n) || ["Chromium ", "Web Custom Format", "WebKit "].iter().any(|s| n.starts_with(s)) => Some(true),
        _ => None,
    }
}

/// He copied something. The same thing again moves up and keeps its pin.
pub fn add(list: &mut Vec<Clip>, what: What, at: f64) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    if !what.fits() {
        return;
    }
    let clip = match list.iter().position(|c| c.what.same(&what)) {
        Some(i) => Clip { at, ..list.remove(i) },
        None => Clip { id: NEXT.fetch_add(1, Ordering::Relaxed), what, at, pinned: false },
    };
    place(list, clip);
    loop {
        let many = list.iter().filter(|c| !c.pinned).count() > MOST;
        if !many && list.iter().map(|c| c.what.size()).sum::<usize>() <= ROOM {
            return;
        }
        // room comes from the oldest picture first, his texts are tiny
        let old = |all: bool| list.iter().rposition(|c| !c.pinned && (all || matches!(c.what, What::Picture(_))));
        match if many { old(true) } else { old(false).or(old(true)) } {
            Some(i) => drop(list.remove(i)),
            None => return, // all pinned, that is his choice
        }
    }
}

/// To the top of its part of the list.
fn place(list: &mut Vec<Clip>, c: Clip) {
    let i = if c.pinned { 0 } else { list.iter().filter(|c| c.pinned).count() };
    list.insert(i, c);
}

/// Pin it, or let it go again. Then it falls back to where its age puts it.
pub fn pin(list: &mut Vec<Clip>, id: u64) {
    if let Some(i) = list.iter().position(|c| c.id == id) {
        let mut c = list.remove(i);
        c.pinned = !c.pinned;
        list.push(c);
        list.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.at.total_cmp(&a.at)));
    }
}

/// A picture the way the clipboard holds it: how wide, how high, and where its pixels
/// begin. None when it is a kind that is not plain pixels, or shorter than it says.
pub fn dib(b: &[u8]) -> Option<(usize, usize, usize)> {
    let long = |at: usize| Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (head, w, h) = (long(0)? as usize, long(4)?, long(8)?.checked_abs()?);
    let (bits, packed, used) = ((long(12)? >> 16) as usize, long(16)?, long(32)? as usize);
    if !(40..=124).contains(&head) || w <= 0 || h == 0 || ![1, 4, 8, 16, 24, 32].contains(&bits) || ![0, 3].contains(&packed) {
        return None;
    }
    let colours = match (bits, used) {
        (1..=8, 0) => 1 << bits,
        (_, n) if n <= 256 => n,
        _ => return None,
    };
    let from = head + colours * 4 + if packed == 3 && head == 40 { 12 } else { 0 };
    let (w, h) = (w as usize, h as usize);
    let size = (w.checked_mul(bits)?.div_ceil(32) * 4).checked_mul(h)?;
    (b.len() >= from.checked_add(size)?).then_some((w, h, from))
}
