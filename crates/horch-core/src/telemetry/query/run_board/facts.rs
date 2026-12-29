use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::clock::civil::{DateTime, Utc};

use super::headline::duration_text;
use super::records::{self, DiveCompaction, DiveConflict, DiveQuestion, RecordedWait};
use super::replay::{self, WaitInputs};
use super::types::{
    AllowedFile, AllowedFileKind, Fact, HeldKind, HeldTask, Milestone, MilestonesLifecycle,
    OperatorGates, OperatorItem, PlanFolder, PrMergeState, ProjectHistory, RunSnapshot, StateTime,
    TailEstimate, TaskRow, TaskState, TaskWaits,
};
use super::waits::{self, WaitsByReason};
use super::{git, plan_folder, Index};
use crate::clock;
use crate::taskledger::model::RunActivityState;
use crate::taskledger::run_state::{totals_by_state_s, RunStateSpan};

const MIN_SAMPLES: usize = 3;
const HANDOFF_PREFIX: &str = "handoff: ";
const MERGE_ITEMS: [&str; 2] = ["pr_merge", "auto_merge"];
const PR_MERGED: &str = "PR merged";
const WAITING_ON_MERGE: &str = "waiting_on_merge";

pub(super) fn fact_open_questions(index: &Index<'_>) -> Fact<Vec<OperatorItem>> {
    let asked = index.facts.values().any(|t| t.messages.recorded);
    if !asked && !records::cover_the_run(index) {
        return Fact::not_recorded("questions to the operator are not recorded for this run");
    }
    Fact::recorded(records::operator_questions(index))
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
        other_gates: records::operator_gates(index),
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
        as_of: index.end,
    });
    Fact::recorded(TaskWaits {
        segments,
        ready_cause: match waits::ready_cause(index, task) {
            Some(cause) => Fact::recorded(cause),
            None => Fact::not_recorded("why a ready task waited for a worker is not recorded yet"),
        },
    })
}

pub(super) fn fact_run_state_spans(
    index: &Index<'_>,
    end: DateTime<Utc>,
) -> Fact<BTreeMap<RunActivityState, u64>> {
    let Some(since) = waits::states_since(index) else {
        return Fact::not_recorded("run state spans are not recorded in the task ledger yet");
    };
    let spans = waits::states_within(index, since, end);
    match totals_by_state_s(&spans, &clock::stamp(end)) {
        Ok(totals) => Fact::recorded(
            totals
                .into_iter()
                .map(|(state, seconds)| (state, u64::try_from(seconds).unwrap_or(0)))
                .collect(),
        ),
        Err(e) => Fact::not_recorded(format!("{e:#}")),
    }
}

pub(super) fn fact_waits_by_reason(index: &Index<'_>, end: DateTime<Utc>) -> Fact<WaitsByReason> {
    match waits::by_reason(index, end) {
        Some(found) => Fact::recorded(found),
        None => Fact::not_recorded("waits are not recorded for this run"),
    }
}

pub(super) fn fact_idle_cause(
    index: &Index<'_>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Fact<String> {
    let since = waits::states_since(index).filter(|since| *since < to);
    let Some(since) = since else {
        return Fact::not_recorded("run states are not recorded for this gap");
    };
    match time_in_states(index, from, to) {
        Fact::Recorded { value } => {
            let known: u64 = value.iter().map(|row| row.duration_s).sum();
            let gap = replay::seconds(from, to).saturating_sub(known);
            let missing =
                (since > from && gap > 0).then(|| format!("not recorded {}", duration_text(gap)));
            let parts: Vec<String> = value
                .iter()
                .map(|row| format!("{} {}", row.label, row.text))
                .chain(missing)
                .collect();
            Fact::recorded(parts.join(", "))
        }
        Fact::NotRecorded { reason } => Fact::not_recorded(reason),
    }
}

pub(super) fn fact_time_in_state(index: &Index<'_>) -> Fact<Vec<StateTime>> {
    match waits::states_since(index) {
        Some(since) => time_in_states(index, since, index.at),
        None => Fact::not_recorded("run states are not recorded for this run"),
    }
}

