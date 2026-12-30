use anyhow::{Context, Result};

use super::levels::{merged, Level, LeveledHook};
use super::spec::{Session, TaskFile, TaskLevels};
use super::Host;
use crate::roster::hooks::HookEvent;
use crate::roster::Roster;
use crate::taskledger::workers::Worker;
use crate::telemetry::hook_runs::{HookOutcome, HookRun};
use crate::workflows::catalog::WorkflowCatalog;
use crate::workflows::graph::is_id as is_named_workflow;
use crate::workflows::named::NamedWorkflows;

pub(crate) fn of_phase(
    workflows: &WorkflowCatalog,
    named: &NamedWorkflows,
    address: &str,
) -> Result<TaskLevels> {
    let Some((workflow_id, phase_id)) = address.split_once('/') else {
        return Ok(TaskLevels::default());
    };
    let context = || format!("the hooks of phase {address}");
    let mut workflow_id = workflow_id.to_string();
    if is_named_workflow(&workflow_id) {
        let stored = named.read(&workflow_id).with_context(context)?;
        let Some(original) = stored.graph.with_context(context)?.fork_of else {
            return Ok(TaskLevels::default());
        };
        workflow_id = original;
    }
    let workflow = workflows.load(&workflow_id).with_context(context)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::graph::Graph;

    fn store() -> (tempfile::TempDir, NamedWorkflows) {
        let dir = tempfile::tempdir().unwrap();
        let named = NamedWorkflows::in_data_root(dir.path());
        (dir, named)
    }

    #[test]
    fn a_workflow_from_an_empty_canvas_has_no_hooks_and_an_absent_one_is_a_fault() {
        let workflows = WorkflowCatalog::bundled();
        let (_dir, named) = store();
        let video = workflows.load("wf-video").unwrap();
        let mut graph = Graph::copy_of(&video, String::new(), "Ship a feature");
        (graph.fork_of, graph.fork_revision) = (None, None);
        graph.nodes.iter_mut().for_each(|node| node.phase = None);
        named.create(graph).unwrap();
        let levels = of_phase(&workflows, &named, "ship-a-feature/01").unwrap();
        assert!(levels.workflow.is_empty() && levels.phase.is_empty());
        for absent in ["wf-absent/01", "absent/01"] {
            assert!(of_phase(&workflows, &named, absent).is_err(), "{absent}");
        }
    }

    #[test]
    fn each_phase_of_a_copy_has_the_hooks_of_the_original() {
        let workflows = WorkflowCatalog::bundled();
        let (_dir, named) = store();
        for (at, id) in workflows.ids().iter().enumerate() {
            let original = workflows.load(id).unwrap();
            let copy = Graph::copy_of(&original, String::new(), &format!("Copy {at}"));
            let copy = named.create(copy).unwrap();
            let steps = ["98".to_string()];
            let phases = original.phases.iter().map(|p| &p.id).chain(&steps);
            for phase in phases {
                let of = |workflow: &str| {
                    of_phase(&workflows, &named, &format!("{workflow}/{phase}")).unwrap()
                };
                let expected = of(id);
                assert!(!expected.workflow.is_empty(), "{id}");
                assert_eq!(of(&copy.id), expected, "{id}/{phase}");
            }
        }
    }
}
