use std::path::Path;
use std::process::Command;

fn help(path: &[&str]) -> Option<String> {
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_horch"))
        .arg("help")
        .args(path)
        .current_dir(home.path())
        .env_clear()
        .env("HOME", home.path())
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap())
}

fn exists(words: &[&str]) -> bool {
    let Some(parent) = help(&words[..1]) else {
        return false;
    };
    let takes_value = parent.contains("\nArguments:") || !parent.contains("\nCommands:");
    words.len() == 1 || takes_value || help(words).is_some()
}

fn is_word(token: &str) -> bool {
    token.starts_with(|c: char| c.is_ascii_lowercase())
        && token.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

fn command_words(after_horch: &str) -> Vec<&str> {
    after_horch
        .split_whitespace()
        .map(|t| t.trim_end_matches(['.', ',', ':', ';', ')', '"']))
        .take(2)
        .take_while(|t| is_word(t))
        .collect()
}

fn commands(text: &str) -> Vec<(usize, Vec<&str>)> {
    let mut found = Vec::new();
    let mut line = 1;
    for (index, segment) in text.split('`').enumerate() {
        if index % 2 == 1 {
            for (at, name) in segment.match_indices("horch") {
                let before = &segment[..at];
                let after = &segment[at + name.len()..];
                let starts = before.is_empty() || before.ends_with([' ', '\n', '(', '"']);
                let words = command_words(after);
                if starts && after.starts_with([' ', '\n']) && !words.is_empty() {
                    found.push((line + before.matches('\n').count(), words));
                }
            }
        }
        line += segment.matches('\n').count();
    }
    found
}

fn misses(file: &str, text: &str) -> Vec<String> {
    commands(text)
        .into_iter()
        .filter(|(_, words)| !exists(words))
        .map(|(line, words)| format!("{file}:{line}: horch {}", words.join(" ")))
        .collect()
}

#[test]
fn each_command_in_a_base_briefing_exists() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates/_base");
    let mut checked = 0;
    let mut missed = Vec::new();
    for item in std::fs::read_dir(base).unwrap() {
        let path = item.unwrap().path();
        let file = format!(
            "teammates/_base/{}",
            path.file_name().unwrap().to_string_lossy()
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text.matches('`').count() % 2,
            0,
            "{file}: unpaired backtick"
        );
        checked += commands(&text).len();
        missed.extend(misses(&file, &text));
    }
    assert!(checked > 0, "no command found in teammates/_base");
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

#[test]
fn a_command_the_binary_does_not_have_is_a_miss_with_its_line() {
    let text = "Run `horch ledger done`.\nThen `horch ask`, `horch ledger result` and\n\
                ```\nhorch tell orchestrator \"x\"\nhorch result\n```\n";
    assert_eq!(
        misses("f.md", text),
        [
            "f.md:2: horch ask",
            "f.md:2: horch ledger result",
            "f.md:5: horch result",
        ]
    );
}
