//! The pen and the letters, all in Rust, so the same notch draws on any machine.
//! tiny-skia fills the shapes, cosmic-text shapes and sets the words.
use super::*;
use cosmic_text::{Attrs, Buffer, CacheKeyFlags, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap, fontdb};
use std::rc::Rc;
use tiny_skia::{Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, PathBuilder, Pixmap, Point, PremultipliedColorU8, RadialGradient, Shader, SpreadMode, Stroke, StrokeDash, Transform};

pub type Result<T> = std::io::Result<T>;

fn no(why: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(why.to_string())
}
pub(super) fn colour(c: Rgba) -> Color {
    let k = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    Color::from_rgba(k(c.0), k(c.1), k(c.2), k(c.3)).unwrap_or(Color::TRANSPARENT)
}
fn pt(p: P2) -> Point {
    Point::from_xy(p.0, p.1)
}

// ---- letters ---------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Semi, // plain text, still a bit bold
    Bold,
    Mono,
}

struct Kit {
    sys: FontSystem,
    cache: SwashCache,
}

type Key = (String, u32, Face, Option<u32>);

/// Fonts and text sizes, kept for the life of the app.
pub struct Fonts {
    kit: RefCell<Kit>,
    set: RefCell<HashMap<Key, Rc<Words>>>,
    tall: [f32; 2], // the height of a line for one unit of size, Inter and Geist Mono
    loaded: u32,
}

/// Words with a place for each letter.
pub struct Words {
    buffer: Buffer,
    pub wide: f32, // with the spaces at the end
    pub high: f32,
}

impl Fonts {
    /// Loads Inter and Geist Mono from the fonts folder, and the fonts of the machine
    /// for the letters those two do not have.
    pub fn new(dir: &Path) -> Result<Self> {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let (mut tall, mut loaded) = ([1.2f32; 2], 0);
        for (i, f) in ["Inter.ttf", "GeistMono.ttf"].into_iter().enumerate() {
            let at = dir.join(f);
            let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(std::fs::read(&at).map_err(|e| no(format!("{}: {e}", at.display())))?)));
            let Some(id) = ids.first() else { return Err(no(format!("{} is no font", at.display()))) };
            loaded += 1;
            db.with_face_data(*id, |data, n| {
                if let Ok(f) = ttf_parser::Face::parse(data, n) {
                    tall[i] = (f32::from(f.ascender()) - f32::from(f.descender()) + f32::from(f.line_gap())) / f32::from(f.units_per_em());
                }
            });
        }
        let kit = Kit { sys: FontSystem::new_with_locale_and_db("en-US".into(), db), cache: SwashCache::new() };
        Ok(Fonts { kit: RefCell::new(kit), set: RefCell::default(), tall, loaded })
    }

    /// How many font families loaded, 2 when all is well.
    pub fn families(&self) -> u32 {
        self.loaded
    }

    /// One line, or several when a width is given.
    fn words(&self, s: &str, size: f32, face: Face, wrap: Option<f32>) -> Rc<Words> {
        let key = (s.to_string(), size.to_bits(), face, wrap.map(f32::to_bits));
        if let Some(w) = self.set.borrow().get(&key) {
            return w.clone();
        }
        let (name, weight, tall) = match face {
            Face::Semi => ("Inter", 600, self.tall[0]),
            Face::Bold => ("Inter", 700, self.tall[0]),
            Face::Mono => ("Geist Mono", 600, self.tall[1]),
        };
        let mut kit = self.kit.borrow_mut();
        let line = size * tall;
        let mut b = Buffer::new(&mut kit.sys, Metrics::new(size, line));
        b.set_wrap(if wrap.is_some() { Wrap::WordOrGlyph } else { Wrap::None });
        b.set_size(wrap.map(|w| w.max(1.0)), None);
        // whole pixels between letters would show at small sizes
        let how = Attrs::new().family(Family::Name(name)).weight(Weight(weight)).cache_key_flags(CacheKeyFlags::DISABLE_HINTING);
        b.set_text(s, &how, Shaping::Advanced, None);
        b.shape_until_scroll(&mut kit.sys, false);
        let (mut wide, mut lines) = (0.0f32, 0);
        for run in b.layout_runs() {
            lines += 1;
            wide = run.glyphs.iter().map(|g| g.x + g.w).fold(wide, f32::max);
        }
        let out = Rc::new(Words { buffer: b, wide, high: lines.max(1) as f32 * line });
        drop(kit);
        let mut set = self.set.borrow_mut();
        if set.len() > 1500 {
            set.clear(); // a clock and a teleprompter make new words all day
        }
        set.insert(key, out.clone());
        out
    }

    /// Text on several lines, `w` wide.
    pub(super) fn wrapped(&self, s: &str, size: f32, face: Face, w: f32) -> Rc<Words> {
        self.words(s, size, face, Some(w))
    }

    fn high(&self, s: &str, size: f32, face: Face, w: f32) -> f32 {
        self.wrapped(s, size, face, w).high
    }

    /// Width of a line in any of the fonts.
    pub fn wide(&self, s: &str, size: f32, face: Face) -> f32 {
        if s.is_empty() { 0.0 } else { self.words(s, size, face, None).wide }
    }

    /// Where each letter of a line begins, and where the last one ends.
    pub(super) fn stops(&self, s: &[char], size: f32) -> Vec<f32> {
        let text: String = s.iter().collect();
        let w = self.words(&text, size, Face::Bold, None);
        let runs: Vec<_> = w.buffer.layout_runs().collect();
        let (mut at, mut last, mut out) = (0, 0.0f32, vec![]);
        for c in s {
            if let Some(g) = runs.iter().flat_map(|r| r.glyphs).find(|g| (g.start..g.end).contains(&at)) {
                last = g.x + g.w * (at - g.start) as f32 / (g.end - g.start).max(1) as f32;
            }
            out.push(last);
            at += c.len_utf8();
        }
        out.push(w.wide);
        out
    }
}

