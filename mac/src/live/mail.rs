//! Reply alert. Watches Gmail for a reply from anyone in "Waiting on others" in
//! Now.md. Port of notch/mail.py. Read only, it never marks mail read.
//!
//! One connection does both jobs: it waits for Gmail to say something landed
//! (IMAP IDLE), looks, and waits again. Python logs in anew for every look.
use super::{Hub, Link};
use crate::data::clock::{Local, MONTHS, unix};
use crate::data::files::{self, Read, Store};
use fancy_regex::Regex;
use mailparse::{MailAddr, MailHeaderMap, addrparse_header};
use native_tls::{TlsConnector, TlsStream};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{self, Error};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

const HOST: &str = "imap.gmail.com";
const NET_WAIT: Duration = Duration::from_secs(60); // a read or connect stuck this long fails
const EVERY: f64 = 300.0; // looks this often even when Gmail said nothing
const MOST: usize = 1 << 20; // no line or header block is bigger

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub who: String,
    pub subject: String,
    pub id: String,
    pub t: f64,
}

// ---- who to look for -----------------------------------------------------
/// Names under "Waiting on others", like "dana" or "pat lee".
pub fn waiting(text: &str) -> Vec<String> {
    static AND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+and\s+").unwrap());
    static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(prof|dr|mr|ms)\.?\s+").unwrap());
    let mut names: Vec<String> = Vec::new();
    let text = text.replace("\r\n", "\n");
    let Some((_, part)) = text.split_once("## Waiting on others") else { return names };
    for line in files::lines(part.split("\n## ").next().unwrap_or("")) {
        let Some(who) = line.strip_prefix("- ").and_then(|l| l.split(['(', ',', '.']).next()) else { continue };
        for one in AND.split(who).flatten() {
            let one = TITLE.replace(one.trim(), "").trim().to_lowercase();
            if one.chars().count() >= 3 && one.split_whitespace().count() <= 3 && !names.contains(&one) {
                names.push(one);
            }
        }
    }
    names
}

/// Whole word match on the sender name, or the name joined up in the address.
pub fn matches(name: &str, from: &str, addr: &str) -> bool {
    let word = Regex::new(&format!(r"\b{}\b", fancy_regex::escape(name)));
    word.is_ok_and(|w| w.is_match(from).unwrap_or(false))
        || (name.chars().count() >= 4 && addr.contains(&name.replace(' ', "")))
}

/// GMAIL_USER and GMAIL_APP_PASSWORD from the .env of the Python notch.
pub fn login(app: &Path) -> Option<(String, String)> {
    Some((secret(app, "GMAIL_USER")?, secret(app, "GMAIL_APP_PASSWORD")?.replace(' ', "")))
}

/// One line of the .env of the Python notch.
pub fn secret(app: &Path, name: &str) -> Option<String> {
    let text = files::text(&app.join(".env"));
    let line = |l: &&str| l.split_once('=').is_some_and(|(n, _)| n.trim() == name);
    let v = files::lines(&text).filter(line).last()?.split_once('=')?.1.trim().trim_matches('"').to_string();
    Some(v).filter(|v| !v.is_empty())
}

// ---- just enough IMAP ----------------------------------------------------
pub trait Wire: io::Read + io::Write {
    /// Wait until there is something to read. False when the time is up.
    fn ready(&mut self, wait: Duration) -> io::Result<bool>;
}

