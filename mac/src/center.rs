//! The notification center: what Windows gives for the apps he chose, and Claude's own,
//! in one place. The rules and the layout, no Windows calls, live/listen.rs has those.
//! Port of ready/notif-center/notif_center.py, plus clear one and one row for each sender.
use crate::cards::Btn;
use crate::data::claude::{Status, Terminal};
use crate::look::*;
use crate::ui::Ui;
use std::collections::HashSet;

#[cfg(test)]
mod tests;

/// The same words again within this many seconds are the same message.
pub const WINDOW: f64 = 5.0 * 60.0;
const HEAD: f32 = 26.0;
const ROW: f32 = 36.0;
const GAP: f32 = 6.0;
const MOST: usize = 4; // rows for each app, the count is in its header

/// One notification out of Windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String, // the name in his list, "Teams"
    pub aumid: String,
    pub from: String,
    pub text: String,
    pub at: f64,
    pub banner: bool, // Windows shows its own for this app, so the pill stays quiet
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl Note {
    /// The same message, from a second copy of the app or sent out twice.
    fn twin(&self, o: &Note) -> bool {
        (self.at - o.at).abs() <= WINDOW && self.app == o.app && squash(&self.from) == squash(&o.from) && squash(&self.text) == squash(&o.text)
    }
}

/// Which app of his list a Windows name belongs to. "Microsoft Teams" and "ms-teams.exe" are Teams.
pub fn app_of<'a>(apps: &'a [String], name: &str) -> Option<&'a String> {
    let name = name.to_lowercase();
    let starts = |i: usize| !name[..i].ends_with(char::is_alphanumeric);
    apps.iter().find(|a| !a.trim().is_empty() && name.match_indices(&a.trim().to_lowercase()).any(|(i, _)| starts(i)))
}

/// The app he is looking at, by its program and window title.
pub fn in_front(apps: &[String], (exe, title): &(String, String)) -> Option<String> {
    // store apps can sit in a frame of Windows, then only the title tells
    app_of(apps, if exe == "applicationframehost.exe" { title } else { exe }).cloned()
}

/// Remembers what was there and what he cleared.
#[derive(Default)]
pub struct Keeper {
    seen: Option<HashSet<u32>>, // None before the first look
    pub gone: Vec<Note>,
    shown: Vec<Note>,
}

impl Keeper {
    /// The whole list from Windows. What to show, newest first, and the new one for the pill.
    pub fn take(&mut self, mut all: Vec<Note>, front: Option<&str>, now: f64) -> (Vec<Note>, Option<Note>) {
        all.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.id.cmp(&b.id)));
        let ids: HashSet<u32> = all.iter().map(|n| n.id).collect();
        // a cleared one also hides its copy that comes a moment later
        self.gone.retain(|g| ids.contains(&g.id) || now - g.at <= WINDOW);
        let new = |id: u32| self.seen.as_ref().is_some_and(|s| !s.contains(&id));
        let (mut shown, mut speak): (Vec<Note>, _) = (vec![], None);
        for n in all {
            if self.gone.iter().any(|g| g.id == n.id) || shown.iter().any(|s| s.twin(&n)) {
                continue;
            }
            if new(n.id) && (front == Some(&n.app) || self.gone.iter().any(|g| g.twin(&n))) {
                self.gone.push(n); // he is reading it right there, or cleared it already
                continue;
            }
            if new(n.id) && !n.banner {
                speak = Some(n.clone());
            }
            shown.push(n);
        }
        shown.reverse();
        self.seen = Some(ids);
        self.shown = shown.clone();
        (shown, speak)
    }

    /// He cleared these. The rest is still there.
    pub fn clear(&mut self, ids: &[u32]) -> Vec<Note> {
        let (gone, stay) = std::mem::take(&mut self.shown).into_iter().partition(|n| ids.contains(&n.id));
        self.gone.extend::<Vec<Note>>(gone);
        self.shown = stay;
        self.shown.clone()
    }
}

/// What a cross takes away.
#[derive(Clone, Debug, PartialEq)]
pub enum Gone {
    Note(u32),
    Mail(String),
    Chat(String), // a finished chat counts as seen
}

pub struct Row {
    pub who: String,
    pub text: String,
    pub at: Option<f64>,
    pub count: usize,
    pub go: Btn,
    pub gone: Vec<Gone>, // empty when it waits for an answer, then it can not be cleared
}

pub struct Group {
    pub app: String,
    pub rows: Vec<Row>,
}

