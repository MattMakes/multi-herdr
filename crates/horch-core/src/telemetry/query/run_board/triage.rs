use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, Utc};
use serde::Serialize;

use super::headline::duration_text;
use super::replay::{paths_overlap, seconds};
use super::types::{
    EventRow, Fact, Milestone, TaskRow, TriageVerdict, WaitKind, WaitSegment, WorkerRow,
};
use super::{dives, facts, waits, Index};
use crate::clock;
use crate::taskledger::model::{RunActivityState, StepName};

const IDLE_GAP_S: u64 = 3600;
const NO_WORKER_MIN_S: u64 = 600;
const TOP_PROBLEMS: usize = 5;
const TOP_LANE_RESOURCES: usize = 5;
const TOP_SINGLE_TASK_LANES: usize = 24;
const FAN_OUT_MIN: usize = 3;
const ENDINGS_SHOWN: usize = 100;

const GROUP_TAIL: [StepName; 3] = [StepName::Recheck, StepName::Land, StepName::Cleanup];
const BY_WORKTREE: &str = "worktree";
const BY_RESOURCE: &str = "resource";

const WORKING: &str = "working";
const ON_OPERATOR: &str = "waiting_on_operator";
const ON_ORCHESTRATOR: &str = "waiting_on_orchestrator";
const ON_CAPACITY: &str = "waiting_on_capacity";
const ON_DEPENDENCY: &str = "waiting_on_dependency";
const NOT_CLOSED: &str = "finished_but_not_closed";
const CAUSE_NOT_RECORDED: &str = "cause_not_recorded";
const WALL_H: &str = "wall-h";
const TASK_H: &str = "task-h";
const WORKER_H: &str = "worker-h";

const SECTION_TITLE_WORDS: usize = 3;
const VACUOUS_KEYWORDS: [&str; 3] = ["not done", "gotchas", "gotcha"];
const VACUOUS_ANSWERS: [&str; 5] = ["nothing", "none", "no gotchas", "no gotcha", "n/a"];

