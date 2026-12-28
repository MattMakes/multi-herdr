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
    let arguments: Vec<String> = argv
        .iter()
        .map(|argument| without_assigned_value(&argument.to_string_lossy()))
        .collect();
    let one_line = arguments
        .join(" ")
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    shortened(one_line)
}

fn without_assigned_value(argument: &str) -> String {
    let assigned = argument
        .match_indices('=')
        .find(|(at, _)| ends_in_variable_name(&argument[..*at]));
    match assigned {
        Some((at, _)) => format!("{}={CUT}", &argument[..at]),
        None => argument.to_string(),
    }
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
    fn a_shown_command_is_1_line_of_at_most_80_characters() {
        let line = shown(&["sh", "-c", "echo\n\ta\u{1b}[31m\r", &"é".repeat(90)]);
        assert!(line.starts_with("sh -c echo a [31m éé"), "{line}");
        assert!(line.ends_with("é..."), "{line}");
        assert_eq!(line.chars().count(), 80);

        let exact = "x".repeat(80);
        assert_eq!(shown(&[&exact]), exact);
    }
}
