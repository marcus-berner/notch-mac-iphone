//! The token strip under the chats and the token stats card. Port of draw_tokens
//! and draw_stats in notch/cards/claude.py.
use super::*;
use crate::live::tokens::{Totals, commas, money, short};
use crate::ui::{Face as Page, Heat};

impl Painter {
    /// All time and today, under the open chats.
    pub(super) fn strip(&self, fonts: &Fonts, r: Rect, ty: f32, th: &Theme, t: &Totals) -> Result<()> {
        let (x, end, cy) = (r.x + LIST_PAD, r.right() - LIST_PAD, ty + TOKENS_H / 2.0 + 1.0);
        self.line((x, ty), (end, ty), th.line, 1.0);
        self.bolt(Rect::new(x, cy - 8.0, 11.0, 16.0), th.green)?;
        let all = short(t.all);
        let w = fonts.width(&all, 13.0);
        self.text(fonts, &all, 13.0, Face::Bold, Rect::new(x + 18.0, cy - 10.0, w + 2.0, 20.0), th.white)?;
        self.text(fonts, "tokens all time", 11.0, Face::Semi, Rect::new(x + 24.0 + w, cy - 10.0, 140.0, 20.0), th.muted)?;
        let today = format!("+{} today", short(t.today));
        let w = fonts.wide(&today, 11.0, Face::Semi);
        self.text(fonts, &today, 11.0, Face::Semi, Rect::new(end - w, cy - 10.0, w + 2.0, 20.0), th.green)
    }

    /// The page dots, chats and stats.
    pub(super) fn pages(&self, ui: &Ui, r: Rect, th: &Theme, page: Page) {
        for (p, b) in Some(ui.page_dots(r)).filter(|d| d.len() > 1).into_iter().flatten() {
            if self.real.get() {
                ui.buttons.borrow_mut().insert(0, (Btn::Chats(p), b));
            }
            self.dot((b.cx(), b.cy()), 3.0, if p == page { th.white } else { th.grey });
        }
    }

    /// Odometer, heatmap since the first week, four tiles.
    pub(super) fn stats(&self, ui: &Ui, fonts: &Fonts, r: Rect, th: &Theme, t: &Totals) -> Result<()> {
        const P: f32 = 22.0;
        let (x, y, wide) = (r.x + P, r.y, STATS_W - P * 2.0);
        let at = |dx: f32, dy: f32, w: f32, h: f32| Rect::new(x + dx, y + dy, w, h);
        self.bolt(at(0.0, 15.0, 9.0, 13.0), th.green)?;
        self.head(fonts, "Tokens all time, Claude Code on this PC", at(15.0, 13.0, wide - 15.0, 18.0), th.second)?;
        let n = ui.odometer(t.all);
        let c = if n < t.all { th.green } else { th.white };
        self.text(fonts, &commas(n), 27.0, Face::Bold, at(-1.0, 32.0, wide, 34.0), c)?;
        self.end(fonts, &short(t.written), 15.0, Face::Bold, at(0.0, 33.0, wide, 20.0), th.white)?;
        self.end(fonts, "written by Claude", 9.0, Face::Semi, at(0.0, 51.0, wide, 14.0), th.muted)?;

        // heatmap, one column per week, Monday on top
        let today = Local::now().date();
        let heat = Heat::new(r, t, today);
        let mut busy: Vec<u64> = t.daily.values().copied().filter(|v| *v > 0).collect();
        busy.sort_unstable();
        let cuts = [0.25, 0.5, 0.75].map(|q| busy.get((busy.len() as f64 * q) as usize).copied().unwrap_or(1));
        for (i, s) in [(0, "M"), (2, "W"), (4, "F")] {
            let b = heat.cell(0, i);
            self.mid(fonts, s, 9.0, Face::Semi, Rect::new(heat.x - 16.0, b.y - 2.0, 12.0, HEAT_CELL + 4.0), th.grey)?;
        }
        let mut month = 0;
        // a first month only one week wide has no room for its name
        let cramped = heat.start.plus(6).ymd().1 != heat.start.plus(13).ymd().1;
        for col in 0..HEAT_COLS {
            // a week is named after the month that starts in it
            let (y, m, _) = heat.start.plus(col * 7 + 6).ymd();
            if m != month && !(col == 0 && cramped) {
                let name = MONTHS[m as usize - 1];
                let name = if m == 1 { format!("{name} {y}") } else { name.into() };
                let b = heat.cell(col, 0);
                self.text(fonts, &name, 9.0, Face::Semi, Rect::new(b.x, heat.y - 15.0, 60.0, 12.0), th.muted)?;
            }
            month = m;
            for row in 0..7 {
                let day = heat.start.plus(col * 7 + row);
                let v = if day <= today { t.daily.get(&day).copied().unwrap_or(0) } else { 0 };
                let level = if v == 0 { 0 } else { 1 + cuts.iter().filter(|k| v > **k).count() };
                let b = heat.cell(col, row);
                self.round(b, 3.0, th.heat[level], None);
                if day == today {
                    self.round(b.grow(1.0), 3.5, th.white, Some(1.2));
                }
            }
        }
        // the day under the mouse, or the best day
        let cap = heat.cell(0, 7).y + 2.0;
        let line = Rect::new(x, cap, wide, 16.0);
        let name = |d: Date| format!("{} {}", d.day_name(), d.month_day());
        // rev, so the first of equal days wins
        let best = t.daily.iter().rev().max_by_key(|(_, v)| **v);
        if let Some(d) = ui.heat_day {
            let v = t.daily.get(&d).copied().filter(|_| d <= today).unwrap_or(0);
            self.text(fonts, &format!("{}   {} tokens", name(d), short(v)), 10.0, Face::Semi, line, th.white)?;
        } else if let Some((d, v)) = best {
            self.text(fonts, &format!("Best {}, {}", d.month_day(), short(*v)), 10.0, Face::Semi, line, th.muted)?;
        }
        if t.average > 0 {
            let row = match t.streak {
                0 | 1 => String::new(),
                n => format!(", {n} days in a row"),
            };
            self.end(fonts, &format!("{} a day{row}", short(t.average)), 10.0, Face::Semi, line, th.muted)?;
        }

        let prev = t.last_week_so_far as f64;
        let trend = (prev > 0.0).then_some((t.week as f64 - prev) / prev * 100.0);
        let tiles = [
            ("Today", short(t.today), None),
            ("This week", short(t.week), trend),
            ("This month", short(t.month), None),
            ("API value", money(t.cost), None),
        ];
        let w = (wide - 24.0) / 4.0;
        for (i, (label, v, trend)) in tiles.iter().enumerate() {
            let b = Rect::new(x + i as f32 * (w + 8.0), cap + 24.0, w, 48.0);
            self.round(b, 12.0, th.white.alpha(14.0 / 255.0), None);
            self.tile(fonts, i, Rect::new(b.x + 9.0, b.y + 9.0, 11.0, 11.0), th.green)?;
            self.text(fonts, label, 9.0, Face::Semi, Rect::new(b.x + 24.0, b.y + 6.0, w - 24.0, 16.0), th.muted)?;
            self.text(fonts, v, 15.0, Face::Bold, Rect::new(b.x + 9.0, b.y + 22.0, w - 9.0, 22.0), th.white)?;
            if let Some(p) = trend {
                let (c, mark) = if *p >= 0.0 { (th.green, '▲') } else { (th.red, '▼') };
                let dx = 13.0 + fonts.width(v, 15.0);
                let at = Rect::new(b.x + dx, b.y + 24.0, w - dx + 6.0, 20.0);
                self.text(fonts, &format!("{mark}{:.0}%", p.abs()), 9.0, Face::Bold, at, c)?;
            }
        }
        Ok(())
    }

