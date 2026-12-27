use anyhow::{Context, Result};

use super::levels::{merged, Level, LeveledHook};
use super::spec::{Session, TaskFile, TaskLevels};
use super::Host;
use crate::roster::hooks::HookEvent;
use crate::roster::Roster;
use crate::taskledger::workers::Worker;
use crate::telemetry::hook_runs::{HookOutcome, HookRun};
use crate::workflows::catalog::WorkflowCatalog;

pub(crate) fn of_phase(workflows: &WorkflowCatalog, address: &str) -> Result<TaskLevels> {
    let Some((workflow_id, phase_id)) = address.split_once('/') else {
        return Ok(TaskLevels::default());
    };
    let workflow = workflows
        .load(workflow_id)
        .with_context(|| format!("the hooks of phase {address}"))?;
    let phase = workflow.phases.into_iter().find(|p| p.id == phase_id);
    Ok(TaskLevels {
        workflow: workflow.hooks,
        phase: phase.map(|phase| phase.hooks).unwrap_or_default(),
    })
}

pub(crate) fn report_uninstalled(
    host: &Host,
    roster: &Roster,
    worker: &Worker,
    task: TaskFile,
) -> Option<String> {
    let session = Session::of_worker(host, roster, worker).ok()??;
    let session = session.on_task(task);
    let hooks = uninstalled(&session);
    if hooks.is_empty() {
        return None;
    }
    for hook in &hooks {
        let run = HookRun::new(
            hook.event,
            &hook.entry.id,
            Some(&session),
            HookOutcome::Unsupported,
        );
        let level = Some(hook.level);
        super::record(host, &HookRun { level, ..run });
    }
    let names: Vec<String> = hooks
        .iter()
        .map(|hook| format!("{} ({})", hook.entry.id, hook.event.as_str()))
        .collect();
    Some(format!(
        "NOTE: this pane started without the native events of these hooks of the workflow, \
         so they do not run: {}.",
        names.join(", ")
    ))
}

fn uninstalled(session: &Session) -> Vec<LeveledHook> {
    let installed = installed_events(session);
    merged(&session.levels())
        .into_iter()
        .filter(|hook| matches!(hook.level, Level::Workflow | Level::Phase))
        .filter(|hook| hook.event.is_native() && !installed.contains(&hook.event))
        .collect()
}

fn installed_events(session: &Session) -> Vec<HookEvent> {
    if !session.spec.harness.capabilities().native_hooks {
        return Vec::new();
    }
    let launch = &session.spec.levels;
    merged(&[
        (Level::Base, &launch.base),
        (Level::Teammate, &launch.teammate),
    ])
    .into_iter()
    .map(|hook| hook.event)
    .collect()
}
