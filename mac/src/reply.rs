//! A reply typed in the notch goes into the box of its chat in VS Code, he presses
//! Enter there. The Claude link drops a prompt for a chat that is already open, so it
//! is pasted, and only when the window in front is surely that chat.
use crate::data::week;
use crate::live::Hub;
use crate::shell::{self, Kept};
use std::time::Duration;

/// What it needs from the machine. There is no way to press Enter in here.
pub trait Desk {
    fn keep(&mut self) -> Option<Kept>; // all he copied, None when it could not go back the same
    fn put_back(&mut self, old: &Kept);
    fn pasted(&mut self) -> String;
    fn copy(&mut self, s: &str) -> bool;
    fn show(&mut self); // the chat comes to the front
    fn wait(&mut self, ms: u64);
    fn front(&mut self) -> (String, String); // program and title
    fn paste(&mut self) -> bool; // false when it may not send keys now
}

#[derive(Debug, PartialEq)]
pub enum Went {
    Pasted, // the chat was in front, where its cursor stood nobody can see
    Copied, // not sure of the window, it is on the clipboard
    Lost,   // not even that
    Kept,   // nothing was done, he would lose what he copied
}

fn plain(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Does this window title start with that chat's tab. The tab cuts a long name, "Fix the menu on a ph…".
fn shows(window: &str, chat: &str) -> bool {
    let (w, c) = (plain(window), plain(chat));
    if c.is_empty() {
        return false;
    }
    let ends = |r: &str| r.starts_with(" - ") || r.starts_with(" — "); // VS Code writes the long one on a Mac
    if w == c || w.strip_prefix(c.as_str()).is_some_and(ends) {
        return true;
    }
    w.split_once('…').is_some_and(|(head, r)| (r.is_empty() || ends(r)) && head.chars().count() >= 8 && c.starts_with(head) && c != head)
}

/// VS Code is in front with this chat, and no other open chat could look the same.
pub fn sure(front: &(String, String), chat: &str, others: &[String]) -> bool {
    front.0 == "code.exe" && shows(&front.1, chat) && !others.iter().any(|o| shows(&front.1, o))
}

/// `by_hand` opens the chat and leaves the text for him to paste, as for T3.
pub fn put(d: &mut impl Desk, text: &str, chat: &str, others: &[String], by_hand: bool) -> Went {
    let Some(old) = d.keep() else { return Went::Kept };
    if !d.copy(text) {
        return Went::Lost;
    }
    d.show();
    if by_hand {
        return Went::Copied;
    }
    // VS Code takes a moment, the cursor is in the box a little after the tab shows
    let there = [900, 700, 700].into_iter().any(|ms| {
        d.wait(ms);
        sure(&d.front(), chat, others)
    });
    if !there {
        return Went::Copied;
    }
    d.wait(300);
    // he may have copied something or gone elsewhere by now
    if d.pasted() != text || !sure(&d.front(), chat, others) {
        return Went::Copied;
    }
    if !d.paste() {
        return Went::Copied;
    }
    d.wait(1500);
    if !old.is_empty() && d.pasted() == text {
        d.put_back(&old);
    }
    Went::Pasted
}

/// The real one, `0` opens the chat.
pub struct Pc<'a, F: FnMut()>(pub F, pub &'a Hub);

