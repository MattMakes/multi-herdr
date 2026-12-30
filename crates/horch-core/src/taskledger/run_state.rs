use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, Transaction};

use super::model::{
    HeldReason, OutboxEvent, RunActivityState, RunStatus, SpawnRefusalReason, StepName, StepStatus,
    TaskStatus, TaskWaitReason, WorkerKind, WorkerStatus,
};
use super::runs::{self, Run};
use super::sql_words::{self, word, TASKS_ENDED};
use super::status::{self, Unsettled};
use super::tasks::Task;
use super::util;
use super::wait_reason::{self, TaskWait, WaitSnapshot, HELD_ORCHESTRATOR};
use super::workers;
use crate::review::store::ReviewStore;

const QUESTION_WAIT: &str = "question";
const DEPS_MISSING: &str = "hark-deps-missing:";

#[derive(Debug, Clone, PartialEq)]
pub struct RunStateInput {
    pub run: Run,
    pub waits: WaitSnapshot,
    pub workers: Vec<WorkerActivity>,
    pub questions: Vec<OpenQuestion>,
    pub parked_worktrees: Vec<PendingItem>,
    pub active_reviews: Vec<PendingItem>,
    pub has_landed_commits: bool,
    pub gate_passed_on_tip: bool,
    pub open_pr: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerActivity {
    pub worker_id: String,
    pub status: WorkerStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenQuestion {
    pub worker_id: Option<String>,
    pub mail_id: String,
    pub role: String,
    pub asked_at: String,
    pub needs_operator: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingItem {
    pub name: String,
    pub since: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunStateClassification {
    pub state: RunActivityState,
    pub item_kind: Option<String>,
    pub item_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunStateSpan {
    pub classification: RunStateClassification,
    pub started_at: String,
    pub ended_at: Option<String>,
}

pub fn classify_run_state(input: &RunStateInput) -> RunStateClassification {
    if input.is_working() {
        return RunStateClassification {
            state: RunActivityState::Working,
            item_kind: None,
            item_ref: None,
        };
    }
    let waits = wait_reason::classify_task_waits(&input.waits);
    input
        .operator_item()
        .or_else(|| input.orchestrator_item(&waits))
        .or_else(|| input.capacity_item(&waits))
        .or_else(|| input.dependency_item(&waits))
        .unwrap_or_else(|| {
            named(
                RunActivityState::FinishedButNotClosed,
                "run_open",
                input.run.slug.clone(),
            )
        })
}

pub fn totals_by_state_s(
    spans: &[RunStateSpan],
    now: &str,
) -> Result<BTreeMap<RunActivityState, i64>> {
    let mut totals: BTreeMap<RunActivityState, i64> =
        RunActivityState::ALL.iter().map(|s| (*s, 0)).collect();
    for span in spans {
        let until_now = seconds(&span.started_at, now)?;
        let length = match &span.ended_at {
            Some(ended_at) => seconds(&span.started_at, ended_at)?.min(until_now),
            None => until_now,
        };
        *totals.entry(span.classification.state).or_default() += length.max(0);
    }
    Ok(totals)
}

pub struct Observed<'a> {
    pub tip: Option<&'a str>,
    pub reviews: &'a [ReviewStore],
}

pub fn load(
    conn: &Connection,
    run_id: &str,
    waits: WaitSnapshot,
    observed: &Observed<'_>,
    now: &str,
) -> Result<RunStateInput> {
    let run = runs::get(conn, run_id)?;
    let gate = match observed.tip {
        Some(tip) => runs::last_gate(conn, run_id, tip)?,
        None => None,
    };
    let has_landed_commits = observed.tip.is_some()
        && runs::recorded_base_commit(conn, run_id)?.as_deref() != observed.tip;
    let mut questions = worker_questions(conn, run_id, now)?;
    questions.extend(escalated_findings(conn, run_id)?);
    Ok(RunStateInput {
        waits,
        workers: worker_activity(conn, run_id)?,
        questions,
        parked_worktrees: parked_worktrees(conn, run_id)?,
        active_reviews: active_reviews(&run.slug, observed.reviews)?,
        has_landed_commits,
        gate_passed_on_tip: gate.is_some_and(|g| g.passed()),
        open_pr: open_pr(conn, &run)?,
        run,
    })
}

pub fn spans(conn: &Connection, run_id: &str) -> Result<Vec<RunStateSpan>> {
    let mut stmt = conn.prepare(
        "SELECT state, item_kind, item_ref, started_at, ended_at FROM run_states
         WHERE run_id = ?1 ORDER BY started_at, state_id",
    )?;
    let rows = stmt
        .query_map([run_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(state, item_kind, item_ref, started_at, ended_at)| {
            Ok(RunStateSpan {
                classification: RunStateClassification {
                    state: RunActivityState::parse(&state)?,
                    item_kind,
                    item_ref,
                },
                started_at,
                ended_at,
            })
        })
        .collect()
}

pub fn reconcile(tx: &Transaction, run_id: &str, input: &RunStateInput, now: &str) -> Result<()> {
    if input.run.status != RunStatus::Active.as_str() {
        return close_open(tx, run_id, now);
    }
    let current = classify_run_state(input);
    let unchanged = spans(tx, run_id)?
        .iter()
        .any(|s| s.ended_at.is_none() && s.classification == current);
    if unchanged {
        return Ok(());
    }
    close_open(tx, run_id, now)?;
    tx.execute(
        "INSERT INTO run_states (run_id, state, item_kind, item_ref, started_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            run_id,
            current.state.as_str(),
            current.item_kind,
            current.item_ref,
            now
        ],
    )?;
    Ok(())
}

pub fn close_open(tx: &Transaction, run_id: &str, now: &str) -> Result<()> {
    tx.execute(
        "UPDATE run_states SET ended_at = ?2 WHERE run_id = ?1 AND ended_at IS NULL",
        params![run_id, now],
    )?;
    Ok(())
}

impl RunStateInput {
    fn is_working(&self) -> bool {
        self.workers.iter().any(|w| self.is_progressing(w))
            || self
                .waits
                .tasks
                .iter()
                .any(|t| t.status == TaskStatus::Landing.as_str())
    }

    fn is_progressing(&self, worker: &WorkerActivity) -> bool {
        match worker.status {
            WorkerStatus::Working => !self
                .questions
                .iter()
                .any(|q| q.worker_id.as_ref() == Some(&worker.worker_id)),
            status => status.is_live(),
        }
    }

    fn all_tasks_ended(&self) -> bool {
        self.waits
            .tasks
            .iter()
            .all(|t| t.status().is_ok_and(|s| TASKS_ENDED.contains(&s)))
    }

    fn needs_run_gate(&self) -> bool {
        self.has_landed_commits && !self.gate_passed_on_tip
    }

    fn mergeable_pr(&self, auto_merge: bool) -> Option<String> {
        let ready = self.all_tasks_ended()
            && self.run.remote.is_some()
            && self.run.auto_merge == auto_merge
            && !self.needs_run_gate();
        self.open_pr
            .filter(|_| ready)
            .map(|number| format!("PR #{number}"))
    }

    fn operator_item(&self) -> Option<RunStateClassification> {
        let holds = self.waits.queued().filter_map(|t| self.operator_hold(t));
        let questions = self
            .questions
            .iter()
            .filter(|q| q.needs_operator)
            .map(|q| (q.asked_at.clone(), "operator_question", q.item_ref()));
        let worktrees = self
            .parked_worktrees
            .iter()
            .map(|w| (w.since.clone(), "parked_worktree", w.name.clone()));
        let reviews = self
            .active_reviews
            .iter()
            .map(|r| (r.since.clone(), "review_gate", r.name.clone()));
        let merge = self
            .mergeable_pr(false)
            .map(|pr| (self.last_task_end(), "pr_merge", pr));
        let (_, kind, item_ref) = holds
            .chain(questions)
            .chain(worktrees)
            .chain(reviews)
            .chain(merge)
            .min()?;
        Some(named(RunActivityState::WaitingOnOperator, kind, item_ref))
    }

    fn operator_hold(&self, task: &Task) -> Option<(String, &'static str, String)> {
        task.held_reason.as_ref()?;
        let since = task.updated_at.clone();
        if task.is_operator_hold() {
            return Some((since, "operator_hold", task.short()));
        }
        if !task.is_gate_hold() {
            return Some((since, "held_task", task.short()));
        }
        if !self.waits.waits_at_open_gate(task) {
            return None;
        }
        let opened = self
            .waits
            .blockers_of(task)
            .into_iter()
            .filter_map(|b| b.finished_at.clone())
            .fold(since, Ord::max);
        Some((opened, "workflow_gate", task.short()))
    }

    fn last_task_end(&self) -> String {
        self.waits
            .tasks
            .iter()
            .filter_map(|t| t.finished_at.clone())
            .max()
            .unwrap_or_else(|| self.run.started_at.clone())
    }

    fn orchestrator_item(
        &self,
        waits: &BTreeMap<String, TaskWait>,
    ) -> Option<RunStateClassification> {
        let state = RunActivityState::WaitingOnOrchestrator;
        self.questions
            .iter()
            .filter(|q| !q.needs_operator)
            .min_by_key(|q| (&q.asked_at, q.item_ref()))
            .map(|q| named(state, "worker_question", q.item_ref()))
            .or_else(|| {
                self.waits
                    .queued()
                    .find(|t| waits.get(&t.task_id).is_some_and(needs_spawn_decision))
                    .map(|t| named(state, "startable_task", t.short()))
            })
            .or_else(|| {
                self.waits
                    .queued()
                    .find(|t| waits.get(&t.task_id).is_some_and(is_orchestrator_step))
                    .map(|t| named(state, HELD_ORCHESTRATOR, t.short()))
            })
            .or_else(|| {
                self.cancelled_blocker()
                    .map(|t| named(state, "cancelled_blocker", t.short()))
            })
            .or_else(|| self.close_step(state))
    }

    fn cancelled_blocker(&self) -> Option<&Task> {
        self.waits
            .queued()
            .flat_map(|t| self.waits.start_blockers_of(t))
            .filter(|b| b.status == TaskStatus::Cancelled.as_str())
            .min_by_key(|b| b.seq)
    }

    fn close_step(&self, state: RunActivityState) -> Option<RunStateClassification> {
        if self.all_tasks_ended() && self.needs_run_gate() {
            return Some(RunStateClassification {
                state,
                item_kind: Some("run_gate".into()),
                item_ref: None,
            });
        }
        self.mergeable_pr(true)
            .map(|pr| named(state, "auto_merge", pr))
    }

    fn capacity_item(&self, waits: &BTreeMap<String, TaskWait>) -> Option<RunStateClassification> {
        let refused = self
            .waits
            .queued()
            .filter_map(|t| waits.get(&t.task_id))
            .find(|w| w.reason == TaskWaitReason::SpawnRefused)?;
        Some(RunStateClassification {
            state: RunActivityState::WaitingOnCapacity,
            item_kind: refused.sub_reason.clone(),
            item_ref: refused.cause_ref.clone(),
        })
    }

    fn dependency_item(
        &self,
        waits: &BTreeMap<String, TaskWait>,
    ) -> Option<RunStateClassification> {
        let state = RunActivityState::WaitingOnDependency;
        let queued = self
            .waits
            .queued()
            .find_map(|t| waits.get(&t.task_id))
            .map(|w| RunStateClassification {
                state,
                item_kind: Some(w.reason.to_string()),
                item_ref: w.cause_ref.clone(),
            });
        queued.or_else(|| {
            self.waits
                .tasks
                .iter()
                .find(|t| t.status == TaskStatus::Running.as_str())
                .map(|t| named(state, "task_in_flight", t.short()))
        })
    }
}

impl OpenQuestion {
    fn item_ref(&self) -> String {
        format!("#{} {}", self.mail_id, self.role)
    }
}

fn named(state: RunActivityState, kind: &str, item_ref: String) -> RunStateClassification {
    RunStateClassification {
        state,
        item_kind: Some(kind.to_string()),
        item_ref: Some(item_ref),
    }
}

fn needs_spawn_decision(wait: &TaskWait) -> bool {
    match wait.reason {
        TaskWaitReason::NoWorkerSpawned => true,
        TaskWaitReason::SpawnRefused => [
            SpawnRefusalReason::ForeignLedger,
            SpawnRefusalReason::AutoSpawnPaused,
        ]
        .iter()
        .any(|reason| wait.sub_reason.as_deref() == Some(reason.as_str())),
        _ => false,
    }
}

fn is_orchestrator_step(wait: &TaskWait) -> bool {
    wait.sub_reason.as_deref() == Some(HELD_ORCHESTRATOR)
}

fn seconds(from: &str, to: &str) -> Result<i64> {
    util::seconds_between(from, to)
        .with_context(|| format!("run state span has an unreadable time: {from:?} to {to:?}"))
}

fn worker_activity(conn: &Connection, run_id: &str) -> Result<Vec<WorkerActivity>> {
    workers::of_run(conn, run_id)?
        .into_iter()
        .filter(|w| w.kind == WorkerKind::Worker.as_str())
        .map(|w| {
            Ok(WorkerActivity {
                status: w.status()?,
                worker_id: w.worker_id,
            })
        })
        .collect()
}

fn worker_questions(conn: &Connection, run_id: &str, now: &str) -> Result<Vec<OpenQuestion>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT w.worker_id, COALESCE(w.role, w.worker_id), q.reason, q.started_at
         FROM worker_waits q JOIN workers w ON w.worker_id = q.worker_id
         WHERE w.run_id = ?1 AND q.kind = ?2 AND q.deadline > ?3
           AND w.kind = {worker} AND w.status IN ({live})",
        worker = word(WorkerKind::Worker),
        live = sql_words::list(sql_words::WORKERS_LIVE)
    ))?;
    let questions = stmt
        .query_map(params![run_id, QUESTION_WAIT, now], |r| {
            let reason: String = r.get(2)?;
            let (id, text) = reason.split_once(' ').unwrap_or((&reason, ""));
            Ok(OpenQuestion {
                worker_id: r.get(0)?,
                mail_id: id.trim_start_matches('#').to_string(),
                role: r.get(1)?,
                asked_at: r.get(3)?,
                needs_operator: needs_operator(text),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(questions)
}

pub(crate) fn needs_operator(text: &str) -> bool {
    text.lines().any(asks_operator)
}

fn asks_operator(line: &str) -> bool {
    let Some((head, body)) = line.split_once(':') else {
        return false;
    };
    let body = body.trim_start();
    head.split_whitespace()
        .any(|w| matches!(w, "QUESTION" | "BLOCKED"))
        && (body.starts_with(DEPS_MISSING)
            || body.starts_with(HeldReason::OPERATOR_PREFIX.trim_end()))
}

fn escalated_findings(conn: &Connection, run_id: &str) -> Result<Vec<OpenQuestion>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT o.id, o.created_at FROM outbox o
         JOIN tasks t ON t.run_id = o.run_id
          AND substr(o.key, 1, length(t.task_id) + 1) = t.task_id || ':'
         JOIN task_steps s ON s.task_id = t.task_id AND s.worker_id = t.current_worker_id
         WHERE o.run_id = ?1 AND o.event = {question} AND o.dropped_at IS NULL
           AND t.status IN ({in_flight}) AND s.name = {sweep} AND s.status = {failed}",
        question = word(OutboxEvent::Question),
        in_flight = sql_words::list(sql_words::TASKS_IN_FLIGHT),
        sweep = word(StepName::CodeSweep),
        failed = word(StepStatus::Failed)
    ))?;
    let findings = stmt
        .query_map([run_id], |r| {
            let id: String = r.get(0)?;
            Ok(OpenQuestion {
                worker_id: None,
                mail_id: id.chars().take(8).collect(),
                role: "horch".into(),
                asked_at: r.get(1)?,
                needs_operator: true,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(findings)
}

fn parked_worktrees(conn: &Connection, run_id: &str) -> Result<Vec<PendingItem>> {
    status::unsettled(conn, run_id)?
        .into_iter()
        .filter_map(|u| match u {
            Unsettled::Parked { path, .. } => Some(path),
            _ => None,
        })
        .map(|path| {
            let since = conn.query_row(
                "SELECT created_at FROM worktrees WHERE path = ?1",
                [&path],
                |r| r.get(0),
            )?;
            let name = Path::new(&path)
                .file_name()
                .map_or(path.clone(), |n| n.to_string_lossy().into_owned());
            Ok(PendingItem { name, since })
        })
        .collect()
}

fn active_reviews(slug: &str, reviews: &[ReviewStore]) -> Result<Vec<PendingItem>> {
    reviews
        .iter()
        .filter(|r| r.slug == slug)
        .map(|r| {
            let folder = std::fs::metadata(r.dir())
                .with_context(|| format!("cannot read review folder {}", r.dir().display()))?;
            let opened = folder.created().or_else(|_| folder.modified())?;
            Ok(PendingItem {
                name: r.target.to_string(),
                since: crate::clock::stamp(opened.into()),
            })
        })
        .collect()
}

fn open_pr(conn: &Connection, run: &Run) -> Result<Option<i64>> {
    let declined: Option<String> = conn.query_row(
        "SELECT pr_declined_reason FROM runs WHERE run_id = ?1",
        [&run.run_id],
        |r| r.get(0),
    )?;
    Ok(run
        .pr_number
        .filter(|_| run.pr_merged_at.is_none() && declined.is_none()))
}
