//! How long the session and the week last at the pace of the last while. Says nothing
//! when there is too little to go on, a wrong time is worse than none.
use super::claude::Usage;
use super::files::{self, Store};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lasts {
    Until(f64), // Unix seconds, used up before the reset
    Whole,      // to the reset
}

/// What is looked at, in seconds and percent.
struct Kind {
    len: f64,   // from one reset to the next
    span: f64,  // how far back
    step: f64,  // between two readings that are kept
    gap: f64,   // without a reading for longer, start over
    least: f64, // the shortest time that says something
    round: f64, // the time is told to this
}
const H: f64 = 3600.0;
const SESSION: Kind = Kind { len: 5.0 * H, span: 1.25 * H, step: 120.0, gap: 0.6 * H, least: 0.25 * H, round: 300.0 };
const WEEK: Kind = Kind { len: 168.0 * H, span: 48.0 * H, step: 0.5 * H, gap: 24.0 * H, least: 6.0 * H, round: H };
/// The whole week for the graph, a night or two without a reading is no reason to start over.
const LINE: Kind = Kind { len: WEEK_LEN, span: WEEK_LEN, step: H, gap: WEEK_LEN, least: 0.0, round: H };
pub const SESSION_LEN: f64 = 5.0 * H;
pub const WEEK_LEN: f64 = 168.0 * H;
const RISE: f64 = 2.0; // whole percents come in, less than this is nothing
const JUMP: f64 = 3.0; // one step that holds most of the rise is no pace

#[derive(Clone, Debug, Default, PartialEq)]
struct Track {
    reset: Option<f64>,
    v: Vec<(f64, f64)>, // when and percent, the latest last
}

impl Track {
    /// True when it is a new reading.
    fn add(&mut self, k: &Kind, t: f64, pct: f64, reset: Option<f64>) -> bool {
        let last = self.v.last().copied();
        if !t.is_finite() || !pct.is_finite() || last.is_some_and(|l| l.0 == t) {
            return false;
        }
        let new_reset = self.reset.is_some_and(|r| r <= t || reset.is_some_and(|n| (n - r).abs() > 600.0));
        // the clock was set back, too long ago, or it began again
        if new_reset || last.is_some_and(|l| t < l.0 || t - l.0 > k.gap || pct < l.1 - 1.0) {
            *self = Track::default();
        }
        self.reset = reset.or(self.reset);
        if let [.., a, _] = self.v[..]
            && t - a.0 < k.step
        {
            self.v.pop();
        }
        self.v.push((t, pct));
        self.v.retain(|x| t - x.0 <= k.span);
        true
    }

    fn lasts(&self, k: &Kind, now: f64) -> Option<Lasts> {
        let (a, b) = (self.v.first()?, self.v.last()?);
        let (time, rise, left) = (b.0 - a.0, b.1 - a.1, 100.0 - b.1);
        let end = self.reset.unwrap_or(b.0 + k.len);
        if time < k.least || left <= 0.0 || end <= now {
            return None;
        }
        // hardly any use, it is only sure when even a little more would fit
        if rise < RISE {
            return (RISE / time * (end - b.0) < left).then_some(Lasts::Whole);
        }
        let most = self.v.windows(2).map(|w| w[1].1 - w[0].1).fold(0.0, f64::max);
        if most > JUMP && most > rise * 2.0 / 3.0 {
            return None;
        }
        let until = b.0 + left * time / rise;
        if until >= end {
            return Some(Lasts::Whole);
        }
        let told = (until / k.round).floor() * k.round;
        (until > now).then_some(Lasts::Until(if told > now { told } else { until }))
    }

    fn json(&self) -> Value {
        json!({"reset": self.reset, "v": self.v})
    }
    fn from(d: &Value) -> Track {
        let one = |x: &Value| Some((x.get(0)?.as_f64()?, x.get(1)?.as_f64()?));
        let v: Vec<_> = d["v"].as_array().into_iter().flatten().filter_map(one).collect();
        if v.is_sorted_by(|a, b| a.0 < b.0) { Track { reset: d["reset"].as_f64(), v } } else { Track::default() }
    }
}

/// Both, kept in pace.json (pace2.json for the second account) so a restart does not start over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pace {
    session: Track,
    week: Track,
    line: Track, // the week from its start, for the graph
    second: bool,
}

impl Pace {
    pub fn of(store: &Store, second: bool) -> Pace {
        let d = files::json(&store.at(Pace::file(second))).unwrap_or_default();
        let week = Track::from(&d["week"]);
        // a file from before the graph starts with what is known
        let line = if d["line"].is_null() { week.clone() } else { Track::from(&d["line"]) };
        Pace { session: Track::from(&d["session"]), week, line, second }
    }

