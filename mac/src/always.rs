//! "Always allow" on a permission question. Decides whether a command may ever be
//! covered, and remembers what he allowed until that chat ends.
//! Everything is refused unless it is on a list here. The lists hold only things that
//! read. Nothing that deletes, sends, pushes or costs money, and nothing that could
//! run another program, may be added. Nothing here asks the system, so all of it can be tested.
use crate::data::claude::Ask;
use serde_json::Value;

#[cfg(test)]
mod tests;

/// What one tap covers. `key` is the same for every command it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover {
    pub key: String,
    pub name: String, // "cat", for the button
    pub risk: String, // one line, what he gives away
}

/// What he allowed. Kept in memory only, so a restart of the notch forgets it too.
#[derive(Default)]
pub struct Rules(Vec<(String, String, String)>); // chat, when it began, what

impl Rules {
    /// False when this one can not be covered.
    pub fn add(&mut self, a: &Ask) -> bool {
        let Some(c) = cover(a) else { return false };
        if !self.0.iter().any(|r| *r == rule(a, &c)) {
            self.0.push(rule(a, &c));
        }
        true
    }
    /// Each command is judged again, the rule alone is never enough.
    pub fn allows(&self, a: &Ask) -> bool {
        cover(a).is_some_and(|c| self.0.contains(&rule(a, &c)))
    }
    /// Only the chats that are still open keep theirs.
    pub fn keep(&mut self, open: impl Fn(&str) -> bool) {
        self.0.retain(|r| open(&r.0));
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A chat that is opened again begins anew, so the old rule does not fit any more.
fn rule(a: &Ask, c: &Cover) -> (String, String, String) {
    (a.sid.clone(), a.began.to_bits().to_string(), c.key.clone())
}

/// What a program may be given. A word that starts with a dash must be on a list.
struct Prog {
    names: &'static [&'static str], // the first one is the key
    reads: bool,                    // shows what is in a file, not only its name
    stars: bool,                    // * and ? may stand in its words
    letters: &'static str,          // short flags that may stand together, -la
    flags: &'static [&'static str], // whole ones, one that ends with = takes any value
    words: bool,                    // takes anything besides flags
}

const BASH: [Prog; 12] = [
    Prog {
        names: &["ls"],
        reads: false,
        stars: false,
        letters: "1aAbBcCdFghiklLmnNopqQrRsStuUvxXZ",
        flags: &["--all", "--almost-all", "--recursive", "--reverse", "--human-readable", "--full-time", "--color=", "--sort=", "--time="],
        words: true,
    },
    Prog { names: &["pwd"], reads: false, stars: false, letters: "", flags: &[], words: false },
    Prog { names: &["cat"], reads: true, stars: false, letters: "nbsAEvTet", flags: &["--number"], words: true },
    Prog { names: &["head"], reads: true, stars: false, letters: "ncqv0123456789", flags: &["--lines=", "--bytes="], words: true },
    // never -f, it would not end
    Prog { names: &["tail"], reads: true, stars: false, letters: "ncqv0123456789", flags: &["--lines=", "--bytes="], words: true },
    Prog { names: &["wc"], reads: false, stars: false, letters: "lwcmL", flags: &["--lines", "--words", "--bytes", "--chars"], words: true },
    // never a whole folder (-r, -R, -d), that would go through the private files too
    Prog {
        names: &["grep"],
        reads: true,
        stars: true,
        letters: "incvwxlLhHoeEFqsabABCm0123456789",
        flags: &["--ignore-case", "--line-number", "--count", "--color="],
        words: true,
    },
    Prog { names: &["stat"], reads: false, stars: false, letters: "Lft", flags: &[], words: true },
    Prog { names: &["file"], reads: false, stars: false, letters: "biL", flags: &["--brief", "--mime-type"], words: true },
    Prog { names: &["du"], reads: false, stars: false, letters: "hsackmbx", flags: &["--max-depth=", "--summarize", "--human-readable"], words: true },
    Prog { names: &["df"], reads: false, stars: false, letters: "hTakm", flags: &["--human-readable"], words: true },
    Prog {
        names: &["find"],
        reads: false,
        stars: true,
        letters: "",
        flags: &[
            "-name", "-iname", "-path", "-ipath", "-type", "-maxdepth", "-mindepth", "-size", "-mtime", "-mmin", "-newer", "-empty",
            "-not", "-o", "-or", "-a", "-and", "-print", "-print0", "-prune",
        ],
        words: true,
    },
];

