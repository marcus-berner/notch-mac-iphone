//! Dictation is not in the Mac version, the Mac has its own. What the notch shows of a take
//! stays, the sample pictures show it.
pub mod show;

/// What the notch shows of a take.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Start,
    Lock,
    Words(String),
    Finishing,
    Done { words: usize, pasted: bool }, // 0 words, nothing to show
}

/// The program in front under the name the rules know, like code.exe.
pub fn front_app() -> String {
    crate::data::week::front_window().0
}
