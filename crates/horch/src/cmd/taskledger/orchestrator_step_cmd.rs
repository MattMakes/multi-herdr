use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::orchestrator_steps::{self, Ended, Shown};
use horch_core::taskledger::tasks::{self, Task};
use horch_core::taskledger::Store;

use super::{orchestrator_only, resolve_run, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::cmd::taskledger_wake;
use crate::output;

#[derive(Subcommand)]
pub enum OrchestratorStepCommand {
    /// (orchestrator) Print the prompt of a step, the reports of the tasks
    /// before it, and the command that ends it.
    Show {
        task: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (orchestrator) Keep the result file of a step and end the step.
    Done {
        task: String,
        /// The file with your decision. The next tasks get a copy of it.
        #[arg(long)]
        result: PathBuf,
        #[command(flatten)]
        run: RunArg,
    },
}

pub(super) fn run_orchestrator_step(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: OrchestratorStepCommand,
) -> Result<ExitCode> {
    match command {
        OrchestratorStepCommand::Show { task, run } => {
            let run = resolve_run(ctx, store, &run)?;
            let task = tasks::resolve(store.conn(), &run.run_id, &task)?;
            output::println(&shown_text(&orchestrator_steps::show(store.conn(), &task)?));
        }
        OrchestratorStepCommand::Done { task, result, run } => {
            orchestrator_only(ctx, store, "orchestrator-step done")?;
            let run = run_to_change(ctx, store, &run)?;
            let task = tasks::resolve(store.conn(), &run.run_id, &task)?;
            let result = ctx.paths.current_dir()?.join(result);
            let ended = store.immediate(|tx| orchestrator_steps::end(tx, &task, &result))?;
            output::println(&ended_text(&ended));
            taskledger_wake::after_done(ctx, store, &run);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn shown_text(shown: &Shown) -> String {
    let mut out = format!(
        "{} ({}): {}\n-----\n{}\n-----\n",
        shown.task.short(),
        shown.task.status,
        shown.task.title,
        shown.prompt.trim_end()
    );
    for report in &shown.reports {
        out.push_str(&format!(
            "Report of {} ({}): {}\n",
            report.task, report.title, report.path
        ));
    }
    for missing in &shown.missing {
        out.push_str(&missing.to_string());
    }
    if !shown.waits_for.is_empty() {
        let names: Vec<String> = shown.waits_for.iter().map(Task::short).collect();
        out.push_str(&format!("It still waits for {}.\n", names.join(", ")));
    }
    out.push_str(&format!("{}.", shown.next));
    out
}

fn ended_text(ended: &Ended) -> String {
    match ended {
        Ended::Now { task, copy } => format!(
            "{} is done. The next tasks read your result at {}.",
            task.short(),
            copy.display()
        ),
        Ended::Before { task } => {
            format!("{} already has this result. Nothing changed.", task.short())
        }
    }
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["orchestrator-step done"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[];

#[cfg(test)]
pub(super) const READS: &[&str] = &["orchestrator-step show"];
