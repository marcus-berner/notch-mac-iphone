//! The Today, Week, Shelf and Settings cards.
use super::cards::Pen;
use super::*;
use crate::cards::{Change, SET_GRID, Sub, set_tile};
use crate::glow::SWITCHES;
use crate::data::week::hours;
use crate::data::{agenda, files};
use crate::quiz::CHAT_SWITCHES;

const DARK_GREY: Rgba = Rgba::hex(0x48484A);

impl Pen<'_> {
    /// Next event, countdowns, journal, night jobs, newest work files.
    pub fn today(&self) -> Result<()> {
        let (p, th, d) = (self.p, self.th, &self.ui.model.data);
        let t = &d.today;
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, OPEN_W - PAD * 2.0);
        self.title("Today")?;
        let now = Local::now();
        let day = format!("{} {}", now.date().day_name(), now.date().month_day());
        self.right(&day, 12.0, Face::Semi, Rect::new(x + w - 120.0, y - 4.0, 120.0, 22.0), th.muted)?;
        let mut cy = y + 28.0;
        if let Some(e) = &d.next {
            let r = Rect::new(x - 6.0, cy - 4.0, w + 12.0, AGENDA_ROW - 6.0);
            if let Some(f) = &t.calendar {
                self.hit(Btn::Open(f.clone()), r);
            }
            if self.over(r) {
                p.round(r, 8.0, self.tint(22.0), None);
            }
            let soon = !e.all_day && e.start.0 - now.0 <= SOON_MIN * 60;
            p.dot((r.x + 10.0, r.y + 11.0), 3.5, if soon { th.green } else { th.blue });
            let line = |dy: f32, h: f32| Rect::new(r.x + 20.0, r.y + dy, r.w - 26.0, h);
            self.text(&e.title, 12.0, Face::Bold, line(2.0, 18.0), th.white)?;
            self.text(&agenda::when(e, now), 11.0, Face::Semi, line(18.0, 16.0), if soon { th.green } else { th.muted })?;
            cy += AGENDA_ROW;
        }
        let col = w / 3.0;
        for (i, (label, days)) in t.countdowns.iter().enumerate() {
            let (cx, ry) = (x + (i % 3) as f32 * col, cy + (i / 3) as f32 * DAYS_ROW);
            let num = days.to_string();
            let nw = self.f.width(&num, 22.0);
            self.text(&num, 22.0, Face::Bold, Rect::new(cx, ry, nw + 4.0, 28.0), th.white)?;
            let word = ["today", "day", "days"][(*days).clamp(0, 2) as usize];
            self.text(word, 11.0, Face::Semi, Rect::new(cx + nw + 5.0, ry + 4.0, col - nw - 5.0, 22.0), th.muted)?;
            self.text(label, 10.0, Face::Bold, Rect::new(cx, ry + 26.0, col - 6.0, 14.0), th.green)?;
        }
        cy += t.countdowns.len().div_ceil(3).max(1) as f32 * DAYS_ROW + 6.0;
        if let Some((am, pm)) = t.journal {
            let pw = (w - 8.0) / 2.0;
            for (i, (done, word, ask)) in [(am, "AM journal", "/am-journal"), (pm, "PM journal", "/pm-journal")].into_iter().enumerate() {
                let r = Rect::new(x + i as f32 * (pw + 8.0), cy, pw, 28.0);
                let on = self.over(r) && !done;
                p.pill(r, self.tint(if on { 34.0 } else { 16.0 }), None);
                let c = (r.x + 16.0, r.cy());
                if done {
                    p.curve(&[vec![(c.0 - 4.0, c.1), (c.0 - 1.0, c.1 + 3.0), (c.0 + 4.0, c.1 - 3.0)]], th.green, 1.8)?;
                } else {
                    p.dot(c, 3.5, th.yellow);
                    self.hit(Btn::NewChat(ask.into()), r);
                }
                let at = Rect::new(r.x + 28.0, r.y, r.w - 28.0, r.h);
                self.text(word, 12.0, Face::Bold, at, if done { th.muted } else { th.white })?;
            }
            cy += 36.0;
        }
        if t.night_row {
            self.text("Night jobs tonight", 12.0, Face::Bold, Rect::new(x, cy, 160.0, 28.0), th.white)?;
            let s = Rect::new(x + w - 40.0, cy + 4.0, 40.0, 22.0);
            self.switch(s, t.night_on);
            if let Some(on) = t.night_on {
                self.hit(Btn::Night(!on), Rect::new(s.x - 6.0, s.y - 4.0, s.w + 10.0, s.h + 8.0));
            }
            cy += 36.0;
        }
        if d.settings.keep_awake {
            let until = d.live.awake.and_then(Local::from_unix);
            let words = until.map_or("Keep awake".into(), |t| format!("Awake until {}", crate::ui::clock(t)));
            self.text(&words, 12.0, Face::Bold, Rect::new(x, cy, 140.0, 28.0), th.white)?;
            let list = match until {
                Some(_) => vec![("Off", Btn::Awake(0), th.white)],
                None => vec![("1 h", Btn::Awake(1), th.white), ("3 h", Btn::Awake(3), th.white)],
            };
            let wide: f32 = list.iter().map(|b| self.f.width(b.0, 12.0) + 30.0).sum::<f32>() - 8.0;
            self.pills(x + w - wide, cy + 1.0, list)?;
            cy += 36.0;
        }
        if !t.files.is_empty() {
            p.head(self.f, "Recent", Rect::new(x, cy + 2.0, 120.0, 16.0), th.second)?;
            cy += 22.0;
        }
        for f in t.files.iter().take(3) {
            let r = Rect::new(x - 6.0, cy, w + 12.0, 24.0);
            self.hit(Btn::Open(f.clone()), r);
            let on = self.over(r);
            if on {
                p.round(r, 7.0, self.tint(22.0), None);
            }
            let kind = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            let c = match kind.as_str() {
                "pptx" => 0xFF9F0A,
                "docx" => 0x0A84FF,
                "xlsx" => 0x30D158,
                "pdf" => 0xFF453A,
                "md" => 0xBF5AF2,
                "html" => 0x64D2FF,
                _ => 0x8E8E93,
            };
            p.round(Rect::new(x, cy + 7.0, 8.0, 10.0), 2.0, Rgba::hex(c), None);
            let at = Rect::new(x + 16.0, cy, w - 16.0, 24.0);
            self.text(&files::stem(f), 12.0, Face::Semi, at, if on { th.white } else { th.muted })?;
            cy += 24.0;
        }
        Ok(())
    }

    fn switch(&self, r: Rect, on: Option<bool>) {
        let th = self.th;
        let back = match on {
            Some(true) => th.green,
            Some(false) => th.line,
            None => th.line.alpha(th.line.3.min(120.0 / 255.0)),
        };
        self.p.pill(r, back, None);
        let k = r.h / 2.0;
        self.p.dot((if on == Some(true) { r.right() - k } else { r.x + k }, r.cy()), k - 2.0, PURE_W);
    }

    /// Where the week went, a page of the bubble: the total, a bar per day in area colours, the top areas.
    pub fn week(&self) -> Result<()> {
        let (p, th, d) = (self.p, self.th, &self.ui.model.data);
        let wk = &d.week;
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, STATS_W - PAD * 2.0);
        let look = |k: &str| -> (Rgba, String) {
            match k {
                "comms" => (Rgba::hex(0x8E8E93), "Email".into()),
                "other" => (DARK_GREY, "Other".into()),
                "break" => (Rgba::hex(0x5E5CE6), "Breaks".into()),
                _ => d.areas.iter().find(|a| a.key == k).map_or((DARK_GREY, k.into()), |a| (Rgba::parse(&a.color), a.name.clone())),
            }
        };
        self.text("Screen time this week", 14.0, Face::Bold, Rect::new(x, y - 4.0, 200.0, 22.0), th.white)?;
        if let Some(now) = &wk.now {
            let (c, name) = look(now);
            let lw = self.f.wide(&name, 11.0, Face::Semi);
            p.dot((x + w - lw - 9.0, y + 7.0), 3.5, c);
            self.right(&name, 11.0, Face::Semi, Rect::new(x + w - lw - 2.0, y - 4.0, lw + 2.0, 22.0), th.muted)?;
        }
        let sum: f64 = wk.total.values().sum();
        let work: f64 = wk.total.iter().filter(|(k, _)| !["break", "other"].contains(&k.as_str())).map(|(_, v)| v).sum();
        let mut cy = y + 24.0;
        let big = hours(sum);
        let bw = self.f.width(&big, 28.0);
        self.text(&big, 28.0, Face::Bold, Rect::new(x, cy, bw + 4.0, 34.0), th.white)?;
        let side = |dy: f32| Rect::new(x + bw + 8.0, cy + dy, w - bw - 8.0, 16.0);
        self.text(&format!("{} on your areas", hours(work)), 11.0, Face::Semi, side(2.0), th.muted)?;
        if wk.last_total > 0.0 {
            let more = sum - wk.last_total;
            let (sign, c) = if more >= 0.0 { ("+", th.green) } else { ("-", th.second) };
            self.text(&format!("{sign}{} on last week", hours(more.abs())), 11.0, Face::Semi, side(17.0), c)?;
        }
        cy += 44.0;

        const BAR: f32 = 64.0;
        let top = wk.days.iter().map(|d| d.values().sum::<f64>()).fold(3600.0, f64::max);
        let mut order: Vec<(&str, f64)> = wk.total.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        let col = w / 7.0;
        let today = Local::now().date().weekday() as usize;
        for (i, day) in wk.days.iter().take(7).enumerate() {
            let b = Rect::new(x + (i as f32 + 0.2) * col, cy, col * 0.6, BAR);
            p.round(b, 4.0, th.fill, None);
            let used: f64 = day.values().sum();
            // the pile, clipped to the round ends of the bar
            if used > 0.0 {
                let clip = p.rounded(b, 4.0);
                let mut from = b.bottom();
                for (k, _) in &order {
                    let h = (BAR as f64 * day.get(*k).copied().unwrap_or(0.0) / top) as f32;
                    if h > 0.0 {
                        if let Some(clip) = &clip {
                            p.inside(clip, Rect::new(b.x, from - h, b.w, h), look(k).0);
                        }
                        from -= h;
                    }
                }
            }
            let now = i == today;
            let face = if now { Face::Bold } else { Face::Semi };
            let at = Rect::new(x + i as f32 * col, cy + BAR + 4.0, col, 14.0);
            self.mid(["M", "T", "W", "T", "F", "S", "S"][i], 11.0, face, at, if now { th.white } else { th.second })?;
        }
        cy += BAR + 26.0;
        order.retain(|(_, v)| *v >= 60.0);
        if order.is_empty() {
            let at = Rect::new(x, cy, w, 18.0);
            return self.text("Counting starts now, away time skipped", 12.0, Face::Semi, at, th.second);
        }
        let half = w / 2.0;
        for (i, (k, v)) in order.iter().take(6).enumerate() {
            let (lx, ly) = (x + (i % 2) as f32 * half, cy + (i / 2) as f32 * 20.0);
            let (c, name) = look(k);
            p.dot((lx + 4.0, ly + 9.0), 3.5, c);
            self.text(&name, 12.0, Face::Semi, Rect::new(lx + 13.0, ly, half - 52.0, 18.0), th.white)?;
            self.right(&hours(*v), 12.0, Face::Semi, Rect::new(lx + half - 46.0, ly, 40.0, 18.0), th.muted)?;
        }
        Ok(())
    }

    /// Files he dropped here. Drag one out, click to open, x takes it off the list.
    pub fn shelf(&self) -> Result<()> {
        let (p, th, ui) = (self.p, self.th, self.ui);
        let items = &ui.model.data.shelf;
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, SHELF_W - PAD * 2.0);
        self.title("Shelf")?;
        if !items.is_empty() {
            self.badge(x + self.f.width("Shelf", 14.0) + 8.0, y + 7.0, items.len(), true)?;
        }
        let at = Rect::new(x + w - 170.0, y - 4.0, 170.0, 22.0);
        match &ui.toast {
            Some(t) => self.right(&t.text, 11.0, Face::Semi, at, t.icon.colour(th))?,
            None if !items.is_empty() => self.right("Drag out to use", 11.0, Face::Semi, at, th.second)?,
            None => {}
        }
        let top = y + 30.0;
        let high = if items.is_empty() { 44.0 } else { items.len() as f32 * SHELF_ROW };
        let area = Rect::new(x - 6.0, top - 2.0, w + 12.0, high + 4.0);
        if ui.drop_in {
            p.round(area, 9.0, th.blue.alpha(30.0 / 255.0), None);
            p.dashed(area, 9.0, th.blue, 1.6);
        }
        if items.is_empty() {
            let (s, c) = if ui.drop_in { ("Drop to hold it here", th.white) } else { ("Drag files onto the notch to hold them", th.muted) };
            return self.mid(s, 12.0, Face::Semi, area, c);
        }
        for (i, it) in items.iter().enumerate() {
            let ry = top + i as f32 * SHELF_ROW;
            if ry + SHELF_ROW > self.r.bottom() - FOOT {
                break; // still growing
            }
            let r = Rect::new(x - 6.0, ry, w + 12.0, SHELF_ROW);
            let cross = Rect::new(r.right() - 24.0, ry + 2.0, 18.0, 18.0);
            self.hit(Btn::Unshelve(it.path.clone()), cross.grow(2.0)); // before the row, it sits inside it
            self.hit(Btn::ShelfFile(it.path.clone()), r);
            let on = self.over(r) && !ui.drop_in;
            if on {
                p.round(r, 7.0, self.tint(22.0), None);
            }
            p.file_icon(&it.path, Rect::new(x, ry + 3.0, 16.0, 16.0), if it.missing { 0.35 } else { 1.0 }, th.grey)?;
            let mut tail = 0.0;
            if it.missing {
                tail = self.f.wide("missing", 11.0, Face::Semi) + 8.0;
                self.text("missing", 11.0, Face::Semi, Rect::new(cross.x - tail, ry, tail, SHELF_ROW), th.grey)?;
            }
            let c = if it.missing { th.grey } else if on { th.white } else { th.muted };
            self.text(&it.name, 12.0, Face::Semi, Rect::new(x + 24.0, ry, cross.x - x - 28.0 - tail, SHELF_ROW), c)?;
            if on {
                let hot = self.over(cross.grow(2.0));
                p.dot((cross.cx(), cross.cy()), 7.0, if hot { th.red } else { th.fill });
                for k in [3.0, -3.0] {
                    let (a, b) = ((cross.cx() - 3.0, cross.cy() - k), (cross.cx() + 3.0, cross.cy() + k));
                    p.line(a, b, if hot { PURE_W } else { th.muted }, 1.5);
                }
            }
        }
        Ok(())
    }

    fn set_head(&self, title: &str, back: bool) -> Result<()> {
        let th = self.th;
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, SET_W - PAD * 2.0);
        // what a button just did takes the place of the title for a moment
        let note = self.ui.toast.as_ref();
        let title = note.map_or(title, |t| &t.text);
        let c = note.map_or(th.white, |t| t.icon.colour(th));
        let size = if note.is_some() { 11.0 } else { 14.0 };
        if back {
            let b = Rect::new(x - 4.0, y - 6.0, 90.0, 26.0);
            self.hit(Btn::Back, b);
            self.text("‹ Settings", 12.0, Face::Bold, Rect::new(x, b.y, 86.0, 26.0), th.blue)?;
            self.mid(title, size, Face::Bold, Rect::new(x, y - 4.0, w, 22.0), c)?;
        } else {
            self.text(title, size, Face::Bold, Rect::new(x, y - 4.0, w - 50.0, 22.0), c)?;
        }
        let b = Rect::new(x + w - 50.0, y - 6.0, 54.0, 26.0);
        self.hit(Btn::Page(Card::Song), b);
        self.right("Done", 12.0, Face::Bold, Rect { w: 50.0, ..b }, th.blue)
    }

    fn set_row(&self, r: Rect, label: &str, value: &str, first: bool, on: bool) -> Result<()> {
        let th = self.th;
        if !first {
            self.rule(r.x, r.y, r.w, th.line);
        }
        if on {
            self.p.round(Rect::new(r.x - 6.0, r.y + 1.0, r.w + 12.0, r.h - 1.0), 7.0, self.tint(16.0), None);
        }
        self.text(label, 12.0, Face::Bold, r, th.white)?;
        let lw = self.f.width(label, 12.0) + 16.0;
        self.right(value, 12.0, Face::Semi, Rect::new(r.x + lw, r.y, r.w - lw, r.h), th.muted)
    }

    /// Dark, Light or Auto, the switches, then rows that step a value or open a page.
    pub fn settings(&self) -> Result<()> {
        let (p, th, d) = (self.p, self.th, &self.ui.model.data);
        let s = &d.settings;
        if let Some(sub) = self.ui.open.sub {
            return self.settings_page(sub);
        }
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD, SET_W - PAD * 2.0);
        self.set_head("Settings", false)?;
        let seg = Rect::new(x, y + 24.0, w, 28.0);
        p.round(seg, 9.0, th.fill, None);
        let part = (w - 4.0) / 3.0;
        for (i, (key, label)) in [("dark", "Dark"), ("light", "Light"), ("auto", "Auto")].into_iter().enumerate() {
            let r = Rect::new(x + 2.0 + i as f32 * part, seg.y + 2.0, part, 24.0);
            let on = s.theme == key;
            if on {
                p.round(r, 7.0, if th.white == LIGHT.white { PURE_W } else { DARK_GREY }, None);
            }
            let (face, c) = if on { (Face::Bold, th.white) } else { (Face::Semi, th.muted) };
            self.mid(label, 12.0, face, r, c)?;
            self.hit(Btn::Set(Change::Theme(key)), r);
        }
        let ty = self.r.y + SET_GRID;
        let flip = |k| Some(Btn::Set(Change::Flip(k)));
        let tiles: [(&str, &str, Option<bool>, Option<Btn>); SET_TILES] = [
            ("pill", "Pill black", Some(s.pill_black), flip("pill_black")),
            ("hide", "Auto hide", Some(s.hide_after.is_some()), flip("auto_hide")),
            ("paste", "Paste", Some(s.paste), flip("paste")),
            ("startup", "Startup", Some(s.startup), Some(Btn::Set(Change::Startup))),
            ("night", "Night jobs", d.today.night_on, d.today.night_on.map(|on| Btn::Night(!on))),
            ("sound", "Sound", Some(s.sound), flip("alert_sound")),
            ("notes", "Messages", Some(s.notes), flip("notes")),
            ("rows", "Chat rows", Some(s.chat_rows), flip("chat_rows")),
            ("clips", "Clipboard", Some(s.clips), flip("clips")),
            ("batteries", "Batteries", Some(s.batteries), flip("batteries")),
            ("breaks", "Quiet breaks", Some(s.focus_pause), flip("focus_pause")),
            ("snippets", "Snippets", Some(s.snippets), flip("snippets")),
            ("prompter", "Prompter", Some(s.prompter), flip("prompter")),
            ("health", "Mac health", Some(s.health), flip("pc_health")),
            ("t3", "New in T3", Some(s.t3_default), flip("t3_default")),
        ];
        for (i, (kind, label, on, b)) in tiles.into_iter().enumerate() {
            let t = set_tile(i, SET_TILES);
            let r = Rect { x: x + t.x, y: ty + t.y, ..t };
            let (lit, over) = (on == Some(true), self.over(r));
            let back = match (lit, over) {
                (true, true) => th.blue.mix(PURE_W, 0.104),
                (true, false) => th.blue,
                (false, true) => self.tint(40.0),
                (false, false) => th.fill,
            };
            p.round(r, 14.0, back, None);
            let c = if lit { PURE_W } else if on.is_none() { th.second } else { th.white };
            let near = if r.h < 48.0 { 4.0 } else { 0.0 }; // six rows are low, so both move to the edges
            p.setting(Rect::new(r.x + 11.0, r.y + 10.0 - near, 14.0, 14.0), kind, c)?;
            self.text(label, 11.0, Face::Bold, Rect::new(r.x + 11.0, r.bottom() - 22.0 + near, r.w - 11.0, 16.0), c)?;
            if let Some(b) = b {
                self.hit(b, r);
            }
        }
        let ry = ty + set_tile(SET_TILES - 1, SET_TILES).bottom() + 10.0;
        let cities: Vec<&str> = d.live.weather.iter().map(|c| c.name.as_str()).collect();
        let cities = if cities.is_empty() { "Not loaded".into() } else { cities.join(", ") };
        let rows = [
            ("Screen", self.ui.screen.clone(), Btn::NextScreen),
            ("Hide after", s.hide_after.map_or("Off".into(), |v| format!("{v:.0} s")), Btn::Set(Change::HideAfter)),
            ("Weather", cities + "  ›", Btn::Sub(Sub::Cities)),
            ("Countdowns", format!("{}  ›", s.countdowns.len()), Btn::Sub(Sub::Countdowns)),
            ("Cards and chats", format!("{} of {}  ›", s.cards.len(), Card::PAGES.len()), Btn::Sub(Sub::Cards)),
            ("Light up", format!("{} of {}  ›", s.lights.iter().filter(|on| **on).count(), s.lights.len()), Btn::Sub(Sub::Light)),
        ];
        for (i, (label, value, b)) in rows.into_iter().enumerate() {
            let r = Rect::new(x, ry + i as f32 * SET_ROW, w, SET_ROW);
            self.set_row(r, label, &value, i == 0, self.over(r))?;
            self.hit(b, r);
        }
        Ok(())
    }

    fn settings_page(&self, sub: Sub) -> Result<()> {
        let (p, th, d) = (self.p, self.th, &self.ui.model.data);
        let (x, y, w) = (self.r.x + PAD, self.r.y + PAD + 34.0, SET_W - PAD * 2.0);
        let row = |i: usize| Rect::new(x, y + i as f32 * SET_ROW, w, SET_ROW);
        match sub {
            Sub::Cities => {
                self.set_head("Weather", true)?;
                for (i, c) in d.live.weather.iter().take(2).enumerate() {
                    let r = row(i);
                    self.set_row(r, &c.name, "", i == 0, self.over(r))?;
                    self.right("Change", 12.0, Face::Bold, r, th.blue)?;
                    self.hit(Btn::Type("city ", i), r);
                }
                let at = Rect::new(x, row(2).y + 4.0, w, 22.0);
                self.text("Change opens Alt+Space, type the city, Enter", 11.0, Face::Semi, at, th.second)
            }
            Sub::Countdowns => {
                self.set_head("Countdowns", true)?;
                let list = &d.settings.countdowns;
                for (i, (label, day)) in list.iter().enumerate() {
                    let r = row(i);
                    self.set_row(Rect { w: r.w - 30.0, ..r }, label, &day.month_day(), i == 0, false)?;
                    let (cx, cy) = (r.right() - 11.0, r.cy());
                    let b = Rect::new(cx - 15.0, cy - 14.0, 30.0, 28.0);
                    let on = self.over(b);
                    p.dot((cx, cy), 8.0, if on { th.red } else { th.fill });
                    p.line((cx - 3.5, cy), (cx + 3.5, cy), if on { PURE_W } else { th.muted }, 1.6);
                    self.hit(Btn::Set(Change::NoCountdown(label.clone(), day.iso())), b);
                }
                let r = row(list.len());
                if !list.is_empty() {
                    self.rule(r.x, r.y, r.w, th.line);
                }
                self.text("+  Add countdown", 12.0, Face::Bold, r, th.blue)?;
                self.hit(Btn::Type("countdown ", 1), r);
                Ok(())
            }
            Sub::Light => {
                self.set_head("Light up", true)?;
                for (i, ((key, label, _), on)) in SWITCHES.into_iter().zip(d.settings.lights).enumerate() {
                    let r = row(i);
                    self.set_row(r, label, "", i == 0, self.over(r))?;
                    self.switch(Rect::new(r.right() - 38.0, r.cy() - 10.0, 38.0, 20.0), Some(on));
                    self.hit(Btn::Set(Change::Flip(key)), r);
                }
                Ok(())
            }
            Sub::Cards => {
                self.set_head("Cards and chats", true)?;
                for (i, c) in Card::PAGES.into_iter().enumerate() {
                    let r = row(i);
                    self.set_row(r, c.name(), "", i == 0, self.over(r))?;
                    self.switch(Rect::new(r.right() - 38.0, r.cy() - 10.0, 38.0, 20.0), Some(d.settings.cards.contains(&c)));
                    self.hit(Btn::Set(Change::Page(c)), r);
                }
                let s = &d.settings;
                let ons = [s.answer_questions, s.stuck_chats, s.always_allow, s.both_accounts, s.pc_stats, s.quiet_in_t3, s.needs_first, s.app_volumes, s.keep_awake];
                for (i, ((key, label), on)) in CHAT_SWITCHES.into_iter().zip(ons).enumerate() {
                    let r = row(Card::PAGES.len() + i);
                    let r = Rect { y: r.y + 12.0, ..r }; // a gap, these are no pages
                    self.set_row(r, label, "", i == 0, self.over(r))?;
                    self.switch(Rect::new(r.right() - 38.0, r.cy() - 10.0, 38.0, 20.0), Some(on));
                    self.hit(Btn::Set(Change::Flip(key)), r);
                }
                Ok(())
            }
        }
    }
}

impl Painter {
    /// The icon of a file, looked up once. A grey sheet when there is none.
    fn file_icon(&self, path: &str, r: Rect, alpha: f32, plain: Rgba) -> Result<()> {
        let icon = self.files.borrow_mut().entry(path.into()).or_insert_with(|| crate::shell::icon(path).map(Arc::new)).clone();
        match icon {
            Some(c) => {
                let Some(shape) = self.path(&[(r, 0.0)])? else { return Ok(()) };
                self.picture(&c, r, &shape, alpha)
            }
            None => {
                self.round(Rect::new(r.x + 3.0, r.y + 1.0, r.w - 6.0, r.h - 2.0), 2.0, plain.alpha(plain.3 * alpha), None);
                Ok(())
            }
        }
    }
}
