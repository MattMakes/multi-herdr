use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::{params, Connection, Transaction};

use super::model::{
    FileMode, SpawnRefusalReason, TaskStatus, TaskWaitReason, WorkerKind, WorkerStatus,
};
use super::orchestrator_steps;
use super::sql_words::{word, TASKS_IN_FLIGHT};
use super::tasks::{self, Task};
use super::util;
use super::workers;

pub const HELD_UNLANDED: &str = "unlanded";
pub const HELD_ATTEMPTS: &str = "attempt_held";
pub const HELD_OPERATOR: &str = "operator_hold";
pub const HELD_GATE: &str = "workflow_gate";
pub const HELD_ORCHESTRATOR: &str = "orchestrator_step";

const PARKED_BLOCKER: &str = "parked";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskWait {
    pub reason: TaskWaitReason,
    pub sub_reason: Option<String>,
    pub cause_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnRefusal {
    pub reason: SpawnRefusalReason,
    pub cause_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveWorker {
    pub label: String,
    pub persona: Option<String>,
    pub target_task_id: Option<String>,
    pub on_its_way: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaitSnapshot {
    pub tasks: Vec<Task>,
    pub blockers: BTreeMap<String, BTreeSet<String>>,
    pub own: BTreeMap<String, BTreeSet<String>>,
    pub workers: Vec<LiveWorker>,
    pub refusals: BTreeMap<String, Vec<SpawnRefusal>>,
}

pub fn classify_task_waits(snapshot: &WaitSnapshot) -> BTreeMap<String, TaskWait> {
    let mut waits = BTreeMap::new();
    let mut startable: Vec<&Task> = Vec::new();
    let mut active = snapshot.active_work();
    for task in snapshot.queued_in_claim_order() {
        let wait = held(snapshot, task)
            .or_else(|| blocked_by(snapshot, task))
            .or_else(|| orchestrator_step(task))
            .or_else(|| contended(snapshot, task, &active));
        if let Some(wait) = wait {
            waits.insert(task.task_id.clone(), wait);
            continue;
        }
        startable.push(task);
        if snapshot.is_staffed(task) && !task.is_review() {
            active.push(task);
        }
    }
    let arriving = arriving_workers(snapshot, &startable);
    for task in startable {
        let wait = arriving
            .get(task.task_id.as_str())
            .map(|worker| TaskWait::caused_by(TaskWaitReason::WorkerOnItsWay, worker.label.clone()))
            .or_else(|| spawn_refused(snapshot, task))
            .unwrap_or(TaskWait {
                reason: TaskWaitReason::NoWorkerSpawned,
                sub_reason: None,
                cause_ref: None,
            });
        waits.insert(task.task_id.clone(), wait);
    }
    waits
}

pub fn load(
    conn: &Connection,
    run_id: &str,
    mut refusals: BTreeMap<String, Vec<SpawnRefusal>>,
    now: &str,
) -> Result<WaitSnapshot> {
    let run = super::runs::get(conn, run_id)?;
    let tasks = tasks::of_run(conn, run_id)?;
    if run.auto_spawn_paused {
        for task in &tasks {
            refusals
                .entry(task.task_id.clone())
                .or_default()
                .push(SpawnRefusal {
                    reason: SpawnRefusalReason::AutoSpawnPaused,
                    cause_ref: run.auto_spawn_paused_reason.clone(),
                });
        }
    }
    let workers = workers::of_run(conn, run_id)?
        .into_iter()
        .filter(|w| w.kind == WorkerKind::Worker.as_str())
        .filter(|w| w.status().is_ok_and(WorkerStatus::is_live))
        .map(|w| LiveWorker {
            label: w.label().to_string(),
            on_its_way: w.status != WorkerStatus::Working.as_str()
                && !workers::is_stale(&w, run.heartbeat_stale_s, now),
            persona: w.persona,
            target_task_id: w.target_task_id,
        })
        .collect();
    Ok(WaitSnapshot {
        tasks,
        blockers: grouped(
            conn,
            "SELECT d.task_id, d.blocked_by FROM task_deps d
             JOIN tasks t ON t.task_id = d.task_id WHERE t.run_id = ?1",
            run_id,
        )?,
        own: grouped(
            conn,
            &format!(
                "SELECT f.task_id, f.path FROM task_files f
                 JOIN tasks t ON t.task_id = f.task_id WHERE t.run_id = ?1 AND f.mode = {}",
                word(FileMode::Own)
            ),
            run_id,
        )?,
        workers,
        refusals,
    })
}

pub fn reconcile(tx: &Transaction, run_id: &str, snapshot: &WaitSnapshot, now: &str) -> Result<()> {
    let mut waits = classify_task_waits(snapshot);
    for (wait_id, task_id, open) in open_waits(tx, run_id)? {
        if waits.get(&task_id) == Some(&open) {
            waits.remove(&task_id);
        } else {
            tx.execute(
                "UPDATE task_waits SET ended_at = ?2 WHERE wait_id = ?1",
                params![wait_id, now],
            )?;
        }
    }
    for (task_id, wait) in waits {
        tx.execute(
            "INSERT INTO task_waits (run_id, task_id, reason, sub_reason, cause_ref, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                run_id,
                task_id,
                wait.reason.as_str(),
                wait.sub_reason,
                wait.cause_ref,
                now
            ],
        )?;
    }
    Ok(())
}

impl TaskWait {
    fn caused_by(reason: TaskWaitReason, cause: String) -> TaskWait {
        TaskWait {
            reason,
            sub_reason: None,
            cause_ref: Some(cause),
        }
    }
}

impl WaitSnapshot {
    pub(super) fn queued(&self) -> impl Iterator<Item = &Task> {
        self.tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Queued.as_str())
    }

    pub(super) fn blockers_of(&self, task: &Task) -> Vec<&Task> {
        let Some(ids) = self.blockers.get(&task.task_id) else {
            return Vec::new();
        };
        let mut blockers: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|t| ids.contains(&t.task_id))
            .collect();
        blockers.sort_by_key(|t| t.seq);
        blockers
    }

    pub(super) fn start_blockers_of(&self, task: &Task) -> Vec<&Task> {
        let mut blockers = self.blockers_of(task);
        blockers.retain(|b| !task.waits_only_to_land_for(b));
        blockers
    }

    pub(super) fn waits_at_open_gate(&self, task: &Task) -> bool {
        task.is_gate_hold() && self.unfinished_blocker(task).is_none()
    }

    fn unfinished_blocker(&self, task: &Task) -> Option<&Task> {
        self.start_blockers_of(task)
            .into_iter()
            .find(|b| b.status != TaskStatus::Done.as_str())
    }

    fn queued_in_claim_order(&self) -> Vec<&Task> {
        let mut queued: Vec<&Task> = self.queued().collect();
        queued.sort_by_key(|t| (t.priority, t.seq));
        queued
    }

    fn active_work(&self) -> Vec<&Task> {
        self.tasks
            .iter()
            .filter(|t| !t.is_review())
            .filter(|t| t.status().is_ok_and(|s| TASKS_IN_FLIGHT.contains(&s)))
            .collect()
    }

    fn is_staffed(&self, task: &Task) -> bool {
        task.claimable_by.is_some() && self.workers.iter().any(|w| w.persona == task.claimable_by)
    }
}