impl Measure for Fonts {
    fn width(&self, s: &str, size: f32) -> f32 {
        self.wide(s, size, Face::Bold)
    }
    fn plain(&self, s: &str, size: f32) -> f32 {
        self.wide(s, size, Face::Semi)
    }
    fn height(&self, s: &str, size: f32, bold: bool, w: f32, lines: usize) -> f32 {
        let face = if bold { Face::Bold } else { Face::Semi };
        self.high(s, size, face, w).min(lines as f32 * self.high("x", size, face, w))
    }
    fn code(&self, s: &str, size: f32, w: f32) -> f32 {
        self.high(s, size, Face::Mono, w)
    }
}

// ---- the picture -----------------------------------------------------------
/// The picture in memory.
pub struct Canvas {
    pub(super) map: Pixmap,
    pub w: i32,
    pub h: i32,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        let map = Pixmap::new(w.max(1) as u32, h.max(1) as u32).ok_or_else(|| no("no room for a picture"))?;
        Ok(Canvas { map, w: w.max(1), h: h.max(1) })
    }
    /// The raw pixels, red green blue alpha, the alpha is already in the colours.
    pub fn pixels(&self) -> &[u8] {
        self.map.data()
    }
}

/// A shape, and how its insides are told.
#[derive(Clone)]
pub struct Path2 {
    path: tiny_skia::Path,
    rule: FillRule,
}

/// Where the pen is: the picture, what may be touched, and the map of the moment.
pub(super) struct Sheet {
    pub map: Pixmap,
    clips: Vec<Mask>,
    pub turn: Transform,
}

impl Default for Sheet {
    fn default() -> Self {
        Sheet { map: Pixmap::new(1, 1).expect("one pixel"), clips: vec![], turn: Transform::identity() }
    }
}

