//! The teleprompter, a script that rolls by under the camera. Like all of the notch it
//! is left out of screen shares (window.rs), so only he sees it.
use crate::cards::Measure;
use crate::look::{PAD, PROMPT_LINE, PROMPT_TEXT, PROMPT_W};
use std::collections::HashMap;
use std::path::Path;

pub const WIDE: f32 = PROMPT_W - PAD * 2.0;
pub const SPEED: u32 = 130; // words a minute, calm talking
const SLOWEST: u32 = 60;
const FASTEST: u32 = 300;
const STEP: u32 = 10;
const LETTERS: usize = 6; // in a word, English has fewer
const PIECE: usize = 60; // letters of a very long word looked at in one go
/// About an hour of talking.
pub const MOST: usize = 50_000;
const MOST_BYTES: u64 = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    Play,
    Slower,
    Faster,
    Close,
}

pub struct Prompter {
    raw: String, // until it is broken into lines
    pub lines: Vec<String>,
    words: usize,
    pub at: f32, // how far it rolled, 0 has the first line on top
    pub speed: u32,
    pub runs: bool,
}

impl Prompter {
    /// It waits for him to press play.
    pub fn new(text: &str, speed: u32) -> Prompter {
        let raw: String = text.chars().take(MOST).collect();
        // Chinese has no spaces, there about six letters take as long as a word
        let letters = raw.chars().filter(|c| !c.is_whitespace()).count();
        Prompter { words: raw.split_whitespace().count().max(letters / LETTERS), raw, lines: vec![], at: 0.0, speed, runs: false }
    }

    pub fn empty(&self) -> bool {
        self.words == 0
    }

    /// Break it into lines, once.
    pub fn lay(&mut self, m: &dyn Measure) {
        let raw = std::mem::take(&mut self.raw);
        if raw.is_empty() {
            return;
        }
        let mut known = HashMap::new();
        let mut wide = |w: &str| *known.entry(w.to_string()).or_insert_with(|| m.plain(w, PROMPT_TEXT));
        let gap = wide(" ");
        for l in raw.lines() {
            let (mut line, mut end) = (String::new(), 0.0);
            for mut w in l.split_whitespace() {
                // a link can be longer than the line, and words without any space can go on for pages
                loop {
                    let piece = &w[..w.char_indices().nth(PIECE).map_or(w.len(), |c| c.0)];
                    let size = wide(piece);
                    if size <= WIDE && piece.len() == w.len() {
                        break;
                    }
                    let n = piece.chars().count();
                    let fits = ((n as f32 * WIDE / size * 0.9) as usize).clamp(1, n);
                    let cut = w.char_indices().nth(fits).map_or(w.len(), |c| c.0);
                    if !line.is_empty() {
                        self.lines.push(std::mem::take(&mut line));
                    }
                    self.lines.push(w[..cut].into());
                    (w, end) = (&w[cut..], 0.0);
                }
                if w.is_empty() {
                    continue;
                }
                if !line.is_empty() && end + gap + wide(w) > WIDE {
                    self.lines.push(std::mem::take(&mut line));
                }
                if line.is_empty() {
                    end = wide(w);
                } else {
                    line.push(' ');
                    end += gap + wide(w);
                }
                line.push_str(w);
            }
            // one empty line between two parts, never more
            if !line.is_empty() || self.lines.last().is_some_and(|l| !l.is_empty()) {
                self.lines.push(line);
            }
        }
        if self.lines.last().is_some_and(String::is_empty) {
            self.lines.pop();
        }
    }

    /// The last line is on top then.
    fn end(&self) -> f32 {
        self.lines.len().saturating_sub(1) as f32 * PROMPT_LINE
    }

    /// Roll on. True when it moved.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.runs {
            return false;
        }
        let lines = self.lines.len() as f32 / self.words.max(1) as f32 * self.speed as f32 / 60.0; // a second
        self.at = (self.at + lines * PROMPT_LINE * dt).min(self.end());
        self.runs = self.at < self.end();
        true
    }

    /// The wheel, `by` lines on or back.
    pub fn roll(&mut self, by: f32) {
        self.at = (self.at + by * PROMPT_LINE).clamp(0.0, self.end());
    }

    /// False when he closed it.
    pub fn push(&mut self, p: Push) -> bool {
        match p {
            Push::Play => {
                self.runs = !self.runs && !self.empty();
                if self.runs && self.at >= self.end() {
                    self.at = 0.0; // once more
                }
            }
            Push::Slower => self.speed = (self.speed - STEP).max(SLOWEST),
            Push::Faster => self.speed = (self.speed + STEP).min(FASTEST),
            Push::Close => return false,
        }
        true
    }
}

/// The words of a file he dropped, or why not.
pub fn read(p: &Path) -> Result<String, &'static str> {
    let kind = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !["txt", "md"].contains(&kind.as_str()) {
        return Err("Only .txt or .md, else copy the words");
    }
    match std::fs::metadata(p) {
        Ok(m) if m.len() > MOST_BYTES => return Err("That file is too long"),
        Ok(_) => {}
        Err(_) => return Err("File not found"),
    }
    let text = decode(&std::fs::read(p).map_err(|_| "Could not read that file")?);
    if text.trim().is_empty() { Err("That file is empty") } else { Ok(text) }
}

/// Notepad saves UTF-8 or UTF-16, the first bytes say which. Older programs save what
/// Windows calls ANSI, one byte a letter.
fn decode(b: &[u8]) -> String {
    let wide = |b: &[u8], one: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| one(*c)).collect::<Vec<_>>())
    };
    match b {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8(b.to_vec()).unwrap_or_else(|_| b.iter().map(|c| ansi(*c)).collect()),
    }
}

