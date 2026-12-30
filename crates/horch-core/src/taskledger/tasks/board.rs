use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use super::{of_run, Task};
use crate::taskledger::model::{TaskStatus, WorkerKind, WorkerStatus};
use crate::taskledger::orchestrator_steps;
use crate::taskledger::sql_words::TASKS_ENDED;
use crate::taskledger::util;
use crate::taskledger::workers;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Wait {
    BlockedBy { task: String, status: String },
    BlockerCancelled { task: String },
    BlockerParked { task: String },
    Exclusive { running: String },
    FileHeld { path: String, by: String },
    SharedCheckout { running: String },
    Orchestrator { next: String },
}

impl std::fmt::Display for Wait {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Wait::BlockedBy { task, status } => write!(f, "blocked by {task} ({status})"),
            Wait::BlockerCancelled { task } => {
                write!(
                    f,
                    "{task} was cancelled: requeue it, or drop the dependency"
                )
            }
            Wait::BlockerParked { task } => write!(
                f,
                "{task} is parked unlanded. Run horch ledger requeue {task} to resume it"
            ),
            Wait::Exclusive { running } => write!(f, "exclusive: waits for {running}"),
            Wait::FileHeld { path, by } => write!(f, "{path} is held by {by}"),
            Wait::SharedCheckout { running } => {
                write!(f, "exclusive: shared checkout, waits for {running}")
            }
            Wait::Orchestrator { next } => {
                write!(f, "a step of the orchestrator, no worker claims it. {next}")
            }
        }
    }
}

