//! Waits for the end of the focus timer. One thread a timer that sleeps the whole time.
use super::song::Press;
use super::{Do, Hub, Live, Say};
use crate::data::clock::unix;
use crate::focus::Timer;
use crate::sys::Result;
use crate::ui::Icon;
use std::sync::Arc;
use std::time::Duration;

pub fn start(hub: &Arc<Hub>, t: Timer) {
    stop(hub);
    hub.live(|l| l.focus = Some(t));
    let h = hub.clone();
    crate::threads::spawn("focus", move || {
        let mut now = Some(t);
        while let Some(t) = now {
            if until(t.end).is_err() {
                std::thread::sleep(Duration::from_secs_f64((t.end - unix()).max(0.0)));
            }
            now = ended(&h, t);
        }
    });
}

/// False when none runs. The song the break paused goes on.
pub fn stop(hub: &Hub) -> bool {
    let mut was = (None, false);
    hub.live(|l| was = (l.focus.take(), playing(l)));
    if was.0.is_some_and(|t| t.held) && !was.1 {
        hub.act(Do::Song(Press::PlayPause));
    }
    was.0.is_some()
}

fn playing(l: &Live) -> bool {
    l.song.as_ref().is_some_and(|s| s.playing)
}

/// What comes after it. Nothing when he stopped it or started another one meanwhile.
fn ended(hub: &Hub, t: Timer) -> Option<Timer> {
    let pause = hub.look(|d| d.settings.focus_pause);
    let (mut mine, mut next) = (false, t.next(unix()));
    hub.live(|l| {
        mine = l.focus == Some(t);
        if mine && let Some(n) = &mut next {
            n.held = pause && playing(l);
            l.focus = Some(*n);
        }
    });
    if !mine {
        return None;
    }
    match next {
        Some(n) if n.held => hub.act(Do::Song(Press::PlayPause)),
        Some(_) => {}
        None => drop(stop(hub)),
    }
    let said = next.map_or("Break is over".into(), |n| format!("Focus done, {} min break", n.mins));
    hub.say(Say::Toast(said, Icon::Ok));
    next
}

/// Sleep until this time by the clock on the wall, also when the laptop slept meanwhile.
pub fn until(end: f64) -> Result<()> {
    // a Mac stops the clock of a sleeping thread while the lid is shut, so look again now and then
    loop {
        let left = end - unix();
        if left <= 0.0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs_f64(left.min(10.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::song::Song;

    fn soon(secs: f64) -> Timer {
        Timer { end: unix() + secs, ..Timer::new(25, 0.0) }
    }

    #[test]
    fn it_waits_by_the_clock_and_goes_into_the_break() {
        let hub = Hub::new().unwrap();
        let t = soon(0.3);
        start(&hub, t);
        assert!(hub.said().is_empty());
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(hub.said(), [Say::Toast("Focus done, 5 min break".into(), Icon::Ok)]);
        let b = hub.look(|d| d.live.focus).unwrap();
        assert_eq!((b.rest, b.end, b.held), (true, t.end + 300.0, false));
        assert_eq!((ended(&hub, b), hub.look(|d| d.live.focus)), (None, None));
        assert_eq!(hub.said(), [Say::Toast("Break is over".into(), Icon::Ok)]);
        until(unix() - 60.0).unwrap(); // long gone, so it does not wait
    }

    #[test]
    fn a_stopped_one_says_nothing_more() {
        let hub = Hub::new().unwrap();
        let (old, new) = (soon(0.0), soon(60.0));
        hub.live(|l| l.focus = Some(new));
        assert_eq!((ended(&hub, old), hub.said(), hub.look(|d| d.live.focus)), (None, vec![], Some(new)));
        assert_eq!((stop(&hub), stop(&hub)), (true, false));
    }

    #[test]
    fn the_break_pauses_only_a_song_that_plays_and_only_when_asked() {
        for (on, plays, held) in [(true, true, true), (true, false, false), (false, true, false)] {
            let hub = Hub::new().unwrap();
            let t = soon(0.0);
            hub.lock().0.settings.focus_pause = on;
            hub.live(|l| (l.focus, l.song) = (Some(t), Some(Song { playing: plays, ..Default::default() })));
            assert_eq!(ended(&hub, t).map(|n| n.held), Some(held), "{on} {plays}");
        }
    }
}
