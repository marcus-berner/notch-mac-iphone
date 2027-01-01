//! Files dragged onto the notch. Always a link or a copy, never a move, so a file stays
//! where it is. mac.rs does the dragging.

/// What happens over the notch, for the window loop.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Drag {
    In,
    Out,
    Drop(Vec<String>),
}
