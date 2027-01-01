//! His own word list for dictation, words.json in the notch folder. `words` go into the
//! hint so they get spelled right, `fixes` are swapped in afterwards. Port of notch/words.py.
//! `snippets` are whole texts, one is pasted when he says its short phrase and nothing else.
use super::files::{self, Read, Store};
use fancy_regex::{NoExpand, Regex, escape};
use serde_json::{Map, Value, json};
use std::io;
use std::path::{Path, PathBuf};

const LONGEST: usize = 20_000; // letters in a saved text
const HINT_MAX: usize = 700; // letters, Whisper reads about 224 pieces of words at most
// Whisper says these on silence or noise
const GHOSTS: [&str; 21] = [
    "thank you", "thank you very much", "thank you so much", "thanks", "thanks for watching", "thank you for watching",
    "thank you so much for watching", "please subscribe", "you", "bye", "bye bye", "so", "um", "uh", "hmm", "okay", "ok", "oh",
    "subtitles by the amaraorg community", "transcribed by", "",
];

/// True when the whole text is one of Whisper's silence phrases.
pub fn ghost(text: &str) -> bool {
    let plain: String = text.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || *c == ' ').collect();
    GHOSTS.contains(&plain.trim())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub words: Vec<String>,
    pub fixes: Vec<(String, String)>, // heard, wanted
    pub snippets: Vec<(String, String)>, // the phrase, its text
}

impl Words {
    pub fn load(store: &Store) -> Words {
        files::json(&store.at("words.json")).map(|v| Words::from(&v)).unwrap_or_default()
    }

    /// What dictation should spell right, his own words first.
    pub fn hint(&self, base: &str) -> String {
        let low = base.to_lowercase();
        let mine: Vec<&str> = self.words.iter().map(String::as_str).filter(|w| !low.contains(&w.to_lowercase())).collect();
        let all = if mine.is_empty() { base.to_string() } else { mine.join(", ") + ", " + base };
        match all.char_indices().nth(HINT_MAX) {
            None => all,
            Some((i, _)) => all[..i].rsplit_once(',').map_or(&all[..i], |(a, _)| a).to_string() + ".",
        }
    }

    /// Swaps in his fixes, whole words, any case, the longest first.
    pub fn fix(&self, text: &str) -> String {
        let mut fixes: Vec<_> = self.fixes.iter().collect();
        fixes.sort_by_key(|(h, _)| std::cmp::Reverse(h.chars().count()));
        fixes.into_iter().fold(text.to_string(), |t, (heard, want)| {
            match Regex::new(&format!(r"(?i)(?<!\w){}(?!\w)", escape(heard))) {
                Ok(r) => r.replace_all(&t, NoExpand(want)).into_owned(),
                Err(_) => t,
            }
        })
    }

    /// The text he saved for this, only when the phrase is all he said.
    pub fn snippet(&self, said: &str) -> Option<&str> {
        let said = letters(said);
        let hit = |p: &str| letters(p) == said || letters(&self.fix(p)) == said;
        self.snippets.iter().find(|(p, _)| !said.is_empty() && hit(p)).map(|(_, t)| t.as_str())
    }

    fn save(self, path: &Path) -> io::Result<()> {
        let map = |l: Vec<(String, String)>| l.into_iter().map(|(k, v)| (k, v.into())).collect::<Map<String, Value>>();
        let all = json!({"words": self.words, "fixes": map(self.fixes), "snippets": map(self.snippets)});
        files::save(path, serde_json::to_string_pretty(&all)?.as_bytes())
    }

    fn from(v: &Value) -> Words {
        let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from).trim().to_string();
        let list = v.get("words").and_then(Value::as_array).into_iter().flatten().map(text);
        let pairs = |key: &str| {
            let all = v.get(key).and_then(Value::as_object).into_iter().flatten();
            all.map(|(k, v)| (k.trim().to_string(), text(v))).filter(|(k, _)| !k.is_empty()).collect()
        };
        Words {
            words: list.filter(|w| !w.is_empty()).collect(),
            fixes: pairs("fixes"),
            snippets: pairs("snippets"),
        }
    }
}

/// Small letters and numbers only. Dictation puts in stops, commas and hyphens as it likes.
fn letters(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// What follows "snippet" in Alt+Space, the phrase and its text. No text means what he
/// copied last, that way it can have many lines.
///   snippet my address = 1 Main Street
///   snippet sign off
pub fn parse_snippet(rest: &str) -> Option<(String, Option<String>)> {
    let (phrase, text) = rest.split_once('=').map_or((rest, None), |(p, t)| (p, Some(t.trim().to_string())));
    let phrase = phrase.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    (!letters(&phrase).is_empty() && phrase.split(' ').count() <= 5).then_some((phrase, text))
}

/// What follows "word" in Alt+Space, as the word and how it was heard.
///   word Boombox           ("Boombox", "boombox")
///   word boombocks = Boombox  ("Boombox", "boombocks")
/// "word doc for Sam" is not one.
pub fn parse(rest: &str) -> Option<(String, String)> {
    let rest = rest.trim();
    if let Some((heard, want)) = rest.split_once('=') {
        let (heard, want) = (heard.trim(), want.trim());
        return (!heard.is_empty() && !want.is_empty()).then(|| (want.into(), heard.into()));
    }
    let low = rest.to_lowercase();
    let first = low.split_whitespace().next()?;
    if rest.split_whitespace().count() > 3 || ["doc", "document", "file", "docs"].contains(&first) {
        return None;
    }
    let heard = if low == rest { String::new() } else { low };
    Some((rest.into(), heard))
}

fn to_change(store: &Store) -> io::Result<(PathBuf, Words)> {
    store.may_write()?;
    let path = store.at("words.json");
    let w = match files::read(&path) {
        Read::Json(v) => Words::from(&v),
        Read::Missing => Words::default(),
        Read::Broken => return Err(io::Error::other("the word list is busy")), // never write over it
    };
    Ok((path, w))
}

/// Saves the text for a phrase, or forgets the phrase when the text is empty.
pub fn add_snippet(store: &Store, phrase: &str, text: &str) -> io::Result<String> {
    let no = |why: &str| Err(io::Error::other(why));
    if ghost(phrase) {
        return no("dictation hears that one in plain noise, pick other words");
    }
    if text.chars().count() > LONGEST {
        return no("the text is too long");
    }
    let (path, mut w) = to_change(store)?;
    let before = w.snippets.len();
    w.snippets.retain(|(p, _)| letters(p) != letters(phrase));
    let said = match (text.trim().is_empty(), w.snippets.len() < before) {
        (true, false) => return no("there is no text for it"),
        (true, true) => format!("Forgot {phrase}"),
        _ => {
            w.snippets.push((phrase.into(), text.trim().into()));
            format!("Say {phrase} alone to paste it")
        }
    };
    w.save(&path)?;
    Ok(said)
}

/// Adds a word, and a fix when it is heard another way. Gives what to tell him.
pub fn add(store: &Store, word: &str, heard: &str) -> io::Result<String> {
    let (path, mut w) = to_change(store)?;
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    if !w.words.iter().any(|x| same(x, word)) {
        w.words.insert(0, word.into()); // newest first, so the hint keeps it
    }
    if !heard.is_empty() && heard != word {
        match w.fixes.iter_mut().find(|(h, _)| h == heard) {
            Some(f) => f.1 = word.into(),
            None => w.fixes.push((heard.into(), word.into())),
        }
    }
    w.save(&path)?;
    let not = if heard.is_empty() || same(heard, word) { String::new() } else { format!(", not {heard}") };
    Ok(format!("Dictation will spell {word}{not}"))
}