/// Only this one. All the others, git log too, can start a program that a repo names in its settings.
const GIT: Prog = Prog {
    names: &["git rev-parse"],
    reads: false,
    stars: false,
    letters: "",
    flags: &["--show-toplevel", "--abbrev-ref", "--short", "--git-dir", "--is-inside-work-tree", "--verify", "--show-prefix"],
    words: true,
};

const POWERSHELL: [Prog; 6] = [
    Prog {
        names: &["get-childitem", "gci", "ls", "dir"],
        reads: false,
        stars: true,
        letters: "",
        flags: &["-path", "-literalpath", "-filter", "-include", "-exclude", "-recurse", "-depth", "-file", "-directory", "-force", "-name", "-hidden"],
        words: true,
    },
    // never -Wait, it would not end
    Prog {
        names: &["get-content", "gc", "cat", "type"],
        reads: true,
        stars: false,
        letters: "",
        flags: &["-path", "-literalpath", "-totalcount", "-tail", "-raw", "-encoding", "-head", "-first", "-last"],
        words: true,
    },
    Prog { names: &["get-item", "gi"], reads: false, stars: false, letters: "", flags: &["-path", "-literalpath", "-force"], words: true },
    Prog { names: &["get-location", "gl", "pwd"], reads: false, stars: false, letters: "", flags: &[], words: false },
    Prog { names: &["test-path"], reads: false, stars: true, letters: "", flags: &["-path", "-literalpath", "-pathtype"], words: true },
    Prog {
        names: &["select-string", "sls"],
        reads: true,
        stars: false,
        letters: "",
        flags: &["-path", "-literalpath", "-pattern", "-simplematch", "-casesensitive", "-quiet", "-list", "-notmatch", "-context"],
        words: true,
    },
];

/// His connected accounts, by the whole name of the tool. Only the ones that look something up.
const LOOKUPS: [(&str, &str, &[&str]); 4] = [
    ("mcp__claude_ai_Gmail__", "your email", &["get_message", "get_thread", "search_threads", "list_drafts", "list_labels"]),
    ("mcp__claude_ai_Google_Calendar__", "your calendar", &["get_event", "list_events", "list_calendars", "search_events"]),
    ("mcp__claude_ai_Google_Drive__", "your Drive", &["get_file_metadata", "read_file_content", "search_files", "list_recent_files"]),
    ("mcp__claude_ai_Google_Docs__", "your Google Docs", &["read_doc"]),
];

/// A path or a word with one of these is his business, it asks every time.
const PRIVATE: [&str; 35] = [
    "personal", "private", "secret", "token", "passw", "pwd", "passcode", "credential", "wallet", "bank", "cookie", "login", "clipboard",
    "key", "id_rsa", "id_ed25519", ".pem", ".pfx", ".p12", ".kdbx", "netrc", "npmrc", "appdata", "history", "ntuser", "shadow", "hosts.yml",
    "tax", "passport", "health", "id_ecdsa", ".ppk",
    // two old names of AppData, Windows still follows them
    "application data", "local settings",
    "library", // where a Mac keeps logins, mail, messages and what starts by itself
];

const LISTS: &str = "Risk, it can list any folder, private names too,";

