//! Notch for the Mac, in Rust.
//! Settings and the hooks sit in Library/Application Support/Notch, see the README.
mod act;
mod always;
mod apps;
mod capture;
mod cards;
mod center;
mod clips;
mod data;
mod drag;
mod focus;
mod glow;
mod grabtext;
mod hands;
mod keys;
mod live;
mod look;
#[cfg_attr(not(target_os = "macos"), path = "pretend.rs")]
mod mac;
mod mine;
mod own;
mod paint;
mod party;
mod prompter;
mod quiz;
mod reply;
mod sample;
mod shell;
mod sys;
mod talk;
#[cfg(test)]
mod tests;
mod threads;
mod tray;
mod typing;
mod ui;
mod window;

use act::May;
use data::Places;
use data::files::{self, Store};
use live::Do;
use live::song::Press;
use std::path::{Path, PathBuf};
use sys::Result;
use ui::{Model, Ui};

const HELP: &str = "notch-rs [--shift UNITS] [--for SECONDS] [--data FOLDER] [--own] [--show CASE] [--dump]
         [--do look|playpause|next|prev|shuffle|repeat|mic|volume=0.5|OUTPUT]
Looks at the live notch files and never writes them. --data uses a copy, which it may write.
--own is the switch: it becomes the real notch, only one runs at a time.
--show puts made up facts on and ignores the real mouse. --dump prints what it reads as json.
--do presses one real button, shows before and after, and opens no window.";

fn stop(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2)
}

fn main() -> Result<()> {
    let mut opt = window::Options { shift: 0.0, seconds: None, hold: None, mic_key: None, cap_key: None, owns: false, hands: None, beat: None };
    let (mut show, mut folder) = (None, None::<PathBuf>);
    let (mut dump, mut own, mut child, mut classify) = (false, false, false, None);
    let all: Vec<String> = std::env::args().skip(1).collect();
    let mut args = all.iter().map(String::as_str);
    while let Some(a) = args.next() {
        match a {
            "--dump" => dump = true,
            "--own" => own = true,
            "--child" => child = true,
            _ => match (a, args.next().unwrap_or_default()) {
                ("--shift", v) if v.parse::<f32>().is_ok() => opt.shift = v.parse().unwrap_or_default(),
                ("--for", v) if v.parse::<f64>().is_ok() => opt.seconds = v.parse().ok(),
                ("--data", v) if !v.is_empty() => folder = Some(v.into()),
                ("--do", v) if button(v).is_some() => return press(v),
                ("--classify", v) => classify = files::json(v.as_ref()),
                ("--show", v) if sample::CASES.contains(&v) => show = Some(v),
                ("--show", _) => stop(&format!("--show takes one of: {}", sample::CASES.join(", "))),
                _ => stop(HELP),
            },
        }
    }
    // opened from Finder it is the real one
    own |= all.is_empty() && std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"));
    let live = mine();
    // the live folder is only ever looked at until the switch, however it is spelled
    if folder.as_ref().is_some_and(|f| same(f, &live)) {
        stop("--data must be a copy, not the live folder");
    }
    let copy_app = std::env::var_os("NOTCH_APP").is_some() && !same(&app_dir(), &their_app());
    if own && folder.is_some() && !copy_app {
        stop("--own with --data also needs NOTCH_APP, a copy of the notch folder");
    }
    let real = own && folder.is_none() && !copy_app;
    let store = Store { write: own || folder.is_some(), dir: folder.unwrap_or(live) };
    let mut places = Places::new(store, app_dir());
    let own_config = std::env::var_os("NOTCH_CAPTURE_CONFIG").is_some();
    places.may = May { brain: real || own_config, settings: real || copy_app, windows: real, mail: real };
    if let Some(pairs) = classify {
        println!("{}", data::classify_all(&places, &pairs));
        return Ok(());
    }
    if dump {
        println!("{}", data::dump(places));
        return Ok(());
    }
    if own && !child {
        return own::watch(&all, &places.app).map(|code| std::process::exit(code));
    }
    let _lock = if own {
        match own::lock(&places.app) {
            Some(f) => Some(f),
            None => return Ok(()), // a notch is already up, Python or this one
        }
    } else {
        None
    };
    // held until the process ends, so two demos never run at once
    let demo = (!own).then(|| own::hold(&std::env::temp_dir().join("notch_demo.lock")));
    if matches!(demo, Some(None)) {
        eprintln!("already running");
        return Ok(());
    }
    let owns = places.store.write && show.is_none();
    // the live notch has the mic key, so only a run that owns its folder asks for it
    opt.mic_key = owns.then(|| keys::mic(&places.cfg.raw)).flatten();
    opt.cap_key = owns.then(|| keys::capture(&places.cfg.raw)).flatten();
    (opt.owns, opt.beat) = (owns, if child { own::beat() } else { None });
    let fonts = paint::Fonts::new(&beside("fonts"))?;
    if fonts.families() < 2 {
        eprintln!("a font file is missing, using one of the Mac");
    }
    let ui = &mut Ui::new(Model::default(), 0.0);
    (ui.owns, ui.mail) = (owns, places.may.mail);
    ui.cap.book = capture::filing::Book::new(&places.cfg, &places.brain).into();
    let (mut feed, mut jobs) = (None, None);
    if let Some(name) = show {
        sample::case(ui, name);
        opt.hold = Some(ui.hover);
    } else {
        if owns {
            // the last billion that had its confetti, two when there was none yet
            let b = files::json(&places.store.at("confetti.json")).map(|v| files::f(&v, "b") as u64);
            ui.party.played = Some(b.unwrap_or(2).max(2));
        }
        let hub = live::Hub::new()?;
        jobs = Some(act::start(&hub, &places, ui.cap.book.clone()));
        data::start(places, &hub);
        feed = Some(hub);
    }
    let mut win = window::Window::new(fonts, feed, jobs, opt)?;
    let t = std::time::Instant::now();
    let done = win.run(ui);
    report(&win.stats, t.elapsed().as_secs_f64());
    let l = &ui.model.data.live;
    println!("tokens {}, weather for {} cities, gmail {:?}, {} mail alerts", l.tokens.is_some(), l.weather.len(), l.mail, l.mails.len());
    done
}

