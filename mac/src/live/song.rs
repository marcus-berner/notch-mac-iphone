//! Spotify on the Mac, asked with AppleScript, no Spotify key needed. The Mac asks once if the
//! notch may control Spotify. It is only asked while Spotify runs, and never started by this.
use super::{Hub, Live, http};
use crate::data::claude::pids;
use crate::sys::{self, no};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

const OPEN: Duration = Duration::from_secs(1); // while the card is open
const PLAYS: Duration = Duration::from_secs(3);
const REST: Duration = Duration::from_secs(10);
const SETTLE: Duration = Duration::from_millis(250); // after a press Spotify needs a moment
const COVER: &str = "160"; // the song card draws it 52 wide, on a screen at up to 300%

/// Nine lines, the title, the artist and the cover last, they can be missing.
const ASK: &str = r#"tell application "Spotify"
set a to (player state as string) & linefeed & shuffling & linefeed & repeating & linefeed & shuffling enabled & linefeed & repeating enabled & linefeed & sound volume
try
set t to current track
set a to a & linefeed & (name of t) & linefeed & (artist of t)
set a to a & linefeed & (artwork url of t)
end try
return a
end tell"#;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub cover: Option<Arc<Cover>>,
    pub shuffle: u8, // 0 off, 1 shuffle
    pub repeat: u8,  // 0 off, 2 whole list, Spotify tells a Mac nothing about one song
    pub can_shuffle: bool,
    pub can_repeat: bool,
}

/// A cover ready to draw, blue green red alpha.
#[derive(Clone, PartialEq, Eq)]
pub struct Cover {
    pub w: usize,
    pub h: usize,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Cover {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Cover {}x{}", self.w, self.h)
    }
}

