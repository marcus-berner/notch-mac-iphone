//! What goes on inside the chat whose row is open, read from its log and the logs of
//! its helpers. Only what was added since the last look is read, a log can be 75 MB.
use super::{Hub, checks};
use crate::data::Watches;
use crate::data::chat::{Step, Story, Tests};
use crate::data::claude::epoch;
use crate::data::clock::unix;
use memchr::memmem::{find, find_iter};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const REST: f64 = 0.7; // a busy chat writes many lines a second
const ANYWAY: f64 = 120.0; // one look this often even when nothing was reported
const QUIET: f64 = 1800.0; // a running helper that wrote nothing for so long
const KEEP: usize = 8; // chats that go on where they were read to when opened again

/// A tool that was started, until its result is in the log.
enum Call {
    Run(Option<bool>), // a test run, and whether its exit code says nothing
    Edit(String),
    Helper,
    Stop(String),
    Send,
    Task(String),
}

struct Helper {
    call: String,
    id: String, // its log is agent-<id>.jsonl, empty until it is known
    name: String,
    step: Step,
    note: String, // the last news of it, the log repeats them
}

/// One log file. Times are as in the log, they sort as text.
#[derive(Default)]
struct Log {
    at: u64,
    own_title: String,
    title: String,
    files: Vec<(String, String)>, // path and when, the latest last
    runs: usize,
    failed: usize,
    last: (String, String), // when, what
    test: (String, Tests),
    green: String,
    waiting: HashMap<String, Call>,
    plan: Vec<(String, String, Step)>, // id, words
    helpers: Vec<Helper>,
    time: String, // of the newest line that was read
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The words of a result, one text or a list of them.
fn words(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| text(&x["text"])).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

fn step(status: &str) -> Step {
    match status {
        "completed" => Step::Done,
        "in_progress" => Step::Doing,
        _ => Step::Todo,
    }
}

/// `<tag>this</tag>`
fn tag<'a>(s: &'a str, name: &str) -> &'a str {
    let from = s.split_once(&format!("<{name}>")).map_or("", |x| x.1);
    from.split_once("</").map_or("", |x| x.0)
}