/// A button by its name on the command line. The name of an output picks it.
fn button(name: &str) -> Option<Do> {
    Some(match name {
        "look" => Do::Look(true),
        "playpause" => Do::Song(Press::PlayPause),
        "next" => Do::Song(Press::Next),
        "prev" => Do::Song(Press::Prev),
        "shuffle" => Do::Song(Press::Shuffle),
        "repeat" => Do::Song(Press::Repeat),
        "mic" => Do::Mic,
        _ => match name.strip_prefix("volume=") {
            Some(v) => Do::Volume(v.parse().ok()?),
            None => Do::Output(mine::OUTPUTS.iter().find(|o| o.0 == name)?.0),
        },
    })
}

/// Press one real button without a window, for trying them out before the cards.
fn press(name: &str) -> Result<()> {
    let hub = live::Hub::new()?;
    live::controls(&hub, "spotify", "Spotify");
    hub.act(Do::Look(true));
    let mut m = Model::default();
    let mut show = |when: &str, secs: f64| {
        std::thread::sleep(std::time::Duration::from_secs_f64(secs));
        if let Some(d) = hub.take() {
            m.take(d);
        }
        let facts = m.facts();
        let line: Vec<_> = facts.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        println!("{when:7}{}", line.join("   "));
        m.data.live.sound.busy.is_some()
    };
    show("now", 2.0);
    let Some(what) = button(name).filter(|w| *w != Do::Look(true)) else { return Ok(()) };
    hub.act(what);
    for _ in 0..8 {
        if !show("after", 1.5) {
            break;
        }
    }
    Ok(())
}

/// The one folder of the notch, its settings and its hooks are in there too on a Mac.
fn mine() -> PathBuf {
    sys::support().join(if cfg!(target_os = "macos") { "Notch" } else { "notch" })
}

fn same(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// A folder in the app or beside the program, or in the project while building.
fn beside(name: &str) -> PathBuf {
    let here = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let near = here.and_then(|p| [p.join("../Resources").join(name), p.join(name)].into_iter().find(|p| p.is_dir()));
    near.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name))
}

/// The folder with the settings. His own one on a Mac, else the one of the program, else
/// the one beside the project.
fn their_app() -> PathBuf {
    if cfg!(target_os = "macos") && mine().join("capture_config.json").is_file() {
        return mine();
    }
    let near = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    if let Some(p) = near.filter(|p| p.join("capture_config.json").is_file()) {
        return p;
    }
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.parent().unwrap_or(&p).join("notch")
}
fn app_dir() -> PathBuf {
    std::env::var_os("NOTCH_APP").map_or_else(their_app, PathBuf::from)
}

/// What this run cost, one line.
fn report(s: &window::Stats, secs: f64) {
    use sysinfo::{ProcessesToUpdate, System, get_current_pid};
    let used = || {
        let (mut all, me) = (System::new().ok()?, get_current_pid().ok()?);
        all.refresh_processes(ProcessesToUpdate::Some(&[me]), true);
        all.process(me).map(|p| (p.accumulated_cpu_time(), p.memory()))
    };
    let (cpu, memory) = used().unwrap_or_default();
    println!(
        "{secs:.1} s, cpu {:.2}% of a core, {} frames at {:.2} ms ({:.2} drawing), {} wakes, memory {:.1} MB in use",
        cpu as f64 / 1000.0 / secs * 100.0,
        s.frames,
        s.paint_s * 1000.0 / s.frames.max(1) as f64,
        s.draw_s * 1000.0 / s.frames.max(1) as f64,
        s.wakes,
        memory as f64 / 1048576.0
    );
}