impl Group {
    pub fn gone(&self) -> Vec<Gone> {
        self.rows.iter().flat_map(|r| r.gone.clone()).collect()
    }
    pub fn count(&self) -> usize {
        self.rows.iter().map(|r| r.count).sum()
    }
}

/// Claude is a bare spark, everything else sits in a tile, so they differ without the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logo {
    Claude,
    Email,
    WhatsApp,
    Teams,
    Other,
}

impl Logo {
    pub fn of(app: &str) -> Logo {
        match app.to_lowercase().as_str() {
            "claude" => Logo::Claude,
            "email" => Logo::Email,
            "whatsapp" => Logo::WhatsApp,
            "teams" => Logo::Teams,
            _ => Logo::Other,
        }
    }
}

/// One group for each app, newest first, and one row for each sender in it.
pub fn groups(notes: &[Note]) -> Vec<Group> {
    let mut out: Vec<(&str, Vec<Vec<&Note>>)> = vec![];
    for n in notes {
        let i = out.iter().position(|g| g.0 == n.app).unwrap_or(out.len());
        if i == out.len() {
            out.push((&n.app, vec![]));
        }
        let senders = &mut out[i].1;
        match senders.iter_mut().find(|s| squash(&s[0].from) == squash(&n.from)) {
            Some(s) => s.push(n),
            None => senders.push(vec![n]),
        }
    }
    let row = |s: Vec<&Note>| {
        let gone: Vec<Gone> = s.iter().map(|n| Gone::Note(n.id)).collect();
        Row {
            who: s[0].from.clone(),
            text: s[0].text.clone(),
            at: Some(s[0].at),
            count: s.len(),
            go: Btn::OpenApp(s[0].aumid.clone(), gone.clone()),
            gone,
        }
    };
    out.into_iter().map(|(app, s)| Group { app: app.into(), rows: s.into_iter().map(row).collect() }).collect()
}

/// "now", "12m", "3h", "2d"
pub fn ago(sec: f64) -> String {
    match (sec / 60.0).max(0.0) as i64 {
        0 => "now".into(),
        m @ 1..60 => format!("{m}m"),
        m @ 60..1440 => format!("{}h", m / 60),
        m => format!("{}d", m / 1440),
    }
}

impl Ui {
    /// Claude first, then the replies by email, then the apps from Windows.
    pub fn center(&self) -> Vec<Group> {
        let m = &self.model;
        let chat = |t: &Terminal| {
            let needs = t.status == Status::Needs;
            (needs || m.fresh(t)).then(|| Row {
                who: format!("{} {}", t.area, if needs { "needs you" } else { "is done" }),
                text: t.task.clone(),
                at: None,
                count: 1,
                go: Btn::Chat(t.id.clone()),
                gone: if needs { vec![] } else { vec![Gone::Chat(t.id.clone())] },
            })
        };
        let mail = |a: &crate::live::mail::Alert| Row {
            who: a.who.clone(),
            text: a.subject.clone(),
            at: Some(a.t),
            count: 1,
            go: Btn::OpenMail(a.id.clone()),
            gone: vec![Gone::Mail(a.id.clone())],
        };
        let own = [
            Group { app: "Claude".into(), rows: m.data.terminals.iter().filter_map(chat).collect() },
            Group { app: "Email".into(), rows: m.data.live.mails.iter().map(mail).collect() },
        ];
        own.into_iter().filter(|g| !g.rows.is_empty()).chain(groups(&m.data.live.center)).collect()
    }

    /// The rows that fit the window, for each group.
    pub fn center_rows(&self, all: &[Group]) -> (f32, Vec<usize>) {
        let tall = |most: usize| {
            let rows: Vec<usize> = all.iter().map(|g| g.rows.len().min(most)).collect();
            let list: f32 = rows.iter().map(|n| HEAD + *n as f32 * ROW + GAP).sum();
            (PAD + 30.0 + if all.is_empty() { 44.0 } else { list } + FOOT + 12.0, rows)
        };
        (0..=MOST).rev().map(tall).find(|t| t.0 <= WIN_H - 10.0).unwrap_or_else(|| tall(0))
    }

    /// Where every header and row goes: the group, and the row in it.
    pub fn center_lay(&self, all: &[Group]) -> Vec<(usize, Option<usize>, f32, f32)> {
        let (mut y, mut out) = (PAD + 30.0, vec![]);
        for (g, n) in self.center_rows(all).1.into_iter().enumerate() {
            out.push((g, None, y, HEAD));
            y += HEAD;
            for r in 0..n {
                out.push((g, Some(r), y, ROW));
                y += ROW;
            }
            y += GAP;
        }
        out
    }
}