fn base(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn titles(l: &[u8]) -> bool {
    l.starts_with(b"{\"type\":\"ai-title\"") || l.starts_with(b"{\"type\":\"custom-title\"")
}

impl Log {
    /// Reads the lines that were added. False when the file is not there.
    fn read(&mut self, path: &Path) -> bool {
        let Ok(mut h) = File::open(path) else { return false };
        let size = h.metadata().map_or(0, |m| m.len());
        if size < self.at {
            *self = Log::default(); // rewritten, start over
        }
        if size == self.at || h.seek(SeekFrom::Start(self.at)).is_err() {
            return true;
        }
        let (mut r, mut line) = (BufReader::with_capacity(1 << 18, h), Vec::new());
        // half a line stays for the next time
        while r.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
            self.at += line.len() as u64;
            self.line(&line);
            line.clear();
        }
        true
    }

    fn line(&mut self, l: &[u8]) {
        let has = |s: &str| find(l, s.as_bytes()).is_some();
        if l.starts_with(b"{\"type\":\"api-request") {
            return; // long, and repeats what was said before
        }
        let titled = titles(l);
        // most of a log is results of tools that do not matter here
        let answers = || {
            let key = b"\"tool_use_id\":\"";
            let id = |i: usize| l[i + key.len()..].split(|b| *b == b'"').next().and_then(|s| std::str::from_utf8(s).ok());
            find_iter(l, key).any(|i| id(i).is_some_and(|id| self.waiting.contains_key(id)))
        };
        if !(titled || has("\"type\":\"tool_use\"") || has("<task-notification>") || answers()) {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(l) else { return };
        for (key, to) in [("customTitle", &mut self.own_title), ("aiTitle", &mut self.title)] {
            if titled && let Some(t) = v[key].as_str() {
                *to = t.trim().into();
            }
        }
        let time = text(&v["timestamp"]);
        if time > self.time.as_str() {
            self.time = time.into();
        }
        let parts = v["message"]["content"].as_array();
        for p in parts.into_iter().flatten() {
            match text(&p["type"]) {
                "tool_use" => self.call(text(&p["id"]), text(&p["name"]), &p["input"], time),
                "tool_result" => self.answer(p, &v["toolUseResult"], time),
                _ => {}
            }
        }
        let quoted = parts.is_some_and(|p| p.iter().any(|x| text(&x["type"]) != "text"));
        if !quoted && has("<task-notification>") {
            self.news(&v, time);
        }
    }

    fn call(&mut self, id: &str, name: &str, input: &Value, time: &str) {
        let s = |k: &str| text(&input[k]).to_string();
        let what = match name {
            "Bash" | "PowerShell" => {
                let cmd = text(&input["command"]);
                let short = Some(text(&input["description"])).filter(|d| !d.is_empty());
                let short = short.unwrap_or(cmd.lines().next().unwrap_or(""));
                self.runs += 1;
                self.last = (time.into(), short.chars().take(90).collect());
                Call::Run(checks::run(cmd))
            }
            "Edit" | "Write" | "MultiEdit" => Call::Edit(s("file_path")),
            "NotebookEdit" => Call::Edit(s("notebook_path")),
            "Agent" | "Task" => {
                let (call, name) = (id.into(), s("description"));
                self.helpers.push(Helper { call, id: String::new(), name, step: Step::Doing, note: String::new() });
                Call::Helper
            }
            "TaskStop" => Call::Stop(s("task_id")),
            "SendMessage" => Call::Send,
            "TodoWrite" => {
                let one = |t: &Value| (String::new(), text(&t["content"]).to_string(), step(text(&t["status"])));
                self.plan = input["todos"].as_array().into_iter().flatten().map(one).collect();
                return;
            }
            "TaskCreate" => Call::Task(s("subject")),
            "TaskUpdate" => {
                let (id, now) = (s("taskId"), text(&input["status"]));
                if now == "deleted" {
                    self.plan.retain(|p| p.0 != id);
                }
                for p in self.plan.iter_mut().filter(|p| p.0 == id) {
                    p.2 = if now.is_empty() { p.2 } else { step(now) };
                    p.1 = input["subject"].as_str().map_or_else(|| p.1.clone(), Into::into);
                }
                return;
            }
            _ => return,
        };
        self.waiting.insert(id.into(), what);
    }

    fn answer(&mut self, p: &Value, more: &Value, time: &str) {
        let id = text(&p["tool_use_id"]);
        let Some(what) = self.waiting.remove(id) else { return };
        let bad = p["is_error"].as_bool().unwrap_or(false);
        match what {
            Call::Run(test) => {
                self.failed += bad as usize;
                let diff = &more["bashEditDiff"];
                let list = |k: &str| diff[k].as_array().into_iter().flatten().map(text);
                let shown = diff["files"].as_array().into_iter().flatten().map(|f| text(&f["filePath"]));
                for f in shown.chain(list("changedFiles")).chain(list("createdFiles")) {
                    self.edited(f, time);
                }
                if more["backgroundTaskId"].is_string() {
                    self.waiting.insert(id.into(), Call::Run(test)); // the news of its end comes later
                } else if let Some(veiled) = test {
                    self.tested(checks::passed(veiled, bad, &words(&p["content"])), time);
                }
            }
            Call::Edit(path) if !bad => self.edited(&path, time),
            Call::Helper => {
                let Some(h) = self.helpers.iter_mut().find(|h| h.call == id) else { return };
                h.id = text(&more["agentId"]).into();
                h.step = match text(&more["status"]) {
                    _ if bad => Step::Failed,
                    "async_launched" => Step::Doing,
                    _ => Step::Done,
                };
            }
            Call::Stop(t) if !bad => self.helper(&t, Step::Failed),
            // a finished one goes on when it is written to
            Call::Send if !bad => self.helper(text(&more["pin"]["id"]), Step::Doing),
            Call::Task(name) if !bad => {
                let said = words(&p["content"]);
                let after = said.split_once('#').map_or("", |x| x.1);
                let number: String = after.chars().take_while(char::is_ascii_digit).collect();
                let id = more["task"]["id"].as_str().map_or(number, Into::into);
                self.plan.push((id, name, Step::Todo));
            }
            _ => {}
        }
    }

    fn helper(&mut self, id: &str, to: Step) {
        if let Some(h) = self.helpers.iter_mut().find(|h| !id.is_empty() && h.id == id) {
            h.step = to;
        }
    }

    /// Something in the background ended.
    fn news(&mut self, v: &Value, time: &str) {
        let mut all = Vec::new();
        texts(v, &mut all);
        for note in all.iter().flat_map(|t| t.split("<task-notification>").skip(1)) {
            let note = note.split("</task-notification>").next().unwrap_or("");
            let (id, call, now) = (tag(note, "task-id"), tag(note, "tool-use-id"), tag(note, "status"));
            if now.is_empty() {
                continue; // only a line of its output
            }
            let ok = now == "completed";
            if let Some(h) = self.helpers.iter_mut().find(|h| h.call == call || (!id.is_empty() && h.id == id)) {
                if h.note != note {
                    (h.note, h.step) = (note.into(), if ok { Step::Done } else { Step::Failed });
                }
            } else if let Some(Call::Run(test)) = self.waiting.remove(call) {
                self.failed += !ok as usize;
                match test {
                    Some(false) => self.tested(Some(ok), time),
                    Some(true) if !ok => self.tested(Some(false), time),
                    _ => {}
                }
            }
        }
    }

    fn tested(&mut self, passed: Option<bool>, time: &str) {
        let Some(ok) = passed else { return };
        self.test = (time.into(), if ok { Tests::Passed } else { Tests::Failed });
        if ok {
            self.green = time.into();
        }
    }

    fn edited(&mut self, path: &str, time: &str) {
        let low = path.replace('\\', "/").to_lowercase();
        // Claude's own notes to itself are not his files
        if low.is_empty() || low.contains("/appdata/local/temp/") {
            return;
        }
        note(&mut self.files, path, time);
    }

    fn name(&self) -> &str {
        if self.own_title.is_empty() { &self.title } else { &self.own_title }
    }
}

/// Every text in there, however deep.
fn texts<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
        Value::Object(o) => o.values().for_each(|x| texts(x, out)),
        _ => {}
    }
}

