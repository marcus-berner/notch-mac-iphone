//! The Gmail half of the inbox swipe: reads the newest emails, and takes the Inbox
//! label off or puts it back. In Gmail that is all archiving is. Port of the network
//! half of notch/inbox.py. One thread and one login, let go after a quiet minute.
use super::mail::{Imap, Wire, connect, login};
use super::{Hub, Say};
use crate::capture::inbox::Letter;
use crate::data::clock::Local;
use crate::shell::quote;
use fancy_regex::{Captures, Regex};
use mailparse::body::Body;
use mailparse::{MailAddr, MailHeaderMap, ParsedMail, addrparse_header};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

const NEWEST: usize = 60; // emails for each round
const PART: usize = 24_000; // bytes of each, enough for the first lines
const QUIET: Duration = Duration::from_secs(60);

pub enum Ask {
    Load,
    Move(u64, bool), // out of the inbox, or back in
}

pub fn start(hub: Arc<Hub>, app: PathBuf) -> Sender<Ask> {
    let (tx, rx) = channel();
    crate::threads::spawn("inbox", move || run(&hub, &app, &rx));
    tx
}

fn run(hub: &Hub, app: &std::path::Path, rx: &Receiver<Ask>) {
    let mut open = None; // the connection
    loop {
        let ask = match rx.recv_timeout(QUIET) {
            Ok(a) => a,
            Err(RecvTimeoutError::Timeout) => {
                open = None;
                match rx.recv() {
                    Ok(a) => a,
                    Err(_) => return,
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some((user, pass)) = login(app) else {
            hub.say(Say::Letters(Err("Gmail is not set up in the notch .env".into())));
            continue;
        };
        let mut once = |fresh: bool| -> io::Result<Option<Vec<Letter>>> {
            if fresh {
                open = None;
            }
            let m = match &mut open {
                Some(m) => m,
                None => {
                    let mut m = Imap::new(connect()?);
                    m.login(&user, &pass)?;
                    open.insert(m)
                }
            };
            match ask {
                Ask::Load => load(m, &user).map(Some),
                Ask::Move(id, back) => shift(m, id, back).map(|()| None),
            }
        };
        // an old connection may be dead by now, so the first miss gets a new one
        let got = once(false).or_else(|_| once(true));
        match got {
            Ok(Some(all)) => hub.say(Say::Letters(Ok(all))),
            Ok(None) => {}
            Err(e) => {
                open = None;
                eprintln!("inbox: {e}");
                hub.say(Say::Letters(Err("Gmail did not answer, try again".into())));
            }
        }
    }
}

fn numbers<S: Wire>(m: &mut Imap<S>, what: &str) -> io::Result<Vec<u64>> {
    let found = m.ask(&format!("UID SEARCH {what}"))?;
    let ids = found.iter().filter_map(|a| a.text.strip_prefix("* SEARCH")).flat_map(str::split_whitespace);
    Ok(ids.filter_map(|n| n.parse().ok()).collect())
}

/// The newest emails in the inbox, newest first. EXAMINE and PEEK mark nothing as read.
pub fn load<S: Wire>(m: &mut Imap<S>, user: &str) -> io::Result<Vec<Letter>> {
    m.ask("EXAMINE INBOX")?;
    let ids = numbers(m, "ALL")?;
    let ids: Vec<String> = ids[ids.len().saturating_sub(NEWEST)..].iter().map(u64::to_string).collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let what = format!("(X-GM-MSGID X-GM-THRID FLAGS BODY.PEEK[]<0.{PART}>)");
    let got = m.ask(&format!("UID FETCH {} {what}", ids.join(",")))?;
    let mut all: Vec<(u64, Letter)> = got
        .iter()
        .filter_map(|a| Some((field(&a.text, "UID")?, letter(&a.text, a.blocks.first()?, user)?)))
        .collect();
    all.sort_by_key(|(uid, _)| std::cmp::Reverse(*uid));
    Ok(all.into_iter().map(|(_, l)| l).collect())
}

/// Archive one email, or put it back in the inbox.
pub fn shift<S: Wire>(m: &mut Imap<S>, id: u64, back: bool) -> io::Result<()> {
    m.ask("SELECT \"[Gmail]/All Mail\"")?;
    for u in numbers(m, &format!("X-GM-MSGID {id}"))? {
        m.ask(&format!("UID STORE {u} {}X-GM-LABELS (\\Inbox)", if back { '+' } else { '-' }))?;
        if !back {
            m.ask(&format!("UID STORE {u} +FLAGS (\\Seen)"))?;
        }
    }
    Ok(())
}

/// The number after a word like UID in Gmail's answer.
fn field(s: &str, name: &str) -> Option<u64> {
    let mut words = s.split([' ', '(', ')']);
    words.find(|w| *w == name)?;
    words.next()?.parse().ok()
}

fn letter(head: &str, raw: &[u8], user: &str) -> Option<Letter> {
    let mail = mailparse::parse_mail(raw).ok()?;
    let h = &mail.headers;
    let (name, addr) = match h.get_first_header("From") {
        Some(f) => match addrparse_header(f).ok().and_then(|l| l.first().cloned()) {
            Some(MailAddr::Single(s)) => (s.display_name.unwrap_or_default(), s.addr),
            _ => (f.get_value(), String::new()),
        },
        None => Default::default(),
    };
    let date = h.get_first_value("Date").and_then(|d| mailparse::dateparse(&d).ok());
    let subject = h.get_first_value("Subject").filter(|s| !s.trim().is_empty());
    let link = |t| format!("https://mail.google.com/mail/?authuser={}#all/thread-f:{t}", quote(user));
    Some(Letter {
        id: field(head, "X-GM-MSGID")?,
        who: if name.is_empty() { addr.clone() } else { name },
        addr,
        subject: subject.unwrap_or_else(|| "(no subject)".into()),
        text: words(&mail),
        when: date.and_then(|t| Local::from_unix(t as f64)),
        unread: !head.contains("\\Seen"),
        url: field(head, "X-GM-THRID").map(link).unwrap_or_default(),
    })
}

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a pattern of ours")
}

/// The first readable words of an email, on one line.
pub fn words(mail: &ParsedMail) -> String {
    static HIDDEN: LazyLock<Regex> = LazyLock::new(|| re(r"(?is)<(script|style)\b.*?</\1>"));
    static TAG: LazyLock<Regex> = LazyLock::new(|| re(r"<[^>]+>"));
    static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^>.*$"));
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| re(r"\nOn .{5,80}wrote:"));
    let attached = |p: &ParsedMail| p.get_content_disposition().params.contains_key("filename") || p.ctype.params.contains_key("name");
    let plain = mail.parts().find(|p| p.ctype.mimetype == "text/plain" && !attached(p));
    let Some(part) = plain.or_else(|| mail.parts().find(|p| p.ctype.mimetype == "text/html")) else { return String::new() };
    let mut t = body(part);
    if part.ctype.mimetype == "text/html" {
        // a pattern that gives up on a strange page leaves the text as it was
        t = HIDDEN.try_replacen(&t, 0, " ").map(|s| s.into_owned()).unwrap_or(t);
        t = unescape(&TAG.replace_all(&t, " "));
    }
    let t = t.replace("\r\n", "\n");
    let t = QUOTED.replace_all(&t, " ");
    let end = BEFORE.find(&t).ok().flatten().map_or(t.len(), |m| m.start());
    let one = t[..end].split_whitespace().collect::<Vec<_>>().join(" ");
    one.chars().take(400).collect()
}

/// The text of one part. Only the start of a long email is read, so base64 can stop
/// in the middle of a letter.
fn body(p: &ParsedMail) -> String {
    if let Ok(t) = p.get_body() {
        return t;
    }
    match p.get_body_encoded() {
        Body::Base64(b) => String::from_utf8_lossy(&unbase64(b.get_raw())).into(),
        _ => String::new(),
    }
}

fn unbase64(raw: &[u8]) -> Vec<u8> {
    let (mut out, mut bits, mut n) = (vec![], 0u32, 0);
    for c in raw {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    out
}

/// &amp; and friends, the ones that show up in emails.
fn unescape(s: &str) -> String {
    static CODE: LazyLock<Regex> = LazyLock::new(|| re(r"&(#[xX]?[0-9a-fA-F]{1,6}|[a-zA-Z]{2,8});"));
    let one = |c: &Captures| -> String {
        let name = &c[1];
        if let Some(n) = name.strip_prefix('#') {
            let v = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16),
                None => n.parse(),
            };
            return v.ok().and_then(char::from_u32).map_or(String::new(), String::from);
        }
        match name {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
            "zwnj" | "zwj" | "shy" => "",
            "rsquo" => "\u{2019}",
            "lsquo" => "\u{2018}",
            "ldquo" => "\u{201c}",
            "rdquo" => "\u{201d}",
            "ndash" => "\u{2013}",
            "mdash" => "\u{2014}",
            "hellip" => "…",
            "middot" => "·",
            "bull" => "•",
            "copy" => "©",
            "reg" => "®",
            "trade" => "™",
            "euro" => "€",
            "pound" => "£",
            "eacute" => "é",
            "egrave" => "è",
            "agrave" => "à",
            "ccedil" => "ç",
            _ => &c[0],
        }
        .into()
    };
    CODE.replace_all(s, one).into_owned()
}
