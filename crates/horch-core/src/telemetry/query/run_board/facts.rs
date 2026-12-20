use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::{DateTime, Utc};

use super::replay::{self, WaitInputs};
use super::types::{
    AllowedFile, AllowedFileKind, ExpectedWaiting, Fact, HeldKind, HeldTask, Milestone,
    MilestonesLifecycle, OperatorGates, PlanFolder, PrMergeState, ProjectHistory, RunSnapshot,
    TailEstimate, TaskRow, TaskState, TaskWaits,
};
use super::{git, plan_folder, Index};
use crate::clock;

const MIN_SAMPLES: usize = 3;
const HANDOFF_PREFIX: &str = "handoff: ";

pub(super) fn fact_open_questions(_index: &Index<'_>) -> Fact<Vec<String>> {
    Fact::not_recorded("QUESTION and answer events with mail_id are not recorded yet")
}

pub(super) fn fact_operator_gates(index: &Index<'_>) -> Fact<OperatorGates> {
    let held = index
        .snapshot
        .tasks
        .iter()
        .filter_map(|task| {
            let state = index.states.get(task.task_id.as_str())?;
            (state.state == TaskState::Held).then(|| HeldTask {
                id: task.task_id.clone(),
                held_kind: state.held_kind.unwrap_or(HeldKind::Unlanded),
                reason: task
                    .held_reason
                    .clone()
                    .unwrap_or_else(|| "unlanded".to_string()),
            })
        })
        .collect();
    Fact::recorded(OperatorGates {
        held,
        other_gates: Fact::not_recorded(
            "review gates, PR merge waits and install approvals are not recorded yet",
        ),
    })
}

pub(super) fn fact_task_wait_reasons(index: &Index<'_>, task: &TaskRow) -> Fact<TaskWaits> {
    let blockers = index.blockers_of(&task.task_id);
    let segments = replay::wait_segments(&WaitInputs {
        task,
        tasks: &index.tasks,
        blockers: &blockers,
        own: &index.own,
        workers: &index.snapshot.workers,
        as_of: index.at,
    });
    Fact::recorded(TaskWaits {
        segments,
        ready_cause: Fact::not_recorded("why a ready task waited for a worker is not recorded yet"),
    })
}

pub(super) fn fact_run_state_spans(_index: &Index<'_>) -> Fact<BTreeMap<String, u64>> {
    Fact::not_recorded("run state spans are not recorded in the task ledger yet")
}

pub(super) fn fact_task_estimate(_task: &TaskRow) -> Fact<u64> {
    Fact::not_recorded("no Estimate line in tickets")
}

pub(super) fn fact_task_changed_files(index: &Index<'_>, task: &TaskRow) -> Fact<Vec<String>> {
    match git::landed_commit(index.snapshot, &task.task_id) {
        None => Fact::not_recorded("the task has not landed"),
        Some(_) => Fact::not_recorded("changed files are not read from git yet"),
    }
}

pub(super) fn fact_conflict_files(_task: &TaskRow) -> Fact<Vec<String>> {
    Fact::not_recorded("landing conflict file names are not recorded yet")
}

pub(super) fn fact_milestones_lifecycle(index: &Index<'_>) -> Fact<MilestonesLifecycle> {
    let run = &index.snapshot.run;
    let mut recorded = vec![Milestone {
        at: run.started_at,
        label: "run created".to_string(),
    }];
    recorded.extend(index.batches.iter().filter(|b| b.burst).filter_map(|b| {
        let first = index.tasks.get(b.tasks.first()?.as_str())?;
        Some(Milestone {
            at: first.created_at,
            label: format!("queued {} tasks", b.tasks.len()),
        })
    }));
    recorded.extend(waves_landed(index));
    recorded.extend(index.snapshot.gates.iter().filter_map(|g| {
        let label = if g.passed() {
            "run gate green"
        } else {
            "run gate red"
        };
        Some(Milestone {
            at: g.ended_at?,
            label: label.to_string(),
        })
    }));
    recorded.extend(
        index
            .snapshot
            .events
            .iter()
            .find(|e| e.kind == "pr_updated")
            .map(|e| Milestone {
                at: e.at,
                label: "PR opened".to_string(),
            }),
    );
    recorded.extend(run.ended_at.map(|at| Milestone {
        at,
        label: "run closed".to_string(),
    }));
    recorded.retain(|m| m.at <= index.at);
    recorded.sort_by(|a, b| (a.at, &a.label).cmp(&(b.at, &b.label)));
    Fact::recorded(MilestonesLifecycle {
        recorded,
        not_recorded: [
            "brief confirmed",
            "spec approved",
            "PR merged",
            "MAP.md milestones",
        ]
        .map(String::from)
        .to_vec(),
    })
}

