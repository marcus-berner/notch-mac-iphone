//! Every small drawn picture. Curves are lists of points, at these sizes that looks
//! the same as real curves. Port of the icon code in notch/cards and look.py.
use super::*;
use std::f32::consts::TAU;

/// Points on part of an ellipse, degrees clockwise from the right.
pub(super) fn arc(c: P2, rx: f32, ry: f32, from: f32, sweep: f32) -> Vec<P2> {
    let n = (sweep.abs() / 9.0).ceil().max(4.0);
    let at = |i: f32| (from + sweep * i / n).to_radians().sin_cos();
    (0..=n as i32).map(|i| at(i as f32)).map(|(s, k)| (c.0 + rx * k, c.1 + ry * s)).collect()
}

fn oval(r: Rect) -> Vec<P2> {
    arc((r.cx(), r.cy()), r.w / 2.0, r.h / 2.0, 0.0, 360.0)
}

/// Points on a curve with two handles.
fn bend(a: P2, b: P2, c: P2, d: P2) -> Vec<P2> {
    (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let mix = |f: fn(P2) -> f32| k[0] * f(a) + k[1] * f(b) + k[2] * f(c) + k[3] * f(d);
            (mix(|p| p.0), mix(|p| p.1))
        })
        .collect()
}

/// With one handle.
fn bow(a: P2, h: P2, b: P2) -> Vec<P2> {
    let to = |p: P2| (p.0 + (h.0 - p.0) * 2.0 / 3.0, p.1 + (h.1 - p.1) * 2.0 / 3.0);
    bend(a, to(a), to(b), b)
}

fn block(r: Rect) -> Vec<P2> {
    vec![(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())]
}

/// Spots on a small drawing of `side` units, placed in `r`.
fn grid(r: Rect, side: f32) -> impl Fn(f32, f32) -> P2 + Copy {
    let s = r.w / side;
    move |a, b| (r.x + a * s, r.y + b * s)
}

impl Painter {
    pub(super) fn mic(&self, r: Rect, c: Rgba) -> Result<()> {
        self.round(Rect::new(r.x + 2.0, r.y, r.w - 4.0, r.h * 0.62), 3.5, c, Some(1.6));
        self.curve(&[arc((r.cx(), r.y + r.h * 0.525), r.w / 2.0, r.h * 0.275, 180.0, -180.0)], c, 1.6)?;
        self.line((r.cx(), r.bottom() - 2.0), (r.cx(), r.bottom()), c, 1.6);
        Ok(())
    }

    /// Red mic with a slash through it.
    pub(super) fn mic_off(&self, r: Rect, th: &Theme) -> Result<()> {
        self.mic(Rect::new(r.x + 3.0, r.y, r.w - 6.0, r.h), th.red)?;
        let (a, b) = ((r.x + 1.0, r.y + 1.0), (r.right() - 1.0, r.bottom() - 1.0));
        self.line(a, b, th.black, 4.0);
        self.line(a, b, th.red, 1.8);
        Ok(())
    }

    /// Green circle with the three curved bars.
    pub(super) fn spotify(&self, r: Rect) -> Result<()> {
        let w = r.w;
        self.dot((r.cx(), r.cy()), w / 2.0, SPOTIFY);
        for (y, half, thick) in [(0.33, 0.30, 0.10), (0.52, 0.26, 0.085), (0.69, 0.21, 0.07)] {
            let (y, dx) = (r.y + w * y, w * half);
            let bar = bow((r.cx() - dx, y), (r.cx(), y - w * 0.09), (r.cx() + dx, y + w * 0.05));
            self.curve(&[bar], PURE_K, w * thick)?;
        }
        Ok(())
    }

