use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::finish::group::{land_group, GroupLand, WithCancelled};
use horch_core::taskledger::group::task_own_add;
use horch_core::taskledger::tasks::{self, Claimed};
use horch_core::taskledger::Store;

use super::{orchestrator_only, tools_with_hooks, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::cmd::taskledger_wake;
use crate::output;

#[derive(Subcommand)]
pub enum TaskOwnCommand {
    /// (orchestrator) Let a task also change PATH.
    Add {
        task: String,
        path: String,
        #[arg(long)]
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
}

#[derive(Subcommand)]
pub enum GroupCommand {
    /// (orchestrator) Land the finished tasks of a shared-worktree group.
    Land {
        group: String,
        /// Also land the commits of this cancelled task, or this commit of an unknown author. Repeat it for each one.
        #[arg(
            long = "with-cancelled",
            value_name = "T-N|COMMIT",
            requires = "reason"
        )]
        with_cancelled: Vec<String>,
        /// Why the cancelled work lands. The ledger keeps it.
        #[arg(long, requires = "with_cancelled")]
        reason: Option<String>,
        #[command(flatten)]
        run: RunArg,
    },
}

pub(super) fn run_task_own(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: TaskOwnCommand,
) -> Result<ExitCode> {
    let TaskOwnCommand::Add {
        task,
        path,
        reason,
        run,
    } = command;
    orchestrator_only(ctx, store, "task-own add")?;
    let run = run_to_change(ctx, store, &run)?;
    let task = tasks::resolve(store.conn(), &run.run_id, &task)?;
    let added = task_own_add(store, &run.run_id, &task.task_id, &path, &reason)?;
    output::println(&format!(
        "{} now owns {added}. Reason: {}",
        task.short(),
        reason.trim()
    ));
    Ok(ExitCode::SUCCESS)
}

pub(super) fn run_group(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: GroupCommand,
) -> Result<ExitCode> {
    let GroupCommand::Land {
        group,
        with_cancelled,
        reason,
        run,
    } = command;
    let consent = WithCancelled {
        names: with_cancelled,
        reason: reason.unwrap_or_default(),
    };
    orchestrator_only(ctx, store, "group land")?;
    let run = run_to_change(ctx, store, &run)?;
    let landed = land_group(store, &tools_with_hooks(ctx), &run.run_id, &group, &consent)?;
    for line in &landed.hooks {
        output::println(line);
    }
    output::println(&landed_text(&landed));
    taskledger_wake::after_done(ctx, store, &run);
    Ok(ExitCode::SUCCESS)
}

fn landed_text(landed: &GroupLand) -> String {
    let result = match &landed.landed_commit {
        Some(commit) => format!("landed at {commit}"),
        None => "closed with no commit to land".to_string(),
    };
    format!(
        "Group {} {result}: {}.\nCleanup: {}",
        landed.group,
        landed.members.join(", "),
        landed
            .cleanup
            .as_deref()
            .unwrap_or("not a step of this run")
    )
}

pub(super) fn claim_group_briefing(c: &Claimed) -> Option<String> {
    if !c.task.is_grouped_worktree() {
        return None;
    }
    let group = c.task.worktree_group.as_deref()?;
    let own = c.own.join(", ");
    Some(format!(
        "Shared worktree: you work in 1 worktree with the other tasks of group {group}.
  Your Own list: {own}
  Create or join it: horch ledger worktree new {group}
  Work in the path that this command prints.
  Commit only with: horch ledger commit -m \"<msg>\" -- <paths>
  That command commits only the paths you name, and refuses a path outside your Own list.
  Never run git add -A, git commit -a, git stash or git reset --hard: they change the work of the other workers.
  Never edit a file outside your Own list. If you need one, send QUESTION: to the orchestrator.
"
    ))
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["group land", "task-own add"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[];

#[cfg(test)]
pub(super) const READS: &[&str] = &[];