#[derive(Debug, Clone, Serialize)]
pub struct HoursByState {
    pub source: &'static str,
    pub window_s: u64,
    pub states: BTreeMap<&'static str, Fact<u64>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub kind: &'static str,
    pub unit: &'static str,
    pub duration_s: u64,
    pub evidence: String,
    pub preventable_by: Vec<&'static str>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WentWell {
    pub one_attempt: Share,
    pub no_failed_step: Share,
    pub parallel_waves: ParallelWaves,
    pub best_clean_fanout: Option<CleanFanOut>,
    pub on_or_under_estimate: Fact<Share>,
    pub worktrees_used: usize,
    pub workers_per_worktree: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Share {
    pub count: u64,
    pub total: u64,
    pub percent: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParallelWaves {
    pub full: u64,
    pub total: u64,
    pub widest: Option<WaveRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaveRef {
    pub batch: usize,
    pub wave: i64,
    pub tasks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanFanOut {
    pub group: String,
    pub members: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskEndings {
    pub total: usize,
    pub not_done: usize,
    pub gotcha: usize,
    pub check_first_pass: usize,
    pub checked: usize,
    pub rows: Vec<TaskEnding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskEnding {
    pub task: String,
    pub summary_preview: Option<String>,
    pub not_done: Option<String>,
    pub gotcha: Option<String>,
    pub check_first_pass: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineLanes {
    pub window: Span,
    pub lanes: Vec<Lane>,
    pub lanes_by_worktree: Vec<Lane>,
    pub worktree_lanes_hidden: usize,
    pub default_lanes_mode: &'static str,
    pub idle_gaps: Vec<IdleGap>,
    pub milestones: Vec<Milestone>,
    pub longest_chain: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lane {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub resource: Option<String>,
    pub wait_s: u64,
    pub items: Vec<LaneItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaneItem {
    pub id: String,
    pub label: String,
    pub link: String,
    pub count: usize,
    pub folded_waits: usize,
    pub waits: Vec<LaneWait>,
    pub work: Option<Span>,
    pub landing: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaneWait {
    pub kind: WaitKind,
    #[serde(flatten)]
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Span {
    pub start: String,
    pub end: String,
    pub duration_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdleGap {
    #[serde(flatten)]
    pub span: Span,
    pub cause: Fact<String>,
}

pub(super) fn verdict(index: &Index<'_>, false_waits: &BTreeMap<String, u64>) -> TriageVerdict {
    let run = Run::new(index);
    TriageVerdict {
        hours_by_state: hours_by_state(&run),
        waits_by_reason: facts::fact_waits_by_reason(index, run.end),
        problems: problems(&run, false_waits),
        went_well: went_well(&run),
        how_tasks_ended: how_tasks_ended(&run),
        lanes: lanes(&run),
    }
}

pub(super) fn sweep_window_states(
    index: &Index<'_>,
    window_start: DateTime<Utc>,
    window_end: DateTime<Utc>,
) -> BTreeMap<&'static str, u64> {
    let mut points: Vec<(DateTime<Utc>, i64, usize)> = Vec::new();
    let counters = [
        claim_spans(index, window_end),
        all_held_spans(index, window_end),
        open_spans(index, window_end),
        blocker_spans(index, window_end),
    ];
    for (counter, spans) in counters.iter().enumerate() {
        for &(from, to) in spans {
            let (from, to) = (from.max(window_start), to.min(window_end));
            if from < to {
                points.push((from, 1, counter));
                points.push((to, -1, counter));
            }
        }
    }
    points.sort_unstable();
    let mut totals: BTreeMap<&'static str, u64> = [
        WORKING,
        ON_OPERATOR,
        ON_DEPENDENCY,
        NOT_CLOSED,
        CAUSE_NOT_RECORDED,
    ]
    .into_iter()
    .map(|s| (s, 0))
    .collect();
    let mut active = [0_i64; 4];
    let mut cursor = window_start;
    for (at, delta, counter) in points {
        *totals.entry(sweep_state(active)).or_default() += seconds(cursor, at);
        cursor = cursor.max(at);
        active[counter] += delta;
    }
    *totals.entry(sweep_state(active)).or_default() += seconds(cursor, window_end);
    totals
}

fn sweep_state([working, held, open, blocked]: [i64; 4]) -> &'static str {
    if working > 0 {
        WORKING
    } else if held > 0 {
        ON_OPERATOR
    } else if open == 0 {
        NOT_CLOSED
    } else if open == blocked {
        ON_DEPENDENCY
    } else {
        CAUSE_NOT_RECORDED
    }
}

fn claim_spans(index: &Index<'_>, end: DateTime<Utc>) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    index
        .snapshot
        .workers
        .iter()
        .filter_map(|w| Some((w.claimed_at?, released_at(index, w, end)?)))
        .collect()
}

fn released_at(index: &Index<'_>, worker: &WorkerRow, end: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let task = index.tasks.get(worker.task_id.as_deref()?)?;
    Some(worker.ended_at.or(task.finished_at).unwrap_or(end))
}

fn all_held_spans(index: &Index<'_>, end: DateTime<Utc>) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    index
        .snapshot
        .tasks
        .iter()
        .flat_map(|t| held_spans(index, t, end))
        .collect()
}

fn held_spans(
    index: &Index<'_>,
    task: &TaskRow,
    end: DateTime<Utc>,
) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    let mut spans = Vec::new();
    let mut since: Option<DateTime<Utc>> = None;
    for event in task_events(index, &task.task_id) {
        match event.kind.as_str() {
            "blocked" | "unlanded" if event.mail_id.is_none() => {
                since.get_or_insert(event.at);
            }
            "requeued" => spans.extend(since.take().map(|from| (from, event.at))),
            _ => {}
        }
    }
    let close = task.finished_at.unwrap_or(end);
    spans.extend(since.map(|from| (from, close.max(from))));
    spans
}

fn open_spans(index: &Index<'_>, end: DateTime<Utc>) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    work_tasks(index)
        .map(|t| (t.created_at, t.finished_at.unwrap_or(end)))
        .collect()
}

fn blocker_spans(index: &Index<'_>, end: DateTime<Utc>) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    work_tasks(index)
        .filter_map(|t| {
            let blockers = index.blockers_of(&t.task_id);
            if blockers.is_empty() {
                return None;
            }
            let ready: Option<DateTime<Utc>> = blockers
                .iter()
                .map(|b| index.tasks.get(b).and_then(|b| b.finished_at))
                .collect::<Option<Vec<_>>>()
                .and_then(|done| done.into_iter().max());
            let until = ready.unwrap_or(end).min(t.finished_at.unwrap_or(end));
            Some((t.created_at, until))
        })
        .collect()
}

fn work_tasks<'a>(index: &Index<'a>) -> impl Iterator<Item = &'a TaskRow> {
    index.snapshot.tasks.iter().filter(|t| t.is_work())
}

fn task_events<'i>(index: &'i Index<'_>, task: &str) -> &'i [&'i EventRow] {
    index.events.get(task).map_or(&[], Vec::as_slice)
}

struct Run<'i, 'a> {
    index: &'i Index<'a>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    waits: BTreeMap<&'a str, Vec<WaitSegment>>,
}

impl<'i, 'a> Run<'i, 'a> {
    fn new(index: &'i Index<'a>) -> Run<'i, 'a> {
        let waits = work_tasks(index)
            .map(|t| (t.task_id.as_str(), wait_segments(index, t)))
            .collect();
        Run {
            index,
            start: index.snapshot.run.started_at,
            end: index.end,
            waits,
        }
    }

    fn work(&self) -> impl Iterator<Item = &'a TaskRow> {
        work_tasks(self.index)
    }

    fn done_work(&self) -> Vec<&'a TaskRow> {
        self.work().filter(|t| t.status == "done").collect()
    }

    fn waited(&self, task: &str, kinds: &[WaitKind]) -> u64 {
        self.waits.get(task).map_or(0, |s| {
            s.iter()
                .filter(|s| kinds.contains(&s.kind))
                .map(|s| s.duration_s)
                .sum()
        })
    }

    fn first_claim(&self, task: &str) -> Option<DateTime<Utc>> {
        self.workers_of(task).filter_map(|w| w.claimed_at).min()
    }

    fn workers_of<'s>(&'s self, task: &'s str) -> impl Iterator<Item = &'a WorkerRow> + 's {
        self.index
            .snapshot
            .workers
            .iter()
            .filter(move |w| w.task_id.as_deref() == Some(task))
    }

    fn first_event(&self, task: &str, kind: &str) -> Option<DateTime<Utc>> {
        task_events(self.index, task)
            .iter()
            .find(|e| e.kind == kind)
            .map(|e| e.at)
    }

    fn has_failed_step(&self, task: &str) -> bool {
        let failed_row = self
            .index
            .snapshot
            .steps
            .iter()
            .any(|s| s.task_id == task && s.status == "failed");
        failed_row || self.first_event(task, "step_failed").is_some()
    }

    fn span(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> u64 {
        seconds(from.max(self.start), to.min(self.end))
    }
}

fn wait_segments(index: &Index<'_>, task: &TaskRow) -> Vec<WaitSegment> {
    match facts::fact_task_wait_reasons(index, task) {
        Fact::Recorded { value } => value.segments,
        Fact::NotRecorded { .. } => Vec::new(),
    }
}

fn hours_by_state(run: &Run<'_, '_>) -> HoursByState {
    let end = run.end;
    let since = waits::states_since(run.index).map(|at| at.clamp(run.start, end));
    match (facts::fact_run_state_spans(run.index, end), since) {
        (Fact::Recorded { value }, Some(since)) => recorded_hours(run, &value, since, end),
        _ => HoursByState {
            source: "sweep",
            window_s: seconds(run.start, run.end),
            states: swept_states(run),
        },
    }
}

fn recorded_hours(
    run: &Run<'_, '_>,
    recorded: &BTreeMap<RunActivityState, u64>,
    since: DateTime<Utc>,
    end: DateTime<Utc>,
) -> HoursByState {
    let mut states = sweep_window_states(run.index, run.start, since);
    for (state, seconds) in recorded {
        *states.entry(state.as_str()).or_default() += seconds;
    }
    let window_s = seconds(run.start, end);
    let known: u64 = states.values().sum();
    *states.entry(CAUSE_NOT_RECORDED).or_default() += window_s.saturating_sub(known);
    HoursByState {
        source: match since > run.start {
            true => "recorded_and_sweep",
            false => "recorded",
        },
        window_s,
        states: states
            .into_iter()
            .map(|(state, seconds)| (state, Fact::recorded(seconds)))
            .collect(),
    }
}

fn swept_states(run: &Run<'_, '_>) -> BTreeMap<&'static str, Fact<u64>> {
    let mut states: BTreeMap<&'static str, Fact<u64>> =
        sweep_window_states(run.index, run.start, run.end)
            .into_iter()
            .map(|(s, v)| (s, Fact::recorded(v)))
            .collect();
    states.insert(
        ON_ORCHESTRATOR,
        Fact::not_recorded("waits on the orchestrator are not recorded yet"),
    );
    states.insert(
        ON_CAPACITY,
        Fact::not_recorded("waits on capacity are not recorded yet"),
    );
    states
}

fn problems(run: &Run<'_, '_>, waited: &BTreeMap<String, u64>) -> Vec<Problem> {
    let mut found: Vec<Problem> = [
        idle(run),
        ready_no_worker(run),
        blocked_by(run),
        dead_workers(run),
        top_step(run),
        false_waits(run, waited),
        cancelled_work(run),
        landing_retries(run),
        held_tasks(run),
    ]
    .into_iter()
    .flatten()
    .filter(|p| p.duration_s > 0)
    .collect();
    found.sort_by_key(|p| std::cmp::Reverse(p.duration_s));
    found.truncate(TOP_PROBLEMS);
    found
}

fn idle(run: &Run<'_, '_>) -> Option<Problem> {
    let gaps = idle_gaps(run);
    let longest = gaps.iter().map(|(from, to)| seconds(*from, *to)).max()?;
    Some(Problem {
        kind: "idle",
        unit: WALL_H,
        duration_s: gaps.iter().map(|(from, to)| seconds(*from, *to)).sum(),
        evidence: format!(
            "{} with no worker over 1 h, longest {}",
            count_text(gaps.len(), "gap"),
            duration_text(longest)
        ),
        preventable_by: vec!["operator", "orchestrator"],
        link: None,
    })
}

fn idle_gaps(run: &Run<'_, '_>) -> Vec<(DateTime<Utc>, DateTime<Utc>)> {
    let end = idle_end(run);
    let mut claims = claim_spans(run.index, end);
    claims.sort_unstable();
    let mut gaps = Vec::new();
    let mut cursor = run.start;
    for (from, to) in claims {
        if from > cursor {
            gaps.push((cursor, from.min(end)));
        }
        cursor = cursor.max(to);
    }
    if end > cursor {
        gaps.push((cursor, end));
    }
    gaps.retain(|(from, to)| seconds(*from, *to) > IDLE_GAP_S);
    gaps
}

fn idle_end(run: &Run<'_, '_>) -> DateTime<Utc> {
    let finishes: Option<Vec<DateTime<Utc>>> = run.work().map(|t| t.finished_at).collect();
    finishes
        .and_then(|f| f.into_iter().max())
        .map_or(run.end, |last| last.clamp(run.start, run.end))
}

struct TaskCost<'a> {
    task: &'a TaskRow,
    seconds: u64,
}

fn task_problem(
    kind: &'static str,
    unit: &'static str,
    preventable_by: Vec<&'static str>,
    costs: Vec<TaskCost<'_>>,
    link: Option<String>,
) -> Option<Problem> {
    let worst = worst_cost(&costs)?;
    Some(Problem {
        kind,
        unit,
        duration_s: costs.iter().map(|c| c.seconds).sum(),
        evidence: task_evidence(&costs, "")?,
        preventable_by,
        link: link.or_else(|| Some(format!("task:{}", label(worst.task)))),
    })
}

fn worst_cost<'c, 'a>(costs: &'c [TaskCost<'a>]) -> Option<&'c TaskCost<'a>> {
    costs
        .iter()
        .max_by_key(|c| (c.seconds, std::cmp::Reverse(c.task.seq)))
}

fn task_evidence(costs: &[TaskCost<'_>], what_happened: &str) -> Option<String> {
    let worst = worst_cost(costs)?;
    Some(format!(
        "{}{what_happened}, worst {} at {}",
        count_text(costs.len(), "task"),
        label(worst.task),
        duration_text(worst.seconds)
    ))
}

fn count_text(count: usize, noun: &str) -> String {
    match count {
        1 => format!("1 {noun}"),
        n => format!("{n} {noun}s"),
    }
}

fn label(task: &TaskRow) -> String {
    format!("T-{}", task.seq)
}

fn costs<'a>(run: &Run<'_, 'a>, cost: impl Fn(&'a TaskRow) -> u64) -> Vec<TaskCost<'a>> {
    run.work()
        .map(|task| TaskCost {
            task,
            seconds: cost(task),
        })
        .filter(|c| c.seconds > 0)
        .collect()
}

