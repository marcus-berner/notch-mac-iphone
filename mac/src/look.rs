//! Sizes, colours, springs and shapes. Port of notch/look.py, same numbers.
use crate::cards::Card;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    pub const fn hex(v: u32) -> Self {
        Rgba(
            ((v >> 16) & 255) as f32 / 255.0,
            ((v >> 8) & 255) as f32 / 255.0,
            (v & 255) as f32 / 255.0,
            1.0,
        )
    }
    pub const fn white(alpha: f32) -> Self {
        Rgba(1.0, 1.0, 1.0, alpha / 255.0)
    }
    /// "#0A84FF" from a config file, grey when it is not a colour.
    pub fn parse(s: &str) -> Self {
        let n = s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
        Rgba::hex(n.unwrap_or(0x8E8E93))
    }
    pub fn darker(self, by: f32) -> Self {
        Rgba(self.0 / by, self.1 / by, self.2 / by, self.3)
    }
    pub fn alpha(self, a: f32) -> Self {
        Rgba(self.0, self.1, self.2, a)
    }
    pub fn mix(self, o: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Rgba(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2), m(self.3, o.3))
    }
}

/// The colours that change between dark and light mode.
pub struct Theme {
    pub black: Rgba,
    pub white: Rgba,
    pub muted: Rgba,
    pub grey: Rgba,
    pub second: Rgba, // section names
    pub edge: Rgba,
    pub line: Rgba,
    pub fill: Rgba, // raised rows, circles and tiles
    pub green: Rgba,
    pub blue: Rgba,
    pub red: Rgba,
    pub yellow: Rgba,
    pub heat: [Rgba; 5], // GitHub's greens, empty then four levels
}

pub const DARK: Theme = Theme {
    black: Rgba::hex(0x000000),
    white: Rgba::hex(0xFFFFFF),
    muted: Rgba::hex(0xD1D1D6),
    grey: Rgba::hex(0x636366),
    second: Rgba::hex(0x8E8E93),
    edge: Rgba::white(18.0),
    line: Rgba::hex(0x2C2C2E),
    fill: Rgba::hex(0x1C1C1E),
    green: Rgba::hex(0x30D158),
    blue: Rgba::hex(0x0A84FF),
    red: Rgba::hex(0xFF453A),
    yellow: Rgba::hex(0xFFD60A),
    heat: [Rgba::hex(0x161B22), Rgba::hex(0x0E4429), Rgba::hex(0x006D32), Rgba::hex(0x26A641), Rgba::hex(0x39D353)],
};
pub const LIGHT: Theme = Theme {
    black: Rgba::hex(0xF5F5F7),
    white: Rgba::hex(0x1C1C1E),
    muted: Rgba::hex(0x3A3A3C),
    grey: Rgba::hex(0xAEAEB2),
    second: Rgba::hex(0x6C6C70),
    edge: Rgba(0.0, 0.0, 0.0, 26.0 / 255.0),
    line: Rgba::hex(0xD8D8DC),
    fill: Rgba::hex(0xE5E5EA),
    green: Rgba::hex(0x24A148),
    blue: Rgba::hex(0x007AFF),
    red: Rgba::hex(0xFF3B30),
    yellow: Rgba::hex(0xE0A800),
    heat: [Rgba::hex(0xEBEDF0), Rgba::hex(0x9BE9A8), Rgba::hex(0x40C463), Rgba::hex(0x30A14E), Rgba::hex(0x216E39)],
};
/// On glass the raised rows and lines are see through, so the blur shows under them too.
pub const DARK_GLASS: Theme = Theme { fill: Rgba::white(24.0), line: Rgba::white(34.0), ..DARK };
pub const LIGHT_GLASS: Theme =
    Theme { fill: Rgba(0.0, 0.0, 0.0, 16.0 / 255.0), line: Rgba(0.0, 0.0, 0.0, 30.0 / 255.0), ..LIGHT };
pub const PURE_W: Rgba = Rgba::hex(0xFFFFFF); // on coloured fills, never themed
pub const PURE_K: Rgba = Rgba::hex(0x000000);
pub const ORANGE: Rgba = Rgba::hex(0xFF9F0A);
pub const SPOTIFY: Rgba = Rgba::hex(0x1ED760);
pub const CLAUDE: Rgba = Rgba::hex(0xD97757);

/// Glass tint: r, g, b, alpha on an open card, alpha on the small pill (0 to 255).
pub const TINT_DARK: [f32; 5] = [18.0, 20.0, 26.0, 30.0, 80.0];
pub const TINT_LIGHT: [f32; 5] = [246.0, 246.0, 248.0, 50.0, 75.0];
pub const FLIP_ON: f32 = 0.60;
pub const FLIP_OFF: f32 = 0.50;
pub const GLASS_LENS: f32 = 1.06;