    fn file(second: bool) -> &'static str {
        if second { "pace2.json" } else { "pace.json" }
    }

    /// The readings of the week that runs now, as how far into the week (0 to 1) and percent.
    pub fn line(&self, u: &Usage) -> Vec<(f32, f32)> {
        let Some(end) = u.week_reset else { return vec![] };
        let at = |t: f64| (t - end) / WEEK_LEN + 1.0;
        self.line.v.iter().filter(|p| (0.0..=1.0).contains(&at(p.0))).map(|p| (at(p.0) as f32, p.1 as f32)).collect()
    }

    /// Takes a reading and fills in how long it lasts. An old one says nothing.
    pub fn tell(&mut self, u: &mut Usage, store: &Store, now: f64) {
        let Some(pct) = u.pct.filter(|_| !u.old) else { return };
        let mut new = self.session.add(&SESSION, u.t, pct, u.reset);
        if let Some(w) = u.week {
            new |= self.week.add(&WEEK, u.t, w, u.week_reset);
            self.line.add(&LINE, u.t, w, u.week_reset);
            u.week_lasts = self.week.lasts(&WEEK, now);
        }
        u.lasts = self.session.lasts(&SESSION, now);
        if new && store.write {
            let d = json!({"session": self.session.json(), "week": self.week.json(), "line": self.line.json()});
            let _ = files::save(&store.at(Pace::file(self.second)), d.to_string().as_bytes()); // lost, it is learned again
        }
    }
}

/// Percent of the week used over what an even pace would have used by now, under it is less than 0.
pub fn over(u: &Usage, now: f64) -> Option<f64> {
    let gone = (1.0 - (u.week_reset? - now) / WEEK_LEN).clamp(0.0, 1.0);
    u.week.filter(|_| !u.old).map(|w| (w - gone * 100.0).round_ties_even())
}

