use std::process::ExitCode;

use anyhow::{bail, Result};
use clap::Subcommand;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::tasks::Claimed;
use horch_core::taskledger::Store;

use super::{orchestrator_only, RunArg};
use crate::cmd::taskledger_claim::run_to_change;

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
    bail!(
        "horch ledger task-own add is not available yet: {task} of run {} does not get {path} ({reason})",
        run.slug
    )
}

pub(super) fn run_group(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: GroupCommand,
) -> Result<ExitCode> {
    let GroupCommand::Land { group, run } = command;
    orchestrator_only(ctx, store, "group land")?;
    let run = run_to_change(ctx, store, &run)?;
    bail!(
        "horch ledger group land is not available yet: group {group} of run {} does not land",
        run.slug
    )
}

pub(super) fn claim_group_briefing(_c: &Claimed) -> Option<String> {
    None
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["group land", "task-own add"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[];

#[cfg(test)]
pub(super) const READS: &[&str] = &[];
