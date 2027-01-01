//! The mic mute key and the voice control key from capture_config.json. Port of the key rules in
//! notch/micmute.py and notch/capture/hotkey.py.
use serde_json::Value;

const RESERVED: [&str; 2] = ["ctrl+alt+y", "ctrl+alt+n"]; // allow and deny a Claude ask

/// Ctrl+Alt+Y and Ctrl+Alt+N for a permission card. Windows may refuse one, hands takes Y
/// for a blink to see who has it, so a refused key is tried again.
#[derive(Default)]
pub struct Answers {
    ours: [bool; 2],
    again: f64, // when to try next, 0 when nothing was refused
}

impl Answers {
    /// `card` is a permission card on show. `quiet` is while a press may be meant for hands,
    /// then it answers nothing. The keys stay ours all the same, hands sees that and takes
    /// only a click, and what we have we keep until a late press can no longer come.
    /// `ask` gets the key 0 or 1 and true to take it, false to give it back.
    pub fn set(&mut self, card: bool, quiet: bool, now: f64, mut ask: impl FnMut(usize, bool) -> bool) {
        let early = now < self.again;
        if !card {
            self.again = 0.0;
        }
        for i in 0..2 {
            if self.ours[i] && !card && !quiet {
                ask(i, false);
                self.ours[i] = false;
            } else if card && !self.ours[i] && !early {
                self.ours[i] = ask(i, true);
                if !self.ours[i] {
                    self.again = now + 0.05;
                }
            }
        }
    }
}

/// Modifier bits and key code the way RegisterHotKey wants them.
pub fn parse(combo: &str) -> Option<(u32, u32)> {
    let (mut mods, mut key) = (0, None);
    for part in combo.to_lowercase().replace(' ', "").split('+') {
        match part {
            "alt" => mods |= 1,
            "ctrl" => mods |= 2,
            "shift" => mods |= 4,
            "win" => mods |= 8,
            "space" => key = Some(0x20),
            "enter" => key = Some(0x0D),
            "tab" => key = Some(0x09),
            p if p.chars().count() == 1 => key = p.to_uppercase().chars().next().map(|c| c as u32),
            _ => {}
        }
    }
    key.map(|k| (mods, k))
}

/// The key for the capture card, Alt+Space unless he set another one.
pub fn capture(cfg: &Value) -> Option<(u32, u32)> {
    parse(cfg.get("hotkey").and_then(Value::as_str).unwrap_or("alt+space")).filter(|k| k.0 != 0)
}

/// The mic mute key, None when it is off, broken or taken by another notch key.
pub fn mic(cfg: &Value) -> Option<(u32, u32)> {
    chosen(cfg, "mic_mute_hotkey", "ctrl+alt+m")
}

/// The keys to talk to hands, one alone and a combo for a keyboard without it. Never with Win,
/// that is dictation.
pub fn hands(cfg: &Value) -> Vec<(u32, u32)> {
    let one = cfg.get("hands_key").map_or("num*", |v| v.as_str().unwrap_or("off"));
    let combo = chosen(cfg, "hands_hotkey", "ctrl+alt+h").filter(|k| k.0 & 8 == 0 && mic(cfg) != Some(*k));
    alone(one).map(|k| (0, k)).into_iter().chain(combo).collect()
}

/// A key that may be taken on its own, he can do without it.
fn alone(name: &str) -> Option<u32> {
    Some(match name.to_lowercase().replace(' ', "").as_str() {
        "num*" => 0x6A,
        "num+" => 0x6B,
        "num-" => 0x6D,
        "num/" => 0x6F,
        "pause" => 0x13,
        "insert" => 0x2D,
        "scrolllock" => 0x91,
        f => 0x6F + f.strip_prefix('f')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n))?,
    })
}

fn chosen(cfg: &Value, name: &str, or: &str) -> Option<(u32, u32)> {
    let text = |k: &str, or: &str| match cfg.get(k) {
        None => or.to_string(),
        Some(v) => v.as_str().unwrap_or("off").trim().to_lowercase(),
    };
    let mine = text(name, or);
    if ["", "off", "none", "false"].contains(&mine.as_str()) {
        return None;
    }
    let mine = parse(&mine).filter(|k| k.0 != 0)?; // a bare letter would type nothing anywhere else
    let capture = text("hotkey", "alt+space");
    let taken = RESERVED.iter().chain([&capture.as_str()]).any(|k| parse(k) == Some(mine));
    (!taken).then_some(mine)
}

