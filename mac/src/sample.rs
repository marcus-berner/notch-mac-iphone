//! Made up facts for every card, none of them real. For --show and for the checks,
//! tests/py/parity.py makes the same ones for the Python notch.
use crate::talk::{Heard, show::Bar};
use crate::cards::{Card, Line, Sub};
use crate::capture::filing::{Book, Row};
use crate::capture::inbox::Letter;
use crate::capture::{Held, Key};
use crate::data::agenda::Event;
use crate::data::areas::Config;
use crate::data::chat::{Step, Story, Tests};
use crate::data::claude::{Account, Ask, Question, Status, Usage};
use crate::center::{Logo, Note};
use crate::clips::{self, Clip, Picture, What};
use crate::data::clock::{Date, Local, unix};
use crate::data::handoffs::Blurb;
use crate::data::reminders::{File, Item, Lists};
use crate::data::pace::Lasts;
use crate::data::today::Today;
use crate::data::week::{Times, Week};
use crate::data::{Data, shelf};
use crate::focus::Timer;
use crate::live::battery::{Battery, MOUSE};
use crate::live::pc::Pc;
use crate::live::song::{Cover, Song};
use crate::hands::News;
use crate::live::{Live, Say, audio::{App, Sound}, mail::Alert, tokens::{Share, Splits, Totals}, weather::Now};
use crate::glow::Use;
use crate::prompter::{Prompter, SPEED};
use crate::ui::{Face, Hover, Icon, Model, Ui, sample};
use serde_json::{Value, json};
use std::sync::Arc;

pub const LONG: &str = "/start work. Finish the plan\nRead the notes from Monday first, then the draft. The client wants the timeline on one page, with owners and dates.\n\nStill open, the budget line and who signs. Ask once, then move on.\nKeep the tone plain, no jargon, short bullets.\nThe old version is in the archive folder, copy the table from there and update the numbers for the new quarter.\nWhen it is done, send it for one last check before Friday, and write down what changed so the next round starts faster.";

const SCRIPT: &str = "Good morning all, and thank you for making the time. Today I want to show you three things we learned this month, what they mean for the launch, and the one decision we need from you.\n\nFirst, the numbers. We talked to forty customers, and most of them asked for the same thing.";

pub fn made_up() -> Model {
    let mut m = Model::default();
    m.take(Arc::new(Data {
        usage: Usage { pct: Some(42.0), reset: None, week: Some(58.0), ..Default::default() },
        terminals: sample(),
        live: Live { tokens: Some(Arc::new(tokens())), ..Default::default() },
        ..Default::default()
    }));
    m
}

/// What two of the chats did, the first still at it.
fn story(done: bool) -> Story {
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let steps = |v: &[(&str, Step)]| v.iter().map(|(s, d)| (s.to_string(), *d)).collect::<Vec<_>>();
    if done {
        return Story {
            id: "c".into(),
            title: "School".into(),
            files: list(&["notes.md", "plan.md"]),
            runs: 4,
            last: "Check every link".into(),
            tests: Tests::Passed,
            helpers: steps(&[("Read the three papers", Step::Done)]),
            ..Default::default()
        };
    }
    Story {
        id: "a".into(),
        missing: false,
        title: "Work".into(),
        files: list(&["menu.js", "page.css", "index.html", "form.js", "test.js"]),
        runs: 12,
        failed: 2,
        last: "Run the site tests".into(),
        tests: Tests::Passed,
        late: list(&["menu.js"]),
        plan: steps(&[
            ("Read the old menu", Step::Done),
            ("Build the new menu", Step::Done),
            ("Fit it on a phone", Step::Doing),
            ("Write the tests", Step::Todo),
            ("Update the guide", Step::Todo),
        ]),
        helpers: steps(&[("Check every link", Step::Done), ("Compare the colours", Step::Doing)]),
    }
}

/// Seventy made up days up to today.
fn tokens() -> Totals {
    let today = Local::now().date();
    Totals {
        all: 3_456_789_012,
        month: 812_000_000,
        week: 123_456_789,
        last_week_so_far: 100_000_000,
        today: 45_600_000,
        written: 31_062_820,
        cost: 2345.0,
        cost_month: 512.0,
        cost_week: 87.0,
        cost_today: 31.0,
        average: 49_000_000,
        streak: 12,
        since: Some(today.plus(-69)),
        daily: (0..70).map(|i| (today.plus(-i), ((i * 7919) % 1000) as u64 * 100_000)).collect(),
        splits: splits(),
    }
}