    /// Whose message it is. Claude is a bare spark, an app is a tile with its own sign.
    pub(super) fn logo(&self, fonts: &Fonts, r: Rect, l: Logo) -> Result<()> {
        let (p, s) = (grid(r, 24.0), r.w / 24.0);
        if l == Logo::Claude {
            for i in 0..8 {
                let (y, x) = (i as f32 * TAU / 8.0).sin_cos();
                let far = if i % 2 == 0 { 11.0 } else { 8.5 };
                self.line(p(12.0 + x * 2.0, 12.0 + y * 2.0), p(12.0 + x * far, 12.0 + y * far), CLAUDE, 2.8 * s);
            }
            return Ok(());
        }
        let back = match l {
            Logo::WhatsApp => Rgba::hex(0x25D366),
            Logo::Teams => Rgba::hex(0x5B5FC7),
            Logo::Email => Rgba::hex(0x0A84FF),
            _ => Rgba::hex(0x8E8E93),
        };
        self.round(r, 6.0 * s, back, None);
        let pts = |v: &[P2]| v.iter().map(|q| p(q.0, q.1)).collect::<Vec<_>>();
        match l {
            Logo::WhatsApp => {
                self.circle(p(12.5, 11.5), 6.5 * s, PURE_W, 2.0 * s);
                self.solid(&[pts(&[(5.0, 19.0), (6.3, 14.0), (10.0, 17.7)])], PURE_W)
            }
            Logo::Teams => self.mid(fonts, "T", 15.0 * s, Face::Bold, r, PURE_W),
            Logo::Email => {
                let (a, b) = (p(5.0, 7.0), p(19.0, 17.0));
                self.round(Rect::new(a.0, a.1, b.0 - a.0, b.1 - a.1), 2.0 * s, PURE_W, Some(1.8 * s));
                self.curve(&[pts(&[(5.5, 8.0), (12.0, 13.0), (18.5, 8.0)])], PURE_W, 1.8 * s)
            }
            _ => {
                let c = p(12.0, 11.0);
                let mut bell = vec![p(6.5, 16.0)];
                bell.extend(arc(c, 4.5 * s, 5.0 * s, 180.0, 180.0));
                bell.push(p(17.5, 16.0));
                self.solid(&[bell], PURE_W)?;
                self.dot(p(12.0, 18.0), 1.5 * s, PURE_W);
                Ok(())
            }
        }
    }

    pub(super) fn bolt(&self, r: Rect, c: Rgba) -> Result<()> {
        let pts = [(0.62, 0.0), (0.05, 0.58), (0.45, 0.58), (0.3, 1.0), (0.95, 0.38), (0.55, 0.38), (0.75, 0.0)];
        self.solid(&[pts.map(|(a, b)| (r.x + a * r.w, r.y + b * r.h)).to_vec()], c)
    }

    pub(super) fn chevron(&self, c: P2, up: bool, col: Rgba) -> Result<()> {
        let k = if up { -2.0 } else { 2.0 };
        self.curve(&[vec![(c.0 - 4.0, c.1 - k), (c.0, c.1 + k), (c.0 + 4.0, c.1 - k)]], col, 1.8)
    }

    /// Small cog, eight teeth round a ring.
    pub(super) fn gear(&self, r: Rect, c: Rgba) {
        let rad = r.w / 2.0;
        for i in 0..8 {
            let (s, k) = (i as f32 * TAU / 8.0).sin_cos();
            let at = |d: f32| (r.cx() + k * rad * d, r.cy() + s * rad * d);
            self.line(at(0.62), at(0.95), c, 2.2);
        }
        self.circle((r.cx(), r.cy()), rad * 0.55, c, 1.8);
    }

    /// Back, play or pause, forward.
    pub(super) fn control(&self, what: crate::live::song::Press, r: Rect, playing: bool, c: Rgba) -> Result<()> {
        use crate::live::song::Press::*;
        let p = grid(r, 24.0);
        let bar = |a: f32, w: f32| vec![p(a, 5.0), p(a + w, 5.0), p(a + w, 19.0), p(a, 19.0)];
        let tip = |pts: [P2; 3]| pts.map(|(a, b)| p(a, b)).to_vec();
        self.solid(
            &match what {
                Prev => vec![bar(6.0, 2.0), tip([(20.0, 5.0), (20.0, 19.0), (9.0, 12.0)])],
                Next => vec![bar(16.0, 2.0), tip([(4.0, 5.0), (4.0, 19.0), (15.0, 12.0)])],
                _ if playing => vec![bar(7.0, 4.0), bar(13.0, 4.0)],
                _ => vec![tip([(7.0, 4.0), (7.0, 20.0), (20.0, 12.0)])],
            },
            c,
        )
    }

    /// Green with a dot under it when on, grey when Spotify does not allow it.
    fn mode_icon(&self, r: Rect, lines: &[Vec<P2>], on: bool, can: bool, th: &Theme) -> Result<()> {
        self.curve(lines, if on { SPOTIFY } else if can { th.muted } else { th.grey }, 2.0)?;
        if on {
            self.dot((r.cx(), r.bottom() + 5.0), 1.8, SPOTIFY);
        }
        Ok(())
    }

