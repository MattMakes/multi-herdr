use std::path::Path;
use std::process::ExitCode;

use anyhow::{ensure, Context, Result};
use horch_core::exeid::exe_identity;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::schema;
use horch_core::taskledger::step_back::{LiveProcess, StepBack, WorkerOf, TO_VERSION};
use horch_core::workspace::paneshell::{shell_word, PaneShell};

use super::{worker_id_opt, EXIT_NOT_COMPLETE};
use crate::output;

pub(super) fn step_back_cmd(ctx: &RuntimeContext) -> Result<ExitCode> {
    ensure!(
        worker_id_opt(ctx).is_none(),
        "horch ledger step-back is for the operator, not a worker"
    );
    let ledger = &ctx.paths.ledger_db;
    let mut step_back = StepBack::open(ledger)?;
    print_tasks(&step_back.tasks_to_settle()?);
    let running = ctx
        .bins
        .current_exe
        .as_deref()
        .context("locating the running horch binary")?;
    let installed = ctx.bins.installed_horch.as_deref();
    refuse_while_this_horch_is_installed(running, installed)?;

    let live = step_back.apply(
        &ctx.paths.state_root,
        installed.and_then(exe_identity).as_ref(),
    )?;
    if !live.is_empty() {
        print_live(&live, running);
        return Ok(ExitCode::from(EXIT_NOT_COMPLETE));
    }
    output::println(&format!(
        "The task ledger {} went from schema version {} to {TO_VERSION}. Every record stays.",
        ledger.display(),
        schema::VERSION
    ));
    Ok(ExitCode::SUCCESS)
}

fn print_tasks(tasks: &[String]) {
    if tasks.is_empty() {
        output::println("No task has a gate with a default answer or a review loop.");
        return;
    }
    output::println("Tasks with a gate or a review loop. Run each command with the old horch:");
    for task in tasks {
        output::println(&format!("  {task}"));
    }
}

fn refuse_while_this_horch_is_installed(running: &Path, installed: Option<&Path>) -> Result<()> {
    let Some(installed) = installed else {
        return Ok(());
    };
    let read = |path: &Path| {
        std::fs::read(path).with_context(|| format!("reading the horch {}", path.display()))
    };
    ensure!(
        read(running)? != read(installed)?,
        "the installed horch {} is still this horch, and its next command upgrades the ledger \
         again. Nothing changed. Keep a copy of this horch, put the old horch back at that path, \
         and run ledger step-back with the copy",
        installed.display()
    );
    Ok(())
}

fn print_live(live: &[LiveProcess], running: &Path) {
    output::println(
        "Nothing changed: these processes of the new horch still run. Stop them in this order, \
         then run this command again:",
    );
    for process in live {
        output::println(&process.line());
        output::println(&format!("    {}", stop_command(process, running)));
    }
}

fn stop_command(process: &LiveProcess, running: &Path) -> String {
    match &process.worker {
        Some(worker) => stop_worker_command(worker, running),
        None => format!("kill {}", process.pid),
    }
}

fn stop_worker_command(worker: &WorkerOf, running: &Path) -> String {
    let path = |path: &Path| PaneShell::Posix.quote(&path.to_string_lossy());
    format!(
        "HORCH_PROJECT_DIR={} HORCH_NO_WATCHDOG=1 {} ledger stop {} --run {} \
         --reason 'ledger step back'",
        path(&worker.project_root),
        path(running),
        worker.worker_id,
        shell_word(&worker.run_slug)
    )
}

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &["step-back"];

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_stop_command_quotes_the_value() {
        let worker = WorkerOf {
            worker_id: "w-1".into(),
            run_slug: "a $(b) `c` d'e\nf".into(),
            project_root: "/p'q".into(),
        };
        assert_eq!(
            stop_worker_command(&worker, Path::new("/bin dir/horch")),
            "HORCH_PROJECT_DIR='/p'\\''q' HORCH_NO_WATCHDOG=1 '/bin dir/horch' ledger stop w-1 \
             --run 'a $(b) `c` d'\\''e\nf' --reason 'ledger step back'"
        );
    }
}