fn splits() -> Splits {
    let rows = |v: &[(&str, u64, f64)]| {
        v.iter().map(|(n, t, c)| Share { name: (*n).into(), tokens: t * 100_000, cost: *c }).collect()
    };
    Splits {
        models: rows(&[("Opus", 24_100, 1702.0), ("Sonnet", 9_400, 588.0), ("Haiku", 852, 12.0), ("Fable", 21, 9.0), ("Older", 194, 34.0)]),
        areas: rows(&[
            ("AI", 11_300, 720.0),
            ("Work", 7_900, 566.0),
            ("CLUB", 6_100, 402.0),
            ("Courses", 4_600, 330.0),
            ("Career", 2_300, 171.0),
            ("No area", 1_270, 81.0),
            ("Other", 903, 41.0),
            ("Older", 194, 34.0),
        ]),
        chats: rows(&[
            ("Notch, the token card with every number he asked for", 412, 29.0),
            ("Board deck, second round", 236, 17.0),
            ("Stats final, practice", 118, 6.0),
            ("Cover letters", 41, 2.0),
        ]),
        hour: Some(22),
        hours: [20, 8, 2, 0, 0, 0, 0, 3, 14, 30, 42, 38, 25, 40, 55, 61, 48, 33, 27, 45, 66, 79, 95, 58].map(|n| n * 1_000_000),
    }
}

fn blurb(id: &str, area: &str, title: &str, text: &str) -> Blurb {
    Blurb { id: id.into(), area: area.into(), title: title.into(), text: text.into(), t: 0.0 }
}

fn item(file: File, what: &str, area: &str, date: Option<Date>) -> Item {
    let (line, what, area) = (format!("- [ ] {what}"), what.into(), area.into());
    Item { file, line, date, what, area, ctx: String::new(), since: String::new(), done: false }
}

/// Everything the cards show.
pub fn full(d: &mut Data) {
    let today = Local::now().date();
    let on = |n: i64| Some(today.plus(n));
    let raw: Value = serde_json::from_str(include_str!("../tests/py/areas.json")).unwrap_or_default();
    d.areas = Config::from(raw).areas.into();
    d.live.weather = vec![
        Now { name: "Toronto".into(), temp: "-3°".into(), desc: "Snow", icon: "snow", day: true },
        Now { name: "New York".into(), temp: "9°".into(), desc: "Partly cloudy", icon: "partly", day: false },
    ];
    d.handoffs = vec![
        blurb("a", "work", "Finish the plan", LONG),
        blurb("b", "work", "Second look at the numbers", "Short."),
        blurb("c", "ai", "Tidy the scripts", "Short."),
        blurb("d", "school", "Practice exam three with a title that is far too long to fit on one row", "Short."),
        blurb("e", "work", "Send the invite", "Short."),
    ];
    let mut long = item(File::Reminders, "Call the bank about the card that never came, and ask for a new one while at it", "", on(0));
    long.ctx = "The number is on the back of the old card. Before five.".into();
    let mut rolled = item(File::Now, "Reply to the two texts", "club", None);
    rolled.since = "from yesterday".into();
    d.notes = Lists {
        today: vec![long],
        past: vec![item(File::Reminders, "Return the library book", "school", on(-3))],
        coming: vec![item(File::Reminders, "Book the train", "", on(2)), item(File::Reminders, "Water the plants", "", on(4))],
        tasks: vec![item(File::Tasks, "Draft the slides", "work", on(0))],
        now: vec![rolled, item(File::Now, "Print the form", "", None)],
        free: vec![],
        count: 5,
    };
    let file = |n: &str| shelf::Item { path: format!("C:\\none\\{n}"), name: n.into(), added: 0.0, missing: true, folder: false };
    d.shelf = vec![file("Plan for the launch.docx"), file("A photo with quite a long name from the summer trip 2026.png")];
    d.today = Today {
        countdowns: vec![("Trip".into(), 0), ("Exam".into(), 1), ("Birthday".into(), 34), ("Start day".into(), 190)],
        journal: Some((true, false)),
        night_row: true,
        night_on: Some(true),
        files: ["Budget.xlsx", "Plan.docx", "Deck.pptx"].map(|n| format!("C:\\none\\{n}").into()).into(),
        calendar: None,
    };
    d.next = Some(Event { start: Local::at(today.plus(1), 14, 0), title: "Coffee with Sam".into(), all_day: false, end: None });
    let hours = |v: &[(&str, f64)]| -> Times { v.iter().map(|(k, h)| (k.to_string(), h * 3600.0)).collect() };
    let mut days = vec![
        hours(&[("work", 3.0), ("ai", 1.5), ("comms", 0.5)]),
        hours(&[("work", 2.0), ("school", 2.5), ("break", 1.0)]),
        hours(&[("club", 1.0), ("ai", 4.0), ("other", 0.25)]),
    ];
    days.resize(7, Times::new());
    let mut total = Times::new();
    days.iter().flatten().for_each(|(k, v)| *total.entry(k.clone()).or_default() += v);
    d.week = Week { days, total, last_total: 12.0 * 3600.0, now: Some("work".into()) };
    d.settings.countdowns = vec![("Trip".into(), today.plus(9)), ("Exam".into(), today.plus(40))];
}