    /// `state` 0 off, 1 shuffle, 2 Smart Shuffle with its sparkle.
    pub(super) fn shuffle(&self, r: Rect, state: u8, can: bool, th: &Theme) -> Result<()> {
        let p = grid(r, 24.0);
        let mut lines = vec![
            bend(p(3.0, 7.0), p(10.0, 7.0), p(12.0, 17.0), p(20.0, 17.0)),
            bend(p(3.0, 17.0), p(10.0, 17.0), p(12.0, 7.0), p(20.0, 7.0)),
        ];
        lines.extend([7.0, 17.0].map(|y| vec![p(17.0, y - 3.0), p(20.5, y), p(17.0, y + 3.0)]));
        self.mode_icon(r, &lines, state > 0, can, th)?;
        if state == 2 {
            let (c, big, k) = (p(22.0, 2.0), r.w / 24.0 * 5.0, r.w / 24.0 * 1.3 * 0.3);
            let tips = [(0.0, -big), (big, 0.0), (0.0, big), (-big, 0.0)].map(|d| (c.0 + d.0, c.1 + d.1));
            let dents = [(k, -k), (k, k), (-k, k), (-k, -k)].map(|d| (c.0 + d.0, c.1 + d.1));
            let star: Vec<P2> = (0..4).flat_map(|i| bow(tips[i], dents[i], tips[(i + 1) % 4])).collect();
            if let Some(g) = self.poly(&[star], true) {
                self.fill(&g, SPOTIFY);
                self.stroke(&g, PURE_K, 2.4);
            }
        }
        Ok(())
    }

    /// `state` 0 off, 1 one song, 2 the whole list.
    pub(super) fn repeat(&self, fonts: &Fonts, r: Rect, state: u8, can: bool, th: &Theme) -> Result<()> {
        let (p, s) = (grid(r, 24.0), r.w / 24.0);
        let (a, b) = (p(3.0, 6.0), p(21.0, 18.0));
        let rad = 4.0 * s;
        let corner = |x: f32, y: f32, from| arc((x, y), rad, rad, from, 90.0);
        let mut ring = corner(b.0 - rad, a.1 + rad, -90.0);
        ring.extend(corner(b.0 - rad, b.1 - rad, 0.0));
        ring.extend(corner(a.0 + rad, b.1 - rad, 90.0));
        ring.extend(corner(a.0 + rad, a.1 + rad, 180.0));
        ring.push(ring[0]);
        self.mode_icon(r, &[ring, vec![p(13.0, 3.0), p(16.0, 6.0), p(13.0, 9.0)]], state > 0, can, th)?;
        if state == 1 {
            self.dot(p(21.0, 4.0), 5.0 * s, SPOTIFY);
            let at = p(16.0, -1.0);
            self.mid(fonts, "1", (8.0 * s).floor().max(7.0), Face::Bold, Rect::new(at.0, at.1, 10.0 * s, 10.0 * s), PURE_K)?;
        }
        Ok(())
    }

    pub(super) fn speaker(&self, r: Rect, c: Rgba) -> Result<()> {
        let (p, s) = (grid(r, 24.0), r.w / 24.0);
        let horn = [(3.0, 9.0), (8.0, 9.0), (14.0, 4.0), (14.0, 20.0), (8.0, 15.0), (3.0, 15.0)];
        self.solid(&[horn.map(|(a, b)| p(a, b)).to_vec()], c)?;
        self.curve(&[arc(p(16.0, 12.0), 4.0 * s, 5.0 * s, -60.0, 120.0)], c, 1.8)
    }

    /// A screen with a triangle under it, where the sound goes.
    pub(super) fn output(&self, r: Rect, c: Rgba) -> Result<()> {
        let p = grid(r, 24.0);
        let screen = [(7.0, 17.0), (3.0, 17.0), (3.0, 4.0), (21.0, 4.0), (21.0, 17.0), (17.0, 17.0)];
        self.curve(&[screen.map(|(a, b)| p(a, b)).to_vec()], c, 1.8)?;
        self.solid(&[vec![p(12.0, 13.0), p(17.5, 21.0), p(6.5, 21.0)]], c)
    }

