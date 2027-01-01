//! Was that command a test run, and did it pass. A guess is never shown as passed.

const RUNNERS: [&[&str]; 14] = [
    &["cargo", "test"],
    &["cargo", "nextest"],
    &["pytest"],
    &["unittest"],
    &["npm", "test"],
    &["npm", "run", "test"],
    &["pnpm", "test"],
    &["yarn", "test"],
    &["vitest"],
    &["jest"],
    &["node", "--test"],
    &["go", "test"],
    &["dotnet", "test"],
    &["Invoke-Pester"],
];
// they only talk about tests
const TALK: [&str; 16] =
    ["git", "gh", "echo", "printf", "grep", "rg", "cat", "sed", "awk", "head", "tail", "ls", "find", "pip", "where", "which"];

/// The command without the texts it feeds to a program (`<<'END'`).
fn bare(cmd: &str) -> String {
    let (mut out, mut end) = (String::new(), None::<String>);
    for line in cmd.lines() {
        if let Some(e) = &end {
            if line.trim() == e {
                end = None;
            }
            continue;
        }
        if let Some((_, rest)) = line.split_once("<<") {
            let word: String = rest.trim_start_matches(['-', ' ', '\'', '"', '\\']).chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            end = (!word.is_empty() && !rest.starts_with('<')).then_some(word);
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn tests(part: &str) -> bool {
    let words: Vec<&str> = part.split_whitespace().map(|w| w.trim_matches(['"', '\'', '(', ')'])).collect();
    let first = words.iter().find(|w| !w.contains('=')).copied().unwrap_or("");
    let base = |w: &str| w.rsplit(['/', '\\']).next().unwrap_or("").trim_end_matches(".exe").to_string();
    if TALK.contains(&base(first).as_str()) || words.iter().any(|w| ["--no-run", "install", "add", "--version", "--help"].contains(w)) {
        return false;
    }
    let own = |w: &&str| {
        let b = base(w);
        b.ends_with(".py") && (b.starts_with("test_") || b.ends_with("_test.py") || b == "tests.py")
    };
    RUNNERS.iter().any(|r| words.windows(r.len()).any(|w| w.iter().zip(*r).all(|(a, b)| base(a) == *b)))
        || (base(first).starts_with("py") && words.iter().any(own))
}

/// None when no tests are run. Else whether its exit code is not that of the tests.
pub fn run(cmd: &str) -> Option<bool> {
    let text = bare(cmd).replace("2>&1", "").replace("&>", ">").replace("\\\n", " ");
    let parts: Vec<&str> = text.split(['\n', ';', '|', '&']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let at = parts.iter().rposition(|p| tests(p))?;
    Some(at + 1 < parts.len())
}

/// How many stand before the word, "3 failed".
fn count(out: &str, word: &str) -> usize {
    out.match_indices(word).filter_map(|(i, _)| out[..i].trim_end().rsplit(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok()).sum()
}

/// Passed, failed, or None when it does not say. `veiled` is what `run` gave.
pub fn passed(veiled: bool, error: bool, out: &str) -> Option<bool> {
    let good = count(out, " passed") > 0 || out.contains("test result: ok") || out.lines().any(|l| l.trim_end() == "OK" || l.starts_with("ok  \t"));
    let bad = count(out, " failed") > 0
        || ["FAILED", "could not compile", "--- FAIL", "Traceback (most recent call last)"].iter().any(|s| out.contains(s));
    match () {
        // stopped by hand or never allowed to start
        _ if error && !out.trim_start_matches("Error: ").starts_with("Exit code") => None,
        _ if bad => Some(false),
        _ if error => (!good).then_some(false), // passed, then something after it failed
        _ => (good || !veiled).then_some(true),
    }
}

#[cfg(test)]
mod tests_of_it {
    use super::*;

    #[test]
    fn knows_a_test_run_from_talk_about_one() {
        for c in [
            "cargo test",
            "cd C:/x && source env.sh && python -I ../slot.py cargo test",
            "RUST_LOG=1 cargo.exe test --release 2>&1",
            "python -m pytest -q",
            "python -I tests/test_menu.py",
            "npm run test",
            "& \"C:/bin/cargo.exe\" test",
        ] {
            assert_eq!(run(c), Some(false), "{c}");
        }
        for c in ["cargo test | tail -5", "cargo test; echo done", "pytest || true", "cargo test\nls", "cargo test && ls"] {
            assert_eq!(run(c), Some(true), "{c}");
        }
        for c in [
            "",
            "cargo build",
            "git commit -m 'cargo test passes'",
            "grep -rn pytest .",
            "pip install pytest",
            "cargo test --no-run",
            "cat > a.sh <<'E'\ncargo test\nE",
            "python - <<EOF\nrun('x')\ncargo test\nEOF\nls",
        ] {
            assert_eq!(run(c), None, "{c}");
        }
    }

    #[test]
    fn says_passed_only_with_proof() {
        assert_eq!(passed(false, false, ""), Some(true));
        assert_eq!(passed(true, false, "nothing to see"), None);
        assert_eq!(passed(true, false, "test result: ok. 9 passed; 0 failed"), Some(true));
        assert_eq!(passed(true, false, "9 passed; 2 failed"), Some(false));
        assert_eq!(passed(true, false, "error: could not compile `x`"), Some(false));
        assert_eq!(passed(false, true, "Exit code 101"), Some(false));
        assert_eq!(passed(true, true, "Exit code 1\n9 passed; 0 failed"), None);
        assert_eq!(passed(false, true, "The user doesn't want to proceed"), None);
        assert_eq!(passed(true, false, "0 passed, é failed"), None);
    }
}