fn song() -> Song {
    Song {
        title: "Midnight City".into(),
        artist: "M83".into(),
        playing: true,
        cover: None,
        shuffle: 1,
        repeat: 2,
        can_shuffle: true,
        can_repeat: true,
    }
}

/// Two questions from a chat, the first one takes one answer, or several.
fn asking(multi: bool) -> Ask {
    let q = |text: &str, multi, options: &[(&str, &str)]| Question {
        text: text.into(),
        options: options.iter().map(|o| (o.0.into(), o.1.into())).collect(),
        multi,
    };
    let first = [
        ("One page", "Short, the client reads it on a phone"),
        ("Three pages", "Room for the timeline and the budget table"),
        ("A deck", "Ten slides, takes about an hour longer than the other two and needs a second look before it goes out"),
        ("Leave it as it is", ""),
    ];
    let more = [("Friday", ""), ("Monday", "")];
    Ask {
        id: "q".into(),
        sid: "a".into(),
        area: "Work".into(),
        tool: "AskUserQuestion".into(),
        detail: "What should the plan look like when it goes to the client?".into(),
        questions: vec![q("What should the plan look like when it goes to the client?", multi, &first), q("When is it due?", false, &more)],
        ..Default::default()
    }
}

/// Everything --show and the comparison can put on.
pub const CASES: [&str; 93] = [
    "center",
    "center empty",
    "center blocked",
    "message",
    "clips",
    "clips empty",
    "capture clip",
    "batteries",
    "focus",
    "focus break",
    "capture focus",
    "capture snippet",
    "capture grab",
    "screen text",
    "capture prompt",
    "prompter",
    "prompter empty",
    "prompter seen",
    "hands", "hands long", "hands done", "hands stopped", "hands error", "hands ask",
    "busy program",
    "rest", "song", "alert", "mail", "muted", "bubble", "accounts", "accounts over", "chat open", "chat done", "chat reply", "stats", "chat needs", "ask", "ask over", "ask always", "question", "question multi", "chat stuck", "idle", "playing", "outputs", "mixer", "awake", "awake on", "hand", "hand area",
    "hand open", "hand all", "hand undo", "tasks", "task open", "task said", "today", "week", "shelf", "shelf drop",
    "shelf empty", "settings", "settings t3", "cities", "countdowns", "cards", "edge light", "light card", "nothing",
    "battery", "battery low", // the pill, then every light on its own
    "Light, plugged in", "Light, unplugged", "Light, battery at 20%", "Light, battery at 10%", "Light, chat finished", "Light, Claude asks",
    "capture", "capture task", "capture dump", "capture same", "capture marked", "capture long", "capture filed", "inbox",
    "inbox empty", "inbox long",
    "talk", "talk start", "talk locked", "talk done",
];

