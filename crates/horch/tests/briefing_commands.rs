use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

const PROSE: [&str; 12] = [
    "allows", "command", "line", "marks", "only", "refuses", "respawns", "sends", "tells", "types",
    "watches", "yourself",
];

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

fn takes_value(path: &[&str]) -> bool {
    help(path).is_none_or(|h| h.contains("\nArguments:") || !h.contains("\nCommands:"))
}

fn exists(words: &[&str]) -> bool {
    help(&words[..1]).is_some()
        && (1..words.len()).all(|at| {
            takes_value(&words[..at]) || PROSE.contains(&words[at]) || help(&words[..=at]).is_some()
        })
}

fn is_word(token: &str) -> bool {
    token.starts_with(|c: char| c.is_ascii_lowercase())
        && token.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

fn command_words(after_horch: &str) -> Vec<&str> {
    after_horch
        .split_whitespace()
        .map(|t| t.trim_end_matches(['.', ',', ':', ';', ')', '"']))
        .take(3)
        .take_while(|t| is_word(t))
        .collect()
}

type Found<'a> = BTreeSet<(usize, Vec<&'a str>)>;

fn backtick_commands(text: &str) -> Found<'_> {
    let mut found = Found::new();
    let mut line = 1;
    for (index, segment) in text.split('`').enumerate() {
        if index % 2 == 1 {
            for (at, name) in segment.match_indices("horch") {
                let before = &segment[..at];
                let after = &segment[at + name.len()..];
                let starts = before.is_empty() || before.ends_with([' ', '\n', '(', '"']);
                let words = command_words(after);
                if starts && after.starts_with([' ', '\n']) && !words.is_empty() {
                    found.insert((line + before.matches('\n').count(), words));
                }
            }
        }
        line += segment.matches('\n').count();
    }
    found
}

fn command_line(line: &str) -> Option<Vec<&str>> {
    let line = line.trim_start();
    let line = line.strip_prefix("- ").unwrap_or(line);
    let words = command_words(line.strip_prefix("horch ")?);
    let prose = words.first().is_none_or(|w| PROSE.contains(w));
    (!prose).then_some(words)
}

fn commands(text: &str) -> Found<'_> {
    let mut found = backtick_commands(text);
    for (index, line) in text.lines().enumerate() {
        found.extend(command_line(line).map(|words| (index + 1, words)));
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
fn no_prose_word_is_a_command() {
    let hidden: Vec<&str> = PROSE.into_iter().filter(|w| exists(&[w])).collect();
    assert!(hidden.is_empty(), "{hidden:?}");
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

#[test]
fn a_command_line_without_backticks_and_a_third_word_are_checked() {
    let text = "- horch ledger claim - take your task.\n\
                - horch ledger worktree wrong <name>\n  horch ledgr status\n\
                horch watches your context size.\n  horch ledger run nwe <slug>\n";
    assert_eq!(
        misses("f.md", text),
        [
            "f.md:2: horch ledger worktree wrong",
            "f.md:3: horch ledgr status",
            "f.md:5: horch ledger run nwe",
        ]
    );
}
