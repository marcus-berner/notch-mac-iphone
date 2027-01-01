//! The notifications of other apps. macOS lets no program read them, so the list stays empty.
use super::Hub;
use std::sync::Arc;

/// He turned the switch on. There is nothing to ask for on a Mac.
pub fn ask(_hub: &Arc<Hub>) {}

pub fn run(hub: &Arc<Hub>) {
    *hub.center() = Default::default();
    hub.live(|l| l.center.clear());
}