/// Set the notch up for one of them. The mouse counts as over the piece that is open.
pub fn case(ui: &mut Ui, name: &str) {
    let mut d = (*made_up().data).clone();
    full(&mut d);
    let o = &mut ui.open;
    let mut card = |c| {
        o.card = Some(c);
        Some(Hover::Pill)
    };
    let mut page = Face::List;
    ui.hover = match name {
        "bubble" | "chat stuck" => Some(Hover::Bubble),
        "accounts" | "accounts over" => {
            let now = unix();
            // like his own on Dec 31, both late in the week and not recorded from its start
            let one = |name: &str, pct, week, line: &[(f32, f32)]| {
                let left = (1.0 - line[line.len() - 1].0 as f64) * 168.0;
                let (reset, week_reset) = (Some(now + 3.0 * 3600.0), Some(now + left * 3600.0));
                let (lasts, week_lasts) = (Some(Lasts::Until(now + 2.0 * 3600.0)), Some(Lasts::Whole));
                let usage = Usage { pct: Some(pct), reset, week: Some(week), week_reset, t: now, lasts, week_lasts, old: false };
                Account { name: name.into(), usage, line: line.into() }
            };
            d.accounts = vec![
                one("Main", 8.0, 70.0, &[(0.58, 43.0), (0.64, 49.0), (0.7, 58.0), (0.76, 69.0), (0.82, 70.0)]),
                one("Second", 20.0, 49.0, &[(0.945, 45.0), (0.955, 47.0), (0.97, 49.0)]),
            ];
            if name == "accounts over" {
                // too fast at the average, and too fast in the last two days only
                d.accounts[0] = one("Main", 8.0, 70.0, &[(0.2, 20.0), (0.4, 52.0), (0.55, 70.0)]);
                d.accounts[0].usage.week_lasts = None;
                d.accounts[1] = one("Second", 20.0, 40.0, &[(0.3, 8.0), (0.5, 12.0), (0.6, 40.0)]);
                d.accounts[1].usage.week_lasts = Some(Lasts::Until(now + 0.25 * 168.0 * 3600.0));
            }
            d.usage = d.accounts[1].usage; // the one in use
            d.live.pc = Some(Pc { cpu: Some(98), memory: (16, 32), disk: (435, 952) });
            Some(Hover::Bubble)
        }
        "chat open" | "chat done" => {
            d.usage.lasts = Some(Lasts::Until(1_796_800_800.0));
            d.usage.week_lasts = Some(Lasts::Whole);
            d.live.story = Some(story(name == "chat done").into());
            o.chat = d.live.story.as_ref().map(|s| s.id.clone());
            Some(Hover::Bubble)
        }
        "ask over" => Some(Hover::Bubble),
        "chat needs" => {
            let t = &mut d.terminals[2];
            (t.status, t.task, t.since) = (Status::Needs, "Which three topics go first?".into(), unix() - 190.0);
            Some(Hover::Bubble)
        }
        "stats" => {
            page = Face::Stats;
            Some(Hover::Bubble)
        }
        "week" => {
            page = Face::Week;
            Some(Hover::Bubble)
        }
        "idle" | "playing" | "outputs" | "batteries" | "mixer" => card(Card::Song),
        "hand" | "hand area" | "hand open" | "hand all" | "hand undo" => card(Card::Hand),
        "tasks" | "task open" | "task said" => card(Card::Tasks),
        "today" | "light card" | "awake" | "awake on" => card(Card::Today),
        "shelf" | "shelf drop" | "shelf empty" => card(Card::Shelf),
        "center" | "center empty" | "center blocked" => card(Card::Center),
        "clips" | "clips empty" => card(Card::Clips),
        "settings" | "settings t3" | "cities" | "countdowns" | "cards" | "edge light" => card(Card::Settings),
        _ => None,
    };
    ui.page = page;
    d.settings.notes = name.starts_with("center");
    d.settings.keep_awake = name.starts_with("awake"); // the others are compared with the Python notch
    d.settings.clips = name.contains("clip");
    d.settings.t3_default = name == "settings t3";
    if ["song", "playing", "outputs", "batteries", "mixer"].contains(&name) {
        d.live.song = Some(song());
        d.live.volume = Some(0.6);
        d.live.sound = Sound { current: Some("AirPods"), busy: None, failed: Some("Sony") };
    }
    match name {
        "alert" => d.terminals[0].status = crate::data::claude::Status::Needs,
        "mail" => d.live.mails = vec![Alert { who: "Pat Lee".into(), subject: String::new(), id: "1".into(), t: 0.0 }],
        "muted" => d.live.mic_muted = Some(true),
        "light card" => d.settings.light = true,
        "shelf empty" => d.shelf.clear(),
        "nothing" => d = Data::default(),
        "center" => {
            d.terminals[0].status = crate::data::claude::Status::Needs;
            d.live.mails = vec![Alert { who: "Pat Lee".into(), subject: "The hours for January".into(), id: "1".into(), t: unix() - 9000.0 }];
            d.live.center = messages();
        }
        "center empty" | "center blocked" => {
            d.terminals.clear();
            d.live.blocked = name == "center blocked";
        }
        "clips" | "capture clip" => d.live.clips = copied(),
        "focus" => d.live.focus = Some(Timer::new(25, unix() - 600.0)),
        "focus break" => d.live.focus = Some(Timer { rest: true, ..Timer::new(5, unix() - 60.0) }),
        "message" => ui.tell("Sam Lee on Teams", Icon::App(Logo::Teams), 0.0),
        "ask" | "ask over" | "hands ask" => {
            let ask = |id: &str| Ask {
                id: id.into(),
                sid: String::new(),
                area: "Work".into(),
                tool: "Bash".into(),
                detail: "Bash  npm run build --workspace site && npm test".into(),
                ..Default::default()
            };
            d.asks = vec![ask("1"), ask("2")];
        }
        "ask always" => {
            d.settings.always_allow = true;
            d.asks = vec![Ask {
                id: "1".into(),
                sid: "a".into(),
                area: "Work".into(),
                tool: "Bash".into(),
                detail: "Bash  tail -n 40 /work/build.log".into(),
                input: Some(json!({"command": "tail -n 40 /work/build.log"})),
                mode: "default".into(),
                began: 1.0,
                cwd: "/work".into(),
                ..Default::default()
            }];
        }
        "question" | "question multi" => d.asks = vec![asking(name == "question multi")],
        "chat stuck" => {
            (d.terminals[0].status, d.terminals[0].task) = (Status::Failed, "Usage limit reached".into());
            (d.terminals[1].status, d.terminals[1].task) = (Status::Quiet, "Nothing new for 14 min".into());
        }
        "outputs" => ui.open.outputs = true,
        "mixer" => {
            ui.open.outputs = true;
            d.live.apps = [("chrome.exe", 0.35), ("ms-teams.exe", 1.0)].map(|(exe, volume)| App { exe: exe.into(), volume }).into();
        }
        "awake on" => d.live.awake = Some(unix() + 3600.0),
        "batteries" => {
            ui.open.outputs = true;
            d.live.batteries = vec![Battery { name: MOUSE, pct: 12 }, Battery { name: "AirPods", pct: 80 }];
        }
        "hand area" => ui.open.area = Some("work".into()),
        "hand open" => (ui.open.area, ui.open.blurb) = (Some("work".into()), Some("a".into())),
        "hand all" => ui.open.all = true,
        "hand undo" => ui.open.undo = Some(Line { text: "Copied Work, Finish the plan".into(), id: "a".into(), until: 1e9 }),
        "task open" => ui.open.item = Some(d.notes.today[0].line.clone()),
        "task said" => ui.open.said = Some(Line { text: "Done, Print the form".into(), id: String::new(), until: 1e9 }),
        "shelf drop" => ui.drop_in = true,
        "cities" => ui.open.sub = Some(Sub::Cities),
        "countdowns" => ui.open.sub = Some(Sub::Countdowns),
        "cards" => ui.open.sub = Some(Sub::Cards),
        "edge light" => ui.open.sub = Some(Sub::Light),
        "battery" => ui.tell("82%", Icon::Charge, 0.0),
        "battery low" => ui.tell("20%", Icon::Low, 0.0),
        "screen text" => ui.tell("Copied 42 words", Icon::Ok, 0.0),
        "busy program" => ui.tell("Chrome busy for 10 min", Icon::Warn, 0.0),
        _ => ui.preview = Use::ALL.into_iter().find(|u| u.name() == name),
    }
    ui.model.take(d.into());
    if name.starts_with("focus") {
        ui.model.count_down(Local::now());
    }
    if name.starts_with("talk") {
        let mut b = Bar::new(1, 0.0);
        b.hear(Heard::Lock, 0.0);
        let more = "so the plan for tomorrow is to send the client the tools and then book the train before the long weekend, and after that ";
        match name {
            "talk" => drop(b.hear(Heard::Words("so the plan for tomorrow".into()), -9.0)),
            "talk locked" => drop(b.hear(Heard::Words(more.repeat(2)), -9.0)),
            "talk done" => drop(b.hear(Heard::Done { words: 25, pasted: true }, 1e9)),
            _ => {}
        }
        b.locked = name == "talk locked";
        ui.talk = Some(b);
    }
    if name.starts_with("hands") {
        ui.hear(Say::Hands(News::Heard("Open my resume and make it bigger".into())), 0.0);
        let next = match name {
            "hands long" => News::Say("Looking for the newest one in your career folder, there are three with that name".into()),
            "hands done" => News::Done("Your resume is open".into()),
            "hands stopped" => News::Stopped,
            "hands error" => News::Error("The file is open somewhere else".into()),
            _ => News::Doing,
        };
        ui.hear(Say::Hands(next), 0.0);
    }
    if name.starts_with("prompter") {
        let mut b = Prompter::new(if name == "prompter empty" { "" } else { SCRIPT }, SPEED);
        (b.at, b.runs) = (if name == "prompter" { 10.0 } else { 0.0 }, name == "prompter");
        ui.prompt = Some(b);
        ui.seen = name == "prompter seen";
    }
    if name.starts_with("capture") || name.starts_with("inbox") {
        capture(ui, name);
    }
    if name == "chat reply" {
        ui.cap.reply("c", "School");
        ui.cap.insert("Good, now shorten the second page");
    }
}

