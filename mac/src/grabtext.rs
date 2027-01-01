//! Text from a part of the screen. A Mac does this itself, he can mark text in any picture.
use crate::live::{Hub, Say};
use crate::ui::Icon;
use std::sync::Arc;

pub fn start(hub: Arc<Hub>) {
    hub.say(Say::Toast("The Mac reads text in pictures itself".into(), Icon::Ok));
}