pub const TOP: f32 = 6.0;
pub const GAP: f32 = 8.0;
pub const WIN_W: f32 = 760.0;
pub const WIN_H: f32 = 560.0;
pub const CARD_R: f32 = 32.0;
pub const PAD: f32 = 18.0; // inside every open card
pub const OPEN_W: f32 = 252.0;
pub const SONG_H: f32 = 226.0;
pub const NO_SONG_H: f32 = 164.0;
pub const SOUND_ROW: f32 = 58.0; // the output icons
pub const APP_ROW: f32 = 24.0; // the volume of one program
pub const HAND_HEAD: f32 = 80.0;
pub const HAND_SEC: f32 = 30.0;
pub const HAND_ROW: f32 = 26.0;
pub const HAND_WIDE: f32 = 330.0; // once an area is open
pub const TASKS_W: f32 = 440.0;
pub const TASKS_WIDE: f32 = 500.0; // while a line is open
pub const TASK_ROW: f32 = 24.0;
pub const TASK_CAP: f32 = 22.0;
pub const AGENDA_ROW: f32 = 40.0;
pub const DAYS_ROW: f32 = 44.0; // one row of countdowns
pub const WEEK_H: f32 = 268.0;
pub const SHELF_W: f32 = 300.0;
pub const SHELF_ROW: f32 = 22.0;
pub const CLIP_ROW: f32 = 30.0;
pub const CLIP_ROWS: usize = 8; // the wheel shows the others
pub const SET_W: f32 = 300.0;
pub const SET_ROW: f32 = 28.0;
pub const SET_TILE: f32 = 52.0;
pub const SET_TILES: usize = 15; // the switches, the card grows with their rows
pub const CAP_W: f32 = 460.0; // the Alt+Space card and the inbox
pub const CAP_ROW: f32 = 30.0;
pub const INBOX_H: f32 = 222.0;
pub const ASK_W: f32 = 380.0;
pub const ASK_H: f32 = 128.0;
pub const UNDO_FOR: f64 = 4.0; // seconds the Undo stays after a copy
pub const SAID_FOR: f64 = 5.0; // and after a tick
pub const LIST_W: f32 = 360.0;
pub const LIST_ROW: f32 = 40.0;
pub const LIST_HEAD: f32 = 44.0;
pub const LIST_PAD: f32 = 20.0;
pub const ROW_X: f32 = 17.0; // the dot of a chat
pub const UNDER: f32 = 14.0; // around the chats under a permission
pub const NEED_H: f32 = 51.0; // the button of the chat that needs him
pub const STORY_ROW: f32 = 18.0; // a line of an opened chat
pub const STORY_GAP: f32 = 5.0; // to the rows above and below
pub const STORY_FOOT: f32 = 44.0; // its buttons
pub const LIST_MAX: usize = 5;
pub const USAGE_H: f32 = 22.0;
pub const PACE_H: f32 = 15.0; // how long it lasts, under the usage
pub const GRAPH_H: f32 = 78.0; // the week of both accounts
pub const BARS_H: f32 = 86.0; // their session and week under it
pub const PC_H: f32 = 34.0; // processor, memory and disk
pub const ACCOUNTS: [Rgba; 2] = [Rgba::hex(0x2563EB), Rgba::hex(0xEB2525)]; // his colours for them in T3 Code
pub const TOKENS_H: f32 = 40.0; // the token strip
pub const FOOT: f32 = 16.0; // page dots
pub const STATS_W: f32 = 400.0;
pub const STATS_H: f32 = 300.0;
pub const HEAT_COLS: i64 = 22; // about 5 months of square days
pub const HEAT_AHEAD: i64 = 4; // weeks kept free after today once it rolls
pub const HEAT_CELL: f32 = 12.0;
pub const HEAT_GAP: f32 = 3.0;
pub const MAIL_X: f32 = 22.0; // the small x on the mail bubble
pub const MIC_W: f32 = 24.0; // the muted mic at the right end of the pill
pub const RING_W: f32 = 24.0; // the focus timer beside it
pub const SOON_MIN: i64 = 30; // the pill counts down to the next event this many minutes before
pub const TALK_W: f32 = 440.0; // the dictation bar
pub const TALK_H: f32 = 66.0;
pub const TALK_LINE: f32 = 22.0;
pub const TALK_WIDE: f32 = TALK_W - 82.0; // for the words
pub const PROMPT_W: f32 = 400.0; // the teleprompter, narrow so his eyes stay by the camera
pub const PROMPT_TEXT: f32 = 19.0;
pub const PROMPT_LINE: f32 = 28.0;
pub const PROMPT_ROWS: f32 = 4.0;
pub const PROMPT_TOP: f32 = 12.0;
pub const PROMPT_H: f32 = PROMPT_TOP + PROMPT_ROWS * PROMPT_LINE + 10.0 + 26.0 + 14.0;
pub const HANDS_H: f32 = 48.0; // the "Doing it" pill
pub const HANDS_X: f32 = 38.0; // left and right of its words
pub const HANDS_MOST: f32 = 340.0; // a permission card still fits beside it
pub const TOAST_FOR: f64 = 1.8; // seconds "Mic muted" stays on the pill
pub const WAKE_ZONE_H: f32 = 14.0;
pub const CLOSE_DELAY: f64 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    /// Grown by this much on every side, negative shrinks it.
    pub fn grow(&self, d: f32) -> Self {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    pub fn union(&self, o: &Rect) -> Self {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn contains(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 <= self.right() && p.1 >= self.y && p.1 <= self.bottom()
    }
}

/// Rounded rect with smooth Apple style corners. Returns the start point and
/// eight steps, a straight line then a curve (two handles and an end) per corner.
pub fn squircle(r: Rect, rad: f32) -> Option<((f32, f32), [Seg; 4])> {
    let Rect { x, y, w, h } = r;
    if w <= 0.5 || h <= 0.5 {
        return None;
    }
    let rad = rad.min(w / 2.0).min(h / 2.0).max(0.0);
    let e = (rad * 1.4).min(w / 2.0).min(h / 2.0);
    let blend = if rad == 0.0 { 0.0 } else { ((rad * 1.4 - e) / (rad * 0.4)).clamp(0.0, 1.0) };
    let c = e * (0.30 + 0.148 * blend);
    let (r, b) = (x + w, y + h);
    Some((
        (x + e, y),
        [
            Seg { line: (r - e, y), a: (r - c, y), b: (r, y + c), end: (r, y + e) },
            Seg { line: (r, b - e), a: (r, b - c), b: (r - c, b), end: (r - e, b) },
            Seg { line: (x + e, b), a: (x + c, b), b: (x, b - c), end: (x, b - e) },
            Seg { line: (x, y + e), a: (x, y + c), b: (x + c, y), end: (x + e, y) },
        ],
    ))
}

#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub line: (f32, f32),
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub end: (f32, f32),
}