impl Wire for TlsStream<TcpStream> {
    fn ready(&mut self, wait: Duration) -> io::Result<bool> {
        if self.buffered_read_size().unwrap_or(0) > 0 {
            return Ok(true);
        }
        // a closed or broken connection also counts as ready, the read after it then fails
        let s = self.get_ref();
        s.set_read_timeout(Some(wait.max(Duration::from_millis(1))))?;
        let got = s.peek(&mut [0u8; 1]);
        s.set_read_timeout(Some(NET_WAIT))?;
        match got {
            Ok(_) => Ok(true),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// One answer line, with the blocks of bytes that were inside it.
pub struct Answer {
    pub text: String,
    pub blocks: Vec<Vec<u8>>,
}

pub struct Imap<S> {
    s: S,
    buf: Vec<u8>,
    tag: u32,
}

impl<S: Wire> Imap<S> {
    pub fn new(s: S) -> Self {
        Imap { s, buf: Vec::new(), tag: 0 }
    }

    /// More bytes. None left means the connection is dead (the laptop slept, the
    /// wifi changed), that must fail. The Python loop once kept asking and used a
    /// whole CPU core (Dec 27).
    fn fill(&mut self) -> io::Result<()> {
        let mut part = [0u8; 4096];
        match self.s.read(&mut part)? {
            0 => Err(Error::other("connection closed")),
            n => {
                self.buf.extend_from_slice(&part[..n]);
                Ok(())
            }
        }
    }

    fn line(&mut self) -> io::Result<String> {
        let mut from = 0;
        loop {
            if let Some(i) = memchr::memchr(b'\n', &self.buf[from..]) {
                let l: Vec<u8> = self.buf.drain(..=from + i).collect();
                return Ok(String::from_utf8_lossy(&l).trim_end_matches(['\r', '\n']).into());
            }
            from = self.buf.len();
            if from > MOST {
                return Err(Error::other("line too long"));
            }
            self.fill()?;
        }
    }

    fn answer(&mut self) -> io::Result<Answer> {
        let mut a = Answer { text: self.line()?, blocks: vec![] };
        // a line that ends in {123} goes on with 123 raw bytes and then more line
        while let Some(n) = a.text.strip_suffix('}').and_then(|t| t.rsplit_once('{')).and_then(|(_, n)| n.parse().ok()) {
            if n > MOST {
                return Err(Error::other("block too big"));
            }
            while self.buf.len() < n {
                self.fill()?;
            }
            a.blocks.push(self.buf.drain(..n).collect());
            a.text = format!("{} {}", a.text.rsplit_once('{').unwrap().0, self.line()?);
        }
        Ok(a)
    }

    fn send(&mut self, s: &str) -> io::Result<String> {
        self.tag += 1;
        let tag = format!("N{}", self.tag);
        self.s.write_all(format!("{tag} {s}\r\n").as_bytes())?;
        self.s.flush()?;
        Ok(tag + " ")
    }

    pub fn ask(&mut self, s: &str) -> io::Result<Vec<Answer>> {
        let (tag, mut out) = (self.send(s)?, vec![]);
        loop {
            let a = self.answer()?;
            match a.text.strip_prefix(&tag) {
                Some(t) if t.starts_with("OK") => return Ok(out),
                Some(t) => return Err(Error::other(t.to_string())), // never the command, it may hold the password
                None => out.push(a),
            }
        }
    }

    pub fn login(&mut self, user: &str, pass: &str) -> io::Result<()> {
        self.line()?; // the greeting
        if (user.to_string() + pass).contains(['\r', '\n']) {
            return Err(Error::other("bad login"));
        }
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        self.ask(&format!("LOGIN {} {}", q(user), q(pass))).map(drop)
    }

    pub fn open(&mut self, user: &str, pass: &str) -> io::Result<()> {
        self.login(user, pass)?;
        // All Mail, so mail that is marked read by a rule still counts. EXAMINE is read only
        self.ask("EXAMINE \"[Gmail]/All Mail\"").map(drop)
    }

    /// Wait until Gmail says something landed (true) or the time is up (false).
    pub fn idle(&mut self, secs: f64) -> io::Result<bool> {
        let tag = self.send("IDLE")?;
        let new = |l: &str| l.starts_with("* ") && l.ends_with(" EXISTS");
        let mut got = false;
        loop {
            let l = self.line()?;
            if l.starts_with('+') {
                break;
            }
            if l.starts_with(&tag) {
                return Err(Error::other("idle refused"));
            }
            got |= new(&l);
        }
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while !got {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() || (self.buf.is_empty() && !self.s.ready(left)?) {
                break;
            }
            got = new(&self.line()?);
        }
        self.s.write_all(b"DONE\r\n")?;
        self.s.flush()?;
        loop {
            let l = self.line()?;
            if l.starts_with(&tag) {
                return Ok(got);
            }
            got |= new(&l);
        }
    }

    /// Mail since yesterday that was not looked at before. The first run ever only
    /// remembers what is there.
    pub fn look(&mut self, me: &str, names: &[String], seen: &mut Option<BTreeSet<u64>>) -> io::Result<Vec<Alert>> {
        let (y, m, d) = Local::now().date().plus(-1).ymd();
        let found = self.ask(&format!("UID SEARCH SINCE {d:02}-{}-{y}", MONTHS[m as usize - 1]))?;
        let ids = found.iter().filter_map(|a| a.text.strip_prefix("* SEARCH")).flat_map(str::split_whitespace);
        let ids: Vec<u64> = ids.filter_map(|n| n.parse().ok()).collect();
        let ids = &ids[ids.len().saturating_sub(80)..];
        let Some(old) = seen else {
            *seen = Some(ids.iter().copied().collect());
            return Ok(vec![]);
        };
        let new: Vec<String> = ids.iter().filter(|i| !old.contains(i)).map(u64::to_string).collect();
        if new.is_empty() {
            return Ok(vec![]);
        }
        let what = "BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]";
        let mails = self.ask(&format!("UID FETCH {} ({what})", new.join(",")))?;
        // only now, so a connection that dies halfway loses no alert
        old.extend(new.iter().filter_map(|n| n.parse::<u64>().ok()));
        let mut out: Vec<Alert> = mails.iter().flat_map(|a| &a.blocks).filter_map(|b| alert(b, me, names)).collect();
        out.reverse();
        Ok(out)
    }
}

/// An alert when these mail headers are from someone he waits on.
pub fn alert(head: &[u8], me: &str, names: &[String]) -> Option<Alert> {
    let (h, _) = mailparse::parse_headers(head).ok()?;
    let from = h.get_first_header("From")?;
    let (name, addr) = match addrparse_header(from).ok().and_then(|l| l.first().cloned()) {
        Some(MailAddr::Single(s)) => (s.display_name.unwrap_or_default(), s.addr),
        _ => (from.get_value(), String::new()),
    };
    let subject = h.get_first_value("Subject").unwrap_or_default();
    let (low, at) = (name.to_lowercase(), addr.to_lowercase());
    let hit = if at == me.to_lowercase() {
        subject.to_lowercase().starts_with("notch test") // a mail to himself tests the alert
    } else {
        names.iter().any(|n| matches(n, &low, &at))
    };
    let id = h.get_first_value("Message-ID").unwrap_or_default();
    let id = id.trim_matches(['<', '>', ' ']).to_string();
    hit.then(|| Alert { who: if name.is_empty() { addr } else { name }, subject, id, t: unix() })
}

// ---- the thread ----------------------------------------------------------
pub fn connect() -> io::Result<TlsStream<TcpStream>> {
    let mut last = Error::other("no address");
    for a in (HOST, 993).to_socket_addrs()? {
        match TcpStream::connect_timeout(&a, NET_WAIT) {
            Ok(t) => {
                t.set_read_timeout(Some(NET_WAIT))?;
                t.set_write_timeout(Some(NET_WAIT))?;
                return TlsConnector::new().map_err(Error::other)?.connect(HOST, t).map_err(|e| Error::other(e.to_string()));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn load_seen(p: &Path) -> Option<BTreeSet<u64>> {
    loop {
        match files::read(p) {
            Read::Json(v) => {
                let one = |v: &Value| v.as_str()?.parse().ok();
                return Some(v.as_array()?.iter().filter_map(one).collect());
            }
            Read::Missing => return None,
            // the live notch is writing it
            Read::Broken if files::age(p, unix()).is_some_and(|a| a < 5.0) => std::thread::sleep(Duration::from_millis(200)),
            Read::Broken => return None,
        }
    }
}

fn save_seen(store: &Store, seen: &BTreeSet<u64>) -> io::Result<()> {
    store.may_write()?;
    let last: Vec<String> = seen.iter().skip(seen.len().saturating_sub(2000)).map(u64::to_string).collect();
    files::save(&store.at("mail_seen.json"), json!(last).to_string().as_bytes())
}

pub fn run(hub: &Hub, store: &Store, app: &Path, brain: &Path) {
    let mut seen = load_seen(&store.at("mail_seen.json"));
    let mut wait = 30;
    loop {
        let Some((user, pass)) = login(app) else {
            hub.live(|l| l.mail = Link::Off);
            std::thread::sleep(Duration::from_secs(60));
            continue;
        };
        let mut part = "connect"; // for the message only
        let mut watch = || -> io::Result<()> {
            let mut m = Imap::new(connect()?);
            part = "login";
            m.open(&user, &pass)?;
            loop {
                part = "look";
                let names = waiting(&files::text(&brain.join("Now.md")));
                let before = seen.as_ref().map(BTreeSet::len);
                let new = m.look(&user, &names, &mut seen)?;
                if let Some(s) = seen.as_ref().filter(|s| Some(s.len()) != before) {
                    let _ = save_seen(store, s);
                }
                wait = 30;
                hub.live(|l| {
                    l.mail = Link::On;
                    l.mails.splice(0..0, new);
                });
                part = "wait";
                m.idle(EVERY)?;
            }
        };
        if let Err(e) = watch() {
            eprintln!("mail, {part}: {e}");
        }
        hub.live(|l| l.mail = Link::Trying);
        std::thread::sleep(Duration::from_secs(wait));
        wait = (wait * 2).min(300); // a wrong password must not knock every 30 s
    }
}