    /// Laptop, earbuds, speaker, boombox as in mine::picture, then the mouse.
    pub(super) fn device(&self, r: Rect, kind: usize, c: Rgba) -> Result<()> {
        let (p, s) = (grid(r, 16.0), r.w / 16.0);
        let frame = |a: f32, b: f32, w: f32, h: f32, rad: f32| {
            let o = p(a, b);
            self.round(Rect::new(o.0, o.1, w * s, h * s), rad * s, c, Some(1.5));
        };
        match kind {
            0 => {
                frame(2.5, 3.0, 11.0, 7.5, 1.2);
                self.line(p(0.5, 13.0), p(15.5, 13.0), c, 1.5);
            }
            1 => {
                for x in [3.5, 12.5] {
                    self.circle(p(x, 5.0), 2.6 * s, c, 1.5);
                    self.line(p(x, 7.6), p(x, 14.0), c, 1.5);
                }
            }
            2 => {
                frame(3.5, 1.0, 9.0, 14.0, 2.0);
                self.circle(p(8.0, 9.5), 2.8 * s, c, 1.5);
                self.dot(p(8.0, 4.0), 0.75, c);
            }
            4 => {
                // the mouse
                frame(3.5, 1.0, 9.0, 14.0, 4.5);
                self.line(p(8.0, 4.0), p(8.0, 6.5), c, 1.5);
            }
            _ => {
                frame(0.5, 5.0, 15.0, 9.0, 2.0);
                self.circle(p(4.5, 9.5), 2.3 * s, c, 1.5);
                self.circle(p(11.5, 9.5), 2.3 * s, c, 1.5);
                self.curve(&[vec![p(4.0, 5.0), p(4.0, 2.0), p(12.0, 2.0), p(12.0, 5.0)]], c, 1.5)?;
            }
        }
        Ok(())
    }