fn held(snapshot: &WaitSnapshot, task: &Task) -> Option<TaskWait> {
    let text = task.held_reason.as_ref()?;
    if task.is_gate_hold() && !snapshot.waits_at_open_gate(task) {
        return None;
    }
    let flavor = if task.is_parked() {
        HELD_UNLANDED
    } else if task.is_operator_hold() {
        HELD_OPERATOR
    } else if task.is_gate_hold() {
        HELD_GATE
    } else {
        HELD_ATTEMPTS
    };
    Some(TaskWait {
        reason: TaskWaitReason::Held,
        sub_reason: Some(flavor.to_string()),
        cause_ref: Some(text.clone()),
    })
}

fn blocked_by(snapshot: &WaitSnapshot, task: &Task) -> Option<TaskWait> {
    let blocker = snapshot.unfinished_blocker(task)?;
    let state = if blocker.is_parked() {
        PARKED_BLOCKER
    } else {
        &blocker.status
    };
    Some(TaskWait::caused_by(
        TaskWaitReason::BlockedBy,
        format!("{} ({state})", blocker.short()),
    ))
}

fn orchestrator_step(task: &Task) -> Option<TaskWait> {
    orchestrator_steps::next_action(task).map(|next| TaskWait {
        reason: TaskWaitReason::Held,
        sub_reason: Some(HELD_ORCHESTRATOR.to_string()),
        cause_ref: Some(next),
    })
}

