use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::clock::civil::{DateTime, Utc};
use serde::Serialize;

use super::headline::duration_text;
use super::replay::seconds;
use super::types::TaskRow;
use super::Index;
use crate::clock;
use crate::taskledger::facts::{TaskFacts, WaitSpan};
use crate::taskledger::model::TaskWaitReason;
use crate::taskledger::run_state::RunStateSpan;
use crate::taskledger::wait_reason::HELD_GATE;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaitsByReason {
    pub since: String,
    pub rows: Vec<ReasonRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReasonRow {
    pub reason: WaitCause,
    pub label: &'static str,
    pub wait_s: u64,
    pub text: String,
    pub tasks: usize,
    pub worst: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitCause {
    Dependency,
    OwnOverlap,
    Exclusive,
    SharedCheckout,
    NoWorker,
    Question,
    Hold,
    Gate,
}

impl WaitCause {
    pub(super) fn of(span: &WaitSpan) -> Option<WaitCause> {
        Some(match TaskWaitReason::parse(&span.reason).ok()? {
            TaskWaitReason::BlockedBy => WaitCause::Dependency,
            TaskWaitReason::OwnOverlap => WaitCause::OwnOverlap,
            TaskWaitReason::Exclusive => WaitCause::Exclusive,
            TaskWaitReason::SharedCheckout => WaitCause::SharedCheckout,
            TaskWaitReason::NoWorkerSpawned
            | TaskWaitReason::WorkerOnItsWay
            | TaskWaitReason::SpawnRefused => WaitCause::NoWorker,
            TaskWaitReason::Held if span.sub_reason.as_deref() == Some(HELD_GATE) => {
                WaitCause::Gate
            }
            TaskWaitReason::Held => WaitCause::Hold,
        })
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            WaitCause::Dependency => "a task it depends on",
            WaitCause::OwnOverlap => "a task with the same Own files",
            WaitCause::Exclusive => "an exclusive task",
            WaitCause::SharedCheckout => "a task in the shared checkout",
            WaitCause::NoWorker => "a worker",
            WaitCause::Question => "an answer to a question",
            WaitCause::Hold => "a hold",
            WaitCause::Gate => "a workflow gate",
        }
    }
}

pub(super) struct Clipped<'a> {
    pub(super) span: &'a WaitSpan,
    pub(super) from: DateTime<Utc>,
    pub(super) to: DateTime<Utc>,
}

pub(super) fn of_task<'a>(
    index: &Index<'a>,
    task: &TaskRow,
    end: DateTime<Utc>,
) -> Vec<Clipped<'a>> {
    let end = task.finished_at.map_or(end, |done| done.min(end));
    let spans = index.waits.get(task.task_id.as_str());
    spans
        .into_iter()
        .flatten()
        .filter_map(|span| {
            let from = clock::parse(&span.started_at)?;
            let to = match &span.ended_at {
                Some(ended) => clock::parse(ended)?.min(end),
                None => end,
            };
            (from <= to).then_some(Clipped { span, from, to })
        })
        .collect()
}

pub(super) fn seconds_ready(index: &Index<'_>, task: &TaskRow, claimed: DateTime<Utc>) -> u64 {
    of_task(index, task, claimed)
        .iter()
        .filter(|w| WaitCause::of(w.span).is_some_and(|cause| cause != WaitCause::Dependency))
        .map(|w| seconds(w.from, w.to))
        .sum()
}

pub(super) fn ready_cause(index: &Index<'_>, task: &TaskRow) -> Option<String> {
    let waits = of_task(index, task, index.at);
    let open = |w: &&Clipped<'_>| {
        w.to == index.at
            && !matches!(
                WaitCause::of(w.span),
                None | Some(WaitCause::Dependency | WaitCause::Hold | WaitCause::Gate)
            )
    };
    let ready = |w: &&Clipped<'_>| WaitCause::of(w.span) == Some(WaitCause::NoWorker);
    let wait = waits
        .iter()
        .rfind(open)
        .or_else(|| waits.iter().rfind(ready))?;
    let refusal = wait.span.sub_reason.clone();
    Some(refusal.unwrap_or_else(|| wait.span.reason.clone()))
}