    /// The pictures on the Settings tiles.
    pub(super) fn setting(&self, r: Rect, kind: &str, c: Rgba) -> Result<()> {
        let Rect { x, y, w, h } = r;
        let go = |a: P2, b: P2| self.line(a, b, c, 1.6);
        match kind {
            "pill" => self.round(Rect::new(x, y + h * 0.3, w, h * 0.4), h * 0.2, c, None),
            "hide" => {
                go((x, y + 2.0), (x + w, y + 2.0));
                go((r.cx(), y + 6.0), (r.cx(), y + h));
                go((r.cx() - 4.0, y + 10.0), (r.cx(), y + 6.0));
                go((r.cx() + 4.0, y + 10.0), (r.cx(), y + 6.0));
            }
            "any app" => self.mic(Rect::new(x + 2.0, y, w - 4.0, h), c)?,
            "paste" => {
                self.round(Rect::new(x + 1.0, y + 2.0, w - 2.0, h - 2.0), 2.5, c, Some(1.6));
                go((x + w * 0.35, y + 2.0), (x + w * 0.65, y + 2.0));
                go((x + 4.0, y + h * 0.55), (x + w - 4.0, y + h * 0.55));
            }
            "batteries" => {
                self.round(Rect::new(x, y + h * 0.25, w - 3.0, h * 0.5), 2.5, c, Some(1.6));
                self.round(Rect::new(x + 3.0, y + h * 0.25 + 3.0, w * 0.35, h * 0.5 - 6.0), 0.5, c, None);
                go((x + w - 0.5, y + h * 0.42), (x + w - 0.5, y + h * 0.58));
            }
            "text" => {
                for (i, end) in [1.0, 1.0, 0.6].into_iter().enumerate() {
                    let at = y + h * (0.15 + 0.35 * i as f32);
                    go((x, at), (x + w * end, at));
                }
            }
            "breaks" => {
                self.curve(&[oval(Rect::new(x, y, w, h))], c, 1.6)?;
                self.bars(r, c);
            }
            "snippets" => {
                // a short line that becomes a whole text
                for (i, end) in [0.4, 1.0, 1.0, 0.7].into_iter().enumerate() {
                    let y = y + h * (0.08 + 0.28 * i as f32);
                    self.curve(&[vec![(x, y), (x + w * end, y)]], c, 1.6)?;
                }
            }
            "grab" => {
                for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                    let (cx, cy) = (x + w * a, y + h * b);
                    let (dx, dy) = (w * 0.3 * (1.0 - 2.0 * a), h * 0.3 * (1.0 - 2.0 * b));
                    self.curve(&[vec![(cx + dx, cy), (cx, cy), (cx, cy + dy)]], c, 1.6)?;
                }
                self.curve(&[vec![(x + w * 0.3, y + h * 0.5), (x + w * 0.7, y + h * 0.5)]], c, 1.6)?;
            }
            "prompter" => {
                self.dot((x + w * 0.5, y + 1.0), 1.6, c); // the camera, and the words under it
                for (i, k) in [1.0, 1.0, 0.6].into_iter().enumerate() {
                    let ly = y + h * (0.4 + 0.27 * i as f32);
                    self.curve(&[vec![(x + w * (1.0 - k) / 2.0, ly), (x + w * (1.0 + k) / 2.0, ly)]], c, 1.6)?;
                }
            }
            "health" => {
                let beat = [(0.0, 0.5), (0.25, 0.5), (0.4, 0.15), (0.62, 0.85), (0.75, 0.5), (1.0, 0.5)];
                self.curve(&[beat.map(|(a, b)| (x + w * a, y + h * b)).to_vec()], c, 1.6)?;
            }
            "t3" => {
                // a chat window with a plus, a new chat
                self.round(Rect::new(x, y + 1.0, w, h - 2.0), 3.5, c, Some(1.6));
                go((r.cx() - 3.0, r.cy()), (r.cx() + 3.0, r.cy()));
                go((r.cx(), r.cy() - 3.0), (r.cx(), r.cy() + 3.0));
            }
            "clips" => {
                self.round(Rect::new(x + 4.0, y, w - 4.0, h - 4.0), 2.5, c, Some(1.6));
                self.curve(&[vec![(x + 1.0, y + 4.0), (x + 1.0, y + h - 1.0), (x + w - 4.0, y + h - 1.0)]], c, 1.6)?;
            }
            "notes" => {
                self.round(Rect::new(x, y + 1.0, w, h - 4.0), 3.5, c, Some(1.6));
                self.curve(&[vec![(x + 3.5, y + h - 3.0), (x + 3.5, y + h), (x + 7.0, y + h - 3.0)]], c, 1.6)?;
            }
            "startup" => {
                let ring = arc((r.cx(), y + 1.0 + h / 2.0), w / 2.0 - 1.0, h / 2.0 - 1.0, -120.0, 240.0);
                // Qt counts the other way round, so the gap is at the lower left like there
                self.curve(&[ring], c, 1.6)?;
                go((r.cx(), y), (r.cx(), y + h * 0.45));
            }
            "sound" => {
                let horn = [(0.0, 0.35), (0.25, 0.35), (0.5, 0.1), (0.5, 0.9), (0.25, 0.65), (0.0, 0.65), (0.0, 0.35)];
                let near = arc((x + w * 0.6, r.cy()), w * 0.15, h * 0.25, -60.0, 120.0);
                let far = arc((x + w * 0.725, r.cy()), w * 0.275, h * 0.45, -60.0, 120.0);
                self.curve(&[horn.map(|(a, b)| (x + w * a, y + h * b)).to_vec(), near, far], c, 1.6)?;
            }
            "buzz" => {
                self.round(Rect::new(x + w * 0.28, y + 1.0, w * 0.44, h - 2.0), w * 0.22, c, Some(1.6));
                go((r.cx(), y + 2.0), (r.cx(), y + h * 0.35));
                go((x + 1.0, y + h * 0.35), (x + 1.0, y + h * 0.65));
                go((x + w - 1.0, y + h * 0.35), (x + w - 1.0, y + h * 0.65));
            }
            "rows" => {
                for (i, y) in [y + 3.0, y + 7.0, y + 11.0].into_iter().enumerate() {
                    go((x + 1.0, y), (x + 1.5, y));
                    go((x + 5.0, y), (x + w - if i == 1 { 4.0 } else { 1.0 }, y));
                }
            }
            _ => self.moon(oval(r), oval(Rect::new(x + w * 0.35, y - h * 0.15, w, h)), c)?,
        }
        Ok(())
    }

    /// The focus timer, white while he works. In the break it is green with a pause sign.
    pub(super) fn focus(&self, r: Rect, left: u8, rest: bool, th: &Theme) -> Result<()> {
        let (c, r) = (if rest { th.green } else { th.white }, Rect::new(r.x + 1.5, r.y + 1.5, r.w - 3.0, r.h - 3.0));
        self.curve(&[oval(r)], th.fill, 2.4)?;
        if left > 0 {
            self.curve(&[arc((r.cx(), r.cy()), r.w / 2.0, r.h / 2.0, -90.0, left as f32 * 6.0)], c, 2.4)?;
        }
        if rest {
            self.bars(r, c);
        }
        Ok(())
    }

    fn bars(&self, r: Rect, c: Rgba) {
        for x in [r.cx() - 1.8, r.cx() + 1.8] {
            self.line((x, r.cy() - 2.2), (x, r.cy() + 2.2), c, 1.5);
        }
    }

    /// Clear, partly, cloud, fog, rain, snow, storm.
    pub(super) fn weather(&self, r: Rect, kind: &str, day: bool, light: bool) -> Result<()> {
        let Rect { x, y, w, .. } = r;
        let (sun, rim) = (Rgba::hex(0xFFD60A), Rgba::hex(0xFF9F0A));
        let cloud = Rgba::hex(match kind {
            "rain" | "storm" => 0x8E9BB3,
            "snow" => 0xC9D6E8,
            "partly" => 0xF2F6FC,
            _ => 0xD5E0EE,
        });
        // pale clouds vanish on a light card
        let shade = |c: Rgba, by: f32| if light { c.darker(by) } else { c };
        let sky = |c: P2, rad: f32| -> Result<()> {
            if !day {
                let bite = arc((c.0 + rad * 0.75, c.1 - rad * 0.55), rad * 1.1, rad * 1.1, 0.0, 360.0);
                return self.moon(arc(c, rad * 1.3, rad * 1.3, 0.0, 360.0), bite, shade(Rgba::hex(0xFFE7A3), 1.25));
            }
            self.sun(c, rad, sun, rim)?;
            for k in 0..8 {
                let (s, o) = (k as f32 * TAU / 8.0).sin_cos();
                let at = |d: f32| (c.0 + o * rad * d, c.1 + s * rad * d);
                self.line(at(1.45), at(1.85), rim, w * 0.07);
            }
            Ok(())
        };
        let puff = |ox: f32, oy: f32, s: f32| {
            let part = |a: f32, b: f32, w: f32, h: f32| Rect::new(ox + a * s, oy + b * s, w * s, h * s);
            let round = [part(0.0, 0.35, 0.5, 0.45), part(0.2, 0.1, 0.55, 0.6), part(0.5, 0.3, 0.45, 0.5)];
            let mut all: Vec<_> = round.map(oval).to_vec();
            all.push(block(part(0.15, 0.45, 0.65, 0.35)));
            self.solid(&all, shade(cloud, 1.5))
        };
        match kind {
            "clear" => return sky((x + w / 2.0, y + w / 2.0), w * 0.26),
            "partly" => {
                sky((x + w * 0.38, y + w * 0.36), w * 0.18)?;
                return puff(x + w * 0.15, y + w * 0.3, w * 0.85);
            }
            "rain" | "snow" | "storm" => puff(x, y, w)?,
            _ => puff(x, y + w * 0.08, w)?,
        }
        let three = [0.3, 0.5, 0.7].map(|k| x + w * k);
        match kind {
            "rain" => {
                three.iter().for_each(|b| self.line((*b, y + w * 0.86), (b - w * 0.06, y + w), Rgba::hex(0x40A9FF), w * 0.08))
            }
            "snow" => three.iter().for_each(|b| self.dot((*b, y + w * 0.93), w * 0.05, Rgba::hex(0xBFE6FF))),
            "storm" => {
                let pts = [(0.52, 0.7), (0.38, 0.92), (0.5, 0.92), (0.42, 1.08), (0.64, 0.82), (0.52, 0.82)];
                self.solid(&[pts.map(|(a, b)| (x + w * a, y + w * b)).to_vec()], sun)?;
            }
            "fog" => [0.9, 1.02].iter().for_each(|k| {
                self.line((x + w * 0.15, y + w * k), (x + w * 0.85, y + w * k), Rgba::hex(0xA9B4C4), w * 0.07)
            }),
            _ => {}
        }
        Ok(())
    }
}