fn plain(c: Rgba) -> Shader<'static> {
    Shader::SolidColor(colour(c))
}
fn paint(shader: Shader<'_>) -> Paint<'_> {
    Paint { shader, anti_alias: true, ..Default::default() }
}

impl Painter {
    /// A colour as it is now, faded with the piece it is on.
    fn now(&self, c: Rgba) -> Rgba {
        c.alpha(c.3 * self.alpha)
    }

    fn lay(&self, p: &Path2, shader: Shader) {
        let s = &mut *self.sheet.borrow_mut();
        s.map.fill_path(&p.path, &paint(shader), p.rule, s.turn, s.clips.last());
    }

    fn rule(&self, p: &Path2, shader: Shader, stroke: &Stroke) {
        let s = &mut *self.sheet.borrow_mut();
        s.map.stroke_path(&p.path, &paint(shader), stroke, s.turn, s.clips.last());
    }

    pub(super) fn fill(&self, p: &Path2, c: Rgba) {
        self.lay(p, plain(self.now(c)));
    }

    pub(super) fn stroke(&self, p: &Path2, c: Rgba, width: f32) {
        self.rule(p, plain(self.now(c)), &Stroke { width, miter_limit: 10.0, ..Default::default() });
    }

    fn rounded_line(width: f32) -> Stroke {
        Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, miter_limit: 10.0, dash: None }
    }

    pub(super) fn dot(&self, c: P2, rad: f32, col: Rgba) {
        if let Some(p) = ellipse(c, rad) {
            self.fill(&p, col);
        }
    }

    pub(super) fn line(&self, a: P2, b: P2, c: Rgba, width: f32) {
        let mut p = PathBuilder::new();
        p.move_to(a.0, a.1);
        p.line_to(b.0, b.1);
        if let Some(path) = p.finish() {
            self.rule(&Path2 { path, rule: FillRule::Winding }, plain(self.now(c)), &Self::rounded_line(width));
        } else {
            self.dot(a, width / 2.0, c); // no length, only its round ends
        }
    }

    /// Fully round ends. Filled, or only the outline when a width is given.
    pub(super) fn pill(&self, r: Rect, c: Rgba, outline: Option<f32>) {
        self.round(r, r.h / 2.0, c, outline);
    }

    pub(super) fn round(&self, r: Rect, rad: f32, c: Rgba, outline: Option<f32>) {
        let Some(p) = self.rounded(r, rad) else { return };
        match outline {
            Some(w) => self.stroke(&p, c, w),
            None => self.fill(&p, c),
        }
    }

    pub(super) fn rounded(&self, r: Rect, rad: f32) -> Option<Path2> {
        if r.w <= 0.0 || r.h <= 0.0 {
            return None;
        }
        let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        let mut p = PathBuilder::new();
        let (x, y, e, b, k) = (r.x, r.y, r.right(), r.bottom(), rad * 0.447_715);
        p.move_to(x + rad, y);
        p.line_to(e - rad, y);
        if rad > 0.0 { p.cubic_to(e - k, y, e, y + k, e, y + rad); }
        p.line_to(e, b - rad);
        if rad > 0.0 { p.cubic_to(e, b - k, e - k, b, e - rad, b); }
        p.line_to(x + rad, b);
        if rad > 0.0 { p.cubic_to(x + k, b, x, b - k, x, b - rad); }
        p.line_to(x, y + rad);
        if rad > 0.0 { p.cubic_to(x, y + k, x + k, y, x + rad, y); }
        p.close();
        p.finish().map(|path| Path2 { path, rule: FillRule::Winding })
    }

    /// The part of `r` that lies inside `shape`.
    pub(super) fn inside(&self, shape: &Path2, r: Rect, c: Rgba) {
        self.clip(r);
        self.fill(shape, c);
        self.unclip();
    }

    pub(super) fn dashed(&self, r: Rect, rad: f32, c: Rgba, width: f32) {
        let Some(p) = self.rounded(r, rad) else { return };
        let dash = StrokeDash::new(vec![4.0 * width, 2.0 * width], 0.0);
        self.rule(&p, plain(self.now(c)), &Stroke { width, miter_limit: 10.0, dash, ..Default::default() });
    }

    /// Nothing outside this rectangle is drawn until `unclip`.
    pub(super) fn clip(&self, r: Rect) {
        self.only(self.rounded(r, 0.0).as_ref(), false);
    }

    /// Nothing outside this shape is drawn until `unclip`, or nothing inside it with `out`.
    pub(super) fn only(&self, p: Option<&Path2>, out: bool) {
        let s = &mut *self.sheet.borrow_mut();
        let Some(mut m) = Mask::new(s.map.width(), s.map.height()) else { return };
        if let Some(p) = p {
            m.fill_path(&p.path, p.rule, true, s.turn);
        }
        if out {
            m.invert();
        }
        if let Some(over) = s.clips.last() {
            m.data_mut().iter_mut().zip(over.data()).for_each(|(a, b)| *a = (u16::from(*a) * u16::from(*b) / 255) as u8);
        }
        s.clips.push(m);
    }

    pub(super) fn unclip(&self) {
        self.sheet.borrow_mut().clips.pop();
    }

    /// One shape with a bite out of it.
    pub(super) fn moon(&self, whole: Vec<P2>, bite: Vec<P2>, c: Rgba) -> Result<()> {
        self.only(self.poly(&[bite], true).as_ref(), true);
        if let Some(p) = self.poly(&[whole], true) {
            self.fill(&p, c);
        }
        self.unclip();
        Ok(())
    }

    pub(super) fn sun(&self, c: P2, rad: f32, mid: Rgba, rim: Rgba) -> Result<()> {
        let from = pt((c.0 - rad * 0.3, c.1 - rad * 0.3));
        let stops = vec![GradientStop::new(0.0, colour(self.now(mid))), GradientStop::new(1.0, colour(self.now(rim)))];
        if let (Some(p), Some(g)) = (ellipse(c, rad), RadialGradient::new(from, 0.0, from, rad * 1.4, stops, SpreadMode::Pad, Transform::identity())) {
            self.lay(&p, g);
        }
        Ok(())
    }

    /// Fill a shape with a colour that grows from nothing at `a` to all of it at `b`, or draw its line this wide.
    pub(super) fn lit(&self, p: &Path2, (a, b, c): (f32, f32, Rgba), how: f32, line: Option<f32>) {
        let c = self.now(c.alpha(how.clamp(0.0, 1.0)));
        let stops = vec![GradientStop::new(0.0, colour(c.alpha(0.0))), GradientStop::new(1.0, colour(c))];
        let Some(g) = LinearGradient::new(pt((a, 0.0)), pt((b, 0.0)), stops, SpreadMode::Pad, Transform::identity()) else { return };
        match line {
            Some(width) => self.rule(p, g, &Stroke { width, miter_limit: 10.0, ..Default::default() }),
            None => self.lay(p, g),
        }
    }

    /// A square picture in a shape, shrunk once for the size it is drawn at.
    pub(super) fn picture(&self, c: &Arc<Cover>, r: Rect, p: &Path2, alpha: f32) -> Result<()> {
        let side = ((r.w * self.zoom).round() as u32).max(1);
        let mut kept = self.covers.borrow_mut();
        let key = (Arc::as_ptr(c) as usize, side);
        if !kept.contains_key(&key) {
            if kept.len() >= 32 {
                kept.clear(); // more than the shelf and two covers, start over
            }
            let small = c.square(side as usize);
            let mut map = Pixmap::new(side, side).ok_or_else(|| no("no room for a picture"))?;
            for (to, from) in map.pixels_mut().iter_mut().zip(small.as_chunks::<4>().0) {
                let a = from[3];
                if let Some(v) = PremultipliedColorU8::from_rgba(from[2].min(a), from[1].min(a), from[0].min(a), a) {
                    *to = v;
                }
            }
            kept.insert(key, (c.clone(), map));
        }
        let Some((_, map)) = kept.get(&key) else { return Ok(()) };
        let place = Transform::from_row(r.w / side as f32, 0.0, 0.0, r.w / side as f32, r.x, r.y);
        let shade = tiny_skia::Pattern::new(map.as_ref(), SpreadMode::Pad, tiny_skia::FilterQuality::Bilinear, (self.alpha * alpha).clamp(0.0, 1.0), place);
        self.lay(p, shade);
        Ok(())
    }

    // ---- words ---------------------------------------------------------
    #[allow(clippy::too_many_arguments)]
    pub(super) fn text(&self, fonts: &Fonts, s: &str, size: f32, face: Face, r: Rect, c: Rgba) -> Result<()> {
        self.text_at(fonts, s, size, face, r, c, true)
    }

    /// One line in the middle of `r` from top to bottom, cut with dots when it is too long.
    /// Lines that move slowly must not jump from pixel to pixel, they say false to `snap`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn text_at(&self, fonts: &Fonts, s: &str, size: f32, face: Face, r: Rect, c: Rgba, snap: bool) -> Result<()> {
        if s.is_empty() || r.w <= 0.0 {
            return Ok(());
        }
        #[cfg(test)]
        self.said.borrow_mut().push((s.into(), r.x, r.x + fonts.wide(s, size, face).min(r.w)));
        #[cfg(test)]
        self.tops.borrow_mut().push((r.y, size));
        let mut w = fonts.words(s, size, face, None);
        if w.wide > r.w + 0.01 {
            w = fonts.words(&fonts.elide(s, size, face, r.w), size, face, None);
        }
        self.write(fonts, &w, (r.x, r.y + (r.h - w.high) / 2.0), c, snap);
        Ok(())
    }

    /// Puts the letters down, their top left corner at `at`.
    pub(super) fn write(&self, fonts: &Fonts, w: &Words, at: P2, c: Rgba, snap: bool) {
        let c = self.now(c);
        if c.3 <= 0.003 {
            return;
        }
        let Sheet { map, clips, turn } = &mut *self.sheet.borrow_mut();
        let (zoom, clip) = (turn.sx, clips.last());
        let (x0, y0) = (at.0 * zoom + turn.tx, at.1 * zoom + turn.ty);
        let (wide, high) = (map.width() as i32, map.height() as i32);
        let Kit { sys, cache } = &mut *fonts.kit.borrow_mut();
        if cache.image_cache.len() > 6000 {
            cache.image_cache.clear(); // every size on the way while something grows
        }
        let ink = [c.0, c.1, c.2].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u32);
        let strong = (c.3.clamp(0.0, 1.0) * 255.0) as u32;
        let px = map.pixels_mut();
        for run in w.buffer.layout_runs() {
            let base = y0 + run.line_y * zoom;
            let base = if snap { base.round() } else { base };
            for g in run.glyphs {
                let spot = g.physical((x0, base), zoom);
                let Some(img) = cache.get_image(sys, spot.cache_key) else { continue };
                let (left, top) = (spot.x + img.placement.left, spot.y - img.placement.top);
                let (iw, ih) = (img.placement.width as i32, img.placement.height as i32);
                let real = matches!(img.content, SwashContent::Color);
                for iy in (-top).max(0)..ih.min(high - top) {
                    for ix in (-left).max(0)..iw.min(wide - left) {
                        let (i, o) = ((iy * iw + ix) as usize, ((top + iy) * wide + left + ix) as usize);
                        let (rgb, cover) = if real {
                            let p = &img.data[i * 4..i * 4 + 4];
                            ([p[0], p[1], p[2]].map(u32::from), u32::from(p[3]))
                        } else {
                            (ink, u32::from(img.data[i]))
                        };
                        let mut a = cover * strong / 255;
                        if let Some(m) = clip {
                            a = a * u32::from(m.data()[o]) / 255;
                        }
                        if a == 0 {
                            continue;
                        }
                        let was = px[o];
                        let mix = |new: u32, old: u8| ((new * a + u32::from(old) * (255 - a) + 127) / 255) as u8;
                        let alpha = mix(255, was.alpha());
                        let (r, g, b) = (mix(rgb[0], was.red()), mix(rgb[1], was.green()), mix(rgb[2], was.blue()));
                        if let Some(v) = PremultipliedColorU8::from_rgba(r.min(alpha), g.min(alpha), b.min(alpha), alpha) {
                            px[o] = v;
                        }
                    }
                }
            }
        }
    }

    // ---- shapes --------------------------------------------------------
    /// One path from several squircles. Two inside each other leave a ring.
    pub(super) fn path(&self, list: &[(Rect, f32)]) -> Result<Option<Path2>> {
        let mut p = PathBuilder::new();
        for (start, segs) in list.iter().filter_map(|&(r, rad)| squircle(r, rad)) {
            p.move_to(start.0, start.1);
            for s in segs {
                p.line_to(s.line.0, s.line.1);
                p.cubic_to(s.a.0, s.a.1, s.b.0, s.b.1, s.end.0, s.end.1);
            }
            p.close();
        }
        Ok(p.finish().map(|path| Path2 { path, rule: FillRule::EvenOdd }))
    }

    /// A shape from lists of points, closed for filling or left open for a line.
    pub(super) fn poly(&self, figures: &[Vec<P2>], closed: bool) -> Option<Path2> {
        let mut p = PathBuilder::new();
        for f in figures.iter().filter(|f| f.len() > 1) {
            p.move_to(f[0].0, f[0].1);
            f[1..].iter().for_each(|q| p.line_to(q.0, q.1));
            if closed {
                p.close();
            }
        }
        p.finish().map(|path| Path2 { path, rule: FillRule::Winding })
    }

    pub(super) fn solid(&self, figures: &[Vec<P2>], c: Rgba) -> Result<()> {
        if let Some(p) = self.poly(figures, true) {
            self.fill(&p, c);
        }
        Ok(())
    }

    /// Lines through the points, with round ends and corners.
    pub(super) fn curve(&self, figures: &[Vec<P2>], c: Rgba, width: f32) -> Result<()> {
        if let Some(p) = self.poly(figures, false) {
            self.rule(&p, plain(self.now(c)), &Self::rounded_line(width));
        }
        Ok(())
    }
}

fn ellipse(c: P2, rad: f32) -> Option<Path2> {
    let r = tiny_skia::Rect::from_xywh(c.0 - rad, c.1 - rad, rad * 2.0, rad * 2.0)?;
    PathBuilder::from_oval(r).map(|path| Path2 { path, rule: FillRule::Winding })
}
