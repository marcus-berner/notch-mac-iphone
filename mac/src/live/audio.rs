//! The volume of Spotify. The Mac has no other outputs or program volumes in the notch, macOS
//! gives no simple way to them. Their types stay, the cards show nothing when they are empty.
use super::{Hub, song};
use std::sync::mpsc::{Receiver, Sender};

/// Which output plays, by its name in OUTPUTS. None is something else, like wired headphones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sound {
    pub current: Option<&'static str>,
    pub busy: Option<&'static str>,
    pub failed: Option<&'static str>,
}

/// One program that makes a sound.
#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub exe: String, // small letters
    pub volume: f32,
}

impl App {
    /// "msedge.exe" is Edge
    pub fn name(&self) -> String {
        let bare = self.exe.strip_suffix(".exe").unwrap_or(&self.exe);
        match bare {
            "msedge" => "Edge".into(),
            "ms-teams" => "Teams".into(),
            "whatsapp.root" => "WhatsApp".into(),
            "msedgewebview2" => "Web window".into(), // new Teams and others play through it
            _ => bare.chars().take(1).flat_map(char::to_uppercase).chain(bare.chars().skip(1)).collect(),
        }
    }
}

/// Only the volume does something here.
#[allow(dead_code)]
pub enum Msg {
    Look(bool),
    Volume(f32),
    Apps(bool),
    App(String, f32),
    Mute,
    Pick(&'static str),
}

pub fn run(_hub: &Hub, rx: Receiver<Msg>, _tx: Sender<Msg>, _exe: &str) {
    while let Ok(m) = rx.recv() {
        // he drags, only the last place of the knob counts
        let last = [m].into_iter().chain(rx.try_iter()).filter_map(|m| if let Msg::Volume(v) = m { Some(v) } else { None }).last();
        if let Some(v) = last {
            song::script(&format!("tell application \"Spotify\" to set sound volume to {}", percent(v)));
        }
    }
}

fn percent(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 100.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_stays_a_percent() {
        assert_eq!([0.0, 0.456, 1.0, 7.0, -1.0].map(percent), [0, 46, 100, 100, 0]);
    }
}
