use std::ffi::OsString;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::clock;
use crate::fsx::{self, DirLockGuard, PRIVATE_FILE};
use crate::runtime::RuntimeContext;

const RECORD: &str = "holder";
const SHOWN_CHARS: usize = 80;
const CUT: &str = "...";
const SECRET_WORDS: [&str; 7] = [
    "token",
    "secret",
    "passw",
    "key",
    "auth",
    "credential",
    "cookie",
];

#[derive(Debug, Serialize, Deserialize)]
struct Holder {
    worker: Option<String>,
    work: String,
    since: String,
}

pub(super) fn record(lock: &DirLockGuard, ctx: &RuntimeContext, work: &str) -> Result<()> {
    let holder = Holder {
        worker: ctx.worker.as_ref().and_then(|worker| worker.role.clone()),
        work: work.to_string(),
        since: clock::now_stamp(),
    };
    let raw = serde_json::to_vec(&holder)?;
    fsx::write_atomic(&lock.path().join(RECORD), &raw, PRIVATE_FILE)?;
    Ok(())
}

pub(super) fn describe(lock: &Path, pid: u32) -> String {
    recorded(lock).map_or(format!("pid {pid}"), |holder| holder.describe(pid))
}

fn recorded(lock: &Path) -> Option<Holder> {
    let raw = fsx::read_regular_bounded(&lock.join(RECORD)).ok()??;
    serde_json::from_str(&raw).ok()
}

impl Holder {
    fn describe(&self, pid: u32) -> String {
        let worker = self.worker.as_ref().map(|worker| format!(" ({worker})"));
        let held = clock::parse(&self.since).map(|since| {
            let secs = (clock::now() - since).num_seconds().max(0);
            format!(" for {secs} s")
        });
        format!(
            "pid {pid}{}{}: {}",
            worker.unwrap_or_default(),
            held.unwrap_or_default(),
            self.work
        )
    }
}

pub fn shown_command(argv: &[OsString]) -> String {
    let mut arguments = Vec::new();
    let mut is_after_secret_option = false;
    for argument in argv {
        let argument = argument.to_string_lossy();
        let is_secret = is_after_secret_option && !argument.starts_with("--");
        is_after_secret_option = !is_secret && ends_in_secret_option(&argument);
        arguments.push(if is_secret {
            CUT.to_string()
        } else {
            without_hidden_value(&argument)
        });
    }
    let one_line = arguments
        .join(" ")
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    shortened(one_line)
}

fn without_hidden_value(argument: &str) -> String {
    let before_value = argument.char_indices().find(|&(at, c)| {
        let name = &argument[..at];
        (c == '=' && ends_in_variable_name(name))
            || ((c == '=' || c.is_whitespace()) && ends_in_secret_option(name))
    });
    match before_value {
        Some((at, separator)) => format!("{}{separator}{CUT}", &argument[..at]),
        None => argument.to_string(),
    }
}

fn ends_in_secret_option(text: &str) -> bool {
    let word = text.rsplit(char::is_whitespace).next().unwrap_or(text);
    let name = word.to_ascii_lowercase();
    name.starts_with('-')
        && !name.contains('=')
        && SECRET_WORDS.iter().any(|secret| name.contains(secret))
}

fn ends_in_variable_name(text: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let word = text.rsplit(char::is_whitespace).next().unwrap_or(text);
    let is_long_option = word
        .strip_prefix("--")
        .is_some_and(|option| option.chars().all(|c| is_name(c) || c == '-'));
    text.trim_end_matches('+').ends_with(is_name) && !is_long_option
}

fn shortened(text: String) -> String {
    if text.chars().count() <= SHOWN_CHARS {
        return text;
    }
    let kept: String = text.chars().take(SHOWN_CHARS - CUT.len()).collect();
    kept + CUT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(argv: &[&str]) -> String {
        let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
        shown_command(&argv)
    }

    #[test]
    fn a_shown_command_has_no_value_of_an_environment_variable() {
        let cases: [(&[&str], &str); 6] = [
            (
                &["env", "PATH=/a:/b", "TOKEN=x y", "node", "--test"],
                "env PATH=... TOKEN=... node --test",
            ),
            (
                &["sh", "-c", "cd /w; TOKEN='x y' node a.js"],
                "sh -c cd /w; TOKEN=...",
            ),
            (&["sh", "-c", "TOKEN+=x node"], "sh -c TOKEN+=..."),
            (
                &["docker", "-eTOKEN=x", "--env=TOKEN=x"],
                "docker -eTOKEN=... --env=TOKEN=...",
            ),
            (
                &["chrome", "--screenshot=a.png", "--window-size=1,2"],
                "chrome --screenshot=a.png --window-size=1,2",
            ),
            (&["test", "=", "x"], "test = x"),
        ];
        for (argv, expected) in cases {
            assert_eq!(shown(argv), expected);
        }
    }

    #[test]
    fn a_shown_command_has_no_value_of_an_option_that_names_a_secret() {
        let cases: [(&[&str], &str); 7] = [
            (&["node", "--token=abc", "a.js"], "node --token=... a.js"),
            (&["node", "--token", "abc", "a.js"], "node --token ... a.js"),
            (
                &["node", "--API-Key", "a b", "--db-password=x"],
                "node --API-Key ... --db-password=...",
            ),
            (&["tool", "-secret", "abc"], "tool -secret ..."),
            (
                &["sh", "-c", "node a.js --port 1 --token abc"],
                "sh -c node a.js --port 1 --token ...",
            ),
            (
                &["chrome", "--use-mock-keychain", "--token", "abc"],
                "chrome --use-mock-keychain --token ...",
            ),
            (&["node", "a.js", "--token"], "node a.js --token"),
        ];
        for (argv, expected) in cases {
            assert_eq!(shown(argv), expected);
        }
    }

    #[test]
    fn a_shown_command_is_1_line_of_at_most_80_characters() {
        let line = shown(&["sh", "-c", "echo\n\ta\u{1b}[31m\r", &"é".repeat(90)]);
        assert!(line.starts_with("sh -c echo a [31m éé"), "{line}");
        assert!(line.ends_with("é..."), "{line}");
        assert_eq!(line.chars().count(), 80);

        let exact = "x".repeat(80);
        assert_eq!(shown(&[&exact]), exact);
    }
}