/// Its name to show him, ctrl+alt+m is Ctrl+Alt+M.
pub fn mic_name(cfg: &Value) -> Option<String> {
    mic(cfg)?;
    let combo = cfg.get("mic_mute_hotkey").and_then(Value::as_str).unwrap_or("ctrl+alt+m").replace(' ', "").to_lowercase();
    let big = |p: &str| {
        let mut rest = p.chars();
        rest.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + rest.as_str())
    };
    Some(combo.split('+').map(big).collect::<Vec<_>>().join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CTRL_ALT_M: Option<(u32, u32)> = Some((3, 'M' as u32));

    #[test]
    fn a_refused_answer_key_is_tried_again() {
        let (mut a, mut said) = (Answers::default(), vec![]);
        let mut at = |card, now, free: bool| {
            a.set(card, false, now, |i, take| {
                said.push((i, take));
                free || i == 1
            });
            std::mem::take(&mut said)
        };
        assert_eq!(at(false, 1.0, true), []); // nothing to give back
        assert_eq!(at(true, 1.0, false), [(0, true), (1, true)]); // hands looks at Y just now
        assert_eq!(at(true, 1.01, true), []); // not at every frame
        assert_eq!(at(true, 1.06, true), [(0, true)]);
        assert_eq!(at(true, 9.0, true), []);
        assert_eq!(at(false, 9.1, true), [(0, false), (1, false)]);
        assert_eq!(at(true, 9.2, false), [(0, true), (1, true)]);
        assert_eq!(at(false, 9.3, true), [(1, false)]); // only what we have
        assert_eq!(at(true, 9.4, true), [(0, true), (1, true)]); // a new card waits for nothing
    }

    #[test]
    fn during_an_order_the_answer_keys_stay_with_the_card() {
        let (mut a, mut said) = (Answers::default(), vec![]);
        let mut at = |card, quiet, now| {
            a.set(card, quiet, now, |i, take| {
                said.push((i, take));
                true
            });
            std::mem::take(&mut said)
        };
        let (take, back) = ([(0, true), (1, true)], [(0, false), (1, false)]);
        assert_eq!(at(false, true, 1.0), []); // no card, the keys are free for hands
        assert_eq!(at(true, true, 2.0), take); // a card comes up in the middle of an order
        assert_eq!(at(false, true, 3.0), []); // it went, a late press must still land nowhere
        assert_eq!(at(false, false, 4.0), back);
        assert_eq!(at(true, false, 5.0), take);
        assert_eq!(at(true, true, 6.0), []); // an order starts, they stay
        assert_eq!(at(true, false, 7.0), []);
        assert_eq!(at(false, false, 8.0), back);
    }

    #[test]
    fn default_and_custom() {
        assert_eq!(mic(&json!({})), CTRL_ALT_M);
        assert_eq!(mic(&json!({"mic_mute_hotkey": "Ctrl + Shift + K"})), Some((6, 'K' as u32)));
        assert_eq!(mic(&json!("not a dict")), CTRL_ALT_M);
        assert_eq!(mic_name(&json!({})).unwrap(), "Ctrl+Alt+M");
        assert_eq!(mic_name(&json!({"mic_mute_hotkey": "off"})), None);
    }

    #[test]
    fn the_hands_key_is_its_own() {
        let with = |k: &str| hands(&json!({"hands_hotkey": k, "hands_key": "off"})).pop();
        assert_eq!(hands(&json!({})), [(0, 0x6A), (3, 'H' as u32)]);
        let one = |k: &str| hands(&json!({"hands_hotkey": "off", "hands_key": k}));
        assert_eq!(one("Num *"), [(0, 0x6A)]);
        assert_eq!(one("F9"), [(0, 0x78)]);
        for no in ["off", "", "h", "f", "f0", "f25", "esc", "ctrl+f9"] {
            assert_eq!(one(no), [], "{no}");
        }
        assert_eq!(with("Ctrl + Shift + K"), Some((6, 'K' as u32)));
        for no in ["off", "", "h", "ctrl+alt", "ctrl+win+h", "ctrl+alt+y", "alt+ctrl+n", "alt+space", "ctrl+alt+m"] {
            assert_eq!(with(no), None, "{no}");
        }
        assert_eq!(hands(&json!({"mic_mute_hotkey": "ctrl+alt+h"})), [(0, 0x6A)]);
    }

    #[test]
    fn off_and_broken() {
        for off in [json!(""), json!("off"), json!("None"), json!(null), json!(false), json!("ctrl+alt"), json!("m")] {
            assert_eq!(mic(&json!({"mic_mute_hotkey": off})), None, "{off}");
        }
    }

    #[test]
    fn clashes_with_notch_keys() {
        let with = |mic_key: &str, capture: &str| mic(&json!({"mic_mute_hotkey": mic_key, "hotkey": capture}));
        assert_eq!(with("alt+space", "alt+space"), None);
        assert_eq!(with("ctrl+alt+m", "alt+m+ctrl"), None);
        assert_eq!(with("ctrl+alt+y", "alt+space"), None);
        assert_eq!(with("alt+ctrl+n", "alt+space"), None);
        assert_eq!(with("ctrl+alt+m", "alt+space"), CTRL_ALT_M);
    }
}