/// A change to a file, a shell tells only the end of the path.
fn note(files: &mut Vec<(String, String)>, path: &str, time: &str) {
    let low = |p: &str| format!("/{}", p.replace('\\', "/").trim_start_matches("./").to_lowercase());
    let new = low(path);
    let mut time = time.to_string();
    if let Some(i) = files.iter().position(|f| low(&f.0).ends_with(&new) || new.ends_with(&low(&f.0))) {
        time = time.max(files.remove(i).1);
    }
    files.push((path.into(), time));
}

/// One chat with its helpers.
#[derive(Default)]
pub struct Chat {
    id: String,
    path: Option<PathBuf>,
    main: Log,
    subs: HashMap<PathBuf, Log>,
}

impl Chat {
    pub fn new(id: &str) -> Chat {
        Chat { id: id.into(), ..Chat::default() }
    }

    fn helpers_dir(&self) -> Option<PathBuf> {
        Some(self.path.as_ref()?.with_extension("").join("subagents"))
    }

    /// Reads what is new in all its logs.
    pub fn read(&mut self, dirs: &[PathBuf]) {
        if !self.path.as_ref().is_some_and(|p| p.is_file()) {
            self.path = log_of(dirs, &self.id);
        }
        let Some(path) = self.path.clone() else { return };
        self.main.read(&path);
        for e in self.helpers_dir().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "jsonl") {
                self.subs.entry(p.clone()).or_default().read(&p);
            }
        }
    }

    pub fn story(&self, now: f64) -> Story {
        let logs = || std::iter::once(&self.main).chain(self.subs.values());
        let mut files = Vec::new();
        let mut every: Vec<_> = logs().flat_map(|l| &l.files).collect();
        every.sort_by(|a, b| a.1.cmp(&b.1));
        every.iter().for_each(|f| note(&mut files, &f.0, &f.1));
        files.reverse();
        let test = logs().map(|l| &l.test).max_by(|a, b| a.0.cmp(&b.0));
        let green = logs().map(|l| l.green.as_str()).max().unwrap_or("");
        let names = |f: &(String, String)| base(&f.0).to_string();
        let quiet = |h: &Helper| {
            let own = self.subs.iter().find(|(p, _)| p.file_stem().is_some_and(|s| *s.to_string_lossy() == format!("agent-{}", h.id)));
            let time = own.map_or(&self.main.time, |(_, l)| &l.time);
            epoch(&Value::String(time.clone())).is_some_and(|t| now - t > QUIET)
        };
        let helper = |h: &Helper| (h.name.clone(), if h.step == Step::Doing && quiet(h) { Step::Todo } else { h.step });
        Story {
            id: self.id.clone(),
            missing: self.path.is_none(),
            title: self.main.name().into(),
            late: files.iter().filter(|f| !green.is_empty() && f.1.as_str() > green).map(names).collect(),
            files: files.iter().map(names).collect(),
            runs: logs().map(|l| l.runs).sum(),
            failed: logs().map(|l| l.failed).sum(),
            last: logs().map(|l| &l.last).max_by(|a, b| a.0.cmp(&b.0)).map(|l| l.1.clone()).unwrap_or_default(),
            tests: test.map(|t| t.1).unwrap_or_default(),
            plan: self.main.plan.iter().map(|p| (p.1.clone(), p.2)).collect(),
            helpers: self.main.helpers.iter().map(helper).collect(),
        }
    }
}

