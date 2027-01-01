//! The icon in the menu bar and its menu.
use crate::data::Settings;
use crate::glow::Use;
use crate::mac;
use crate::sys::{RECT, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Screen(String), // "main" or the name of one
    Needs,
    Capture,
    Sample,
    Confetti,
    Light(Use),
    Normal,
    Startup,
    Quit,
}

/// One screen as macOS names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub at: RECT, // in points, y goes down from the top of the main screen
    pub main: bool,
}

/// One line of the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Pick(String, bool, usize), // with a tick, and its number
    More(&'static str, Vec<Line>),
    Rule,
}

/// A black pill with a green dot, in 32 by 32 pixels.
fn picture() -> Vec<u8> {
    let mut px = vec![0u8; 32 * 32 * 4];
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // sixteen looks per pixel make soft edges
        let (mut black, mut rim, mut green) = (0, 0, 0);
        for k in 0..16 {
            let x = (i % 32) as f32 + (k % 4) as f32 / 4.0 + 0.125;
            let y = (i / 32) as f32 + (k / 4) as f32 / 4.0 + 0.125;
            let far = |cx: f32, cy: f32| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let d = far(x.clamp(8.0, 24.0), 16.0);
            if far(24.0, 16.0) <= 2.6 {
                green += 1;
            } else if d <= 6.0 {
                black += 1;
            } else if d <= 7.0 {
                rim += 1;
            }
        }
        let a = ((black + green) * 255 + rim * 150) / 16;
        let on = |g: u32, r: u32| (((green * g) + rim * r) / 16) as u8;
        *p = [on(0x30, 130), on(0xD1, 130), on(0x58, 130), a as u8]; // already multiplied by alpha
    }
    px
}

/// The lines, and what each number stands for.
fn lines(s: &Settings, list: &[Screen]) -> (Vec<Line>, Vec<Pick>) {
    let mut picks: Vec<Pick> = vec![];
    let mut line = |text: &str, on: bool, p: Pick| {
        picks.push(p);
        Line::Pick(text.into(), on, picks.len() - 1)
    };
    let own = list.iter().any(|x| x.name == s.screen);
    let mut screen = vec![line("Main display (the one with the menu bar)", !own, Pick::Screen("main".into()))];
    for (i, x) in list.iter().enumerate() {
        let (w, h) = (x.at.right - x.at.left, x.at.bottom - x.at.top);
        let main = if x.main { " (main)" } else { "" };
        screen.push(line(&format!("Screen {}, {}, {w}x{h}{main}", i + 1, x.name), x.name == s.screen, Pick::Screen(x.name.clone())));
    }
    let mut show: Vec<Line> = [("Terminal needs you", Pick::Needs), ("Option+Space card", Pick::Capture), ("Sample terminals", Pick::Sample), ("Confetti", Pick::Confetti)]
        .into_iter()
        .map(|(text, p)| line(text, false, p))
        .collect();
    show.extend(Use::ALL.map(|u| line(u.name(), false, Pick::Light(u))));
    show.push(line("Back to normal", false, Pick::Normal));
    let all = vec![
        Line::More("Screen", screen),
        Line::More("Preview states", show),
        line("Start with the Mac", s.startup, Pick::Startup),
        Line::Rule,
        line("Quit Notch", false, Pick::Quit),
    ];
    (all, picks)
}

pub struct Tray(mac::Status);

impl Tray {
    pub fn new(tip: &str) -> Result<Tray> {
        mac::Status::new(tip, &picture(), 32).map(Tray)
    }

    /// The menu under the icon. Comes back with what he picked.
    pub fn menu(&self, s: &Settings, list: &[Screen]) -> Option<Pick> {
        let (all, picks) = lines(s, list);
        picks.into_iter().nth(self.0.menu(&all)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_in_the_menu_is_what_it_says() {
        let at = RECT { left: 0, top: 0, right: 1440, bottom: 900 };
        let s = Settings { screen: "Studio".into(), ..Settings::default() };
        let (all, picks) = lines(&s, &[Screen { name: "Built-in".into(), at, main: true }, Screen { name: "Studio".into(), at, main: false }]);
        let Line::More("Screen", screens) = &all[0] else { panic!("{all:?}") };
        assert_eq!(screens[2], Line::Pick("Screen 2, Studio, 1440x900".into(), true, 2));
        assert_eq!(picks[2], Pick::Screen("Studio".into()));
        assert_eq!(all.last(), Some(&Line::Pick("Quit Notch".into(), false, picks.len() - 1)));
        assert_eq!(picks.last(), Some(&Pick::Quit));
    }
}