/// The western one, 1252. It is Latin 1 but for these 32.
fn ansi(c: u8) -> char {
    const OWN: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8D}Ž\u{8F}\u{90}‘’“”•–—˜™š›œ\u{9D}žŸ";
    c.checked_sub(0x80).and_then(|i| OWN.chars().nth(i.into())).unwrap_or(c.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ten(s: &str, _: f32) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    fn laid(text: &str) -> Prompter {
        let mut p = Prompter::new(text, SPEED);
        p.lay(&ten);
        p
    }

    #[test]
    fn a_script_is_broken_into_lines_that_fit_and_no_word_is_lost() {
        let link = format!("https://{}", "é".repeat(90));
        let text = format!("\n\nHello all, {}\n\n\n\nsee {link} for more\n\n", "so the plan is simple ".repeat(9));
        let p = laid(&text);
        assert!(p.lines.iter().all(|l| ten(l, 0.0) <= WIDE), "{:?}", p.lines);
        assert_eq!(p.lines.iter().filter(|l| l.is_empty()).count(), 1); // between the two parts
        assert!(!p.lines[0].is_empty() && !p.lines[p.lines.len() - 1].is_empty());
        let bare = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(bare(&p.lines.concat()), bare(&text));
        // pages without one space, each letter is measured about twice and not once a line
        let seen = std::cell::Cell::new(0);
        let count = |s: &str, _: f32| {
            seen.set(seen.get() + s.chars().count());
            ten(s, 0.0)
        };
        let mut p = Prompter::new(&("a".repeat(MOST - 5) + "é b c"), SPEED);
        p.lay(&count);
        assert!(p.lines.iter().all(|l| ten(l, 0.0) <= WIDE) && seen.get() < MOST * 3, "{}", seen.get());
        assert_eq!(p.lines.concat().chars().filter(|c| *c != ' ').count(), MOST - 2);
        assert!(laid("  \n ").empty() && laid("").lines.is_empty());
        assert_eq!(Prompter::new(&"é".repeat(MOST + 9), SPEED).raw.chars().count(), MOST);
    }

    #[test]
    fn it_waits_for_play_rolls_at_his_speed_and_stops_at_the_end() {
        let mut p = laid(&"word ".repeat(260));
        assert!(!p.step(0.05) && p.at == 0.0);
        assert!(p.push(Push::Play) && p.runs);
        // 260 words at 130 a minute, so half of it after a minute
        (0..1200).for_each(|_| assert!(p.step(0.05)));
        let half = p.lines.len() as f32 * PROMPT_LINE / 2.0;
        assert!((p.at - half).abs() < 2.0, "{} {half}", p.at);
        p.push(Push::Play);
        let at = p.at;
        assert!(!p.step(0.05) && p.at == at); // paused
        p.push(Push::Play);
        (0..1300).for_each(|_| _ = p.step(0.05));
        assert!(!p.runs && p.at == p.end());
        p.push(Push::Play);
        assert!(p.runs && p.at == 0.0); // from the top again
        assert!(!p.push(Push::Close));

        // words without spaces take as long as the same letters with them
        let mut p = laid(&"a".repeat(260 * 6));
        p.push(Push::Play);
        (0..1200).for_each(|_| _ = p.step(0.05));
        let half = p.lines.len() as f32 * PROMPT_LINE / 2.0;
        assert!((p.at - half).abs() < 2.0, "{} {half}", p.at);

        let mut p = laid("");
        p.push(Push::Play);
        assert!(!p.runs);
    }

    #[test]
    fn speed_and_wheel_stay_in_range() {
        let mut p = laid(&"word ".repeat(200));
        (0..50).for_each(|_| _ = p.push(Push::Faster));
        assert_eq!(p.speed, FASTEST);
        (0..50).for_each(|_| _ = p.push(Push::Slower));
        assert_eq!(p.speed, SLOWEST);
        p.roll(2.0);
        assert_eq!(p.at, PROMPT_LINE * 2.0);
        p.roll(-9.0);
        assert_eq!(p.at, 0.0);
        p.roll(999.0);
        assert_eq!(p.at, p.end());
    }

    #[test]
    fn a_dropped_file_is_read_or_says_why_not() {
        let dir = std::env::temp_dir().join(format!("notch-prompter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, b: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, b).unwrap();
            read(&p)
        };
        assert_eq!(put("a.txt", "Café".as_bytes()), Ok("Café".into()));
        assert_eq!(put("b.TXT", b"\xEF\xBB\xBFHi"), Ok("Hi".into()));
        assert_eq!(put("c.md", b"\xFF\xFEH\0i\0"), Ok("Hi".into()));
        assert_eq!(put("d.txt", b"\xFE\xFF\0H\0i"), Ok("Hi".into()));
        let old = b"Caf\xE9 \x80 5 \x96 it\x92s"; // from an older program, not UTF-8
        assert_eq!(put("h.txt", old), Ok("Café € 5 – it’s".into()));
        assert!(put("e.txt", b" \n").is_err_and(|e| e.contains("empty")));
        assert!(put("f.docx", b"PK").is_err_and(|e| e.contains("copy the words")));
        assert!(put("g.txt", &vec![b'a'; 1_000_001]).is_err_and(|e| e.contains("too long")));
        assert!(read(&dir.join("none.txt")).is_err());
    }
}
