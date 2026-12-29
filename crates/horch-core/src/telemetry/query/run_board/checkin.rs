use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, Utc};
use serde::Serialize;

use super::replay::{self, StateAt};
use super::types::{
    CheckinVerdict, EventRow, Fact, HeldKind, Milestone, OperatorItem, ProjectHistory, RunSnapshot,
    TaskRow, TaskState, WaitKind, WorkerRow,
};
use super::{facts, headline, Index};
use crate::clock;

const STILL_S: u64 = 600;
const MIN_SAMPLES: usize = 3;
const STUCK_ROWS: usize = 5;
const CAPACITY_CAVEAT: &str = "assumes a free worker for every ready task";
const READY_CAUSES: [(&str, StuckKind, Unblocker, &str); 12] = [
    (
        "usage_limit",
        StuckKind::Capacity,
        Unblocker::Capacity,
        "ready, but the usage limit is reached",
    ),
    (
        "pool_pace",
        StuckKind::Capacity,
        Unblocker::Capacity,
        "ready, but the usage pool is used faster than its limit allows",
    ),
    (
        "load_limit",
        StuckKind::Capacity,
        Unblocker::Capacity,
        "ready, but the machine load is over its limit",
    ),
    (
        "worker_limit",
        StuckKind::Capacity,
        Unblocker::Capacity,
        "ready, but the maximum number of workers is running",
    ),
    (
        "harness_unavailable",
        StuckKind::Capacity,
        Unblocker::Capacity,
        "ready, but the agent CLI for its worker did not start",
    ),
    (
        "worker_on_its_way",
        StuckKind::Capacity,
        Unblocker::Capacity,
        "ready, and a worker is on its way",
    ),
    (
        "no_worker_spawned",
        StuckKind::NoWorker,
        Unblocker::Orchestrator,
        "ready, but the orchestrator has not started a worker for it",
    ),
    (
        "auto_spawn_paused",
        StuckKind::NoWorker,
        Unblocker::Orchestrator,
        "ready, but the automatic start of workers is paused",
    ),
    (
        "foreign_ledger",
        StuckKind::NoWorker,
        Unblocker::Orchestrator,
        "ready, but this ledger is a copy, and a copy starts no workers",
    ),
    (
        "own_overlap",
        StuckKind::OwnOverlap,
        Unblocker::Dependency,
        "ready, but another task holds the same Own files",
    ),
    (
        "exclusive",
        StuckKind::Exclusive,
        Unblocker::Dependency,
        "ready, but an exclusive task is in the way",
    ),
    (
        "shared_checkout",
        StuckKind::SharedCheckout,
        Unblocker::Dependency,
        "ready, but another task works in the shared checkout",
    ),
];
const HOLD_EVENTS: [&str; 2] = ["unlanded", "blocked"];
const REQUEUE_EVENTS: [&str; 3] = ["reaped", "requeued", "reopened"];

