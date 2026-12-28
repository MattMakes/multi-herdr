use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Args;
use horch_core::execution::store::ExecutionStore;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::debug::{self, Report, Reported, PERSONA};
use horch_core::taskledger::runs;
use horch_core::taskledger::wakes::Cause;
use horch_core::taskledger::workers;
use horch_core::taskledger::Store;

use super::finish_cmd::existing_file;
use super::worker_id;
use crate::cmd::{load_roster_unwarned, taskledger_wake};
use crate::output;

#[derive(Args)]
pub struct DebugArgs {
    /// The error in 1 line.
    title: String,
    /// A file with the command that showed the error and its output.
    /// horch keeps a copy.
    #[arg(long, value_name = "FILE")]
    evidence: PathBuf,
    /// A path that the fix changes, relative to the repository root. Repeat
    /// the flag.
    #[arg(long, value_name = "PATH")]
    own: Vec<String>,
    /// Your task does not land before the fix ends.
    #[arg(long)]
    blocks_me: bool,
}

impl DebugArgs {
    pub(super) fn words_and_files(&self) -> (Vec<String>, Vec<PathBuf>) {
        let mut words = vec!["ledger".to_string(), "debug".to_string()];
        words.extend(self.own.iter().map(|path| format!("--own={path}")));
        words.extend(self.blocks_me.then(|| "--blocks-me".to_string()));
        words.extend(["--".to_string(), self.title.clone()]);
        (words, vec![self.evidence.clone()])
    }
}

pub(super) fn debug_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    args: &DebugArgs,
) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let evidence = existing_file(ctx, &args.evidence, "evidence")?;
    require_teammates(ctx, store, &wid)?;
    let report = Report {
        title: &args.title,
        evidence: &evidence,
        own: &args.own,
        blocks_me: args.blocks_me,
    };
    let reported = debug::report(store, &wid, &report)?;
    if !reported.already {
        let run = runs::get(store.conn(), &reported.task.run_id)?;
        let cause = Cause::ErrorReported {
            task_id: &reported.task.task_id,
        };
        taskledger_wake::wake_for(ctx, store, &run, &cause);
    }
    print_reported(&reported, args.blocks_me);
    Ok(ExitCode::SUCCESS)
}

fn require_teammates(ctx: &RuntimeContext, store: &Store, wid: &str) -> Result<()> {
    let roster = load_roster_unwarned(ctx, None)?;
    if roster.get(PERSONA).is_none() {
        bail!("the roster has no teammate '{PERSONA}', so no worker can take the error");
    }
    let worker = workers::get(store.conn(), wid)?;
    let records = ExecutionStore::open_in(ctx)?.read()?;
    let record = records
        .iter()
        .rfind(|r| r.record_id == wid || worker.legacy_record_id.as_ref() == Some(&r.record_id))
        .with_context(|| {
            format!("worker {wid} has no execution record, so its spawn_only limit is unknown")
        })?;
    let teammate = roster.get(&record.tier).with_context(|| {
        format!(
            "the roster has no teammate '{}', so its spawn_only limit is unknown",
            record.tier
        )
    })?;
    if !teammate.spawn_only.is_empty() {
        bail!(
            "{} has spawn_only [{}], so it starts no {PERSONA}. Send the error to the orchestrator as a QUESTION",
            record.tier,
            teammate.spawn_only.join(", ")
        );
    }
    Ok(())
}

fn print_reported(reported: &Reported, blocks_me: bool) {
    let (task, mine) = (reported.task.short(), reported.reporter.short());
    if reported.already {
        output::println(&format!(
            "{task} already has this error ({}). Nothing new was queued.",
            reported.task.status
        ));
    } else {
        output::println(&format!(
            "{task} queued for {PERSONA}: {}.",
            reported.task.title
        ));
    }
    if blocks_me {
        output::println(&format!("{mine} lands after {task} ends."));
    }
    output::println(&format!(
        "Continue {mine}. Read the fix with horch ledger show {task}."
    ));
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &[];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &["debug"];

#[cfg(test)]
pub(super) const READS: &[&str] = &[];