fn copied() -> Vec<Clip> {
    let mut l = vec![];
    let small: Arc<Cover> = Cover { w: 2, h: 1, bgra: vec![200, 120, 40, 255, 60, 160, 90, 255] }.into();
    for i in 0..9 {
        clips::add(&mut l, What::Text(format!("Line {i} of the notes for the call").into()), unix() - 9000.0 + i as f64 * 600.0);
    }
    clips::add(&mut l, What::Picture(Picture { w: 1920, h: 1080, dib: vec![0; 8], small }.into()), unix() - 400.0);
    clips::add(&mut l, What::Text("The invoice for March, with the new address and a line that is too long for one row".into()), unix() - 30.0);
    let id = l[4].id;
    clips::pin(&mut l, id);
    l
}

fn messages() -> Vec<Note> {
    let one = |id, app: &str, from: &str, text: &str, ago: f64| Note {
        id,
        app: app.into(),
        from: from.into(),
        text: text.into(),
        at: unix() - ago,
        ..Default::default()
    };
    vec![
        one(1, "Teams", "Sam Lee", "The deck is up, can you look at slide four before the call", 40.0),
        one(2, "Teams", "Sam Lee", "Morning", 300.0),
        one(3, "Teams", "Event team with a very long name that does not fit", "Room is booked", 5000.0),
        one(4, "WhatsApp", "Kim", "See you at eight", 700.0),
    ]
}