#[derive(Debug, Clone, Serialize)]
pub struct NeedsYou {
    pub held: Vec<HeldRow>,
    pub open_operator_questions: Fact<Vec<OperatorItem>>,
    pub operator_gates: Fact<Vec<OperatorItem>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeldRow {
    pub id: String,
    pub label: String,
    pub seq: i64,
    pub title: String,
    pub held_kind: HeldKind,
    pub reason: String,
    pub age_s: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StuckCard {
    pub rows: Vec<StuckRow>,
    pub more_rows: usize,
    pub more_tasks: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StuckKind {
    Still,
    OwnOverlap,
    Exclusive,
    SharedCheckout,
    Capacity,
    NoWorker,
    ReadyNotRecorded,
    BlockedBy,
}

impl StuckKind {
    fn priority(self) -> u8 {
        match self {
            StuckKind::Still => 0,
            StuckKind::OwnOverlap | StuckKind::Exclusive | StuckKind::SharedCheckout => 1,
            StuckKind::Capacity | StuckKind::NoWorker | StuckKind::ReadyNotRecorded => 2,
            StuckKind::BlockedBy => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Unblocker {
    #[serde(rename = "operator")]
    Operator,
    #[serde(rename = "orchestrator")]
    Orchestrator,
    #[serde(rename = "capacity")]
    Capacity,
    #[serde(rename = "dependency")]
    Dependency,
    #[serde(rename = "capacity or orchestrator")]
    CapacityOrOrchestrator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StuckRow {
    pub kind: StuckKind,
    pub unblocker: Unblocker,
    pub text: String,
    pub tasks: Vec<String>,
    pub path: String,
    pub holders: Vec<String>,
    pub age_s: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TaskCounts {
    pub done: u64,
    pub running: u64,
    pub landing: u64,
    pub queued: u64,
    pub held: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TimeLeft {
    Zero,
    NoEstimate {
        chain_length: usize,
        tasks: Vec<String>,
        thin_count: usize,
    },
    Range {
        p25: u64,
        p50: u64,
        p75: u64,
        chain_length: usize,
        tasks: Vec<String>,
        thin_count: usize,
        rough_count: usize,
        caveat: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActualAgainstEstimate {
    pub tasks: usize,
    pub actual_s: u64,
    pub estimate_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WhoRow {
    pub id: String,
    pub label: String,
    pub title: String,
    pub state: Option<TaskState>,
    pub role: Option<String>,
    pub record_id: Option<String>,
    pub worktree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_worker_count: Option<usize>,
    pub note: Option<String>,
    pub note_age_s: Option<u64>,
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<WhoRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlowStrip {
    pub batches: Vec<StripBatch>,
    pub milestones: Vec<Milestone>,
    pub as_of: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StripBatch {
    pub index: usize,
    pub label: String,
    pub columns: Vec<StripColumn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StripColumn {
    pub label: String,
    pub tasks: Vec<String>,
    pub done: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TaskEstimate {
    pub(super) quartiles: [u64; 3],
    pub(super) rough: bool,
}

impl TaskEstimate {
    pub(super) fn firm(quartiles: [u64; 3]) -> TaskEstimate {
        TaskEstimate {
            quartiles,
            rough: false,
        }
    }

    fn rough(quartiles: [u64; 3]) -> TaskEstimate {
        TaskEstimate {
            quartiles,
            rough: true,
        }
    }
}

pub(super) type Estimates<'a> = BTreeMap<&'a str, Option<TaskEstimate>>;

pub(super) fn verdict(index: &Index<'_>, history: &ProjectHistory) -> CheckinVerdict {
    let estimates = open_task_estimates(index, history);
    CheckinVerdict {
        needs_you: needs_you(index),
        stuck: stuck(index),
        counts: counts(index),
        time_left: critical_path(index, &estimates),
        next_milestone: next_milestone(index),
        actual_against_estimate: actual_against_estimate(index),
        who_works: who_works(index),
        flow_strip: flow_strip(index),
    }
}

pub(super) fn open_task_estimates<'a>(
    index: &Index<'a>,
    history: &ProjectHistory,
) -> Estimates<'a> {
    let run_samples = samples(index.snapshot, index.at);
    let project_samples: Vec<Sample<'_>> = history
        .runs
        .iter()
        .filter(|run| run.run.run_id != index.snapshot.run.run_id)
        .flat_map(|run| samples(run, index.at))
        .collect();
    let claims = first_claims(index.snapshot);
    open_work(index)
        .map(|task| {
            let quartiles = lookup(
                facts::fact_task_estimate(task),
                task,
                [&run_samples, &project_samples],
            );
            let elapsed = elapsed_s(index, task, &claims);
            let remaining = quartiles.map(|found| TaskEstimate {
                quartiles: found.quartiles.map(|v| v.saturating_sub(elapsed)),
                ..found
            });
            (task.task_id.as_str(), remaining)
        })
        .collect()
}

pub(super) fn critical_path(index: &Index<'_>, estimates: &Estimates<'_>) -> TimeLeft {
    let mut memo: BTreeMap<&str, Chain> = BTreeMap::new();
    for id in estimates.keys() {
        chain_to(id, index, estimates, &mut memo, &mut BTreeSet::new());
    }
    let Some(best) = memo.into_values().max_by_key(Chain::rank) else {
        return TimeLeft::Zero;
    };
    let tasks: Vec<String> = best.tasks.iter().map(|t| t.to_string()).collect();
    if best.sum[1] == 0 && best.thin > 0 {
        return TimeLeft::NoEstimate {
            chain_length: tasks.len(),
            tasks,
            thin_count: best.thin,
        };
    }
    TimeLeft::Range {
        p25: best.sum[0],
        p50: best.sum[1],
        p75: best.sum[2],
        chain_length: tasks.len(),
        tasks,
        thin_count: best.thin,
        rough_count: best.rough,
        caveat: CAPACITY_CAVEAT,
    }
}

fn needs_you(index: &Index<'_>) -> NeedsYou {
    let (held, operator_gates) = match facts::fact_operator_gates(index) {
        Fact::Recorded { value } => (value.held, value.other_gates),
        Fact::NotRecorded { reason } => (Vec::new(), Fact::not_recorded(reason)),
    };
    let mut held: Vec<HeldRow> = held
        .into_iter()
        .filter_map(|hold| {
            let task = index.tasks.get(hold.id.as_str())?;
            let since = last_event_at(index, task, &HOLD_EVENTS).unwrap_or(task.created_at);
            Some(HeldRow {
                label: task.label(),
                seq: task.seq,
                title: task.title.clone(),
                held_kind: hold.held_kind,
                reason: hold.reason,
                age_s: replay::seconds(since, index.at),
                id: hold.id,
            })
        })
        .collect();
    held.sort_by_key(|row| (Reverse(row.age_s), row.seq));
    NeedsYou {
        held,
        open_operator_questions: facts::fact_open_questions(index),
        operator_gates,
    }
}

struct StuckItem<'a> {
    kind: StuckKind,
    unblocker: Unblocker,
    text: String,
    task: &'a TaskRow,
    path: String,
    holders: Vec<String>,
    age_s: u64,
}

fn stuck(index: &Index<'_>) -> StuckCard {
    let items: Vec<StuckItem<'_>> = index
        .visible
        .iter()
        .filter(|task| task.is_work())
        .filter_map(|task| classify(index, task))
        .collect();
    let mut rows = group_stuck(index, items);
    rows.sort_by_key(|(seq, row)| (row.kind.priority(), Reverse(row.age_s), *seq));
    let rest = rows.split_off(rows.len().min(STUCK_ROWS));
    StuckCard {
        rows: rows.into_iter().map(|(_, row)| row).collect(),
        more_rows: rest.len(),
        more_tasks: rest.iter().map(|(_, row)| row.tasks.len()).sum(),
    }
}

fn group_stuck(index: &Index<'_>, items: Vec<StuckItem<'_>>) -> Vec<(i64, StuckRow)> {
    type Key = (StuckKind, String, String, Vec<String>);
    let mut groups: BTreeMap<Key, (i64, StuckRow)> = BTreeMap::new();
    for item in items {
        let id = item.task.task_id.as_str();
        let place = index.group_of.get(id).map_or(id, String::as_str);
        let key = (
            item.kind,
            place.to_string(),
            item.path.clone(),
            item.holders.clone(),
        );
        let (seq, row) = groups.entry(key).or_insert_with(|| {
            (
                item.task.seq,
                StuckRow {
                    kind: item.kind,
                    unblocker: item.unblocker,
                    text: item.text,
                    tasks: Vec::new(),
                    path: item.path,
                    holders: item.holders,
                    age_s: 0,
                },
            )
        });
        *seq = (*seq).min(item.task.seq);
        row.tasks.push(id.to_string());
        row.age_s = row.age_s.max(item.age_s);
    }
    groups
        .into_values()
        .map(|(seq, mut row)| {
            let tasks: Vec<&str> = row.tasks.iter().map(String::as_str).collect();
            row.text = format!("{}: {}", short_ids(index, &tasks), row.text);
            (seq, row)
        })
        .collect()
}

fn classify<'a>(index: &Index<'_>, task: &'a TaskRow) -> Option<StuckItem<'a>> {
    match state_of(index, &task.task_id) {
        TaskState::Running | TaskState::Landing => still(index, task),
        TaskState::Queued => Some(queued_wait(index, task)),
        _ => None,
    }
}

fn still<'a>(index: &Index<'_>, task: &'a TaskRow) -> Option<StuckItem<'a>> {
    let claimed = active_worker(index, &task.task_id).and_then(|w| w.claimed_at);
    let last_event = task_events(index, &task.task_id).last().map(|e| e.at);
    let since = claimed.max(last_event).unwrap_or(task.created_at);
    let age_s = replay::seconds(since, index.at);
    (age_s >= STILL_S).then(|| StuckItem {
        kind: StuckKind::Still,
        unblocker: Unblocker::Orchestrator,
        text: format!("no progress for {}", headline::duration_text(age_s)),
        task,
        path: String::new(),
        holders: Vec::new(),
        age_s,
    })
}

fn queued_wait<'a>(index: &Index<'_>, task: &'a TaskRow) -> StuckItem<'a> {
    let queued_since = last_event_at(index, task, &REQUEUE_EVENTS).unwrap_or(task.created_at);
    let blockers = index.blockers_of(&task.task_id);
    let mut open: Vec<&str> = blockers
        .iter()
        .copied()
        .filter(|b| state_of(index, b) != TaskState::Done)
        .collect();
    open.sort_unstable();
    if !open.is_empty() {
        return blocked_by(index, task, &open, queued_since);
    }
    let blockers_done = blockers
        .iter()
        .filter_map(|b| index.tasks.get(b).and_then(|t| t.finished_at))
        .filter(|done| *done <= index.at)
        .max();
    let ready_since = queued_since.max(blockers_done.unwrap_or(queued_since));
    let age_s = replay::seconds(ready_since, index.at);
    ready_wait(index, task, age_s)
}

fn blocked_by<'a>(
    index: &Index<'_>,
    task: &'a TaskRow,
    open: &[&str],
    queued_since: DateTime<Utc>,
) -> StuckItem<'a> {
    let states: Vec<TaskState> = open.iter().map(|b| state_of(index, b)).collect();
    let unblocker = if states.contains(&TaskState::Cancelled) {
        Unblocker::Orchestrator
    } else if states.contains(&TaskState::Held) {
        Unblocker::Operator
    } else {
        Unblocker::Dependency
    };
    StuckItem {
        kind: StuckKind::BlockedBy,
        unblocker,
        text: format!("waits on {}", short_ids(index, open)),
        task,
        path: String::new(),
        holders: open.iter().map(|b| b.to_string()).collect(),
        age_s: replay::seconds(queued_since, index.at),
    }
}

fn ready_wait<'a>(index: &Index<'_>, task: &'a TaskRow, age_s: u64) -> StuckItem<'a> {
    let item = |kind, unblocker, text: String, path: String, holders: Vec<String>| StuckItem {
        kind,
        unblocker,
        text,
        task,
        path,
        holders,
        age_s,
    };
    let Fact::Recorded { value: waits } = facts::fact_task_wait_reasons(index, task) else {
        let (kind, unblocker, text) = ready_cause(&Fact::not_recorded(""));
        return item(kind, unblocker, text, String::new(), Vec::new());
    };
    let current = waits.segments.last().filter(|s| s.end == index.end);
    let conflict = current.and_then(|segment| match segment.kind {
        WaitKind::OwnOverlap => Some((StuckKind::OwnOverlap, "Own overlaps")),
        WaitKind::Exclusive => Some((StuckKind::Exclusive, "exclusive task, waits for")),
        WaitKind::SharedCheckout => Some((StuckKind::SharedCheckout, "shared checkout, waits for")),
        WaitKind::BlockedBy | WaitKind::NoWorker => None,
    });
    match (conflict, current) {
        (Some((kind, label)), Some(segment)) => {
            let holders: Vec<&str> = segment.holders.iter().map(String::as_str).collect();
            let path = overlap_path(index, &task.task_id, &holders);
            let text = format!("{label} {}", short_ids(index, &holders));
            item(
                kind,
                Unblocker::Dependency,
                text,
                path,
                segment.holders.clone(),
            )
        }
        _ => {
            let (kind, unblocker, text) = ready_cause(&waits.ready_cause);
            item(kind, unblocker, text, String::new(), Vec::new())
        }
    }
}

fn ready_cause(cause: &Fact<String>) -> (StuckKind, Unblocker, String) {
    let known = match cause {
        Fact::Recorded { value } => READY_CAUSES.iter().find(|(cause, ..)| cause == value),
        Fact::NotRecorded { .. } => None,
    };
    let (kind, unblocker, text) = known.map_or(
        (
            StuckKind::ReadyNotRecorded,
            Unblocker::CapacityOrOrchestrator,
            "ready, but it has no worker, and why is not recorded yet",
        ),
        |(_, kind, unblocker, text)| (*kind, *unblocker, *text),
    );
    (kind, unblocker, text.to_string())
}

fn overlap_path(index: &Index<'_>, task: &str, holders: &[&str]) -> String {
    let own = |id: &str| index.own.get(id).cloned().unwrap_or_default();
    let theirs: Vec<&str> = holders.iter().flat_map(|h| own(h)).collect();
    own(task)
        .into_iter()
        .find(|mine| theirs.iter().any(|p| replay::paths_overlap(mine, p)))
        .unwrap_or_default()
        .to_string()
}

fn counts(index: &Index<'_>) -> TaskCounts {
    let mut counts = TaskCounts::default();
    for task in index.visible.iter().filter(|t| t.is_work()) {
        let slot = match state_of(index, &task.task_id) {
            TaskState::Done => &mut counts.done,
            TaskState::Running => &mut counts.running,
            TaskState::Landing => &mut counts.landing,
            TaskState::Queued => &mut counts.queued,
            TaskState::Held => &mut counts.held,
            TaskState::Future | TaskState::Cancelled => continue,
        };
        *slot += 1;
    }
    counts
}

fn next_milestone(index: &Index<'_>) -> String {
    let mut waves: BTreeMap<(usize, i64), (u64, u64)> = BTreeMap::new();
    for task in index.visible.iter().filter(|t| t.is_work()) {
        let state = state_of(index, &task.task_id);
        let (Some(wave), true) = (task.wave, state.is_open() || state == TaskState::Done) else {
            continue;
        };
        let batch = index.batch_of.get(&task.task_id).copied().unwrap_or(0);
        let (done, total) = waves.entry((batch, wave)).or_default();
        *total += 1;
        *done += u64::from(state == TaskState::Done);
    }
    if let Some(((_, wave), (done, total))) = waves.iter().find(|(_, (d, t))| d < t) {
        return format!("wave {wave} landed · {done} of {total} done");
    }
    match open_work(index).count() {
        0 => {}
        1 => return "1 open task done".to_string(),
        open => return format!("{open} open tasks done"),
    }
    let gate_green = index
        .snapshot
        .gates
        .iter()
        .any(|g| g.passed() && g.ended_at.is_some_and(|end| end <= index.at));
    match (gate_green, index.snapshot.run.is_local_only()) {
        (false, _) => "run gate green",
        (true, true) => "run closed",
        (true, false) => "PR merged",
    }
    .to_string()
}

fn actual_against_estimate(index: &Index<'_>) -> Fact<ActualAgainstEstimate> {
    let claims = first_claims(index.snapshot);
    let mut reason = None;
    let mut total = ActualAgainstEstimate {
        tasks: 0,
        actual_s: 0,
        estimate_s: 0,
    };
    for task in index.visible.iter().filter(|t| t.is_work()) {
        let Some(actual) = sample_seconds(task, &claims, index.at) else {
            continue;
        };
        match facts::fact_task_estimate(task) {
            Fact::Recorded { value } => {
                total.tasks += 1;
                total.actual_s += actual;
                total.estimate_s += value;
            }
            Fact::NotRecorded { reason: why } => {
                reason.get_or_insert(why);
            }
        }
    }
    match (total.tasks, reason) {
        (0, reason) => Fact::not_recorded(
            reason.unwrap_or_else(|| "no done task has an Estimate line".to_string()),
        ),
        _ => Fact::recorded(total),
    }
}

fn who_works(index: &Index<'_>) -> Vec<WhoRow> {
    let mut rows: Vec<WhoRow> = Vec::new();
    let mut group_rows: BTreeMap<&str, usize> = BTreeMap::new();
    let active: Vec<&TaskRow> = index
        .visible
        .iter()
        .copied()
        .filter(|t| {
            matches!(
                state_of(index, &t.task_id),
                TaskState::Running | TaskState::Landing
            )
        })
        .collect();
    let mut workers_in: BTreeMap<&str, usize> = BTreeMap::new();
    for group in active
        .iter()
        .filter_map(|t| index.snapshot.worktree_group_of(t))
    {
        *workers_in.entry(group).or_default() += 1;
    }
    for task in active {
        let row = who_row(index, task, &workers_in);
        let Some(group) = index.group_of.get(&task.task_id) else {
            rows.push(row);
            continue;
        };
        let slot = *group_rows.entry(group.as_str()).or_insert_with(|| {
            rows.push(group_row(index, group));
            rows.len() - 1
        });
        rows[slot].members.push(row);
    }
    rows
}

fn group_row(index: &Index<'_>, group: &str) -> WhoRow {
    let title = index
        .groups
        .iter()
        .find(|g| g.id == group)
        .map(|g| g.title_pattern.clone())
        .unwrap_or_default();
    WhoRow {
        id: group.to_string(),
        label: group.to_string(),
        title,
        state: None,
        role: None,
        record_id: None,
        worktree: None,
        worktree_group: None,
        group_worker_count: None,
        note: None,
        note_age_s: None,
        command: None,
        members: Vec::new(),
    }
}

fn who_row(index: &Index<'_>, task: &TaskRow, workers_in: &BTreeMap<&str, usize>) -> WhoRow {
    let worktree_group = index.snapshot.worktree_group_of(task);
    let worker = active_worker(index, &task.task_id);
    let note = task_events(index, &task.task_id)
        .into_iter()
        .rev()
        .find(|e| e.kind == "progress");
    WhoRow {
        id: task.task_id.clone(),
        label: task.label(),
        title: task.title.clone(),
        state: Some(state_of(index, &task.task_id)),
        role: worker.and_then(|w| w.role.clone()),
        record_id: worker.and_then(|w| w.legacy_record_id.clone()),
        worktree: worktree_path(index.snapshot, &task.task_id),
        worktree_group: worktree_group.map(String::from),
        group_worker_count: worktree_group.and_then(|group| workers_in.get(group).copied()),
        note: note.map(|e| e.text.clone()),
        note_age_s: note.map(|e| replay::seconds(e.at, index.at)),
        command: Some(format!("horch ledger show T-{}", task.seq)),
        members: Vec::new(),
    }
}

fn worktree_path(snapshot: &RunSnapshot, task: &str) -> Option<String> {
    let mine: Vec<_> = snapshot.worktrees_of(task).collect();
    mine.iter()
        .find(|w| matches!(w.status.as_str(), "open" | "landing"))
        .or(mine.last())
        .map(|w| w.path.clone())
}

fn flow_strip(index: &Index<'_>) -> FlowStrip {
    let batches = index
        .batches
        .iter()
        .map(|batch| {
            let mut columns: BTreeMap<(i64, String), StripColumn> = BTreeMap::new();
            for id in &batch.tasks {
                let (order, label) = index
                    .columns
                    .get(id)
                    .map_or((0, "d0".to_string()), |c| (c.index, c.label.clone()));
                let column = columns
                    .entry((order, label.clone()))
                    .or_insert_with(|| StripColumn {
                        label,
                        tasks: Vec::new(),
                        done: 0,
                    });
                column.tasks.push(id.clone());
                column.done += usize::from(state_of(index, id) == TaskState::Done);
            }
            StripBatch {
                index: batch.index,
                label: batch.label.clone(),
                columns: columns.into_values().collect(),
            }
        })
        .collect();
    let milestones = match facts::fact_milestones_lifecycle(index) {
        Fact::Recorded { value } => value.recorded,
        Fact::NotRecorded { .. } => Vec::new(),
    };
    FlowStrip {
        batches,
        milestones,
        as_of: clock::stamp(index.at),
    }
}

struct Sample<'a> {
    persona: Option<&'a str>,
    work_kind: Option<&'a str>,
    seconds: u64,
}

fn samples(snapshot: &RunSnapshot, as_of: DateTime<Utc>) -> Vec<Sample<'_>> {
    let claims = first_claims(snapshot);
    snapshot
        .tasks
        .iter()
        .filter(|t| t.is_work() && t.status == "done")
        .filter_map(|task| {
            Some(Sample {
                persona: task.primary_persona.as_deref(),
                work_kind: task.work_kind.as_deref(),
                seconds: sample_seconds(task, &claims, as_of)?,
            })
        })
        .collect()
}

fn sample_seconds(
    task: &TaskRow,
    claims: &BTreeMap<&str, DateTime<Utc>>,
    as_of: DateTime<Utc>,
) -> Option<u64> {
    let finished = task.finished_at.filter(|f| *f <= as_of)?;
    let claimed = claims.get(task.task_id.as_str())?;
    (task.status == "done").then(|| replay::seconds(*claimed, finished))
}

fn first_claims(snapshot: &RunSnapshot) -> BTreeMap<&str, DateTime<Utc>> {
    let workers = snapshot
        .workers
        .iter()
        .filter_map(|w| Some((w.task_id.as_deref()?, w.claimed_at?)));
    let events = snapshot
        .events
        .iter()
        .filter(|e| e.kind == "claimed")
        .filter_map(|e| Some((e.task_id.as_deref()?, e.at)));
    let mut first: BTreeMap<&str, DateTime<Utc>> = BTreeMap::new();
    for (task, at) in workers.chain(events) {
        first
            .entry(task)
            .and_modify(|t| *t = (*t).min(at))
            .or_insert(at);
    }
    first
}

fn lookup(recorded: Fact<u64>, task: &TaskRow, pools: [&[Sample<'_>]; 2]) -> Option<TaskEstimate> {
    if let Fact::Recorded { value } = recorded {
        return Some(TaskEstimate::firm([value; 3]));
    }
    same_persona(task, pools)
        .map(TaskEstimate::firm)
        .or_else(|| {
            pools
                .iter()
                .find_map(|pool| quartiles_of(pool, None, None, 1))
                .map(TaskEstimate::rough)
        })
}

fn same_persona(task: &TaskRow, pools: [&[Sample<'_>]; 2]) -> Option<[u64; 3]> {
    let persona = task.primary_persona.as_deref()?;
    let kind = task.work_kind.as_deref();
    pools.iter().find_map(|pool| {
        kind.and_then(|k| quartiles_of(pool, Some(persona), Some(k), MIN_SAMPLES))
            .or_else(|| quartiles_of(pool, Some(persona), None, MIN_SAMPLES))
    })
}

fn quartiles_of(
    pool: &[Sample<'_>],
    persona: Option<&str>,
    kind: Option<&str>,
    min_samples: usize,
) -> Option<[u64; 3]> {
    let seconds: Vec<u64> = pool
        .iter()
        .filter(|s| persona.is_none() || s.persona == persona)
        .filter(|s| kind.is_none() || s.work_kind == kind)
        .map(|s| s.seconds)
        .collect();
    (seconds.len() >= min_samples)
        .then(|| replay::quartiles(&seconds))
        .flatten()
}

fn elapsed_s(index: &Index<'_>, task: &TaskRow, claims: &BTreeMap<&str, DateTime<Utc>>) -> u64 {
    let working = matches!(
        state_of(index, &task.task_id),
        TaskState::Running | TaskState::Landing
    );
    match claims.get(task.task_id.as_str()) {
        Some(claimed) if working && *claimed <= index.at => replay::seconds(*claimed, index.at),
        _ => 0,
    }
}

#[derive(Debug, Clone, Default)]
struct Chain<'a> {
    sum: [u64; 3],
    thin: usize,
    rough: usize,
    tasks: Vec<&'a str>,
    tail_seq: i64,
}

impl Chain<'_> {
    fn rank(&self) -> (u64, usize, Reverse<i64>) {
        (self.sum[1], self.tasks.len(), Reverse(self.tail_seq))
    }
}

fn chain_to<'a>(
    id: &'a str,
    index: &Index<'a>,
    estimates: &Estimates<'a>,
    memo: &mut BTreeMap<&'a str, Chain<'a>>,
    visiting: &mut BTreeSet<&'a str>,
) -> Chain<'a> {
    if let Some(chain) = memo.get(id) {
        return chain.clone();
    }
    if !visiting.insert(id) {
        return Chain::default();
    }
    let blockers: Vec<&str> = index
        .blockers_of(id)
        .into_iter()
        .filter(|b| estimates.contains_key(b) && !visiting.contains(b))
        .collect();
    let mut chain = blockers
        .into_iter()
        .map(|b| chain_to(b, index, estimates, memo, visiting))
        .max_by_key(Chain::rank)
        .unwrap_or_default();
    let estimate = estimates.get(id).copied().flatten();
    let own = estimate.map_or([0; 3], |e| e.quartiles);
    for (total, part) in chain.sum.iter_mut().zip(own) {
        *total += part;
    }
    chain.thin += usize::from(estimate.is_none());
    chain.rough += usize::from(estimate.is_some_and(|e| e.rough));
    chain.tasks.push(id);
    chain.tail_seq = index.tasks.get(id).map_or(0, |t| t.seq);
    visiting.remove(id);
    memo.insert(id, chain.clone());
    chain
}

fn open_work<'a, 'b>(index: &'b Index<'a>) -> impl Iterator<Item = &'a TaskRow> + 'b {
    index
        .visible
        .iter()
        .copied()
        .filter(|t| t.is_work() && state_of(index, &t.task_id).is_open())
}

fn state_of(index: &Index<'_>, task: &str) -> TaskState {
    index
        .states
        .get(task)
        .map_or(TaskState::Queued, |s: &StateAt| s.state)
}

fn task_events<'a>(index: &Index<'a>, task: &str) -> Vec<&'a EventRow> {
    index
        .events
        .get(task)
        .map(|events| {
            events
                .iter()
                .copied()
                .filter(|e| e.at <= index.at)
                .collect()
        })
        .unwrap_or_default()
}

fn last_event_at(index: &Index<'_>, task: &TaskRow, kinds: &[&str]) -> Option<DateTime<Utc>> {
    task_events(index, &task.task_id)
        .iter()
        .rev()
        .find(|e| e.mail_id.is_none() && kinds.contains(&e.kind.as_str()))
        .map(|e| e.at)
}

fn active_worker<'a>(index: &Index<'a>, task: &str) -> Option<&'a WorkerRow> {
    index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(task))
        .filter(|w| w.claimed_at.is_some_and(|c| c <= index.at))
        .filter(|w| w.ended_at.is_none_or(|e| e > index.at))
        .max_by_key(|w| w.claimed_at)
}

fn short_ids(index: &Index<'_>, ids: &[&str]) -> String {
    ids.iter()
        .map(|id| {
            index
                .tasks
                .get(id)
                .map_or_else(|| id.to_string(), |t| format!("T-{}", t.seq))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::SpawnRefusalReason;

    fn task(persona: &str, kind: Option<&str>) -> TaskRow {
        TaskRow {
            task_id: "t".into(),
            seq: 1,
            title: "t".into(),
            task_file: None,
            spec_ref: None,
            primary_persona: Some(persona.into()),
            work_kind: kind.map(String::from),
            parallel: true,
            wave: None,
            worktree_mode: "worktree".into(),
            worktree_group: None,
            kind: "work".into(),
            parent_task_id: None,
            status: "queued".into(),
            held_reason: None,
            attempts: 0,
            summary: None,
            has_ticket_snapshot: false,
            created_at: DateTime::<Utc>::UNIX_EPOCH,
            finished_at: None,
        }
    }

    fn sample(persona: &str, seconds: u64) -> Sample<'_> {
        Sample {
            persona: Some(persona),
            work_kind: Some("feature"),
            seconds,
        }
    }

    #[test]
    fn lookup_level_1_a_recorded_ticket_estimate_wins_over_history() {
        let run = [sample("dev", 10), sample("dev", 20), sample("dev", 30)];
        let found = lookup(
            Fact::recorded(900),
            &task("dev", Some("feature")),
            [&run, &[]],
        );
        assert_eq!(found, Some(TaskEstimate::firm([900, 900, 900])));
    }

    #[test]
    fn lookup_level_7_without_a_persona_takes_every_finished_task_of_the_run_as_rough() {
        let mut nobody = task("dev", None);
        nobody.primary_persona = None;
        let run = [sample("dev", 10), sample("ops", 20), sample("dev", 30)];
        let project = [sample("dev", 900)];
        assert_eq!(
            lookup(Fact::not_recorded("x"), &nobody, [&run, &project]),
            Some(TaskEstimate::rough([15, 20, 25]))
        );
    }

    #[test]
    fn lookup_level_8_takes_1_finished_task_of_a_past_run_as_rough() {
        let project = [sample("ops", 600)];
        assert_eq!(
            lookup(Fact::not_recorded("x"), &task("dev", None), [&[], &project]),
            Some(TaskEstimate::rough([600, 600, 600]))
        );
    }

    #[test]
    fn lookup_without_any_finished_task_is_thin_history() {
        assert_eq!(
            lookup(Fact::not_recorded("x"), &task("dev", None), [&[], &[]]),
            None
        );
    }

    #[test]
    fn card_2_every_spawn_refusal_has_a_plain_sentence_and_an_unblocker() {
        for refusal in SpawnRefusalReason::ALL {
            let expected = match refusal {
                SpawnRefusalReason::ForeignLedger | SpawnRefusalReason::AutoSpawnPaused => {
                    (StuckKind::NoWorker, Unblocker::Orchestrator)
                }
                _ => (StuckKind::Capacity, Unblocker::Capacity),
            };
            let (kind, unblocker, text) = ready_cause(&Fact::recorded(refusal.to_string()));
            assert_eq!((kind, unblocker), expected, "{refusal}");
            assert!(!text.contains(refusal.as_str()), "{text}");
        }
    }

    #[test]
    fn card_2_an_unknown_recorded_cause_stays_capacity_or_orchestrator() {
        let (kind, unblocker, _) = ready_cause(&Fact::recorded("other".to_string()));
        assert_eq!(
            (kind, unblocker),
            (
                StuckKind::ReadyNotRecorded,
                Unblocker::CapacityOrOrchestrator
            )
        );
    }
}