pub(super) fn time_in_states(
    index: &Index<'_>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Fact<Vec<StateTime>> {
    let spans = waits::states_within(index, from, to);
    let (merge, other): (Vec<_>, Vec<_>) = spans.into_iter().partition(waits_for_merge);
    let now = clock::stamp(to);
    let totals = totals_by_state_s(&other, &now)
        .and_then(|other| Ok((other, totals_by_state_s(&merge, &now)?)));
    match totals {
        Ok((other, merge)) => {
            let merge_s = merge.values().sum();
            let rows = other
                .into_iter()
                .map(|(state, seconds)| (state.as_str(), state_label(state), seconds))
                .chain([(WAITING_ON_MERGE, "waiting for the merge", merge_s)]);
            Fact::recorded(rows.filter_map(state_time).collect())
        }
        Err(e) => Fact::not_recorded(format!("{e:#}")),
    }
}

fn waits_for_merge(span: &RunStateSpan) -> bool {
    let item = span.classification.item_kind.as_deref();
    item.is_some_and(|kind| MERGE_ITEMS.contains(&kind))
}

fn state_label(state: RunActivityState) -> &'static str {
    match state {
        RunActivityState::Working => "working",
        RunActivityState::WaitingOnOperator => "waiting for the operator",
        RunActivityState::WaitingOnOrchestrator => "waiting for the orchestrator",
        RunActivityState::WaitingOnCapacity => "waiting for a worker",
        RunActivityState::WaitingOnDependency => "waiting for another task",
        RunActivityState::FinishedButNotClosed => "finished, not closed",
    }
}

fn state_time((state, label, seconds): (&'static str, &'static str, i64)) -> Option<StateTime> {
    let duration_s = u64::try_from(seconds).ok().filter(|s| *s > 0)?;
    Some(StateTime {
        state,
        label,
        duration_s,
        text: duration_text(duration_s),
    })
}

pub(super) fn fact_task_estimate(_task: &TaskRow) -> Fact<u64> {
    Fact::not_recorded("no Estimate line in tickets")
}

pub(super) fn fact_task_changed_files(index: &Index<'_>, task: &TaskRow) -> Fact<Vec<String>> {
    match index.facts.get(task.task_id.as_str()) {
        Some(found) if found.changed_files.recorded => {
            Fact::recorded(found.changed_files.files.iter().cloned().collect())
        }
        _ => git::changed_files(index.snapshot, &task.task_id),
    }
}