fn pairs(conn: &Connection, sql: &str, run_id: &str) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([run_id], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn exclusive(t: &Task, work: &[&&Task]) -> Option<Wait> {
    let blocker = work
        .iter()
        .find(|a| !a.parallel)
        .or_else(|| (!t.parallel).then(|| work.first()).flatten());
    blocker.map(|x| Wait::Exclusive { running: x.short() })
}

fn shared_checkout(t: &Task, work: &[&&Task]) -> Option<Wait> {
    if t.uses_worktree() {
        return None;
    }
    work.iter()
        .find(|a| !a.uses_worktree())
        .map(|a| Wait::SharedCheckout { running: a.short() })
}

fn orchestrator(t: &Task) -> Option<Wait> {
    orchestrator_steps::next_action(t).map(|next| Wait::Orchestrator { next })
}

impl Task {
    pub(in crate::taskledger) fn waits_only_to_land_for(&self, blocker: &Task) -> bool {
        self.attempts > 0 && blocker.is_error_report()
    }
}

pub(super) struct Board {
    tasks: Vec<Task>,
    own: BTreeMap<String, Vec<String>>,
    deps: BTreeMap<String, Vec<String>>,
    staffed: BTreeSet<String>,
}

impl Board {
    pub(super) fn load(conn: &Connection, run_id: &str) -> Result<Board> {
        let tasks = of_run(conn, run_id)?;
        let mut own: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (t, p) in pairs(
            conn,
            "SELECT f.task_id, f.path FROM task_files f JOIN tasks t ON t.task_id = f.task_id
             WHERE t.run_id = ?1 AND f.mode = 'own'",
            run_id,
        )? {
            own.entry(t).or_default().push(p);
        }
        let mut deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (t, b) in pairs(
            conn,
            "SELECT d.task_id, d.blocked_by FROM task_deps d JOIN tasks t ON t.task_id = d.task_id
             WHERE t.run_id = ?1",
            run_id,
        )? {
            deps.entry(t).or_default().push(b);
        }
        let staffed = workers::of_run(conn, run_id)?
            .into_iter()
            .filter(|w| w.kind == WorkerKind::Worker.as_str())
            .filter(|w| w.status().is_ok_and(WorkerStatus::is_live))
            .filter_map(|w| w.persona)
            .collect();
        Ok(Board {
            tasks,
            own,
            deps,
            staffed,
        })
    }

    fn is_staffed(&self, t: &Task) -> bool {
        t.claimable_by
            .as_deref()
            .is_some_and(|p| self.staffed.contains(p))
    }

    fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.task_id == id)
    }

    fn is_active(t: &Task) -> bool {
        matches!(t.status.as_str(), "running" | "landing")
    }

    fn wait(&self, t: &Task, active: &[&Task]) -> Option<Wait> {
        self.blocked_by(t).or_else(|| orchestrator(t)).or_else(|| {
            let work: Vec<&&Task> = active.iter().filter(|a| !a.is_review()).collect();
            (!t.is_review())
                .then(|| {
                    exclusive(t, &work)
                        .or_else(|| shared_checkout(t, &work))
                        .or_else(|| self.file_held(t, &work))
                })
                .flatten()
        })
    }

    fn blocked_by(&self, t: &Task) -> Option<Wait> {
        self.deps
            .get(&t.task_id)
            .into_iter()
            .flatten()
            .filter_map(|b| self.task(b))
            .filter(|bt| !t.waits_only_to_land_for(bt))
            .find_map(|bt| {
                if bt.status == TaskStatus::Cancelled.as_str() {
                    Some(Wait::BlockerCancelled { task: bt.short() })
                } else if bt.is_parked() {
                    Some(Wait::BlockerParked { task: bt.short() })
                } else if bt.status != TaskStatus::Done.as_str() {
                    Some(Wait::BlockedBy {
                        task: bt.short(),
                        status: bt.status.clone(),
                    })
                } else {
                    None
                }
            })
    }

    fn file_held(&self, t: &Task, work: &[&&Task]) -> Option<Wait> {
        let mine = self.own.get(&t.task_id).cloned().unwrap_or_default();
        work.iter().find_map(|a| {
            self.own
                .get(&a.task_id)
                .into_iter()
                .flatten()
                .find_map(|theirs| {
                    mine.iter()
                        .find(|m| util::paths_overlap(m, theirs))
                        .map(|p| Wait::FileHeld {
                            path: p.clone(),
                            by: a.short(),
                        })
                })
        })
    }

    fn queued(&self) -> Vec<&Task> {
        let mut q: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Queued.as_str() && t.held_reason.is_none())
            .collect();
        q.sort_by_key(|t| (t.priority, t.seq));
        q
    }

    fn plan(&self) -> Vec<(&Task, Option<Wait>)> {
        let mut active: Vec<&Task> = self.tasks.iter().filter(|t| Self::is_active(t)).collect();
        let mut out = Vec::new();
        for t in self.queued() {
            let w = self.wait(t, &active);
            if w.is_none() && self.is_staffed(t) {
                active.push(t);
            }
            out.push((t, w));
        }
        out
    }

    fn landing_blockers(&self, t: &Task) -> Vec<&Task> {
        self.tasks
            .iter()
            .filter(|mate| mate.lands_with(t))
            .filter_map(|mate| self.deps.get(&mate.task_id))
            .flatten()
            .filter_map(|id| self.task(id))
            .filter(|b| !TASKS_ENDED.iter().any(|s| s.as_str() == b.status))
            .collect()
    }

    fn waits_for(&self, t: &Task) -> Vec<&Task> {
        let mut waits = self.landing_blockers(t);
        if t.status == TaskStatus::Queued.as_str() && !t.is_review() {
            let holds = |a: &&Task| {
                exclusive(t, &[a])
                    .or_else(|| shared_checkout(t, &[a]))
                    .or_else(|| self.file_held(t, &[a]))
                    .is_some()
            };
            let work = self.tasks.iter().filter(|a| !a.is_review());
            waits.extend(work.filter(|a| Self::is_active(a)).filter(holds));
        }
        waits
    }

    fn waits_on(&self, from: &Task, to: &Task) -> bool {
        let mut seen = BTreeSet::new();
        let mut open = vec![from];
        while let Some(t) = open.pop() {
            if t.lands_with(to) {
                return true;
            }
            if seen.insert(&t.task_id) {
                open.extend(self.waits_for(t));
            }
        }
        false
    }

    pub(super) fn startable(&self) -> Vec<&Task> {
        self.plan()
            .into_iter()
            .filter(|(_, w)| w.is_none())
            .map(|(t, _)| t)
            .collect()
    }
}

pub fn startable(conn: &Connection, run_id: &str) -> Result<Vec<Task>> {
    let board = Board::load(conn, run_id)?;
    Ok(board.startable().into_iter().cloned().collect())
}

pub(crate) fn waits_on(conn: &Connection, from: &Task, to: &Task) -> Result<bool> {
    Ok(Board::load(conn, &from.run_id)?.waits_on(from, to))
}

pub fn waits(conn: &Connection, run_id: &str) -> Result<Vec<(Task, Wait)>> {
    let board = Board::load(conn, run_id)?;
    Ok(board
        .plan()
        .into_iter()
        .filter_map(|(t, w)| w.map(|w| (t.clone(), w)))
        .collect())
}

#[cfg(test)]
mod tests;