fn ready_no_worker(run: &Run<'_, '_>) -> Option<Problem> {
    let mut rows = costs(run, |t| run.waited(&t.task_id, &[WaitKind::NoWorker]));
    rows.retain(|c| c.seconds >= NO_WORKER_MIN_S);
    task_problem("ready_no_worker", TASK_H, vec!["orchestrator"], rows, None)
}

fn blocked_by(run: &Run<'_, '_>) -> Option<Problem> {
    let rows = costs(run, |t| run.waited(&t.task_id, &[WaitKind::BlockedBy]));
    let link = Some(format!("chain:{}", dives::LONGEST));
    task_problem("blocked_by", TASK_H, vec!["dependency"], rows, link)
}

fn dead_workers(run: &Run<'_, '_>) -> Option<Problem> {
    let rows = costs(run, |t| {
        if t.status == "cancelled" {
            return 0;
        }
        worker_seconds(run, &t.task_id, died)
    });
    let evidence = task_evidence(&rows, " lost a worker")?;
    let problem = task_problem(
        "dead_workers",
        WORKER_H,
        vec!["orchestrator", "capacity"],
        rows,
        None,
    )?;
    Some(Problem {
        evidence,
        ..problem
    })
}

fn died(worker: &WorkerRow) -> bool {
    worker.status == "incomplete"
        || worker.status.starts_with("dead")
        || worker.status == "reaped"
        || worker.end_reason.as_deref() == Some("reaped")
}