pub(super) fn fact_conflict_files(index: &Index<'_>, task: &TaskRow) -> Fact<Vec<DiveConflict>> {
    records::of_task(
        index,
        task,
        records::conflicts,
        "landing conflict file names are not recorded for this task",
    )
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
    recorded.extend(run.pr_merged_at.map(|at| Milestone {
        at,
        label: PR_MERGED.to_string(),
    }));
    recorded.extend(run.ended_at.map(|at| Milestone {
        at,
        label: "run closed".to_string(),
    }));
    recorded.retain(|m| m.at <= index.at);
    recorded.sort_by(|a, b| (a.at, &a.label).cmp(&(b.at, &b.label)));
    let not_recorded = [
        "brief confirmed",
        "spec approved",
        PR_MERGED,
        "MAP.md milestones",
    ];
    Fact::recorded(MilestonesLifecycle {
        recorded,
        not_recorded: not_recorded
            .into_iter()
            .filter(|label| *label != PR_MERGED || !run.merged_by(index.at))
            .map(String::from)
            .collect(),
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

pub(super) fn fact_task_compactions(
    index: &Index<'_>,
    task: &TaskRow,
) -> Fact<Vec<DiveCompaction>> {
    records::of_task(
        index,
        task,
        records::compactions,
        "compactions are not recorded for this task",
    )
}

pub(super) fn fact_task_questions(index: &Index<'_>, task: &TaskRow) -> Fact<Vec<DiveQuestion>> {
    records::of_task(
        index,
        task,
        records::questions,
        "questions and answers are not recorded for this task",
    )
}

pub(super) fn fact_task_recorded_waits(
    index: &Index<'_>,
    task: &TaskRow,
) -> Fact<Vec<RecordedWait>> {
    records::of_task(
        index,
        task,
        records::waits,
        "wait reasons are not recorded for this task",
    )
}

pub(super) fn fact_task_holds(index: &Index<'_>, task: &TaskRow) -> Fact<Vec<RecordedWait>> {
    match fact_task_recorded_waits(index, task) {
        Fact::Recorded { value } => {
            Fact::recorded(value.into_iter().filter(RecordedWait::is_hold).collect())
        }
        Fact::NotRecorded { .. } => Fact::not_recorded("holds are not recorded for this task"),
    }
}

pub(super) fn fact_auto_spawns(index: &Index<'_>) -> Fact<Vec<String>> {
    let spawns = records::auto_spawns(index);
    if spawns.is_empty() && !records::cover_the_run(index) {
        return Fact::not_recorded("auto spawns are not recorded for this run");
    }
    Fact::recorded(spawns)
}

pub(super) fn fact_auto_merge(index: &Index<'_>) -> Fact<String> {
    match records::auto_merge(index) {
        Some(text) => Fact::recorded(text),
        None => Fact::not_recorded("auto merge is not recorded for this run"),
    }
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
    let nothing_lands =
        snapshot.run.run_branch.is_none() || !snapshot.tasks.iter().any(TaskRow::is_work);
    if nothing_lands || (gate_after_work && index.open_work() == 0) {
        return Fact::recorded(TailEstimate::Range {
            p25: 0,
            p50: 0,
            p75: 0,
            samples: 0,
        });
    }
    let samples: Vec<u64> = done_runs(history).filter_map(gate_seconds).collect();
    let running_s = snapshot
        .gates
        .iter()
        .filter(|g| g.started_at <= index.at && g.ended_at.is_none_or(|end| end > index.at))
        .map(|g| replay::seconds(g.started_at, index.at))
        .max()
        .unwrap_or(0);
    Fact::recorded(match estimate(&samples) {
        TailEstimate::Range {
            p25,
            p50,
            p75,
            samples,
        } => TailEstimate::Range {
            p25: p25.saturating_sub(running_s),
            p50: p50.saturating_sub(running_s),
            p75: p75.saturating_sub(running_s),
            samples,
        },
        other => other,
    })
}

fn gate_seconds(run: &RunSnapshot) -> Option<u64> {
    run.gates.iter().any(|g| g.passed()).then(|| {
        run.gates
            .iter()
            .filter_map(|g| Some(replay::seconds(g.started_at, g.ended_at?)))
            .sum()
    })
}

pub(super) fn fact_finish_tail_ci(
    history: &ProjectHistory,
    index: &Index<'_>,
) -> Fact<TailEstimate> {
    if index.snapshot.run.is_local_only() {
        return Fact::recorded(TailEstimate::NotApplicable);
    }
    match fact_finish_tail_merge_wait(history, index) {
        Fact::Recorded {
            value: TailEstimate::Range { .. },
        } => Fact::recorded(TailEstimate::InMergeWait),
        _ => Fact::not_recorded("CI run duration is not recorded in the task ledger yet"),
    }
}

pub(super) fn fact_finish_tail_merge_wait(
    history: &ProjectHistory,
    index: &Index<'_>,
) -> Fact<TailEstimate> {
    let local_only = index.snapshot.run.is_local_only();
    let samples: Vec<u64> = done_runs(history)
        .filter(|run| run.run.is_local_only() == local_only)
        .filter_map(|run| match local_only {
            true => close_wait(run, run.run.ended_at?),
            false => close_wait(run, run.run.pr_merged_at?),
        })
        .collect();
    if samples.is_empty() && !local_only {
        return Fact::not_recorded("no past run has a recorded PR merge time");
    }
    Fact::recorded(estimate(&samples))
}

fn close_wait(run: &RunSnapshot, landed: DateTime<Utc>) -> Option<u64> {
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
    Some(replay::seconds(ready, landed))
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

pub(super) fn fact_plan_folder(snapshot: &RunSnapshot, project_root: &Path) -> Fact<PlanFolder> {
    match plan_folder::resolve(project_root, &snapshot.run.slug, &snapshot.tasks) {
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
    if let Some(merged) = run.pr_merged_at.filter(|_| run.merged_by(index.at)) {
        return Fact::recorded(PrMergeState {
            state: "merged",
            merged_at: Fact::recorded(clock::stamp(merged)),
        });
    }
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
