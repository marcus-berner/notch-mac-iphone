//! Stands in for mac.rs when this builds on a PC, for the tests and the sample pictures.
//! The same names as mac.rs. Nothing here touches the machine.
use crate::live::song::Cover;
use crate::sys::{POINT, RECT, Result};
use crate::tray::{Line, Screen};
use std::path::Path;

pub fn start() {}
pub fn watch() {}
pub fn every(_seconds: f64, _f: Box<dyn FnMut()>) {}
pub fn wake() {}
pub fn pump(seconds: f64) {
    std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
}
pub fn cursor() -> POINT {
    POINT { x: -30_000, y: -30_000 }
}
pub fn screens() -> Vec<Screen> {
    vec![Screen { name: "Pretend".into(), at: RECT { left: 0, top: 0, right: 1440, bottom: 900 }, main: true }]
}
pub fn room(_at: RECT) -> (f32, i32) {
    (2.0, 0)
}

/// A window that nobody sees.
pub struct Panel;

impl Panel {
    pub fn new() -> Result<Panel> {
        Ok(Panel)
    }
    pub fn place(&self, _x: i32, _y: i32, _w: f32, _h: f32) {}
    pub fn draw(&self, _rgba: &[u8], _w: usize, _h: usize, _x: f32, _y: f32, _scale: f32) -> Result<()> {
        Ok(())
    }
    pub fn show(&self, _on: bool) {}
    pub fn through(&self, _on: bool) {}
    pub fn hidden(&self) -> bool {
        true
    }
    pub fn out(&self, _path: &str) -> Result<()> {
        Ok(())
    }
}

pub struct Keys;

impl Keys {
    pub fn new() -> Result<Keys> {
        Ok(Keys)
    }
    pub fn open(&self, _x: i32, _y: i32) {}
    pub fn close(&self) {}
    pub fn has(&self) -> bool {
        false
    }
}

pub fn take_key(_id: i32, _mods: u32, _key: u32) -> bool {
    false
}
pub fn give_key(_id: i32) -> bool {
    false
}

pub struct Status;

impl Status {
    pub fn new(_tip: &str, _rgba: &[u8], _side: usize) -> Result<Status> {
        Ok(Status)
    }
    pub fn menu(&self, _lines: &[Line]) -> Option<usize> {
        None
    }
}

/// Seconds since the last key or mouse move.
pub fn idle() -> f64 {
    0.0
}
/// The app in front and the title of its window, empty when not known or not allowed.
pub fn front() -> (String, String) {
    Default::default()
}
/// Goes up every time something is copied.
pub fn clip_count() -> i64 {
    0
}
/// The kinds on the clipboard, like "public.utf8-plain-text".
pub fn clip_types() -> Vec<String> {
    vec![]
}
pub fn clip_read(_kind: &str) -> Option<Vec<u8>> {
    None
}
/// Puts these on the clipboard in place of what is there.
pub fn clip_write(_what: &[(String, Vec<u8>)]) -> bool {
    false
}
/// The copied picture (png or tiff), ready to draw.
pub fn clip_picture() -> Option<Cover> {
    None
}
/// Presses Cmd+V in the app in front. False without the Accessibility permission.
pub fn press_paste() -> bool {
    false
}
/// The icon Finder shows for this file.
pub fn icon(_path: &Path, _side: u32) -> Option<Cover> {
    None
}