fn worker_seconds(run: &Run<'_, '_>, task: &str, keep: fn(&WorkerRow) -> bool) -> u64 {
    run.workers_of(task)
        .filter(|w| keep(w))
        .filter_map(|w| Some(run.span(w.claimed_at?, released_at(run.index, w, run.end)?)))
        .sum()
}

fn top_step(run: &Run<'_, '_>) -> Option<Problem> {
    let mut by_step: BTreeMap<&str, BTreeMap<&str, u64>> = BTreeMap::new();
    for step in &run.index.snapshot.steps {
        let work = run
            .index
            .tasks
            .get(step.task_id.as_str())
            .is_some_and(|t| t.is_work());
        if let (true, false, Some(from), Some(to)) = (
            work,
            step.status == "not_applicable",
            step.started_at,
            step.ended_at,
        ) {
            *by_step
                .entry(step.name.as_str())
                .or_default()
                .entry(step.task_id.as_str())
                .or_default() += seconds(from, to);
        }
    }
    let (name, per_task) = by_step.into_iter().max_by_key(|(name, per_task)| {
        (per_task.values().sum::<u64>(), std::cmp::Reverse(*name))
    })?;
    let rows = costs(run, |t| {
        per_task.get(t.task_id.as_str()).copied().unwrap_or(0)
    });
    let tags = if name == "land" {
        vec!["dependency"]
    } else {
        vec!["orchestrator", "capacity"]
    };
    let problem = task_problem("top_step", TASK_H, tags, rows, None)?;
    Some(Problem {
        evidence: format!("step {name}: {}", problem.evidence),
        ..problem
    })
}

fn false_waits(run: &Run<'_, '_>, waited: &BTreeMap<String, u64>) -> Option<Problem> {
    let rows = costs(run, |t| waited.get(&t.task_id).copied().unwrap_or(0));
    let link = contended_resources(run)
        .first()
        .map(|(path, _)| format!("file:{path}"));
    task_problem(
        "false_waits",
        TASK_H,
        vec!["dependency", "ticket-writer"],
        rows,
        link,
    )
}

fn contended_resources(run: &Run<'_, '_>) -> Vec<(String, u64)> {
    let mut by_path: BTreeMap<String, u64> = BTreeMap::new();
    for (task, segments) in run.waits.iter().filter(|(id, _)| is_counted(run.index, id)) {
        for segment in segments.iter().filter(|s| s.kind == WaitKind::OwnOverlap) {
            for path in shared_paths(run.index, task, &segment.holders) {
                *by_path.entry(path).or_default() += segment.duration_s;
            }
        }
    }
    let mut ranked: Vec<(String, u64)> = by_path.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
}