/// None when it must ask every time.
pub fn cover(a: &Ask) -> Option<Cover> {
    let input = a.input.as_ref()?;
    let yes = |k: &str| input.get(k).is_some_and(|v| *v != Value::Bool(false));
    // no start time means an old hook, then nothing says when the chat ends.
    // a helper inside the chat is not the one he said yes to
    if a.helper || a.began <= 0.0 || a.sid.is_empty() || a.mode == "plan" || yes("dangerouslyDisableSandbox") || yes("run_in_background") {
        return None;
    }
    // "ids.md" says nothing when the chat itself is in a private folder
    path(Some(a.cwd.as_str()).filter(|c| rooted(c))?, true, false)?;
    // names of what else it was called with, a new one could mean anything
    let only = |ok: &[&str]| match input.get("more") {
        None => true,
        Some(Value::Array(l)) => l.iter().all(|k| k.as_str().is_some_and(|k| ok.contains(&k))),
        _ => false,
    };
    let text = |k: &str| input.get(k).and_then(Value::as_str);
    let ends = "without asking until this chat ends";
    let made = |key: String, name: &str, what: String| Some(Cover { key, name: name.into(), risk: format!("{what} {ends}") });
    match a.tool.as_str() {
        t @ ("Bash" | "PowerShell") if only(&["description", "timeout"]) => {
            let (name, reads) = shell(text("command")?, t == "PowerShell")?;
            let what = match name {
                _ if reads => "Risk, it can read any file".into(),
                "ls" | "find" | "du" | "get-childitem" => LISTS.into(),
                _ => format!("Risk, it can run {name}"),
            };
            made(format!("{t} {name}"), name, what)
        }
        "Read" if only(&["offset", "limit", "pages"]) => {
            path(text("file_path").filter(|p| rooted(p))?, true, false)?;
            made("Read".into(), "Read", "Risk, it can read any file".into())
        }
        "Glob" if only(&[]) => {
            path(text("pattern")?, false, true)?;
            path(text("path").unwrap_or("."), false, true)?;
            made("Glob".into(), "Glob", LISTS.into())
        }
        t => {
            let (_, whose, _) = LOOKUPS.iter().find(|(pre, _, all)| t.strip_prefix(pre).is_some_and(|n| all.contains(&n)))?;
            let short = t.rsplit("__").next()?.replace('_', " ");
            made(t.into(), &short, format!("Risk, it can read {whose}"))
        }
    }
}

/// The program of one plain command, and whether it shows what is in files.
fn shell(line: &str, ps: bool) -> Option<(&'static str, bool)> {
    let words = split(line, ps)?;
    let (first, mut rest) = words.split_first()?;
    if first.quoted {
        return None;
    }
    let p = if ps {
        let low = first.text.to_ascii_lowercase();
        POWERSHELL.iter().find(|p| p.names.contains(&low.as_str()))?
    } else if first.text == "git" {
        let (sub, more) = rest.split_first()?;
        rest = more;
        // a..b goes and gets what is missing, with the program the repo names for that
        let fine = sub.text == "rev-parse" && !sub.quoted && !more.iter().any(|w| w.text.contains(".."));
        fine.then_some(&GIT)?
    } else {
        BASH.iter().find(|p| p.names.contains(&first.text.as_str()))?
    };
    for w in rest {
        let flag = if ps { w.text.to_ascii_lowercase() } else { w.text.clone() };
        if let Some(short) = flag.strip_prefix('-') {
            let known = p.flags.iter().any(|f| if f.ends_with('=') { flag.starts_with(f) } else { flag == *f });
            if !known && (short.is_empty() || !short.chars().all(|c| p.letters.contains(c))) {
                return None;
            }
        } else if !p.words {
            return None;
        }
        // in PowerShell a star opens files even inside quotes, in Bash only outside of them
        if w.text.contains(['*', '?']) && !(p.stars && (ps || w.quoted)) {
            return None;
        }
        path(&w.text, p.reads, p.stars)?;
    }
    (!p.reads || whole_paths(p.names[0], rest, ps)).then_some((p.names[0], p.reads))
}

