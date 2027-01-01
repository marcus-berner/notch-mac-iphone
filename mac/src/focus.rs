//! The focus timer, "focus 25" in Alt+Space. What it is, live/focus.rs waits for its end.
const MOST: u32 = 240; // minutes

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timer {
    pub mins: u32,
    pub end: f64,   // unix time, so a laptop that slept does not end it late
    pub rest: bool, // the break after it
    pub held: bool, // the notch paused the song for this break
}

/// "", "25", "25m", "25 min" or "stop" after the word focus. None is a plain line,
/// like "focus on the slides".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Start(u32),
    Stop,
}

pub fn parse(rest: &str, on: bool) -> Option<Ask> {
    let rest = rest.trim().to_lowercase();
    match rest.as_str() {
        "" if !on => Some(Ask::Start(25)),
        "" | "stop" => Some(Ask::Stop),
        n => {
            let n = ["minutes", "min", "m"].iter().find_map(|m| n.strip_suffix(m)).unwrap_or(n);
            n.trim().parse().ok().map(|n: u32| Ask::Start(n.clamp(1, MOST)))
        }
    }
}

impl Timer {
    pub fn new(mins: u32, now: f64) -> Timer {
        Timer { mins, end: now + mins as f64 * 60.0, rest: false, held: false }
    }

    /// The break, a fifth as long. None after a break, and when the laptop slept through it.
    pub fn next(&self, now: f64) -> Option<Timer> {
        let mins = (self.mins / 5).clamp(1, 15);
        let t = Timer { rest: true, ..Timer::new(mins, self.end) };
        (!self.rest && t.end > now).then_some(t)
    }

    /// How much of the ring is left, of 60, so it moves in small still steps.
    pub fn ring(&self, now: f64) -> u8 {
        ((self.end - now) / self.mins as f64).ceil().clamp(0.0, 60.0) as u8
    }

    /// When the ring shows one step less.
    pub fn ticks_at(&self, now: f64) -> f64 {
        match self.ring(now) {
            0 => f64::INFINITY,
            n => self.end - (n - 1) as f64 * self.mins as f64,
        }
    }

    pub fn left(&self, now: f64) -> u32 {
        ((self.end - now) / 60.0).ceil().max(1.0) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_number_or_stop_is_for_the_timer() {
        for (rest, ask) in [("", 25), ("25", 25), (" 50m", 50), ("10 min", 10), ("0", 1), ("999", 240)] {
            assert_eq!(parse(rest, false), Some(Ask::Start(ask)), "{rest}");
        }
        assert_eq!((parse("", true), parse("Stop", false), parse("5", true)), (Some(Ask::Stop), Some(Ask::Stop), Some(Ask::Start(5))));
        for rest in ["on the slides", "25 slides", "group m", "-3"] {
            assert_eq!(parse(rest, true), None, "{rest}");
        }
    }

    #[test]
    fn a_break_follows_and_then_it_is_over() {
        let t = Timer::new(25, 1000.0);
        assert_eq!((t.ring(1000.0), t.ring(1000.0 + 750.0), t.ring(t.end), t.left(1000.0 + 61.0)), (60, 30, 0, 24));
        for now in [1000.0, 1000.5, 1024.9, 1750.0, t.end - 0.1] {
            let at = t.ticks_at(now);
            assert!(at > now && at - now <= 25.0 && t.ring(at) + 1 == t.ring(now), "{now}");
        }
        assert_eq!(t.ticks_at(t.end), f64::INFINITY);
        let b = t.next(t.end).unwrap();
        assert_eq!((b.mins, b.end, b.rest, b.next(b.end)), (5, t.end + 300.0, true, None));
        assert_eq!(t.next(t.end + 301.0), None, "the laptop slept through the break");
        assert_eq!([4, 50, 240].map(|m| Timer::new(m, 0.0).next(0.0).unwrap().mins), [1, 10, 15]);
    }
}