fn waves_landed(index: &Index<'_>) -> Vec<Milestone> {
    let mut waves: BTreeMap<(usize, i64), Vec<&TaskRow>> = BTreeMap::new();
    for batch in &index.batches {
        for id in &batch.tasks {
            let Some(task) = index.tasks.get(id.as_str()) else {
                continue;
            };
            if let (Some(wave), true) = (task.wave, task.is_work() && task.status != "cancelled") {
                waves.entry((batch.index, wave)).or_default().push(task);
            }
        }
    }
    waves
        .into_iter()
        .filter_map(|((_, wave), tasks)| {
            let finished: Option<Vec<DateTime<Utc>>> = tasks
                .iter()
                .map(|t| t.finished_at.filter(|_| t.status == "done"))
                .collect();
            Some(Milestone {
                at: finished?.into_iter().max()?,
                label: format!("wave {wave} landed"),
            })
        })
        .collect()
}

pub(super) fn fact_task_compactions(_task: &TaskRow) -> Fact<Vec<String>> {
    Fact::not_recorded("compactions are not recorded in the task ledger yet")
}

pub(super) fn fact_task_messages(_task: &TaskRow) -> Fact<Vec<String>> {
    Fact::not_recorded("horch tell messages and answers are not recorded in the task ledger yet")
}

pub(super) fn fact_run_allowed_files(snapshot: &RunSnapshot) -> Fact<Vec<AllowedFile>> {
    let mut files: BTreeSet<AllowedFile> = BTreeSet::new();
    for task in &snapshot.tasks {
        if let Some(path) = &task.task_file {
            files.insert(allowed(
                path,
                AllowedFileKind::Ticket,
                Some(task),
                "ticket",
                task.has_ticket_snapshot,
            ));
        }
        if let Some(path) = task.spec_ref.as_deref().filter(|p| !p.contains("://")) {
            files.insert(allowed(
                path,
                AllowedFileKind::Spec,
                Some(task),
                "spec",
                false,
            ));
        }
    }
    let task_of =
        |id: Option<&str>| id.and_then(|id| snapshot.tasks.iter().find(|t| t.task_id == id));
    for worker in &snapshot.workers {
        if let Some(path) = &worker.handoff_path {
            files.insert(allowed(
                path,
                AllowedFileKind::Handoff,
                task_of(worker.task_id.as_deref()),
                "handoff",
                false,
            ));
        }
    }
    for event in &snapshot.events {
        let is_note = matches!(event.kind.as_str(), "progress" | "note" | "requeued");
        if let Some(path) = event.text.strip_prefix(HANDOFF_PREFIX).filter(|_| is_note) {
            files.insert(allowed(
                path.trim(),
                AllowedFileKind::Handoff,
                task_of(event.task_id.as_deref()),
                "handoff",
                false,
            ));
        }
    }
    for step in &snapshot.steps {
        if let Some(path) = &step.evidence_path {
            let label = format!("{} report", step.name);
            files.insert(allowed(
                path,
                AllowedFileKind::Report,
                task_of(Some(&step.task_id)),
                &label,
                false,
            ));
        }
    }
    for gate in &snapshot.gates {
        if let Some(path) = &gate.log_path {
            files.insert(allowed(
                path,
                AllowedFileKind::Report,
                None,
                "run gate log",
                false,
            ));
        }
    }
    Fact::recorded(files.into_iter().collect())
}

fn allowed(
    path: &str,
    kind: AllowedFileKind,
    task: Option<&TaskRow>,
    label: &str,
    has_snapshot: bool,
) -> AllowedFile {
    AllowedFile {
        path: path.to_string(),
        kind,
        task: task.map(|t| t.task_id.clone()),
        label: label.to_string(),
        has_snapshot,
    }
}