impl<F: FnMut()> Desk for Pc<'_, F> {
    fn keep(&mut self) -> Option<Kept> {
        shell::keep()
    }
    fn put_back(&mut self, old: &Kept) {
        shell::put_back(old);
    }
    fn pasted(&mut self) -> String {
        shell::pasted()
    }
    fn copy(&mut self, s: &str) -> bool {
        shell::copy_quiet(s)
    }
    fn show(&mut self) {
        (self.0)()
    }
    fn wait(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn front(&mut self) -> (String, String) {
        week::front_window()
    }
    fn paste(&mut self) -> bool {
        shell::paste(self.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made up PC. Nothing here reaches the real clipboard, keys or windows.
    struct Fake {
        clip: String,
        old: Option<Kept>,
        fronts: Vec<&'static str>, // what each look finds, the last one stays
        exe: &'static str,
        copies_own: bool, // he copies something while it waits
        busy: bool,       // hands runs an order
        did: Vec<String>,
    }
    impl Desk for Fake {
        fn keep(&mut self) -> Option<Kept> {
            self.old.clone()
        }
        fn put_back(&mut self, old: &Kept) {
            assert_eq!(Some(old), self.old.as_ref(), "every format of it");
            self.clip = "old".into();
            self.did.push("back".into());
        }
        fn pasted(&mut self) -> String {
            self.clip.clone()
        }
        fn copy(&mut self, s: &str) -> bool {
            self.clip = s.into();
            true
        }
        fn show(&mut self) {
            self.did.push("show".into());
        }
        fn wait(&mut self, ms: u64) {
            if self.copies_own && ms == 300 {
                self.clip = "his own".into();
            }
        }
        fn front(&mut self) -> (String, String) {
            let t = if self.fronts.len() > 1 { self.fronts.remove(0) } else { self.fronts[0] };
            (self.exe.into(), t.into())
        }
        fn paste(&mut self) -> bool {
            if !self.busy {
                self.did.push(format!("paste {}", self.clip));
            }
            !self.busy
        }
    }
    fn pc(fronts: &[&'static str]) -> Fake {
        Fake { clip: "old".into(), old: Some(vec![("public.png".into(), vec![1, 2]), ("public.html".into(), vec![3])]), fronts: fronts.to_vec(), exe: "code.exe", copies_own: false, busy: false, did: vec![] }
    }
    const MENU: &str = "Menu - Site - Visual Studio Code";

    #[test]
    fn it_stands_in_the_right_chat_and_is_never_sent() {
        let mut d = pc(&["Other - Site - Visual Studio Code", MENU]);
        assert_eq!(put(&mut d, "go on\nplease", "Menu", &["Other".into()], false), Went::Pasted);
        assert_eq!(d.did, ["show", "paste go on\nplease", "back"], "one paste and never an Enter");
        assert_eq!(d.clip, "old", "his clipboard is back");
    }

    #[test]
    fn a_t3_chat_is_never_pasted_into() {
        let mut d = pc(&[MENU]);
        assert_eq!(put(&mut d, "go on", "Menu", &[], true), Went::Copied);
        assert_eq!((d.did.clone(), d.clip.as_str()), (vec!["show".to_string()], "go on"));
    }

    #[test]
    fn what_can_not_go_back_is_not_touched() {
        let mut d = Fake { old: None, ..pc(&[MENU]) };
        assert_eq!(put(&mut d, "go on", "Menu", &[], false), Went::Kept);
        assert_eq!((d.clip.as_str(), d.did.len()), ("old", 0));
    }

    #[test]
    fn not_sure_means_no_paste() {
        let stays = |mut d: Fake, chat: &str, others: &[String]| {
            assert_eq!(put(&mut d, "go on", chat, others, false), Went::Copied);
            assert_eq!(d.did, ["show"]);
            d.clip
        };
        assert_eq!(stays(pc(&["Other - Site - Visual Studio Code"]), "Menu", &[]), "go on");
        stays(pc(&[MENU, "Mail"]), "Menu", &[]); // he went elsewhere at the last moment
        stays(Fake { exe: "outlook.exe", ..pc(&[MENU]) }, "Menu", &[]);
        stays(pc(&[MENU]), "", &[]); // its name is not known
        stays(pc(&[MENU]), "Menu", &["Menu ".into()]); // two of the same name
        stays(pc(&[""]), "Menu", &[]);
        assert_eq!(stays(Fake { busy: true, ..pc(&[MENU]) }, "Menu", &[]), "go on");
        assert_eq!(stays(Fake { copies_own: true, ..pc(&[MENU]) }, "Menu", &[]), "his own");
    }

    #[test]
    fn knows_the_tab_of_a_chat() {
        let long = "Fix the menu on a phone and test it";
        assert!(shows("Fix the menu on a phone … - Site - Visual Studio Code", "Fix the menu on a phone  and test it"));
        assert!(shows("Fix - now - Site - Visual Studio Code", "Fix - now"));
        assert!(shows("Menu — Site", "Menu") && shows("Menu", "Menu"), "the way a Mac writes it");
        for w in ["Menus - Site", "menu.js - Site", "Fix the… - Site - Visual Studio Code", "… - Site", "Fix the menu on a tablet… - Site"] {
            assert!(!shows(w, "Menu") && !shows(w, long), "{w}");
        }
        // cut to the same letters, either could be it
        let front = ("code.exe".to_string(), "Fix the menu on a phone … - Site".to_string());
        assert!(sure(&front, long, &["Fix the menu".into()]));
        assert!(!sure(&front, long, &["Fix the menu on a phone at last".into()]));
    }
}