fn is_counted(index: &Index<'_>, task: &str) -> bool {
    index.tasks.get(task).is_some_and(|t| t.is_counted_work())
}

fn shared_paths(index: &Index<'_>, task: &str, holders: &[String]) -> BTreeSet<String> {
    let own_of = |id: &str| index.own.get(id).cloned().unwrap_or_default();
    let mine = own_of(task);
    let mut paths = BTreeSet::new();
    for holder in holders.iter().filter(|id| is_counted(index, id)) {
        for theirs in own_of(holder) {
            for m in mine.iter().filter(|m| paths_overlap(m, theirs)) {
                let specific = if m.len() >= theirs.len() { m } else { &theirs };
                paths.insert(specific.to_string());
            }
        }
    }
    paths
}

fn cancelled_work(run: &Run<'_, '_>) -> Option<Problem> {
    let rows = costs(run, |t| {
        if t.status != "cancelled" {
            return 0;
        }
        worker_seconds(run, &t.task_id, |_| true)
    });
    let reason = top_cancel_reason(run, &rows);
    let problem = task_problem("cancelled_work", WORKER_H, vec!["orchestrator"], rows, None)?;
    Some(Problem {
        evidence: format!("{}; top reason: {reason}", problem.evidence),
        ..problem
    })
}

fn top_cancel_reason(run: &Run<'_, '_>, rows: &[TaskCost<'_>]) -> String {
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    for row in rows {
        for event in task_events(run.index, &row.task.task_id) {
            if event.kind == "cancelled" && !event.text.trim().is_empty() {
                *counts.entry(event.text.trim()).or_default() += 1;
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|(text, count)| (*count, std::cmp::Reverse(*text)))
        .map_or_else(|| "not recorded".to_string(), |(text, _)| text.to_string())
}

fn landing_retries(run: &Run<'_, '_>) -> Option<Problem> {
    let rows = costs(run, |t| {
        if run.first_event(&t.task_id, "land_red").is_none() {
            return 0;
        }
        run.first_event(&t.task_id, "land_started")
            .map_or(0, |from| run.span(from, t.finished_at.unwrap_or(run.end)))
    });
    task_problem(
        "landing_retries",
        TASK_H,
        vec!["dependency", "ticket-writer"],
        rows,
        None,
    )
}

fn held_tasks(run: &Run<'_, '_>) -> Option<Problem> {
    let rows = costs(run, |t| {
        held_spans(run.index, t, run.end)
            .into_iter()
            .map(|(from, to)| run.span(from, to))
            .sum()
    });
    task_problem("held_tasks", TASK_H, vec!["operator"], rows, None)
}

fn went_well(run: &Run<'_, '_>) -> WentWell {
    let done = run.done_work();
    let used: Vec<WorktreeUse<'_>> = worktree_uses(run)
        .into_iter()
        .filter(|used| used.exists)
        .collect();
    let workers: usize = used.iter().map(|used| used.tasks.len()).sum();
    let share_of_done = |keep: &dyn Fn(&TaskRow) -> bool| {
        share(done.iter().filter(|t| keep(t)).count(), done.len())
    };
    WentWell {
        one_attempt: share_of_done(&|t| t.attempts == 1),
        no_failed_step: share_of_done(&|t| !run.has_failed_step(&t.task_id)),
        parallel_waves: parallel_waves(run, &done),
        best_clean_fanout: best_clean_fanout(run),
        on_or_under_estimate: Fact::not_recorded("no Estimate line in tickets"),
        worktrees_used: used.len(),
        workers_per_worktree: match used.len() {
            0 => 0.0,
            worktrees => workers as f64 / worktrees as f64,
        },
    }
}

fn share(count: usize, total: usize) -> Share {
    let (count, total) = (count as u64, total as u64);
    Share {
        count,
        total,
        percent: (total > 0).then(|| (count * 100 + total / 2) / total),
    }
}

fn parallel_waves(run: &Run<'_, '_>, done: &[&TaskRow]) -> ParallelWaves {
    let mut waves: BTreeMap<(usize, i64), Vec<&TaskRow>> = BTreeMap::new();
    for task in done {
        if let (Some(wave), Some(batch)) = (task.wave, run.index.batch_of.get(&task.task_id)) {
            waves.entry((*batch, wave)).or_default().push(task);
        }
    }
    waves.retain(|_, tasks| tasks.len() >= 2);
    let full: Vec<WaveRef> = waves
        .iter()
        .filter(|(_, tasks)| ran_in_parallel(run, tasks))
        .map(|(&(batch, wave), tasks)| WaveRef {
            batch,
            wave,
            tasks: tasks.len() as u64,
        })
        .collect();
    ParallelWaves {
        full: full.len() as u64,
        total: waves.len() as u64,
        widest: full.iter().rev().max_by_key(|w| w.tasks).cloned(),
    }
}

fn ran_in_parallel(run: &Run<'_, '_>, tasks: &[&TaskRow]) -> bool {
    let claims: Option<Vec<DateTime<Utc>>> =
        tasks.iter().map(|t| run.first_claim(&t.task_id)).collect();
    let finishes: Option<Vec<DateTime<Utc>>> = tasks.iter().map(|t| t.finished_at).collect();
    match (claims, finishes) {
        (Some(claims), Some(finishes)) => claims.iter().max() < finishes.iter().min(),
        _ => false,
    }
}

fn best_clean_fanout(run: &Run<'_, '_>) -> Option<CleanFanOut> {
    run.index
        .groups
        .iter()
        .filter(|g| g.tasks.len() >= FAN_OUT_MIN)
        .filter(|g| g.tasks.iter().all(|id| clean(run, id)))
        .rev()
        .max_by_key(|g| g.tasks.len())
        .map(|g| CleanFanOut {
            group: g.id.clone(),
            members: g.tasks.len() as u64,
        })
}

fn clean(run: &Run<'_, '_>, id: &str) -> bool {
    run.index
        .tasks
        .get(id)
        .is_some_and(|t| t.status == "done" && t.attempts == 1 && !run.has_failed_step(id))
}

fn how_tasks_ended(run: &Run<'_, '_>) -> TaskEndings {
    let mut rows: Vec<(i64, TaskEnding)> = run
        .work()
        .filter(|t| ended(run, t))
        .map(|t| (t.seq, task_ending(run, t)))
        .collect();
    rows.sort_by_key(|(seq, row)| (row.not_done.is_none(), row.gotcha.is_none(), *seq));
    let rows: Vec<TaskEnding> = rows.into_iter().map(|(_, row)| row).collect();
    let checked: Vec<bool> = rows.iter().filter_map(|r| r.check_first_pass).collect();
    TaskEndings {
        total: rows.len(),
        not_done: rows.iter().filter(|r| r.not_done.is_some()).count(),
        gotcha: rows.iter().filter(|r| r.gotcha.is_some()).count(),
        check_first_pass: checked.iter().filter(|passed| **passed).count(),
        checked: checked.len(),
        rows: rows.into_iter().take(ENDINGS_SHOWN).collect(),
    }
}

fn ended(run: &Run<'_, '_>, task: &TaskRow) -> bool {
    let summary = task
        .summary
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    summary || run.first_event(&task.task_id, "done").is_some()
}

fn task_ending(run: &Run<'_, '_>, task: &TaskRow) -> TaskEnding {
    let summary = task.summary.as_deref().unwrap_or("");
    TaskEnding {
        task: label(task),
        summary_preview: task.summary.as_deref().map(super::preview),
        not_done: telling_sentence(summary, "not done"),
        gotcha: telling_sentence(summary, "gotcha"),
        check_first_pass: run.index.snapshot.check_first_pass(&task.task_id),
    }
}

fn telling_sentence(summary: &str, keyword: &str) -> Option<String> {
    let sentences = sentences(summary);
    sentences
        .iter()
        .enumerate()
        .filter(|(_, s)| s.to_lowercase().contains(keyword))
        .filter_map(|(at, s)| match heading(s) {
            Some(heading) => Some(format!("{heading}: {}", next_item(&sentences[at + 1..])?)),
            None => Some(s.to_string()),
        })
        .find(|text| !is_vacuous(&text.to_lowercase()))
}

fn heading(sentence: &str) -> Option<&str> {
    let decoration = |c: char| c.is_whitespace() || matches!(c, '#' | '*' | '-' | '_');
    let (head, rest) = match sentence.rsplit_once(':') {
        Some((head, rest)) => (head, rest.trim_matches(decoration)),
        None => (sentence, ""),
    };
    let head = head.trim_matches(decoration);
    let bare = VACUOUS_KEYWORDS.contains(&head.to_lowercase().as_str());
    (without_marker(rest).is_empty() && (bare || sentence.contains(':'))).then_some(head)
}

fn next_item<'a>(following: &[&'a str]) -> Option<&'a str> {
    let mut listed = false;
    for sentence in following {
        let text = without_marker(sentence);
        listed |= text != *sentence;
        if !text.is_empty() {
            return (!opens_section(text, listed)).then_some(text);
        }
    }
    None
}

