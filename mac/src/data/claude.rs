//! Open Claude Code chats, permission asks and the session percent, from the files
//! hooks/notch_hook.py writes. Port of the reading half of notch/claude.py.
use super::clock::Date;
use super::pace::Lasts;
use super::files::{self, Read, Store, f, s};
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const STALE: f64 = 8.0 * 3600.0; // a terminal file untouched this long is left over
const ASK_FOR: f64 = 600.0;
const USAGE_FOR: f64 = 6.0 * 3600.0;
const OLD: f64 = 15.0 * 60.0; // it is asked every 3 minutes, so by then something is wrong
const SWEEP_AGE: f64 = 7.0 * 86_400.0;
const QUIET: f64 = 15.0 * 60.0; // a chat at work that writes nothing for this long may be stuck

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Working,
    Done,
    Idle,
    Needs,
    Failed, // it stopped on an error
    Quiet,  // it says it works, but nothing has come for long
}

#[derive(Clone, Debug, PartialEq)]
pub struct Terminal {
    pub id: String,
    pub area: String, // the chat title when it has one
    pub task: String,
    pub status: Status,
    pub size: u64, // chat size in tokens, 0 when unknown
    pub t3: bool,  // the chat is in T3 Code
    pub since: f64, // when it began to need him, else 0
}

/// A permission question, or up to four multiple choice ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub id: String,
    pub sid: String,
    pub area: String,
    pub tool: String,
    pub detail: String,
    pub t: f64,
    pub questions: Vec<Question>, // empty for a permission
    pub input: Option<Value>,     // what always.rs may judge, None from an older hook
    pub mode: String,             // plan, default and so on
    pub began: f64,               // when the chat was opened, 0 from an older hook
    pub helper: bool,             // a helper inside the chat asks, not the chat
    pub cwd: String,              // the folder the chat is in, empty from an older hook
    pub t3: bool,                 // the chat is in T3 Code
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Question {
    pub text: String,
    pub options: Vec<(String, String)>, // the choice and the line under it
    pub multi: bool,                    // he may pick more than one
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub pct: Option<f64>,
    pub reset: Option<f64>, // Unix seconds
    pub week: Option<f64>,
    pub week_reset: Option<f64>,
    pub t: f64, // when it was asked
    pub lasts: Option<Lasts>, // at the pace of the last while
    pub week_lasts: Option<Lasts>,
    pub old: bool, // no answer for a while, the card says from when it is
}

/// One of his Claude accounts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Account {
    pub name: String,
    pub usage: Usage,
    pub line: Vec<(f32, f32)>, // the week so far, from 0 to 1 and percent
}

/// Something was caught halfway through being written, read again in a moment.
pub struct Again;

/// Every open chat, by file name. `heard` says when a chat last wrote in its log, None
/// when there is no log. It is only asked for a chat that has worked for long.
pub fn terminals(store: &Store, now: f64, heard: impl Fn(&str) -> Option<f64>) -> Result<Vec<Terminal>, Again> {
    let mut out = Vec::new();
    for p in files::list(&store.at("terminals")) {
        let d = match files::read(&p) {
            Read::Json(d) => d,
            Read::Missing => continue,
            // an old broken file must not keep the whole list waiting
            Read::Broken if files::age(&p, now).is_some_and(|a| a < 5.0) => return Err(Again),
            Read::Broken => continue,
        };
        let (st, task) = (s(&d, "status"), s(&d, "task"));
        if now - f(&d, "t") > STALE || (matches!(st, "idle" | "") && task.is_empty()) {
            continue; // left over, or opened but never used
        }
        let id = files::stem(&p);
        // without a log nobody can say that it is quiet
        let last = Some(f(&d, "t")).filter(|t| st == "working" && now - t > QUIET).and_then(|t| Some(heard(&id)?.max(t)));
        let quiet = last.map(|t| now - t).filter(|q| *q > QUIET);
        let status = match st {
            "working" if quiet.is_some() => Status::Quiet,
            "working" => Status::Working,
            "failed" => Status::Failed,
            "done" => Status::Done,
            "needs" => Status::Needs,
            _ => Status::Idle,
        };
        let why = s(&d, "why");
        let task = match quiet {
            Some(q) => format!("Nothing new for {} min", (q / 60.0) as u32),
            None if matches!(status, Status::Needs | Status::Failed) && !why.is_empty() => why.into(),
            None => task.into(),
        };
        out.push(Terminal {
            id,
            area: [s(&d, "title"), s(&d, "area"), "Claude"].into_iter().find(|v| !v.is_empty()).unwrap().into(),
            task,
            status,
            size: f(&d, "tokens") as u64,
            t3: s(&d, "app") == "t3",
            since: if status == Status::Needs { f(&d, "t") } else { 0.0 },
        });
    }
    Ok(out)
}

/// The T3 thread of a chat, empty when the hook did not say. None for a VS Code chat.
pub fn t3_thread(store: &Store, id: &str) -> Option<String> {
    match files::read(&store.at("terminals").join(format!("{id}.json"))) {
        Read::Json(d) if s(&d, "app") == "t3" => Some(s(&d, "thread").into()),
        _ => None,
    }
}