/// Every file it reads must be named from the top. "notes.md" alone could be in a private
/// folder, the chat may have gone there before and the question does not say where it is.
fn whole_paths(name: &str, words: &[Word], ps: bool) -> bool {
    let counts: &[&str] = match name {
        "head" | "tail" => &["-n", "-c"],
        "grep" => &["-A", "-B", "-C", "-m"],
        _ if ps => &["-totalcount", "-tail", "-head", "-first", "-last", "-context"],
        _ => &[],
    };
    let flag = |w: &Word, l: &[&str]| l.iter().any(|f| if ps { w.text.eq_ignore_ascii_case(f) } else { w.text == *f });
    // the first word is what to look for, unless a flag says that already
    let mut looks = match name {
        "grep" => !words.iter().any(|w| w.text.starts_with('-') && !w.text.starts_with("--") && w.text.contains('e')),
        "select-string" => !words.iter().any(|w| flag(w, &["-pattern", "-path", "-literalpath"])),
        _ => false,
    };
    words.iter().enumerate().all(|(i, w)| {
        let after = |l: &[&str]| i > 0 && flag(&words[i - 1], l);
        w.text.starts_with('-')
            || (after(counts) && w.text.chars().all(|c| c.is_ascii_digit()))
            || (name == "select-string" && after(&["-pattern"]))
            || std::mem::take(&mut looks)
            || if ps { w.text.split(',').all(rooted) } else { rooted(&w.text) }
    })
}

fn rooted(word: &str) -> bool {
    let w = word.replace('\\', "/");
    w.starts_with('/') || w == "~" || w.starts_with("~/") || w.get(1..3) == Some(":/")
}

struct Word {
    text: String, // without its quotes
    quoted: bool, // all of it
}

/// The words of one command. None for anything that is more than a program and its words.
fn split(line: &str, ps: bool) -> Option<Vec<Word>> {
    const PLAIN: &str = " -_./,=:+~*?";
    let fine = |c: char| c.is_ascii_alphanumeric() || PLAIN.contains(c) || (ps && c == '\\');
    if line.len() > 400 || !line.chars().all(|c| fine(c) || c == '"' || c == '\'') {
        return None;
    }
    let mut out: Vec<Word> = vec![];
    let mut now: Option<Word> = None;
    let mut quote = None;
    let mut chars = line.trim_matches(' ').chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => {
                quote = None;
                // a quote must close its word, "a"b and "a""b" are read differently by each shell
                if chars.peek().is_some_and(|c| *c != ' ') {
                    return None;
                }
            }
            Some(_) if c == '"' || c == '\'' => return None,
            Some(_) => now.as_mut()?.text.push(c),
            None if c == '"' || c == '\'' => {
                if now.is_some() {
                    return None; // and it must open it
                }
                quote = Some(c);
                now = Some(Word { text: String::new(), quoted: true });
            }
            None if c == ' ' => out.extend(now.take()),
            None => now.get_or_insert(Word { text: String::new(), quoted: false }).text.push(c),
        }
    }
    out.extend(now);
    (quote.is_none() && !out.is_empty()).then_some(out)
}

/// None when a word could reach another computer, a device, or something private.
fn path(word: &str, reads: bool, stars: bool) -> Option<()> {
    let low = word.to_ascii_lowercase().replace('\\', "/");
    let bad = !word.chars().all(|c| c == ' ' || c.is_ascii_graphic())
        || low.contains("//") // another computer, or a web address
        || low.contains("/??/") // the same, the way Windows writes it inside
        || low.contains("/dev/")
        || low.contains("/proc")
        || low.contains("/net/") // a Mac opens other computers there
        || (!stars && low.contains(['*', '?']))
        || low.contains(['$', '%', '`', '|', '<', '>', ';', '&']);
    // a colon only behind a drive letter, not Env: or a stream of a file
    let drive = |i: usize| i == 1 && low.as_bytes()[0].is_ascii_alphabetic() && low.as_bytes().get(2).is_none_or(|c| *c == b'/');
    // ~ only as the own folder, PERSON~1 is a short name that hides the real one
    let home = |i: usize| i == 0 && low.as_bytes().get(1).is_none_or(|c| *c == b'/');
    if bad || low.match_indices(':').any(|(i, _)| !drive(i)) || low.match_indices('~').any(|(i, _)| !home(i)) {
        return None;
    }
    // settings folders like .ssh and files like .env hold logins
    let hidden = |part: &str| part.starts_with('.') && !matches!(part, "." | "..");
    if low.contains(".env") || PRIVATE.iter().any(|p| low.contains(p)) || (reads && low.split(['/', ' ', ',', '=']).any(hidden)) {
        return None;
    }
    Some(())
}
