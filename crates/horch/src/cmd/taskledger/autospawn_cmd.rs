use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::auto_spawn::{self, AutoSpawnStatus};
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::Run;
use horch_core::taskledger::workers;
use horch_core::taskledger::Store;

use super::{json, orchestrator_only, resolve_run, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::output;

#[derive(Subcommand)]
pub enum AutoSpawnCommand {
    /// (orchestrator) Stop automatic worker spawning for the run. Running
    /// workers and held tasks do not change.
    Pause {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        reason: Option<String>,
    },
    /// (orchestrator) Start automatic worker spawning for the run again.
    Resume {
        #[command(flatten)]
        run: RunArg,
    },
    /// Whether automatic spawning is paused, the tasks it holds and why, and
    /// its last spawns and refusals.
    Status {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
}

pub(super) fn auto_spawn_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: AutoSpawnCommand,
) -> Result<ExitCode> {
    match command {
        AutoSpawnCommand::Pause { run, reason } => pause(ctx, store, &run, reason.as_deref())?,
        AutoSpawnCommand::Resume { run } => resume(ctx, store, &run)?,
        AutoSpawnCommand::Status { run, json: as_json } => status(ctx, store, &run, as_json)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn pause(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &RunArg,
    reason: Option<&str>,
) -> Result<()> {
    orchestrator_only(ctx, store, "auto-spawn pause")?;
    let run = run_to_change(ctx, store, run)?;
    let actor = actor(ctx, store, &run)?;
    store.immediate(|tx| auto_spawn::pause(tx, &run.run_id, actor, reason))?;
    output::println(&format!(
        "Automatic worker spawning of run {} is paused.",
        run.slug
    ));
    Ok(())
}

fn resume(ctx: &RuntimeContext, store: &mut Store, run: &RunArg) -> Result<()> {
    orchestrator_only(ctx, store, "auto-spawn resume")?;
    let run = run_to_change(ctx, store, run)?;
    let actor = actor(ctx, store, &run)?;
    store.immediate(|tx| auto_spawn::resume(tx, &run.run_id, actor))?;
    output::println(&format!(
        "Automatic worker spawning of run {} is on.",
        run.slug
    ));
    Ok(())
}

fn status(ctx: &RuntimeContext, store: &Store, run: &RunArg, as_json: bool) -> Result<()> {
    let run = resolve_run(ctx, store, run)?;
    let status = auto_spawn::status(store.conn(), &run.run_id)?;
    if as_json {
        return json(&status);
    }
    for line in status_lines(&run.slug, &status) {
        output::println(&line);
    }
    Ok(())
}

fn status_lines(slug: &str, status: &AutoSpawnStatus) -> Vec<String> {
    let state = match (status.paused, &status.reason) {
        (false, _) => "on".to_string(),
        (true, None) => "paused".to_string(),
        (true, Some(reason)) => format!("paused: {reason}"),
    };
    let mut lines = vec![format!(
        "Automatic worker spawning of run {slug} is {state}."
    )];
    lines.extend(status.active_refusals.iter().map(|r| {
        format!("{} gets no worker: {} {}", r.task, r.reason, r.cause_ref)
            .trim_end()
            .to_string()
    }));
    lines.extend(
        status
            .recent_events
            .iter()
            .map(|e| format!("{} {}", e.at, e.text)),
    );
    lines
}

fn actor(ctx: &RuntimeContext, store: &Store, run: &Run) -> Result<Actor> {
    let orchestrator = match &run.orchestrator_worker_id {
        Some(id) => workers::find(store.conn(), id)?,
        None => None,
    };
    let caller = ctx.herdr.pane.as_ref().map(|p| p.as_str());
    let orchestrator_calls =
        caller.is_some() && orchestrator.is_some_and(|w| w.pane_id.as_deref() == caller);
    Ok(if orchestrator_calls {
        Actor::Orchestrator
    } else {
        Actor::Operator
    })
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["auto-spawn pause", "auto-spawn resume"];

#[cfg(test)]
pub(super) const READS: &[&str] = &["auto-spawn status"];