fn without_marker(text: &str) -> &str {
    let after_number = text
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .strip_prefix(['.', ')'])
        .filter(|_| text.starts_with(|c: char| c.is_ascii_digit()));
    after_number
        .or_else(|| text.strip_prefix(['-', '*', '•']))
        .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
        .map_or(text, str::trim_start)
}

fn opens_section(text: &str, listed: bool) -> bool {
    let lower = text.to_lowercase();
    let known = VACUOUS_KEYWORDS.iter().any(|k| lower.starts_with(k));
    let titled = text.split_once(':').is_some_and(|(title, _)| {
        title.split_whitespace().count() <= SECTION_TITLE_WORDS
            && title.chars().all(|c| c.is_alphabetic() || c == ' ')
    });
    known || (titled && !listed)
}

fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for line in text.lines() {
        let mut start = 0;
        let mut chars = line.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let at_break = chars.peek().is_none_or(|(_, next)| next.is_whitespace());
            if matches!(c, '.' | '!' | '?') && at_break {
                found.push(line[start..=i].trim());
                start = i + 1;
            }
        }
        found.push(line[start..].trim());
    }
    found.retain(|s| !s.is_empty());
    found
}

fn is_vacuous(lower: &str) -> bool {
    if lower.contains("nothing is not done") {
        return true;
    }
    VACUOUS_KEYWORDS.iter().any(|keyword| {
        lower.match_indices(keyword).any(|(i, _)| {
            let rest = lower[i + keyword.len()..].trim_start_matches(|c: char| !is_word(c));
            VACUOUS_ANSWERS.iter().any(|answer| {
                rest.strip_prefix(answer)
                    .is_some_and(|after| after.chars().next().is_none_or(|c| !is_word(c)))
            })
        })
    })
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn lanes(run: &Run<'_, '_>) -> TimelineLanes {
    let resources: Vec<(String, u64)> = contended_resources(run)
        .into_iter()
        .take(TOP_LANE_RESOURCES)
        .collect();
    let mut lanes: Vec<Lane> = resources
        .iter()
        .map(|(path, wait_s)| Lane {
            label: None,
            resource: Some(path.clone()),
            wait_s: *wait_s,
            items: Vec::new(),
        })
        .collect();
    let mut other = Lane {
        label: None,
        resource: None,
        wait_s: 0,
        items: Vec::new(),
    };
    for members in flow_items(run) {
        let lane = resources
            .iter()
            .position(|(path, _)| owns(run.index, &members, path))
            .map_or(&mut other, |i| &mut lanes[i]);
        lane.items.push(lane_item(run, &members));
    }
    lanes.push(other);
    lanes.retain(|l| !l.items.is_empty());
    let worktrees = worktree_uses(run);
    let lanes_by_worktree = lanes_by_worktree(run, &worktrees);
    TimelineLanes {
        window: span(run.start, run.end),
        lanes,
        default_lanes_mode: match worktrees.iter().any(|used| used.group.is_some()) {
            true => BY_WORKTREE,
            false => BY_RESOURCE,
        },
        worktree_lanes_hidden: worktrees.len() - lanes_by_worktree.len(),
        lanes_by_worktree,
        idle_gaps: idle_gaps(run)
            .into_iter()
            .map(|(from, to)| IdleGap {
                span: span(from, to),
                cause: facts::fact_idle_cause(run.index, from, to),
            })
            .collect(),
        milestones: match facts::fact_milestones_lifecycle(run.index) {
            Fact::Recorded { value } => value.recorded,
            Fact::NotRecorded { .. } => Vec::new(),
        },
        longest_chain: dives::longest_chain(run.index),
    }
}

struct WorktreeUse<'a> {
    group: Option<&'a str>,
    tasks: Vec<&'a TaskRow>,
    exists: bool,
}