/// The log of a chat, it sits in the folder of the project it was started in.
pub fn log_of(dirs: &[PathBuf], id: &str) -> Option<PathBuf> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let file = format!("{id}.jsonl");
    let inside = dirs.iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten());
    inside.map(|e| e.path().join(&file)).find(|p| p.is_file())
}

/// When a chat or one of its helpers last wrote in a log, in Unix seconds.
pub fn heard(dirs: &[PathBuf], id: &str) -> Option<f64> {
    let log = log_of(dirs, id)?;
    let helpers = fs::read_dir(log.with_extension("").join("subagents")).into_iter().flatten().flatten().map(|e| e.path());
    let wrote = |p: PathBuf| fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok();
    helpers.chain([log]).filter_map(wrote).max().map(|t| t.as_secs_f64())
}

/// The name on a chat's tab, "" when it has none yet.
pub fn title(dirs: &[PathBuf], id: &str) -> String {
    let mut names = Log::default();
    let Some(mut r) = log_of(dirs, id).and_then(|p| File::open(p).ok()).map(|h| BufReader::with_capacity(1 << 18, h)) else {
        return String::new();
    };
    let mut line = Vec::new();
    while r.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        if titles(&line) {
            names.line(&line);
        }
        line.clear();
    }
    names.name().into()
}

pub fn run(hub: &Hub, dirs: &[PathBuf]) {
    let mut kept: Vec<Chat> = Vec::new();
    let mut watch = Watches::new(hub.opened());
    let mut on = Vec::new();
    loop {
        let Some(id) = hub.open_chat() else {
            (watch, on) = (Watches::new(hub.opened()), Vec::new());
            watch.wait(f64::INFINITY);
            continue;
        };
        let mut chat = kept.iter().position(|c| c.id == id).map_or_else(|| Chat::new(&id), |i| kept.remove(i));
        chat.path = chat.path.filter(|p| p.is_file()).or_else(|| log_of(dirs, &id));
        // its own folder and that of its helpers, or everywhere until it has a log
        let want: Vec<_> = match (&chat.path, chat.helpers_dir()) {
            (Some(p), Some(h)) => [p.parent().map(Into::into), Some(h)].into_iter().flatten().map(|d| (d, 1, false)).collect(),
            _ => dirs.iter().map(|d| (d.clone(), 1, true)).collect(),
        };
        if want != on {
            watch = Watches::new(hub.opened());
            on = want;
        }
        watch.open(&on);
        chat.read(dirs);
        let story = chat.story(unix());
        kept.insert(0, chat);
        kept.truncate(KEEP);
        if hub.open_chat().as_ref() == Some(&id) {
            hub.live(|l| l.story = Some(story.into()));
            watch.wait(ANYWAY);
        }
        if hub.open_chat() == Some(id) {
            Watches::new(hub.opened()).wait(REST); // another chat's row does not wait for it
        }
    }
}

#[cfg(test)]
mod tests;