pub(super) fn fact_finish_tail_gate(
    history: &ProjectHistory,
    index: &Index<'_>,
) -> Fact<TailEstimate> {
    let snapshot = index.snapshot;
    let last_work = snapshot
        .tasks
        .iter()
        .filter(|t| t.is_work())
        .filter_map(|t| t.finished_at)
        .max();
    let gate_after_work = snapshot
        .gates
        .iter()
        .filter(|g| g.passed() && g.ended_at <= Some(index.at))
        .any(|g| last_work.is_none_or(|w| g.started_at >= w));
    let nothing_lands = !snapshot.tasks.iter().any(TaskRow::is_work);
    if nothing_lands || (gate_after_work && index.open_work() == 0) {
        return Fact::recorded(TailEstimate::NotApplicable);
    }
    let samples: Vec<u64> = done_runs(history)
        .flat_map(|run| run.gates.iter().filter(|g| g.passed()))
        .filter_map(|g| Some(replay::seconds(g.started_at, g.ended_at?)))
        .collect();
    Fact::recorded(estimate(&samples))
}

pub(super) fn fact_finish_tail_ci(index: &Index<'_>) -> Fact<TailEstimate> {
    if index.snapshot.run.is_local_only() {
        return Fact::recorded(TailEstimate::NotApplicable);
    }
    Fact::not_recorded("CI run duration is not recorded in the task ledger yet")
}

pub(super) fn fact_finish_tail_merge_wait(
    history: &ProjectHistory,
    index: &Index<'_>,
) -> Fact<TailEstimate> {
    if !index.snapshot.run.is_local_only() {
        return Fact::not_recorded("PR merge timestamp is not recorded in the task ledger yet");
    }
    let samples: Vec<u64> = done_runs(history)
        .filter(|run| run.run.is_local_only())
        .filter_map(close_wait)
        .collect();
    Fact::recorded(estimate(&samples))
}

fn close_wait(run: &RunSnapshot) -> Option<u64> {
    let ended = run.run.ended_at?;
    let last_work = run
        .tasks
        .iter()
        .filter(|t| t.is_work())
        .filter_map(|t| t.finished_at)
        .max();
    let last_gate = run
        .gates
        .iter()
        .filter(|g| g.passed())
        .filter_map(|g| g.ended_at)
        .max();
    let ready = last_work.max(last_gate)?;
    Some(replay::seconds(ready, ended))
}

fn done_runs(history: &ProjectHistory) -> impl Iterator<Item = &RunSnapshot> {
    history.runs.iter().filter(|r| r.run.status == "done")
}

fn estimate(samples: &[u64]) -> TailEstimate {
    match replay::quartiles(samples) {
        Some([p25, p50, p75]) if samples.len() >= MIN_SAMPLES => TailEstimate::Range {
            p25,
            p50,
            p75,
            samples: samples.len(),
        },
        _ => TailEstimate::NoEstimate {
            samples: samples.len(),
        },
    }
}

pub(super) fn fact_expected_waiting(index: &Index<'_>) -> Fact<ExpectedWaiting> {
    let live_workers = index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.kind == "worker" && w.status == "working")
        .count() as u64;
    Fact::recorded(ExpectedWaiting {
        live_workers,
        wait_reasons_recorded: false,
        source_label: "from past runs",
        recorded_wait_reasons: Fact::not_recorded(
            "task wait reasons and capacity/orchestrator run states are not recorded yet",
        ),
    })
}

pub(super) fn fact_plan_folder(snapshot: &RunSnapshot, project_root: &Path) -> Fact<PlanFolder> {
    let task_paths: Vec<&str> = snapshot
        .tasks
        .iter()
        .flat_map(|t| [t.spec_ref.as_deref(), t.task_file.as_deref()])
        .flatten()
        .collect();
    match plan_folder::resolve(project_root, &snapshot.run.slug, &task_paths) {
        Some(folder) => Fact::recorded(folder),
        None => Fact::not_recorded(format!(
            "no plan folder found for run `{}`",
            snapshot.run.slug
        )),
    }
}

pub(super) fn fact_pr_merge_state(index: &Index<'_>) -> Fact<PrMergeState> {
    let run = &index.snapshot.run;
    let closed_at = run
        .ended_at
        .filter(|end| run.status == "done" && *end <= index.at);
    match (run.is_local_only(), closed_at) {
        (true, Some(end)) => Fact::recorded(PrMergeState {
            state: "closed",
            merged_at: Fact::recorded(clock::stamp(end)),
        }),
        (true, None) => Fact::recorded(PrMergeState {
            state: "open",
            merged_at: Fact::not_recorded("the run is not closed"),
        }),
        (false, Some(_)) => Fact::recorded(PrMergeState {
            state: "closed",
            merged_at: Fact::not_recorded(
                "PR merge timestamp is not recorded in the task ledger yet",
            ),
        }),
        (false, None) => {
            Fact::not_recorded("live PR merge state is not recorded in the task ledger yet")
        }
    }
}
