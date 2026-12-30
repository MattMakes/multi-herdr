use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::Ordering;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::{Claim, Executor, Identity, LedgerExecutor, Reply, Request, MAX_REQUEST};
use crate::fsx;
use crate::messaging::private;
use crate::taskledger::git::Stop;

pub const MAX_FILE: usize = 1024 * 1024;

const MAX_FILES: usize = 4;

const EXTENSIONS: &[&str] = &["md", "txt", "log", "json"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SentFile {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Copy)]
enum Slot {
    Closed,
    Argument,
    Option(&'static str),
}

struct PaneCommand {
    words: &'static [&'static str],
    options: &'static [&'static str],
    files: Slot,
}

const fn plain(words: &'static [&'static str], options: &'static [&'static str]) -> PaneCommand {
    PaneCommand {
        words,
        options,
        files: Slot::Closed,
    }
}

const SPAWN: &[&str] = &["spawn"];

const COMMANDS: &[PaneCommand] = &[
    plain(SPAWN, &["--exact"]),
    plain(&["tell"], &["--answers"]),
    plain(&["note"], &["--fact"]),
    plain(&["inbox"], &["--roles", "--peek"]),
    plain(&["done"], &["--unlanded"]),
    plain(
        &["context"],
        &[
            "--over",
            "--windows",
            "--json",
            "--all-workspaces",
            "--live",
            "--role",
        ],
    ),
    plain(&["skills", "read"], &["--files", "--raw"]),
    plain(&["skills", "search"], &["--persona", "--limit", "--json"]),
    plain(&["skills", "path"], &["--script"]),
    plain(&["ledger", "claim"], &["--json"]),
    plain(&["ledger", "progress"], &[]),
    plain(&["ledger", "step"], &["--status", "--note", "--json"]),
    plain(&["ledger", "status"], &["--run", "--json"]),
    plain(&["ledger", "show"], &["--run", "--json"]),
    plain(&["ledger", "steps"], &["--run", "--json"]),
    plain(&["ledger", "events"], &["--run", "--json"]),
    PaneCommand {
        words: &["ledger", "debug"],
        options: &["--own", "--blocks-me"],
        files: Slot::Option("--evidence"),
    },
    PaneCommand {
        words: &["ledger", "pr-note"],
        options: &["--no-section"],
        files: Slot::Argument,
    },
    plain(&["ledger", "finish"], &["--rereview"]),
    PaneCommand {
        words: &["ledger", "done"],
        options: &["--unlanded"],
        files: Slot::Option("--output"),
    },
    PaneCommand {
        words: &["ledger", "handoff"],
        options: &[],
        files: Slot::Argument,
    },
];

fn command_of(args: &[String]) -> Option<&'static PaneCommand> {
    COMMANDS.iter().find(|command| {
        args.len() >= command.words.len() && command.words.iter().zip(args).all(|(w, a)| w == a)
    })
}

pub fn runs_in_the_parent(args: &[String]) -> bool {
    command_of(args).is_some()
}

fn option_name(word: &str) -> Option<&str> {
    let name = word.split('=').next().unwrap_or(word);
    let letters = name.strip_prefix("--")?;
    let is_name = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    (!letters.is_empty() && letters.bytes().all(is_name)).then_some(name)
}

pub(super) fn check(args: &[String], files: &[SentFile]) -> Result<()> {
    if args.iter().any(|word| word.contains('\0')) {
        bail!("an argument has a NUL");
    }
    if args.iter().map(String::len).sum::<usize>() > MAX_REQUEST {
        bail!("the command is over {MAX_REQUEST} bytes; put long text in a file");
    }
    let Some(command) = command_of(args) else {
        let named: Vec<&str> = args.iter().take(2).map(String::as_str).collect();
        bail!(
            "the parent of this pane does not run horch {}",
            named.join(" ")
        );
    };
    let name = command.words.join(" ");
    let rest = &args[command.words.len()..];
    let refused = rest
        .iter()
        .filter_map(|word| option_name(word))
        .find(|option| !command.options.contains(option));
    if let Some(option) = refused {
        bail!("horch {name} takes no {option} in this pane");
    }
    check_files(command, &name, rest, files)
}

