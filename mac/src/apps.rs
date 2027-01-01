//! The two places a chat can live, VS Code and T3 Code, and the links into them. All
//! pure, the caller reads the files and opens the link.

/// Only brings T3 to the front.
pub const T3_FRONT: &str = "t3code://app/";

pub fn name(t3: bool) -> &'static str {
    if t3 { "T3" } else { "VS Code" }
}

/// One part of a T3 link, so a slash is encoded too.
fn part(s: &str) -> String {
    crate::shell::quote(s).replace('/', "%2F")
}

/// The chat in the app it came from. `thread` is None for a VS Code chat, else the T3
/// thread, empty when the hook did not say. Without it or the environment T3 only
/// comes to the front.
pub fn chat(id: &str, thread: Option<&str>, environment: &str) -> String {
    let environment = environment.trim();
    match thread {
        None => format!("vscode://anthropic.claude-code/open?session={}", crate::shell::quote(id)),
        Some(t) if t.is_empty() || environment.is_empty() => T3_FRONT.into(),
        Some(t) => format!("t3code://threads/{}/{}", part(environment), part(t)),
    }
}

/// A new chat with the text in its box. T3 picks the project by the GitHub name of the
/// Brain folder, without it the chat opens in the project he used last.
pub fn new_chat(t3: bool, prompt: &str) -> String {
    if t3 {
        let repo = crate::mine::T3_REPO.trim();
        let repo = if repo.is_empty() { String::new() } else { format!("&repo={}", part(repo)) };
        format!("t3code://new?prompt={}{repo}", part(prompt))
    } else {
        format!("vscode://anthropic.claude-code/open?prompt={}", crate::shell::quote(prompt))
    }
}

/// Is this program T3's window, "T3 Code (Beta).exe".
pub fn is_t3(exe: &str) -> bool {
    exe.to_lowercase().starts_with("t3 code")
}

/// Whether he is in T3. The notch itself in front, he types in it, changes nothing.
pub fn in_t3(front: &str, before: bool) -> bool {
    if matches!(front, "notch-rs.exe" | "notch.exe") { before } else { is_t3(front) }
}

/// VS Code or T3, where he talks to Claude.
pub fn is_editor(exe: &str) -> bool {
    exe.eq_ignore_ascii_case("code.exe") || is_t3(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vs_code_links_are_as_they_were() {
        assert_eq!(chat("ab-12", None, "env"), "vscode://anthropic.claude-code/open?session=ab-12");
        assert_eq!(new_chat(false, "a b/c"), "vscode://anthropic.claude-code/open?prompt=a%20b/c");
    }

    #[test]
    fn a_t3_chat_opens_its_thread_or_t3() {
        assert_eq!(chat("s", Some("mcp:743b"), " env-1\r\n"), "t3code://threads/env-1/mcp%3A743b");
        assert_eq!(chat("s", Some("a/b"), "e:v"), "t3code://threads/e%3Av/a%2Fb");
        assert_eq!(chat("s", Some(""), "env-1"), T3_FRONT);
        assert_eq!(chat("s", Some("mcp:743b"), "  \n"), T3_FRONT);
    }

    #[test]
    fn a_new_t3_chat_opens_in_its_folder_with_its_text_whole() {
        assert_eq!(new_chat(true, "/start ai\nDo it & stop"), "t3code://new?prompt=%2Fstart%20ai%0ADo%20it%20%26%20stop&repo=me%2Fmy-files");
    }

    #[test]
    fn knows_the_program_of_each() {
        assert!(is_t3("T3 Code (Beta).exe") && is_t3("t3 code.exe") && !is_t3("code.exe") && !is_t3("t3.exe"));
        assert!(in_t3("t3 code (beta).exe", false) && !in_t3("code.exe", true) && !in_t3("", true));
        assert!(in_t3("notch-rs.exe", true) && !in_t3("notch-rs.exe", false), "typing in the notch");
        assert!(is_editor("Code.exe") && is_editor("t3 code (beta).exe") && !is_editor("chrome.exe") && !is_editor(""));
    }
}
