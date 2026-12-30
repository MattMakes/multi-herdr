use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use clap::Args;
use horch_core::messaging::broker::{
    self, Identity, LedgerExecutor, NoAnswer, Reply, Request, SentFile,
};
use horch_core::runtime::{ProcessEnv, RuntimeContext};

use super::taskledger::{
    evidence_root, print_created, words_and_files, worker_id, LedgerCommand, WorktreeCommand,
};
use crate::output;

#[derive(Args)]
pub struct CommitArgs {
    #[arg(short, long, allow_hyphen_values = true, help = "The commit message.")]
    pub message: String,
    #[arg(
        required = true,
        last = true,
        help = "The files and folders to commit, relative to the root of the worktree."
    )]
    pub paths: Vec<String>,
}

#[derive(Args)]
pub struct ResolvedArgs {
    #[arg(
        required = true,
        last = true,
        help = "The files with a resolved conflict, relative to the root of the worktree."
    )]
    pub paths: Vec<String>,
}

pub fn run(ctx: &RuntimeContext, command: &LedgerCommand) -> Result<Option<ExitCode>> {
    let socket = ctx.broker_socket.as_deref();
    match (command, socket) {
        (LedgerCommand::Commit(args), _) => commit(ctx, socket, args)?,
        (LedgerCommand::RebaseContinue(args), _) => rebase_continue(socket, args)?,
        (LedgerCommand::RebaseAbort, _) => rebase_abort(socket)?,
        (LedgerCommand::Worktree { command }, Some(socket)) => worktree(socket, command)?,
        _ => return Ok(None),
    }
    Ok(Some(ExitCode::SUCCESS))
}

pub fn run_in_the_parent(
    socket: &Path,
    args: Vec<String>,
    command: Option<&LedgerCommand>,
) -> Result<Option<ExitCode>> {
    let can_close = closes_the_pane(&args);
    let (args, paths) = command
        .and_then(words_and_files)
        .unwrap_or((args, Vec::new()));
    let files = paths.iter().map(|path| sent_file(path));
    let files = files.collect::<Result<Vec<_>>>()?;
    let reply = match broker::send(socket, &Request::Horch { args, files }) {
        Err(e) if can_close && e.downcast_ref() == Some(&NoAnswer::Ended) => {
            eprintln!("horch: the worker is closing this pane");
            return Ok(Some(ExitCode::SUCCESS));
        }
        Err(e) if e.downcast_ref() == Some(&NoAnswer::OlderParent) => return Ok(None),
        reply => reply?,
    };
    output::print(&reply.stdout.unwrap_or_default());
    eprint!("{}", reply.stderr.unwrap_or_default());
    let code = reply.code.context("the broker reply has no exit code")?;
    Ok(Some(ExitCode::from(u8::try_from(code).unwrap_or(1))))
}

fn closes_the_pane(args: &[String]) -> bool {
    let words: Vec<&str> = args.iter().take(2).map(String::as_str).collect();
    matches!(words[..], ["done", ..] | ["ledger", "done" | "handoff"])
}

fn sent_file(path: &Path) -> Result<SentFile> {
    let reading = || format!("reading {}", path.display());
    let bytes = std::fs::metadata(path).with_context(reading)?.len();
    if bytes > broker::MAX_FILE as u64 {
        bail!(
            "{} has {bytes} bytes, and the limit is {} bytes",
            path.display(),
            broker::MAX_FILE
        );
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(SentFile {
        name: name.into_owned(),
        text: std::fs::read_to_string(path).with_context(reading)?,
    })
}

fn print_field(name: &str, value: Option<String>) -> Result<()> {
    output::println(&format!("{name}: {}", field(name, value)?));
    Ok(())
}

fn field(name: &str, value: Option<String>) -> Result<String> {
    value.with_context(|| format!("the broker reply has no {name}"))
}

fn commit(ctx: &RuntimeContext, socket: Option<&Path>, args: &CommitArgs) -> Result<()> {
    let request = Request::Commit {
        message: args.message.clone(),
        paths: args.paths.clone(),
    };
    let reply = match socket {
        Some(socket) => broker::send(socket, &request)?,
        None => commit_here(ctx, &request)?,
    };
    print_field("commit", reply.commit)
}

fn commit_here(ctx: &RuntimeContext, request: &Request) -> Result<Reply> {
    let identity = Identity {
        worker_id: worker_id(ctx)?,
    };
    let exec = LedgerExecutor {
        ledger: ctx.paths.ledger_db.clone(),
        git: ctx.bins.harness.git.clone(),
        evidence_root: evidence_root(ctx),
        hooks: hooks_dir(ctx),
        worktrees: None,
        env: Arc::new(ProcessEnv),
    };
    broker::run_here(request, &identity, &exec)
}

fn hooks_dir(ctx: &RuntimeContext) -> PathBuf {
    ctx.paths.state_root.join("broker-hooks")
}

fn rebase_socket(socket: Option<&Path>) -> Result<&Path> {
    socket.context("this pane has no broker: use git directly (git rebase --continue or --abort)")
}

fn rebase_continue(socket: Option<&Path>, args: &ResolvedArgs) -> Result<()> {
    let request = Request::RebaseContinue {
        paths: args.paths.clone(),
    };
    let reply = broker::send(rebase_socket(socket)?, &request)?;
    if reply.conflict {
        bail!(
            "the rebase stopped again with conflicts in: {}; {}",
            reply.files.join(", "),
            horch_core::taskledger::finish::land::RESOLVE_REBASE
        );
    }
    print_field("head", reply.head)?;
    output::println("The rebase is complete. Run: horch ledger finish");
    Ok(())
}

fn rebase_abort(socket: Option<&Path>) -> Result<()> {
    let reply = broker::send(rebase_socket(socket)?, &Request::RebaseAbort {})?;
    print_field("head", reply.head)?;
    output::println("The branch is as it was before the rebase.");
    Ok(())
}

fn worktree(socket: &Path, command: &WorktreeCommand) -> Result<()> {
    match command {
        WorktreeCommand::New { name, from } => {
            let request = Request::WorktreeNew {
                name: name.clone(),
                from: from.clone(),
            };
            let made = broker::send(socket, &request)?;
            print_created(
                &field("path", made.path)?,
                &field("branch", made.branch)?,
                &field("base", made.base)?,
            );
            Ok(())
        }
        WorktreeCommand::Scratch { .. } => {
            bail!("a worker with a broker makes no scratch worktree; use horch ledger worktree new")
        }
        WorktreeCommand::Drop { run, .. } if run.run.is_some() => {
            bail!("a worker with a broker drops a worktree only in its own run; leave out --run")
        }
        WorktreeCommand::Drop {
            name,
            reason,
            keep_branch,
            ..
        } => {
            let request = Request::WorktreeDrop {
                name: name.clone(),
                reason: reason.clone(),
                keep_branch: *keep_branch,
            };
            let dropped = broker::send(socket, &request)?;
            let status = field("status", dropped.status)?;
            output::println(&format!("{status}: {name} ({reason})"));
            Ok(())
        }
    }
}