fn capture(ui: &mut Ui, name: &str) {
    let raw: Value = serde_json::from_str(include_str!("../tests/py/areas.json")).unwrap_or_default();
    ui.cap.book = Book::new(&Config::from(raw), "C:\\none".as_ref()).into();
    ui.cap.open_with(
        match name {
            "capture" | "capture filed" => "",
            "capture task" => "task work finish the plan in 3 days 10am",
            "capture dump" => "call the bank about the card tomorrow",
            "capture same" => "task send the client deck",
            "capture marked" => "log sent the memo to Sam",
            "capture clip" => "clip line",
            "capture focus" => "focus 25",
            "capture grab" => "grab",
            "capture prompt" => "prompt",
            "capture snippet" => "snippet sign off = Best, Sam",
            "capture long" => "task work a line that is so long that it does not fit on the card any more, so it shows its end",
            _ => "inbox",
        },
        1,
    );
    match name {
        "capture same" => {
            let text = "- [ ] Send the client deck (work, due Tue Dec 8)".into();
            ui.cap.same = Some(Row { path: "C:\\none\\Tasks.md".into(), number: 4, text });
        }
        "capture marked" => {
            ui.cap.place(4, false);
            ui.cap.place(8, true);
        }
        "capture filed" => {
            ui.cap.insert("log x");
            ui.cap.key(Key::Enter, Held::default(), 0.0, false);
            ui.cap.answer(&Ok("Filed to Tasks, Work".into()), 1e9);
        }
        n if n.starts_with("inbox") => {
            ui.cap.key(Key::Enter, Held::default(), 0.0, false);
            let long = "Hi all, the plan is nearly there. Two things are open, the budget line and who signs. ".repeat(4);
            let (subject, text) = match n {
                "inbox long" => ("A subject that goes on and on until it needs a second line on the card, and then even a bit more than that second line", long.as_str()),
                _ => ("The plan for Monday", "Hi, here is the plan for Monday. Tell me what you think."),
            };
            let one = Letter {
                id: 1,
                who: "Pat Lee".into(),
                subject: subject.into(),
                text: text.trim().into(),
                when: Some(Local::at(Local::now().date(), 15, 5)),
                unread: true,
                url: "x".into(),
                ..Default::default()
            };
            ui.cap.letters(Ok(if n == "inbox empty" { vec![] } else { vec![one.clone(), one] }), 0.0);
        }
        _ => {}
    }
}
