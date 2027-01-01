//! Dates and local time, only what the notch needs.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DAY: i64 = 86_400;
pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Days since Jan 1 1970.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(pub i64);

impl Date {
    /// None when that day does not exist.
    pub fn new(y: i64, m: u32, d: u32) -> Option<Date> {
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 {
            return None;
        }
        // days before a date, counting years from March so Feb 29 comes last
        let yy = if m <= 2 { y - 1 } else { y };
        let mp = (m as i64 + 9) % 12;
        let days = yy * 365 + yy.div_euclid(4) - yy.div_euclid(100) + yy.div_euclid(400);
        let date = Date(days + (153 * mp + 2) / 5 + d as i64 - 1 - 719_468);
        (date.ymd() == (y, m, d)).then_some(date)
    }

    pub fn ymd(self) -> (i64, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (yoe + era * 400 + (m <= 2) as i64, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
    }

    /// "2026-12-27"
    pub fn parse(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !s.is_ascii() {
            return None;
        }
        let n = |r: std::ops::Range<usize>| Some(&s[r]).filter(|t| !t.starts_with('+')).and_then(|t| t.parse::<u32>().ok());
        Date::new(n(0..4)? as i64, n(5..7)?, n(8..10)?)
    }

    pub fn iso(self) -> String {
        let (y, m, d) = self.ymd();
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// 0 is Monday.
    pub fn weekday(self) -> i64 {
        (self.0 + 3).rem_euclid(7)
    }
    /// "Sun"
    pub fn day_name(self) -> &'static str {
        DAYS[self.weekday() as usize]
    }
    /// "Dec 27"
    pub fn month_day(self) -> String {
        let (_, m, d) = self.ymd();
        format!("{} {d}", MONTHS[m as usize - 1])
    }
    pub fn plus(self, days: i64) -> Date {
        Date(self.0 + days)
    }

    /// This month and day in the year that puts it closest to `today`.
    pub fn nearest(m: u32, d: u32, today: Date) -> Option<Date> {
        let y = today.ymd().0;
        // min_by_key keeps the first of two equally close ones
        (y - 1..=y + 1).filter_map(|y| Date::new(y, m, d)).min_by_key(|c| (c.0 - today.0).abs())
    }
}

/// Seconds on the wall clock since 1970, in local time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Local(pub i64);

impl Local {
    pub fn at(d: Date, h: u32, m: u32) -> Local {
        Local(d.0 * DAY + h as i64 * 3600 + m as i64 * 60)
    }
    pub fn now() -> Local {
        Local::of(chrono::Local::now())
    }
    fn of(t: chrono::DateTime<chrono::Local>) -> Local {
        Local(t.naive_local().and_utc().timestamp())
    }
    /// From Unix seconds, using this PC's time zone.
    pub fn from_unix(t: f64) -> Option<Local> {
        let t = chrono::DateTime::from_timestamp(t as i64, 0)?;
        Some(Local::of(t.with_timezone(&chrono::Local)))
    }
    pub fn date(self) -> Date {
        Date(self.0.div_euclid(DAY))
    }
    /// Hour and minute.
    pub fn hm(self) -> (i64, i64) {
        let s = self.0.rem_euclid(DAY);
        (s / 3600, s / 60 % 60)
    }
}

/// Unix seconds now.
pub fn unix() -> f64 {
    since(SystemTime::now())
}

pub fn since(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs_f64()
}
