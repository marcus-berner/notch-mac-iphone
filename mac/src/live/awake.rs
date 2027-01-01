//! Keeps the PC awake for some hours, the screen may still go dark. It sleeps until he asks.
use super::{Hub, focus};
use crate::data::clock::unix;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Until(f64), // takes the place of the last one, a time that is past lets the PC sleep again
    Over(f64),  // the clock got to the end of that one
}

/// `tell` is its own line, for the clocks. They go by the time on the wall, so an end that
/// passed while the laptop slept (lid shut) lets go right after.
pub fn run(hub: &Hub, orders: Receiver<Order>, tell: Sender<Order>) {
    let (mut now, mut held) = (None, None::<std::process::Child>);
    while let Ok(order) = orders.recv() {
        let end = match order {
            Order::Until(end) => Some(end).filter(|e| *e > unix()),
            Order::Over(end) if now == Some(end) => None,
            Order::Over(_) => continue, // he picked again or turned it off since
        };
        if let Some(mut c) = held.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        now = end;
        if end.is_some() && cfg!(target_os = "macos") {
            // macOS has a program for it. It also ends by itself when the notch does
            let me = std::process::id().to_string();
            match std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &me]).spawn() {
                Ok(c) => held = Some(c),
                Err(e) => {
                    eprintln!("keep awake: {e}");
                    now = None;
                }
            }
        }
        hub.live(|l| l.awake = now);
        if let Some(end) = now {
            let tell = tell.clone();
            crate::threads::spawn("awake clock", move || {
                if focus::until(end).is_err() {
                    std::thread::sleep(Duration::from_secs_f64((end - unix()).max(0.0)));
                }
                let _ = tell.send(Order::Over(end));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn it_holds_until_the_last_pick_ends_and_lets_go() {
        let hub = Hub::new().unwrap();
        let (tell, orders) = channel();
        let (h, t) = (hub.clone(), tell.clone());
        std::thread::spawn(move || run(&h, orders, t));
        let after = |order| {
            tell.send(order).unwrap();
            std::thread::sleep(Duration::from_millis(100));
            hub.look(|d| d.live.awake)
        };
        let (one, three) = (unix() + 3600.0, unix() + 3.0 * 3600.0);
        assert_eq!(after(Order::Until(one)), Some(one));
        assert_eq!(after(Order::Until(three)), Some(three), "a new pick takes its place");
        assert_eq!(after(Order::Over(one)), Some(three), "the end of the old one changes nothing");
        assert_eq!(after(Order::Over(three)), None);
        after(Order::Until(three));
        assert_eq!(after(Order::Until(0.0)), None, "Off");
        let soon = unix() + 0.5;
        assert_eq!(after(Order::Until(soon)), Some(soon));
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(hub.look(|d| d.live.awake), None, "it ended by itself");
    }
}