/// Where the line of the week is going from its last point, at the average so far. The pace of
/// the last two days wins when it knows better. The first day says nothing.
pub fn ahead(u: &Usage, last: (f32, f32)) -> Option<(f32, f32)> {
    let (x, pct) = last;
    if u.old || u.week.is_none() || x < 1.0 / 7.0 || pct <= 0.0 || pct >= 100.0 {
        return None;
    }
    let to = match (u.week_lasts, 100.0 * x / pct) {
        (Some(Lasts::Until(t)), _) => (((t - u.week_reset?) / WEEK_LEN + 1.0) as f32, 100.0),
        (None, full) if full < 1.0 => (full, 100.0),
        _ => (1.0, (pct / x).min(100.0)),
    };
    (to.0 > x).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lasts::*;

    #[test]
    fn the_week_says_how_far_off_an_even_pace_it_is() {
        let now = T;
        let u = |gone: f64, week| Usage { week: Some(week), week_reset: Some(now + (1.0 - gone) * WEEK_LEN), ..Usage::default() };
        assert_eq!(over(&u(0.82, 70.0), now), Some(-12.0));
        assert_eq!(over(&u(0.55, 70.0), now), Some(15.0));
        assert_eq!(over(&u(0.5, 50.2), now), Some(0.0));
        assert_eq!(over(&Usage { old: true, ..u(0.5, 70.0) }, now), None);
        assert_eq!(over(&Usage::default(), now), None);
    }

    #[test]
    fn the_line_goes_on_to_the_reset_or_to_the_limit() {
        let u = |week_lasts| Usage { week: Some(1.0), week_reset: Some(T + 0.5 * WEEK_LEN), week_lasts, ..Usage::default() };
        assert_eq!(ahead(&u(Some(Whole)), (0.5, 40.0)), Some((1.0, 80.0)));
        assert_eq!(ahead(&u(None), (0.5, 80.0)), Some((0.625, 100.0)));
        // the last two days say it lasts, or when it does not
        assert_eq!(ahead(&u(Some(Whole)), (0.5, 80.0)), Some((1.0, 100.0)));
        assert_eq!(ahead(&u(Some(Until(T + 0.25 * WEEK_LEN))), (0.5, 40.0)), Some((0.75, 100.0)));
        for last in [(0.1, 40.0), (0.5, 0.0), (0.5, 100.0), (1.0, 50.0)] {
            assert_eq!(ahead(&u(None), last), None, "{last:?}");
        }
        assert_eq!(ahead(&Usage { old: true, ..u(None) }, (0.5, 40.0)), None);
        assert_eq!(ahead(&Usage { week: None, ..u(None) }, (0.5, 40.0)), None);
    }

    const T: f64 = 1_798_000_200.0; // on a whole 5 minutes, not on the hour
    const M: f64 = 60.0;

    /// Readings every `every` minutes.
    fn track(k: &Kind, every: f64, reset: Option<f64>, v: &[f64]) -> (Track, f64) {
        let mut t = Track::default();
        v.iter().enumerate().for_each(|(i, p)| assert!(t.add(k, T + i as f64 * every * M, *p, reset)));
        (t, T + (v.len() - 1) as f64 * every * M)
    }
    fn session(reset: Option<f64>, v: &[f64]) -> Option<Lasts> {
        let (t, now) = track(&SESSION, 5.0, reset, v);
        t.lasts(&SESSION, now)
    }

    #[test]
    fn a_steady_pace_gives_the_time() {
        // 2 percent every 5 minutes from 50, at 60 after 25 minutes, 40 more take 100 minutes
        let v = [50.0, 52.0, 54.0, 56.0, 58.0, 60.0];
        assert_eq!(session(Some(T + 4.0 * H), &v), Some(Until(T + 125.0 * M)));
        assert_eq!(session(None, &v), Some(Until(T + 125.0 * M)));
        assert_eq!(session(Some(T + 2.0 * H), &v), Some(Whole), "the reset comes first");
        assert_eq!(session(Some(T + 4.0 * H), &[50.0, 52.0, 53.0, 56.0, 57.0, 61.0]), Some(Until(T + 110.0 * M)), "told in 5 minutes, never too late");
    }

    #[test]
    fn too_little_says_nothing() {
        let end = Some(T + 4.0 * H);
        assert_eq!(Track::default().lasts(&SESSION, T), None);
        assert_eq!(session(end, &[50.0]), None);
        assert_eq!(session(end, &[50.0, 53.0, 56.0]), None, "10 minutes");
        assert_eq!(session(end, &[90.0, 95.0, 98.0, 100.0]), None, "used up already");
    }

    #[test]
    fn a_flat_pace_lasts_only_when_it_surely_does() {
        let end = Some(T + 4.0 * H);
        assert_eq!(session(end, &[30.0; 7]), Some(Whole));
        assert_eq!(session(end, &[30.0, 30.0, 30.0, 31.0]), Some(Whole));
        assert_eq!(session(end, &[95.0; 7]), None, "a little more would not fit");
    }

    #[test]
    fn a_reset_in_the_middle_starts_over() {
        let end = Some(T + 4.0 * H);
        assert_eq!(session(end, &[80.0, 85.0, 90.0, 95.0, 2.0, 4.0]), None, "it fell");
        assert_eq!(session(end, &[80.0, 85.0, 90.0, 95.0, 0.0, 2.0, 4.0, 6.0]), Some(Whole));
        // the reset time moved though the percent did not fall
        let (mut t, now) = track(&SESSION, 5.0, Some(T + H), &[1.0, 3.0, 5.0, 7.0, 9.0]);
        t.add(&SESSION, now + 5.0 * M, 10.0, Some(T + 6.0 * H));
        assert_eq!(t.v.len(), 1);
        // the reset passed and the next one is not known yet
        let (mut t, _) = track(&SESSION, 5.0, Some(T + 22.0 * M), &[1.0, 3.0, 5.0, 7.0, 9.0]);
        assert_eq!(t.lasts(&SESSION, T + 23.0 * M), None);
        t.add(&SESSION, T + 25.0 * M, 9.0, None);
        assert_eq!((t.v.len(), t.reset), (1, None));
        // told a second later or earlier each time, that is the same one
        let (mut t, now) = track(&SESSION, 5.0, Some(T + H), &[1.0, 3.0]);
        t.add(&SESSION, now + 5.0 * M, 4.0, Some(T + H + 1.0));
        assert_eq!(t.v.len(), 3);
    }

    #[test]
    fn a_jump_is_no_pace() {
        let end = Some(T + 4.0 * H);
        assert_eq!(session(end, &[20.0, 20.0, 20.0, 40.0, 40.0, 41.0]), None);
        assert_eq!(session(end, &[20.0, 25.0, 30.0, 35.0, 40.0, 45.0]), Some(Until(T + 80.0 * M)), "big steps that go on are");
        // it is forgotten once it is too long ago
        let mut v = vec![20.0, 40.0];
        v.extend((0..16).map(|i| 40.0 + i as f64));
        assert!(matches!(session(end, &v), Some(Whole | Until(_))));
    }

    #[test]
    fn a_changed_clock_starts_over() {
        let end = Some(T + 4.0 * H);
        let v = [50.0, 52.0, 54.0, 56.0, 58.0];
        for by in [-H, H] {
            let (mut t, now) = track(&SESSION, 5.0, end, &v);
            t.add(&SESSION, now + by, 60.0, end);
            assert_eq!((t.v.len(), t.lasts(&SESSION, now + by)), (1, None), "{by}");
        }
        let (mut t, now) = track(&SESSION, 5.0, end, &v);
        assert!(!t.add(&SESSION, now, 58.0, end), "the same reading again");
        assert!(!t.add(&SESSION, f64::NAN, 58.0, end) && !t.add(&SESSION, now + M, f64::NAN, end));
        assert_eq!(t.v.len(), 5);
    }

    #[test]
    fn the_week_goes_by_two_days() {
        // 1 percent an hour from 40, nights without a reading are fine
        let end = Some(T + 100.0 * H);
        let v: Vec<f64> = (0..11).map(|i| 40.0 + i as f64).collect();
        let (mut t, now) = track(&WEEK, 60.0, end, &v);
        assert_eq!(t.lasts(&WEEK, now), Some(Until(((T + 60.0 * H) / H).floor() * H)));
        assert_eq!(track(&WEEK, 60.0, end, &v[..6]).0.lasts(&WEEK, now), None, "5 hours");
        t.add(&WEEK, now + 10.0 * H, 51.0, None);
        assert_eq!((t.v.len(), t.reset), (12, end));
        // one reading every 3 minutes is thinned out
        let (t, _) = track(&WEEK, 3.0, end, &[40.0; 480]);
        assert!(t.v.len() < 56, "{}", t.v.len());
        assert_eq!(t.v.last().unwrap().0, T + 479.0 * 3.0 * M);
    }

    #[test]
    fn the_graph_keeps_the_whole_week_and_starts_again_with_the_next() {
        let dir = std::env::temp_dir().join("notch_rs_tests").join(format!("line-{}-{}", std::process::id(), super::super::clock::unix()));
        std::fs::create_dir_all(&dir).unwrap();
        let own = Store { dir, write: true };
        // an old file knows two days only, the graph starts with them
        let end = T + 100.0 * H;
        std::fs::write(own.at("pace.json"), json!({"week": {"reset": end, "v": [[T, 40.0], [T + H, 41.0]]}}).to_string()).unwrap();
        let mut p = Pace::of(&own, false);
        let read = |t: f64, w: f64, reset: f64| Usage { pct: Some(5.0), week: Some(w), week_reset: Some(reset), t, ..Default::default() };
        // every 3 minutes for four days, nothing in between is lost and it stays small
        for i in 1..1900 {
            let mut u = read(T + H + i as f64 * 3.0 * M, 41.0 + i as f64 / 100.0, end);
            p.tell(&mut u, &Store { dir: own.dir.clone(), write: i == 1899 }, T);
        }
        let u = read(T + 96.0 * H, 60.0, end);
        let line = Pace::of(&own, false).line(&u);
        assert_eq!(line, p.line(&u), "kept over a restart");
        assert!((90..120).contains(&line.len()), "{}", line.len());
        assert!((line[0].0 - 68.0 / 168.0).abs() < 0.001 && line[0].1 == 40.0, "{:?}", line[0]);
        assert!(line.is_sorted_by(|a, b| a.0 < b.0) && line.last().unwrap().0 < 1.0);
        assert!(p.line(&Usage::default()).is_empty(), "no reset time, no place on the graph");
        p.tell(&mut read(end + H, 1.0, end + WEEK_LEN), &own, end + H);
        assert_eq!(p.line(&read(end + H, 1.0, end + WEEK_LEN)).len(), 1);
    }

    #[test]
    fn it_is_kept_over_a_restart_and_a_look_writes_nothing() {
        let dir = std::env::temp_dir().join("notch_rs_tests").join(format!("pace-{}-{}", std::process::id(), super::super::clock::unix()));
        std::fs::create_dir_all(&dir).unwrap();
        let (own, look) = (Store { dir: dir.clone(), write: true }, Store { dir, write: false });
        let at = |i: i32| Usage { pct: Some(50.0 + 2.0 * i as f64), week: Some(10.0), t: T + i as f64 * 5.0 * M, ..Default::default() };
        let mut p = Pace::of(&look, false);
        p.tell(&mut at(0), &look, T);
        assert!(!own.at("pace.json").exists());
        for i in 0..6 {
            let mut u = at(i);
            let now = u.t;
            Pace::of(&own, false).tell(&mut u, &own, now); // a restart each time
            assert_eq!(u.lasts, (i >= 3).then_some(Until(T + 125.0 * M)));
            assert_eq!(u.week_lasts, None);
        }
        let mut none = Usage::default();
        Pace::of(&own, false).tell(&mut none, &own, T + 3.0 * H);
        assert_eq!(none, Usage::default(), "old or missing");
        for bad in ["", "{", "[]", "{\"session\":{\"v\":[[5,1],[4,1]]},\"week\":{\"v\":[7,null]}}"] {
            std::fs::write(own.at("pace.json"), bad).unwrap();
            assert_eq!(Pace::of(&own, false), Pace::default());
        }
    }
}