impl Cover {
    /// A square of this many pixels, each the average of what it covers.
    pub fn square(&self, side: usize) -> Vec<u8> {
        let span = |i: usize, n: usize| {
            let a = i * n / side;
            a..((i + 1) * n).div_ceil(side).max(a + 1)
        };
        let mut out = Vec::with_capacity(side * side * 4);
        for y in 0..side {
            for x in 0..side {
                let (rows, cols) = (span(y, self.h), span(x, self.w));
                let (mut sum, count) = ([0usize; 4], rows.len() * cols.len());
                for row in rows {
                    for px in self.bgra[(row * self.w + cols.start) * 4..(row * self.w + cols.end) * 4].as_chunks::<4>().0 {
                        sum.iter_mut().zip(px).for_each(|(s, v)| *s += *v as usize);
                    }
                }
                out.extend(sum.map(|s| ((s + count / 2) / count) as u8));
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    PlayPause,
    Next,
    Prev,
    Shuffle,
    Repeat,
}

pub enum Msg {
    Press(Press),
    Look(bool), // the card opened or closed
}

/// Runs a script against Spotify, None when it fails or he said no to the Mac.
pub(super) fn script(s: &str) -> Option<String> {
    sys::ask("/usr/bin/osascript", &["-e", s])
}

/// What ASK answered: the song without its cover, the volume, and where the cover is.
fn read(said: &str) -> Option<(Song, f32, String)> {
    let mut l = said.lines();
    let state = l.next()?;
    let mut on = || l.next().map(|s| s == "true");
    let (shuffle, repeat, can_shuffle, can_repeat) = (on()?, on()?, on()?, on()?);
    let volume = l.next()?.parse::<f32>().ok()? / 100.0;
    let mut next = || l.next().unwrap_or_default().to_string();
    let (title, artist, url) = (next(), next(), next());
    let song = Song { title, artist, playing: state == "playing", cover: None, shuffle: shuffle as u8, repeat: if repeat { 2 } else { 0 }, can_shuffle, can_repeat };
    Some((song, volume, url))
}

fn press(p: Press) -> bool {
    let what = match p {
        Press::PlayPause => "playpause",
        Press::Next => "next track",
        Press::Prev => "previous track",
        Press::Shuffle => "set shuffling to not shuffling",
        Press::Repeat => "set repeating to not repeating",
    };
    script(&format!("tell application \"Spotify\" to {what}")).is_some()
}

/// A png as a cover.
pub fn png(raw: &[u8]) -> sys::Result<Cover> {
    let p = tiny_skia::Pixmap::decode_png(raw).map_err(no)?;
    let bgra = p.data().as_chunks::<4>().0.iter().flat_map(|c| [c[2], c[1], c[0], c[3]]).collect();
    Ok(Cover { w: p.width() as usize, h: p.height() as usize, bgra })
}

/// Gets the cover from Spotify's own picture server. sips of the Mac makes it small and a png.
fn cover(url: &str) -> sys::Result<Cover> {
    let (host, path) = url.split_once("://").and_then(|u| u.1.split_once('/')).ok_or_else(|| no("no cover"))?;
    if ![".scdn.co", ".spotifycdn.com"].iter().any(|h| host.ends_with(h)) {
        return Err(no("the cover is not at Spotify"));
    }
    let r = http::get(host, &format!("/{path}"), "")?;
    if r.status != 200 {
        return Err(no(r.status));
    }
    let at = |end: &str| std::env::temp_dir().join(format!("notch-cover-{}.{end}", std::process::id()));
    let (from, to) = (at("jpg"), at("png"));
    std::fs::write(&from, &r.body)?;
    sys::ask("/usr/bin/sips", &["-s", "format", "png", "-Z", COVER, &from.to_string_lossy(), "--out", &to.to_string_lossy()]).ok_or_else(|| no("sips"))?;
    png(&std::fs::read(to)?)
}

pub fn run(hub: &Hub, rx: Receiver<Msg>, _tx: Sender<Msg>, _player: &str, exe: &str) {
    let (mut open, mut url, mut art) = (false, String::new(), None);
    loop {
        let runs = pids(&[exe]).is_some_and(|p| !p.is_empty());
        let got = runs.then(|| script(ASK)).flatten().and_then(|s| read(&s));
        let pause = if open && got.is_some() { OPEN } else if got.as_ref().is_some_and(|g| g.0.playing) { PLAYS } else { REST };
        let show = got.map(|(mut song, volume, at)| {
            if at != url {
                art = if at.is_empty() { None } else { cover(&at).inspect_err(|e| eprintln!("cover: {e}")).ok().map(Arc::new) };
                url = at;
            }
            song.cover = art.clone();
            (song, volume)
        });
        hub.live(|l: &mut Live| (l.song, l.volume) = show.unzip());
        let mut news = rx.recv_timeout(pause).ok().into_iter().chain(rx.try_iter()).collect::<Vec<_>>().into_iter().peekable();
        while let Some(m) = news.next() {
            match m {
                Msg::Look(on) => open = on,
                Msg::Press(p) => {
                    // none of this starts Spotify by itself
                    if runs && press(p) && news.peek().is_none() {
                        std::thread::sleep(SETTLE);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_spotify_says() {
        let (s, v, url) = read("playing\ntrue\nfalse\ntrue\nfalse\n70\nA song\nA band\nhttps://i.scdn.co/image/ab").unwrap();
        assert_eq!((s.title.as_str(), s.artist.as_str(), s.playing, s.shuffle, s.repeat, s.can_shuffle, s.can_repeat), ("A song", "A band", true, 1, 0, true, false));
        assert_eq!((v, url.as_str()), (0.7, "https://i.scdn.co/image/ab"));
        let (s, ..) = read("stopped\nfalse\ntrue\ntrue\ntrue\n0").unwrap();
        assert_eq!((s.title.as_str(), s.playing, s.repeat), ("", false, 2));
        assert!(read("").is_none() && read("playing\ntrue").is_none());
    }

    #[test]
    fn a_cover_comes_from_spotify_or_not_at_all() {
        assert!(["", "x", "https://example.com/a", "file:///etc/hosts"].iter().all(|u| cover(u).is_err()));
    }

    #[test]
    fn covers_are_read_and_shrunk() {
        let mut p = tiny_skia::Pixmap::new(30, 30).unwrap();
        for (i, c) in p.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *c = if i % 30 < 15 { [0, 0, 255, 255] } else { [255, 0, 0, 255] };
        }
        let c = png(&p.encode_png().unwrap()).unwrap();
        assert_eq!((c.w, c.h, &c.bgra[..4]), (30, 30, &[255, 0, 0, 255][..]));
        let s = c.square(3);
        assert_eq!((s.len(), &s[..12]), (36, &[255, 0, 0, 255, 128, 0, 128, 255, 0, 0, 255, 255][..]));
        assert_eq!(c.square(50).len(), 50 * 50 * 4);
        assert!(png(b"not a picture").is_err() && png(b"").is_err());
    }
}