/// One animated number. Light bounce, settles in about half a second.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub v: f32,
    pub t: f32,
    vel: f32,
    k: f32,
    c: f32,
}

impl Spring {
    pub fn new(v: f32) -> Self {
        Self::with(v, 260.0, 0.82)
    }
    pub fn with(v: f32, k: f32, damp: f32) -> Self {
        Spring { v, t: v, vel: 0.0, k, c: 2.0 * k.sqrt() * damp }
    }
    pub fn step(&mut self, dt: f32) {
        self.vel += (self.k * (self.t - self.v) - self.c * self.vel) * dt;
        self.v += self.vel * dt;
        if (self.t - self.v).abs() < 0.05 && self.vel.abs() < 0.5 {
            self.v = self.t;
            self.vel = 0.0;
        }
    }
    pub fn busy(&self) -> bool {
        self.v != self.t || self.vel != 0.0
    }
}

/// What is drawn inside a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Rest,
    Toast, // a short line like "Mic muted"
    Talk,  // he is dictating
    Prompt, // the teleprompter
    Hands,  // an order runs
    Cover,
    Card(Card),
    Line,         // Alt+Space
    Filed,        // and what it says after Enter
    Inbox(usize), // two sides that take turns, so one can slide out as the next slides in
    Dots,
    Alert,
    Mail,
    Ask,
    List,
    Stats,
    Week,
}

impl Mode {
    /// Small pill shapes, these can stay black in light mode.
    pub fn closed(self) -> bool {
        !matches!(self, Mode::Card(_) | Mode::Prompt | Mode::Line | Mode::Inbox(_) | Mode::Ask | Mode::List | Mode::Stats | Mode::Week)
    }
}

/// Width, height and corner of one piece, all springs, plus the cross fade.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub w: Spring,
    pub h: Spring,
    pub r: Spring,
    pub mode: Option<Mode>,
    pub old: Option<Mode>,
    pub fade: f32,
    pub slide: f32, // a page flip slides sideways, -1 or 1, 0 only fades
    pub next_slide: f32,
}

impl Shape {
    pub fn new(w: f32, h: f32, r: f32) -> Self {
        let [w, h, r] = [w, h, r].map(Spring::new);
        Shape { w, h, r, mode: None, old: None, fade: 1.0, slide: 0.0, next_slide: 0.0 }
    }
    pub fn target(&mut self, w: f32, h: f32, r: f32) {
        (self.w.t, self.h.t, self.r.t) = (w, h, r);
    }
    pub fn set_mode(&mut self, m: Mode) {
        if self.mode != Some(m) {
            self.old = self.mode;
            self.mode = Some(m);
            self.fade = 0.0;
            self.slide = std::mem::take(&mut self.next_slide);
        }
    }
    pub fn step(&mut self, dt: f32) {
        self.w.step(dt);
        self.h.step(dt);
        self.r.step(dt);
        self.fade = (self.fade + dt / 0.35).min(1.0);
    }
    pub fn busy(&self) -> bool {
        self.w.busy() || self.h.busy() || self.r.busy() || self.fade < 1.0
    }
}