fn contended(snapshot: &WaitSnapshot, task: &Task, active: &[&Task]) -> Option<TaskWait> {
    if task.is_review() {
        return None;
    }
    let first = |blocks: &dyn Fn(&Task) -> bool| {
        active
            .iter()
            .copied()
            .filter(|a| blocks(a))
            .min_by_key(|a| a.seq)
    };
    first(&|a| !task.parallel || !a.parallel)
        .map(|a| TaskWait::caused_by(TaskWaitReason::Exclusive, a.short()))
        .or_else(|| {
            first(&|a| !task.uses_worktree() && !a.uses_worktree())
                .map(|a| TaskWait::caused_by(TaskWaitReason::SharedCheckout, a.short()))
        })
        .or_else(|| own_overlap(snapshot, task, active))
}

fn own_overlap(snapshot: &WaitSnapshot, task: &Task, active: &[&Task]) -> Option<TaskWait> {
    let mine = snapshot.own.get(&task.task_id)?;
    let (_, path, holder) = active
        .iter()
        .filter_map(|a| {
            let theirs = snapshot.own.get(&a.task_id)?;
            let path = mine
                .iter()
                .find(|m| theirs.iter().any(|t| util::paths_overlap(m, t)))?;
            Some((a.seq, path, a.short()))
        })
        .min()?;
    Some(TaskWait::caused_by(
        TaskWaitReason::OwnOverlap,
        format!("{path} ({holder})"),
    ))
}

fn arriving_workers<'a>(
    snapshot: &'a WaitSnapshot,
    startable: &[&'a Task],
) -> BTreeMap<&'a str, &'a LiveWorker> {
    let mut arriving: BTreeMap<&str, &LiveWorker> = BTreeMap::new();
    let mut unreserved = Vec::new();
    for worker in snapshot.workers.iter().filter(|w| w.on_its_way) {
        let target = startable
            .iter()
            .find(|t| worker.target_task_id.as_ref() == Some(&t.task_id));
        match target {
            Some(task) => {
                arriving.entry(task.task_id.as_str()).or_insert(worker);
            }
            None => unreserved.push(worker),
        }
    }
    for worker in unreserved {
        let next = startable.iter().find(|t| {
            t.claimable_by.is_some()
                && t.claimable_by == worker.persona
                && !arriving.contains_key(t.task_id.as_str())
        });
        if let Some(task) = next {
            arriving.insert(task.task_id.as_str(), worker);
        }
    }
    arriving
}

fn spawn_refused(snapshot: &WaitSnapshot, task: &Task) -> Option<TaskWait> {
    let refusal = snapshot
        .refusals
        .get(&task.task_id)?
        .iter()
        .min_by_key(|r| (r.reason, &r.cause_ref))?;
    Some(TaskWait {
        reason: TaskWaitReason::SpawnRefused,
        sub_reason: Some(refusal.reason.to_string()),
        cause_ref: refusal.cause_ref.clone(),
    })
}

fn grouped(
    conn: &Connection,
    sql: &str,
    run_id: &str,
) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut stmt = conn.prepare(sql)?;
    let mut groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for pair in stmt.query_map([run_id], |r| r.try_into())? {
        let (key, value): (String, String) = pair?;
        groups.entry(key).or_default().insert(value);
    }
    Ok(groups)
}

fn open_waits(conn: &Connection, run_id: &str) -> Result<Vec<(i64, String, TaskWait)>> {
    let mut stmt = conn.prepare(
        "SELECT wait_id, task_id, reason, sub_reason, cause_ref FROM task_waits
         WHERE run_id = ?1 AND ended_at IS NULL ORDER BY wait_id",
    )?;
    let rows = stmt
        .query_map([run_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get::<_, String>(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(wait_id, task_id, reason, sub_reason, cause_ref)| {
            let wait = TaskWait {
                reason: TaskWaitReason::parse(&reason)?,
                sub_reason,
                cause_ref,
            };
            Ok((wait_id, task_id, wait))
        })
        .collect()
}
