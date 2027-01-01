//! Confetti and a banner at each new billion tokens, from three billion up.
//! Port of notch/cards/party.py.
use crate::look::{Rgba, TOP, WIN_H, WIN_W};

const COLOURS: [u32; 8] = [0xFF453A, 0xFF9F0A, 0xFFD60A, 0x30D158, 0x64D2FF, 0x0A84FF, 0xBF5AF2, 0xFF375F];
const LASTS: f64 = 6.0; // seconds one piece may fall
pub const BANNER: f64 = 5.0;

pub struct Bit {
    pub x: f32,
    pub y: f32,
    pub angle: f32, // degrees
    pub w: f32,
    pub h: f32,
    pub color: Rgba,
    pub round: bool,
    pub born: f64,
    speed: (f32, f32),
    spin: f32,
    wobble: f32,
}

impl Bit {
    pub fn fade(&self, now: f64) -> f32 {
        ((WIN_H + 10.0 - self.y) / 80.0).min((LASTS - (now - self.born)) as f32).clamp(0.0, 1.0)
    }
}

#[derive(Default)]
pub struct Party {
    pub bits: Vec<Bit>,
    pub banner: Option<(String, f64)>, // and when it came up
    pub played: Option<u64>,           // the last billion that had its party
    seed: u32,
}

impl Party {
    /// Whether this many tokens is a new billion. Unknown until confetti.json was read.
    pub fn due(&self, tokens: u64) -> bool {
        let b = tokens / 1_000_000_000;
        b >= 3 && self.played.is_some_and(|p| b > p)
    }

    pub fn on(&self) -> bool {
        self.banner.is_some() || !self.bits.is_empty()
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        // xorshift, plenty for paper
        let mut s = self.seed;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.seed = s;
        a + (b - a) * (s >> 8) as f32 / (1 << 24) as f32
    }

    /// Two bursts out of the notch.
    pub fn start(&mut self, billions: u64, now: f64) {
        self.played = self.played.map(|p| p.max(billions));
        self.banner = Some((format!("{billions} billion tokens"), now));
        self.seed = ((now * 1000.0) as u32) | 1;
        for i in 0..180 {
            let side = if i < 90 { -1.0 } else { 1.0 };
            let (s, c) = self.between(15.0, 80.0).to_radians().sin_cos();
            let push = self.between(260.0, 620.0);
            let bit = Bit {
                x: WIN_W / 2.0 + side * self.between(40.0, 120.0),
                y: TOP + 30.0,
                angle: self.between(0.0, 360.0),
                w: self.between(5.0, 9.0),
                h: self.between(3.0, 5.0),
                color: Rgba::hex(COLOURS[self.between(0.0, 8.0) as usize % 8]),
                round: self.between(0.0, 1.0) < 0.25,
                born: now + self.between(0.0, 0.25) as f64,
                speed: (side * c * push, s * push * 0.35 - self.between(40.0, 160.0)),
                spin: self.between(-540.0, 540.0),
                wobble: self.between(0.0, std::f32::consts::TAU),
            };
            self.bits.push(bit);
        }
    }

    /// Let everything fall. True while the party lasts.
    pub fn step(&mut self, dt: f32, now: f64) -> bool {
        if !self.on() {
            return false;
        }
        for b in self.bits.iter_mut().filter(|b| now >= b.born) {
            b.speed.1 = (b.speed.1 + 520.0 * dt).min(210.0); // flutters, does not drop
            b.speed.0 *= 1.0 - 1.6 * dt; // air
            b.x += (b.speed.0 + 30.0 * ((now * 5.0) as f32 + b.wobble).sin()) * dt;
            b.y += b.speed.1 * dt;
            b.angle += b.spin * dt;
        }
        self.bits.retain(|b| b.y < WIN_H + 20.0 && now - b.born < LASTS);
        self.banner.take_if(|b| now - b.1 > BANNER);
        true
    }
}