/// Permission asks still open, oldest first.
pub fn asks(store: &Store, now: f64) -> Result<Vec<Ask>, Again> {
    let mut out = Vec::new();
    for p in files::list(&store.at("asks")) {
        let Some(age) = files::age(&p, now).filter(|a| *a < ASK_FOR) else { continue };
        let d = match files::read(&p) {
            Read::Json(d) => d,
            Read::Broken if age < 5.0 => return Err(Again),
            _ => continue,
        };
        if d.get("open").and_then(Value::as_bool) == Some(true) && now - f(&d, "t") < ASK_FOR {
            let g = |k| s(&d, k).to_string();
            let Some(questions) = questions(d.get("questions")) else { continue };
            out.push(Ask {
                id: g("id"),
                sid: g("sid"),
                area: g("area"),
                tool: g("tool"),
                detail: g("detail"),
                t: f(&d, "t"),
                questions,
                input: d.get("input").cloned(),
                mode: g("mode"),
                began: f(&d, "began"),
                helper: d.get("helper").and_then(Value::as_bool) == Some(true),
                cwd: g("cwd"),
                t3: t3_thread(store, &g("sid")).is_some(),
            });
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(out)
}

/// None when the card can not show them all, the box in VS Code is up anyway.
fn questions(v: Option<&Value>) -> Option<Vec<Question>> {
    let Some(v) = v else { return Some(vec![]) };
    let option = |o: &Value| Some((s(o, "label").to_string(), s(o, "description").to_string())).filter(|o| !o.0.trim().is_empty());
    let one = |q: &Value| {
        let options = q.get("options")?.as_array()?.iter().map(option).collect::<Option<Vec<_>>>()?;
        let multi = q.get("multiSelect").and_then(Value::as_bool) == Some(true);
        Some(Question { text: s(q, "question").into(), options, multi }).filter(|q| !q.text.trim().is_empty() && q.options.len() <= 4)
    };
    let all = v.as_array()?.iter().map(one).collect::<Option<Vec<_>>>()?;
    // the answers go back by the text of the question, so no two may be the same
    let twice = all.iter().enumerate().any(|(i, q)| all[..i].iter().any(|p| p.text == q.text));
    (!twice && (1..=4).contains(&all.len())).then_some(all)
}

/// Unix seconds from a number (seconds or milliseconds) or ISO text with a zone.
pub fn epoch(v: &Value) -> Option<f64> {
    let n = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(t) => t.trim().parse().ok(),
        _ => return None,
    };
    if let Some(n) = n {
        return Some(if n > 1e11 { n / 1000.0 } else { n });
    }
    let t = v.as_str()?;
    let day = Date::parse(t.get(..10)?)?;
    let (clock, zone) = match t.get(11..)? {
        c if c.ends_with('Z') => (&c[..c.len() - 1], 0.0),
        c => {
            let i = c.rfind(['+', '-'])?;
            let (h, m) = c[i + 1..].split_once(':')?;
            let z = h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0;
            (&c[..i], if c[i..].starts_with('-') { -z } else { z })
        }
    };
    let mut secs = 0.0;
    for (part, k) in clock.split(':').zip([3600.0, 60.0, 1.0]) {
        secs += part.parse::<f64>().ok()? * k;
    }
    Some(day.0 as f64 * 86_400.0 + secs - zone)
}

/// Session percent, its reset time and the week percent. Empty when old or missing.
pub fn usage(path: &Path, now: f64) -> Result<Usage, Again> {
    let d = match files::read(path) {
        Read::Json(d) => d,
        Read::Missing => return Ok(Usage::default()),
        Read::Broken => return Err(Again),
    };
    if now - f(&d, "t") >= USAGE_FOR {
        return Ok(Usage::default());
    }
    let n = |k: &str| d.get(k).and_then(Value::as_f64);
    let reset = |k: &str| d.get(k).and_then(epoch).filter(|r| *r > now); // a passed reset is dropped
    Ok(Usage { pct: n("pct"), reset: reset("reset"), week: n("week"), week_reset: reset("week_reset"), t: f(&d, "t"), ..Default::default() })
}

/// Every account live/usage.rs has read, the main one first. A percent whose window has ended is dropped.
pub fn accounts(path: &Path, now: f64) -> Result<Vec<Account>, Again> {
    let d = match files::read(path) {
        Read::Json(d) => d,
        Read::Missing => return Ok(vec![]),
        Read::Broken => return Err(Again),
    };
    let one = |d: &Value| {
        let (name, t) = (s(d, "name"), f(d, "t"));
        let part = |pct: &str, reset: &str, hours: f64| {
            let reset = d.get(reset).and_then(epoch);
            // nothing used yet has no reset time, then it is good for one window
            let holds = reset.map_or(now - t < hours * 3600.0, |r| r > now);
            (d.get(pct).and_then(Value::as_f64).filter(|_| holds), reset.filter(|_| holds))
        };
        let ((pct, reset), (week, week_reset)) = (part("pct", "reset", 5.0), part("week", "week_reset", 168.0));
        let usage = Usage { pct, reset, week, week_reset, t, old: now - t >= OLD, ..Default::default() };
        (!name.is_empty()).then(|| Account { name: name.into(), usage, line: vec![] })
    };
    Ok(d.as_array().into_iter().flatten().filter_map(one).collect())
}

/// Which login the chat in use runs on: the one that began to work last, or with none at
/// work the one used last. None when no open chat is in the lists Claude Code keeps itself.
pub fn in_use(logins: &[(String, PathBuf)], chats: &[Terminal], now: f64) -> Result<Option<usize>, Again> {
    let mut best: Option<((bool, f64), usize)> = None;
    for (i, (_, dir)) in logins.iter().enumerate() {
        for p in files::list(&dir.join("sessions")) {
            let d = match files::read(&p) {
                Read::Json(d) => d,
                Read::Broken if files::age(&p, now).is_some_and(|a| a < 5.0) => return Err(Again),
                _ => continue,
            };
            // one left behind by a crash is in no open chat
            let Some(chat) = chats.iter().find(|c| c.id == s(&d, "sessionId")) else { continue };
            let new = (matches!(chat.status, Status::Working | Status::Needs), f(&d, "statusUpdatedAt"));
            if best.is_none_or(|(old, _)| new > old) {
                best = Some((new, i));
            }
        }
    }
    Ok(best.map(|b| b.1))
}

/// VS Code, T3 Code, Cursor, Windsurf, the Claude app or the claude command is open, or a
/// hook wrote in the last 90 s (a claude that runs as node.exe).
pub fn running(store: &Store, now: f64) -> bool {
    const NAMES: [&str; 4] = ["code.exe", "claude.exe", "cursor.exe", "windsurf.exe"];
    files::list(&store.at("terminals")).iter().any(|p| files::age(p, now).is_some_and(|a| a < 90.0))
        || programs().is_none_or(|p| p.iter().any(|(_, exe)| NAMES.iter().any(|n| exe.eq_ignore_ascii_case(n)) || crate::apps::is_t3(exe)))
}

/// Every running program with one of these names, None when Windows does not say.
pub fn pids(names: &[&str]) -> Option<Vec<u32>> {
    let ours = |p: &(u32, String)| names.iter().any(|x| p.1.eq_ignore_ascii_case(x));
    Some(programs()?.into_iter().filter(ours).map(|p| p.0).collect())
}

/// Every running program, its number and its file name.
pub fn programs() -> Option<Vec<(u32, String)>> {
    let sys = processes(false)?;
    Some(sys.processes().iter().map(|(pid, p)| (pid.as_u32(), program(p))).collect())
}

/// Every running program as sysinfo knows it, with its processor time when asked.
pub fn processes(cpu: bool) -> Option<sysinfo::System> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    let what = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet).without_tasks();
    let mut sys = sysinfo::System::new().ok()?;
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, if cpu { what.with_cpu() } else { what });
    Some(sys)
}