fn check_files(
    command: &PaneCommand,
    name: &str,
    rest: &[String],
    files: &[SentFile],
) -> Result<()> {
    let most = match command.files {
        Slot::Closed => 0,
        Slot::Argument => 1,
        Slot::Option(_) => MAX_FILES,
    };
    if files.len() > most {
        bail!("horch {name} takes at most {most} files in this pane");
    }
    let names_a_path = rest.iter().any(|word| option_name(word).is_none());
    if matches!(command.files, Slot::Argument) && names_a_path {
        bail!("horch {name} takes the text of a file from this pane, and not a path");
    }
    if let Some(file) = files.iter().find(|file| file.text.len() > MAX_FILE) {
        bail!("the file {:?} is over {MAX_FILE} bytes", file.name);
    }
    Ok(())
}

type Run = dyn Fn(&[String], &Stop) -> Result<Output> + Send + Sync;

pub struct Commands {
    pub files: PathBuf,
    pub may_spawn: bool,
    pub run: Box<Run>,
}

struct Written(PathBuf);

impl Drop for Written {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file_name(at: usize, sent: &SentFile) -> String {
    let extension = Path::new(&sent.name).extension().and_then(|e| e.to_str());
    let known = EXTENSIONS.iter().find(|known| Some(**known) == extension);
    format!("file-{}.{}", at + 1, known.unwrap_or(&"txt"))
}

impl Commands {
    pub(super) fn run(&self, args: &[String], files: &[SentFile], stop: &Stop) -> Result<Reply> {
        let command = command_of(args).context("no command")?;
        if command.words == SPAWN && !self.may_spawn {
            bail!("the teammate of this pane has no spawn_only list, so it starts no worker");
        }
        let written = Written(self.files.clone());
        let mut args = args.to_vec();
        for (at, sent) in files.iter().enumerate() {
            let path = self.write(at, sent)?;
            if let Slot::Option(option) = command.files {
                args.insert(command.words.len() + at, format!("{option}={path}"));
            } else {
                args.push(path);
            }
        }
        let ran = (self.run)(&args, stop);
        let may_go_on_after_the_pane = ran.is_err() && stop.load(Ordering::SeqCst);
        if may_go_on_after_the_pane {
            std::mem::forget(written);
        } else {
            drop(written);
        }
        let out = ran?;
        Ok(Reply {
            code: Some(out.status.code().unwrap_or(1)),
            stdout: Some(String::from_utf8_lossy(&out.stdout).into_owned()),
            stderr: Some(String::from_utf8_lossy(&out.stderr).into_owned()),
            ..Reply::done()
        })
    }

    fn write(&self, at: usize, sent: &SentFile) -> Result<String> {
        private::ensure_dir(&self.files)?;
        let path = self.files.join(file_name(at, sent));
        fsx::write_atomic(&path, sent.text.as_bytes(), fsx::PRIVATE_FILE)?;
        let path = path.to_str().context("the file folder is not UTF-8")?;
        Ok(path.to_string())
    }
}

fn is_a_step_of_finish(request: &Request) -> bool {
    matches!(
        request,
        Request::LandRebase {}
            | Request::LandAdvance { .. }
            | Request::WorktreeRemove {}
            | Request::CleanCopyNew { .. }
            | Request::CleanCopyRemove {}
    )
}

pub struct PaneExecutor {
    pub ledger: LedgerExecutor,
    pub commands: Commands,
}

impl Executor for PaneExecutor {
    fn claim(&self, identity: &Identity) -> Result<Claim> {
        if identity.worker_id.is_empty() {
            bail!("this pane has no task in the ledger, so horch makes no worktree and no commit for it");
        }
        self.ledger.claim(identity)
    }

    fn run(&self, identity: &Identity, request: &Request, stop: &Stop) -> Result<Reply> {
        if is_a_step_of_finish(request) {
            bail!("only horch ledger finish does this, and the parent of this pane runs it");
        }
        self.ledger.run(identity, request, stop)
    }

    fn horch(&self, args: &[String], files: &[SentFile], stop: &Stop) -> Result<Reply> {
        self.commands.run(args, files, stop)
    }

    fn before_the_worker_starts(&self, identity: &Identity) -> Result<()> {
        if identity.worker_id.is_empty() {
            return Ok(());
        }
        self.ledger.before_the_worker_starts(identity)
    }
}

#[cfg(test)]
mod tests;