    /// Sun, rising line, calendar, coin.
    fn tile(&self, fonts: &Fonts, kind: usize, r: Rect, c: Rgba) -> Result<()> {
        let go = |a: P2, b: P2| self.line(a, b, c, 1.4);
        match kind {
            0 => {
                self.circle((r.cx(), r.cy()), 2.6, c, 1.4);
                for k in 0..8 {
                    let (s, o) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    go((r.cx() + 4.3 * o, r.cy() + 4.3 * s), (r.cx() + 5.8 * o, r.cy() + 5.8 * s));
                }
            }
            1 => {
                let p = [(r.x, r.bottom() - 1.0), (r.x + 4.0, r.y + 5.0), (r.x + 7.0, r.y + 7.5), (r.right(), r.y + 1.0)];
                p.windows(2).for_each(|w| go(w[0], w[1]));
            }
            2 => {
                self.round(Rect::new(r.x, r.y + 1.0, r.w, r.h - 1.0), 2.0, c, Some(1.4));
                go((r.x, r.y + 4.5), (r.right(), r.y + 4.5));
                go((r.x + 3.0, r.y), (r.x + 3.0, r.y + 2.0));
                go((r.right() - 3.0, r.y), (r.right() - 3.0, r.y + 2.0));
            }
            _ => {
                self.circle((r.cx(), r.cy()), 5.5, c, 1.4);
                self.mid(fonts, "$", 8.0, Face::Bold, r.grow(2.0), c)?;
            }
        }
        Ok(())
    }

    pub(super) fn circle(&self, c: P2, rad: f32, col: Rgba, width: f32) {
        self.round(Rect::new(c.0 - rad, c.1 - rad, rad * 2.0, rad * 2.0), rad, col, Some(width));
    }

    /// Words that end at the right of `r`.
    pub(super) fn end(&self, fonts: &Fonts, s: &str, size: f32, face: Face, r: Rect, c: Rgba) -> Result<()> {
        let w = fonts.wide(s, size, face);
        self.text(fonts, s, size, face, Rect::new(r.right() - w, r.y, w + 2.0, r.h), c)
    }

    /// Words in the middle of `r`.
    pub(super) fn mid(&self, fonts: &Fonts, s: &str, size: f32, face: Face, r: Rect, c: Rgba) -> Result<()> {
        let w = fonts.wide(s, size, face);
        self.text(fonts, s, size, face, Rect::new(r.cx() - w / 2.0, r.y, w + 2.0, r.h), c)
    }

    /// A section name, written like a sentence. Never all capitals.
    pub(super) fn head(&self, fonts: &Fonts, s: &str, r: Rect, c: Rgba) -> Result<()> {
        self.text(fonts, s, 11.0, Face::Bold, r, c)
    }
}
