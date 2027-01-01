//! What is different on every computer, from capture_config.json. Two Claude logins at
//! most, the speakers and headphones on the song card, the mouse, and the GitHub name of
//! the Brain folder. Read once at the start, a part that is missing is simply left out.
use serde_json::Value;
use std::path::PathBuf;
use std::sync::LazyLock;

type Pairs = &'static [(&'static str, &'static str)];

/// The name on the card and the folder of its login in the home folder, the main one first.
pub static ACCOUNTS: LazyLock<Pairs> = LazyLock::new(|| {
    let all = pairs(&RAW, "accounts", "folder");
    if all.is_empty() { &[("Main", ".claude")] } else { &all[..all.len().min(2)] }
});
/// Name on the notch, and how the Windows name starts.
pub static OUTPUTS: LazyLock<Pairs> = LazyLock::new(|| pairs(&RAW, "outputs", "windows"));
/// How the Windows name of the mouse starts, for its battery. Blank is no mouse.
pub static MOUSE: LazyLock<&'static str> = LazyLock::new(|| word(&RAW, "mouse"));
/// "name/folder" on GitHub. T3 picks the project by it. Blank, and T3 opens the chat where it was last.
pub static T3_REPO: LazyLock<&'static str> = LazyLock::new(|| word(&RAW, "t3_repo"));
/// Dates are written as 2027-01-31, else as "due Sun Jan 31".
pub fn iso(raw: &Value) -> bool {
    raw["dates"] == "iso"
}

static RAW: LazyLock<Value> = LazyLock::new(raw);

#[cfg(not(test))]
fn raw() -> Value {
    let own = std::env::var_os("NOTCH_CAPTURE_CONFIG").map_or_else(|| crate::app_dir().join("capture_config.json"), PathBuf::from);
    crate::data::files::json(&own).unwrap_or_default()
}

#[cfg(test)]
fn raw() -> Value {
    let _: Option<PathBuf> = None;
    serde_json::json!({
        "accounts": [{"name": "Main", "folder": ".claude"}, {"name": "Second", "folder": ".claude-2"}],
        "outputs": [
            {"name": "Laptop", "windows": "Speaker (Realtek"},
            {"name": "AirPods", "windows": "Headphones (My AirPods)"},
            {"name": "Sony", "windows": "Speakers (SRS-XB100)"},
            {"name": "Boombox", "windows": "Headphones (Boombox 3)"},
        ],
        "mouse": "MX Master",
        "t3_repo": "me/my-files",
    })
}

fn word(raw: &Value, key: &str) -> &'static str {
    raw[key].as_str().unwrap_or("").trim().to_string().leak()
}

/// At most four, more do not fit next to each other.
fn pairs(raw: &Value, key: &str, second: &str) -> Pairs {
    let all = raw[key].as_array().into_iter().flatten().map(|v| (word(v, "name"), word(v, second)));
    all.filter(|(a, b)| !a.is_empty() && !b.is_empty()).take(4).collect::<Vec<_>>().leak()
}

/// The picture of an output. 0 laptop, 1 earbuds, 2 speaker, 3 boombox.
pub fn picture(name: &str, windows: &str) -> usize {
    let low = format!("{name} {windows}").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| low.contains(w));
    if has(&["boombox"]) {
        3
    } else if has(&["headphone", "headset", "airpod", "buds"]) {
        1
    } else if has(&["realtek", "laptop", "built-in"]) {
        0
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_missing_or_broken_part_is_left_out() {
        let v = json!({"outputs": [{"name": "A", "windows": ""}, 3, {"name": " B ", "windows": "x"}], "mouse": 4});
        assert_eq!(pairs(&v, "outputs", "windows"), [("B", "x")]);
        assert_eq!((pairs(&Value::Null, "outputs", "windows").len(), word(&v, "mouse")), (0, ""));
    }

    #[test]
    fn the_picture_fits_the_name() {
        let of = |(a, b): &(&str, &str)| picture(a, b);
        assert_eq!(OUTPUTS.iter().map(of).collect::<Vec<_>>(), [0, 1, 2, 3]);
    }
}