fn worktree_uses<'a>(run: &Run<'_, 'a>) -> Vec<WorktreeUse<'a>> {
    let snapshot = run.index.snapshot;
    let mut uses: Vec<WorktreeUse<'a>> = Vec::new();
    let mut lane_of: BTreeMap<&str, usize> = BTreeMap::new();
    for task in run.work().filter(|t| t.is_counted_work()) {
        let exists = snapshot.worktrees_of(&task.task_id).next().is_some();
        let group = snapshot.worktree_group_of(task);
        if !exists && group.is_none() {
            continue;
        }
        let at = *lane_of
            .entry(group.unwrap_or(&task.task_id))
            .or_insert(uses.len());
        if at == uses.len() {
            uses.push(WorktreeUse {
                group,
                tasks: Vec::new(),
                exists: false,
            });
        }
        uses[at].tasks.push(task);
        uses[at].exists |= exists;
    }
    uses
}

fn lanes_by_worktree(run: &Run<'_, '_>, worktrees: &[WorktreeUse<'_>]) -> Vec<Lane> {
    let lanes: Vec<Lane> = worktrees
        .iter()
        .map(|used| worktree_lane(run, used))
        .collect();
    let mut single: Vec<usize> = (0..lanes.len())
        .filter(|&at| worktrees[at].group.is_none())
        .collect();
    single.sort_by_key(|&at| Reverse(lane_time(&lanes[at])));
    let hidden: BTreeSet<usize> = single.into_iter().skip(TOP_SINGLE_TASK_LANES).collect();
    lanes
        .into_iter()
        .enumerate()
        .filter(|(at, _)| !hidden.contains(at))
        .map(|(_, lane)| lane)
        .collect()
}

fn lane_time(lane: &Lane) -> u64 {
    lane.items
        .iter()
        .flat_map(|item| {
            let waits = item.waits.iter().map(|wait| &wait.span);
            waits.chain(&item.work).chain(&item.landing)
        })
        .map(|span| span.duration_s)
        .sum()
}

fn worktree_lane(run: &Run<'_, '_>, used: &WorktreeUse<'_>) -> Lane {
    let Some(group) = used.group else {
        let task = used.tasks[0];
        return Lane {
            label: Some(format!("{} (1 task)", label(task))),
            resource: None,
            wait_s: 0,
            items: vec![item_of(run, &used.tasks, ItemName::of_task(task))],
        };
    };
    let count = count_text(used.tasks.len(), "task");
    let mut items: Vec<LaneItem> = used.tasks.iter().map(|t| member_item(run, t)).collect();
    items.extend(group_tail(run, group, &used.tasks));
    Lane {
        label: Some(format!("G-{group} ({count}, 1 land)")),
        resource: None,
        wait_s: 0,
        items,
    }
}

fn member_item(run: &Run<'_, '_>, task: &TaskRow) -> LaneItem {
    let ready = run
        .index
        .snapshot
        .group_members
        .iter()
        .filter(|m| m.task_id == task.task_id)
        .filter_map(|m| m.ready_at)
        .max();
    let until = ready.unwrap_or_else(|| work_end(run, task));
    LaneItem {
        work: run
            .first_claim(&task.task_id)
            .map(|from| span(from, until.max(from))),
        landing: None,
        ..item_of(run, &[task], ItemName::of_task(task))
    }
}

fn group_tail(run: &Run<'_, '_>, group: &str, tasks: &[&TaskRow]) -> Option<LaneItem> {
    let steps = run
        .index
        .snapshot
        .steps
        .iter()
        .filter(|s| GROUP_TAIL.iter().any(|name| name.as_str() == s.name))
        .filter(|s| tasks.iter().any(|t| t.task_id == s.task_id))
        .filter_map(|s| Some((s.started_at?, s.ended_at.unwrap_or(run.end))));
    let landings = tasks
        .iter()
        .filter_map(|t| Some((landed_from(run, t)?, ends(run, t))));
    let landing = hull(steps).or_else(|| hull(landings))?;
    Some(LaneItem {
        id: format!("G-{group}"),
        label: "recheck, land and cleanup".to_string(),
        link: format!("task:{}", label(tasks.last()?)),
        count: tasks.len(),
        folded_waits: 0,
        waits: Vec::new(),
        work: None,
        landing: Some(landing),
    })
}

fn ends(run: &Run<'_, '_>, task: &TaskRow) -> DateTime<Utc> {
    task.finished_at.unwrap_or(run.end)
}

fn landed_from(run: &Run<'_, '_>, task: &TaskRow) -> Option<DateTime<Utc>> {
    run.first_event(&task.task_id, "land_started")
}

fn work_end(run: &Run<'_, '_>, task: &TaskRow) -> DateTime<Utc> {
    landed_from(run, task).unwrap_or_else(|| ends(run, task))
}

struct ItemName {
    id: String,
    label: String,
    link: String,
}

impl ItemName {
    fn of_task(task: &TaskRow) -> ItemName {
        let label = label(task);
        ItemName {
            id: task.task_id.clone(),
            link: format!("task:{label}"),
            label,
        }
    }
}

fn flow_items<'a>(run: &Run<'_, 'a>) -> Vec<Vec<&'a TaskRow>> {
    let mut items: Vec<(String, Vec<&TaskRow>)> = Vec::new();
    for task in run.index.visible.iter().filter(|t| t.is_work()) {
        let key = run
            .index
            .group_of
            .get(&task.task_id)
            .cloned()
            .unwrap_or_else(|| task.task_id.clone());
        match items.iter_mut().find(|(k, _)| *k == key) {
            Some((_, members)) => members.push(task),
            None => items.push((key, vec![task])),
        }
    }
    items.into_iter().map(|(_, members)| members).collect()
}

fn owns(index: &Index<'_>, members: &[&TaskRow], path: &str) -> bool {
    members.iter().any(|t| {
        index
            .own
            .get(t.task_id.as_str())
            .is_some_and(|own| own.iter().any(|p| paths_overlap(p, path)))
    })
}

fn lane_item(run: &Run<'_, '_>, members: &[&TaskRow]) -> LaneItem {
    let name = match run.index.group_of.get(&members[0].task_id) {
        Some(g) => ItemName {
            id: g.clone(),
            label: format!("{g} x{}", members.len()),
            link: format!("group:{g}"),
        },
        None => ItemName::of_task(members[0]),
    };
    item_of(run, members, name)
}

fn item_of(run: &Run<'_, '_>, members: &[&TaskRow], name: ItemName) -> LaneItem {
    let waits: Vec<WaitSegment> = members
        .iter()
        .flat_map(|t| {
            run.waits
                .get(t.task_id.as_str())
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let member_waits = waits.len();
    let mut waits = merge_waits(waits);
    waits.sort_by_key(|s| (s.start, s.kind));
    let work = members
        .iter()
        .filter_map(|t| Some((run.first_claim(&t.task_id)?, work_end(run, t))));
    let landing = members
        .iter()
        .filter_map(|t| Some((landed_from(run, t)?, ends(run, t))));
    LaneItem {
        id: name.id,
        label: name.label,
        link: name.link,
        count: members.len(),
        folded_waits: member_waits - waits.len(),
        waits: waits
            .iter()
            .map(|s| LaneWait {
                kind: s.kind,
                span: span(s.start, s.end),
            })
            .collect(),
        work: hull(work),
        landing: hull(landing),
    }
}

fn merge_waits(mut waits: Vec<WaitSegment>) -> Vec<WaitSegment> {
    waits.sort_by_key(|s| (s.kind, s.start));
    let mut merged: Vec<WaitSegment> = Vec::new();
    for segment in waits {
        match merged.last_mut() {
            Some(last) if last.kind == segment.kind && segment.start <= last.end => {
                last.end = last.end.max(segment.end);
            }
            _ => merged.push(segment),
        }
    }
    merged
}

fn hull(spans: impl Iterator<Item = (DateTime<Utc>, DateTime<Utc>)>) -> Option<Span> {
    let spans: Vec<_> = spans.collect();
    let from = spans.iter().map(|s| s.0).min()?;
    let to = spans.iter().map(|s| s.1).max()?;
    Some(span(from, to))
}

fn span(from: DateTime<Utc>, to: DateTime<Utc>) -> Span {
    Span {
        start: clock::stamp(from),
        end: clock::stamp(to),
        duration_s: seconds(from, to),
    }
}
