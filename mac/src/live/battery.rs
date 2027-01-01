//! The battery of mouse and headphones. The Mac shows these itself, so the list stays empty here.
use super::Hub;

pub const MOUSE: &str = "Mouse";
pub const LOW: u8 = 15; // under it the number is orange

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub name: &'static str, // MOUSE, or one of OUTPUTS
    pub pct: u8,
}

pub fn run(_hub: &Hub) {}