/// Its file name, as the rules know it from the PC.
pub fn program(p: &sysinfo::Process) -> String {
    let at = p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    if at.contains("Visual Studio Code.app/Contents/MacOS/") {
        return "code.exe".into();
    }
    crate::sys::exe(&p.name().to_string_lossy())
}

/// allow, deny or vscode (show the normal prompt instead).
pub fn answer(store: &Store, a: &Ask, choice: &str) -> io::Result<()> {
    reply(store, a, json!({"id": a.id, "choice": choice}))
}

/// What he picked or typed, for each question by its text.
pub fn answers(store: &Store, a: &Ask, said: &[(String, String)]) -> io::Result<()> {
    let said: serde_json::Map<String, Value> = said.iter().map(|(q, a)| (q.clone(), json!(a))).collect();
    reply(store, a, json!({"id": a.id, "choice": "answer", "answers": said}))
}

fn reply(store: &Store, a: &Ask, body: Value) -> io::Result<()> {
    store.may_write()?;
    files::save(&store.at("answers").join(format!("{}.json", a.sid)), body.to_string().as_bytes())
}

/// Tells the hook the notch is up.
pub fn alive(store: &Store, now: f64) -> io::Result<()> {
    store.may_write()?;
    fs::create_dir_all(&store.dir)?;
    fs::write(store.at("notch.alive"), now.to_string())
}

/// Moves terminal files untouched for a week to terminals/old. Never deletes.
pub fn sweep(store: &Store, now: f64) -> io::Result<usize> {
    store.may_write()?;
    let dir = store.at("terminals");
    let mut moved = 0;
    for p in files::list(&dir).iter().filter(|p| files::age(p, now).is_some_and(|a| a >= SWEEP_AGE)) {
        fs::create_dir_all(dir.join("old"))?;
        fs::rename(p, dir.join("old").join(p.file_name().unwrap_or_default()))?;
        moved += 1;
    }
    Ok(moved)
}