pub(super) fn by_reason(index: &Index<'_>, end: DateTime<Utc>) -> Option<WaitsByReason> {
    let since = first_wait_record(index)?;
    let mut rows: BTreeMap<WaitCause, Vec<(u64, &TaskRow)>> = BTreeMap::new();
    for task in index.snapshot.tasks.iter().filter(|t| t.is_work()) {
        for (cause, waited) in task_waits(index, task, end) {
            rows.entry(cause).or_default().push((waited, task));
        }
    }
    let mut rows: Vec<ReasonRow> = rows
        .into_iter()
        .filter_map(|(cause, waits)| reason_row(cause, &waits))
        .collect();
    rows.sort_by_key(|row| (Reverse(row.wait_s), row.reason));
    Some(WaitsByReason {
        since: clock::stamp(since),
        rows,
    })
}

fn first_wait_record(index: &Index<'_>) -> Option<DateTime<Utc>> {
    let waits = index.snapshot.waits.iter().map(|w| w.started_at.as_str());
    let asked = index
        .facts
        .values()
        .flat_map(|t| &t.questions.rows)
        .map(|q| q.asked_at.as_str());
    waits
        .chain(asked)
        .filter_map(clock::parse)
        .filter(|at| *at <= index.at)
        .min()
}

fn task_waits(index: &Index<'_>, task: &TaskRow, end: DateTime<Utc>) -> BTreeMap<WaitCause, u64> {
    let mut waits: BTreeMap<WaitCause, u64> = BTreeMap::new();
    for wait in of_task(index, task, end) {
        if let Some(cause) = WaitCause::of(wait.span) {
            *waits.entry(cause).or_default() += seconds(wait.from, wait.to);
        }
    }
    let asked = index.facts.get(task.task_id.as_str());
    if let Some(open_s) = asked.and_then(|f| u64::try_from(f.open_question_s?).ok()) {
        waits.insert(WaitCause::Question, open_s);
    }
    waits.retain(|_, waited| *waited > 0);
    waits
}

fn reason_row(reason: WaitCause, waits: &[(u64, &TaskRow)]) -> Option<ReasonRow> {
    let (_, worst) = waits
        .iter()
        .max_by_key(|(waited, task)| (*waited, Reverse(task.seq)))?;
    let wait_s = waits.iter().map(|(waited, _)| waited).sum();
    Some(ReasonRow {
        reason,
        label: reason.label(),
        wait_s,
        text: duration_text(wait_s),
        tasks: waits.len(),
        worst: worst.label(),
    })
}

pub(super) fn states_since(index: &Index<'_>) -> Option<DateTime<Utc>> {
    index
        .snapshot
        .states
        .iter()
        .filter_map(|s| clock::parse(&s.started_at))
        .filter(|at| *at <= index.at)
        .min()
}

pub(super) fn states_within(
    index: &Index<'_>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Vec<RunStateSpan> {
    index
        .snapshot
        .states
        .iter()
        .filter_map(|span| {
            let started = clock::parse(&span.started_at)?.max(from);
            let ended = match &span.ended_at {
                Some(ended) => clock::parse(ended)?.min(to),
                None => to,
            };
            (started < ended).then(|| RunStateSpan {
                classification: span.classification.clone(),
                started_at: clock::stamp(started),
                ended_at: Some(clock::stamp(ended)),
            })
        })
        .collect()
}

pub(super) fn spans_by_task(waits: &[WaitSpan]) -> BTreeMap<&str, Vec<&WaitSpan>> {
    let mut by_task: BTreeMap<&str, Vec<&WaitSpan>> = BTreeMap::new();
    for span in waits {
        by_task.entry(span.task_id.as_str()).or_default().push(span);
    }
    for spans in by_task.values_mut() {
        spans.sort_by_key(|span| (span.started_at.as_str(), span.wait_id));
    }
    by_task
}

pub(super) fn facts_by_task(tasks: &[TaskFacts]) -> BTreeMap<&str, &TaskFacts> {
    tasks.iter().map(|t| (t.task_id.as_str(), t)).collect()
}
