use std::collections::{BTreeMap, BTreeSet};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, Transaction};
use serde::Serialize;

use super::board::Board;
use super::plan::is_on_the_way;
use super::{files, get, Task};
use crate::routing::runs_on::RunChoice;
use crate::taskledger::handoffs;
use crate::taskledger::import;
use crate::taskledger::model::{
    Actor, EndReason, EventKind, FileMode, OutboxEvent, StepName, TaskStatus, WorkerKind,
    WorkerStatus,
};
use crate::taskledger::outbox::{self, Wake};
use crate::taskledger::runs;
use crate::taskledger::sql_words::{self, word};
use crate::taskledger::store::optional;
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::{self, Worker};
use crate::workspace::paneshell::shell_word;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PriorAttempt {
    pub worker_id: String,
    pub role: Option<String>,
    pub attempt: Option<i64>,
    pub status: String,
    pub end_reason: Option<String>,
    pub summary: Option<String>,
    pub session_id: Option<String>,
    pub transcript_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Claimed {
    pub task: Task,
    pub own: Vec<String>,
    pub do_not_touch: Vec<String>,
    pub attempt: i64,
    pub prior: Vec<PriorAttempt>,
    pub worktree: Option<String>,
    pub reopened_from: Option<String>,
    pub worktree_branch: Option<String>,
    pub landed_commit: Option<String>,
    pub steps_after_land: Vec<String>,
    pub ticket_snapshot: Option<String>,
    pub handoff_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ClaimOutcome {
    Claimed(Box<Claimed>),
    NoTask {
        persona: String,
        role: Option<String>,
        supervisor_pid: Option<i64>,
        tell: String,
    },
}

pub fn claim(conn: &Connection, worker_id: &str) -> Result<ClaimOutcome> {
    let w = workers::get(conn, worker_id)?;
    let (run_id, persona) = check_claimer(&w)?;
    match held_task(conn, &w)? {
        Some(task) => claimed_outcome(conn, &w, task),
        None => claim_next(conn, &w, &run_id, &persona),
    }
}

pub fn reserve_for_worktree(conn: &Connection, worker_id: &str) -> Result<Option<Task>> {
    let w = workers::get(conn, worker_id)?;
    reserve(conn, &w, |t| {
        t.uses_worktree() && !t.is_grouped_worktree() && !t.declares_no_worktree()
    })
}

pub fn reserve_for_group(conn: &Connection, worker_id: &str) -> Result<Option<Task>> {
    let Some(w) = workers::find(conn, worker_id)? else {
        return Ok(None);
    };
    match held_task(conn, &w)? {
        Some(task) => Ok(Some(task).filter(Task::is_grouped_worktree)),
        None => reserve(conn, &w, Task::is_grouped_worktree),
    }
}

pub fn reserve_for_choice(conn: &Connection, worker_id: &str) -> Result<Option<Task>> {
    let w = workers::get(conn, worker_id)?;
    let has_a_choice = |t: &Task| !t.run_choice().is_default();
    if let Some(target) = &w.target_task_id {
        return Ok(Some(get(conn, target)?).filter(has_a_choice));
    }
    let (run_id, persona) = check_claimer(&w)?;
    let predecessor = predecessor_task(conn, &w)?;
    let open = open_tasks_of(conn, &w, &run_id, &persona)?;
    let next = match open
        .iter()
        .find(|t| predecessor.as_ref() == Some(&t.task_id))
    {
        Some(left) => Some(left),
        None => {
            let mut taken = untargeted_on_the_way(conn, &w, &run_id, &persona)?;
            open.iter().find(|t| {
                let is_taken = taken > 0 && !has_a_choice(t);
                taken -= usize::from(is_taken);
                !is_taken
            })
        }
    };
    let Some(task) = next.filter(|t| has_a_choice(t)) else {
        return Ok(None);
    };
    set_target(conn, &w, task)?;
    Ok(Some(task.clone()))
}

pub fn reserve_for_resume(conn: &Connection, worker_id: &str) -> Result<()> {
    let w = workers::get(conn, worker_id)?;
    let (run_id, persona) = check_claimer(&w)?;
    let left = predecessor_task(conn, &w)?;
    let next = pick_task(conn, &w, &run_id, &persona)?
        .filter(|t| left.as_ref() == Some(&t.task_id) || !t.run_choice().is_default());
    match next {
        Some(task) => set_target(conn, &w, &task),
        None => Ok(()),
    }
}

pub(super) fn unended_task_of_the_session(conn: &Connection, w: &Worker) -> Result<Option<Task>> {
    let left = match w.resumed_from_session {
        Some(_) => predecessor_task(conn, w)?,
        None => None,
    };
    let task = left.map(|id| get(conn, &id)).transpose()?;
    Ok(task.filter(|t| {
        !t.status()
            .is_ok_and(|status| sql_words::TASKS_ENDED.contains(&status))
    }))
}

pub(super) fn choice_of_the_session(conn: &Connection, w: &Worker) -> Result<RunChoice> {
    let last = match w.resumed_from_session {
        Some(_) => predecessor_task(conn, w)?,
        None => None,
    };
    last.map_or(Ok(RunChoice::default()), |id| {
        Ok(get(conn, &id)?.run_choice())
    })
}

fn untargeted_on_the_way(
    conn: &Connection,
    w: &Worker,
    run_id: &str,
    persona: &str,
) -> Result<usize> {
    let stale_s = runs::get(conn, run_id)?.heartbeat_stale_s;
    let now = util::now();
    Ok(workers::of_run(conn, run_id)?
        .iter()
        .filter(|o| o.worker_id != w.worker_id && o.target_task_id.is_none())
        .filter(|o| is_on_the_way(o, persona, stale_s, &now))
        .count())
}

fn set_target(conn: &Connection, w: &Worker, task: &Task) -> Result<()> {
    conn.execute(
        "UPDATE workers SET target_task_id = ?2 WHERE worker_id = ?1",
        params![w.worker_id, task.task_id],
    )?;
    Ok(())
}

fn reserve(conn: &Connection, w: &Worker, wanted: fn(&Task) -> bool) -> Result<Option<Task>> {
    let (run_id, persona) = check_claimer(w)?;
    let Some(task) = pick_task(conn, w, &run_id, &persona)? else {
        return Ok(None);
    };
    if !wanted(&task) || task.is_review() {
        return Ok(None);
    }
    let others = reservations(conn, &run_id, Some(&w.worker_id))?;
    if others.values().any(|t| *t == task.task_id) {
        bail!("{} is reserved by another worker", task.short());
    }
    set_target(conn, w, &task)?;
    Ok(Some(task))
}

fn held_task(conn: &Connection, w: &Worker) -> Result<Option<Task>> {
    match (&w.task_id, w.status()? == WorkerStatus::Working) {
        (Some(t), true) => Ok(Some(get(conn, t)?)),
        _ => Ok(None),
    }
}

fn claim_next(conn: &Connection, w: &Worker, run_id: &str, persona: &str) -> Result<ClaimOutcome> {
    let Some(task) = pick_task(conn, w, run_id, persona)? else {
        return no_task(conn, w, persona, run_id);
    };
    take_task(conn, w, run_id, &task)?;
    let task = get(conn, &task.task_id)?;
    let w = workers::get(conn, &w.worker_id)?;
    claimed_outcome(conn, &w, task)
}

fn claimed_outcome(conn: &Connection, w: &Worker, task: Task) -> Result<ClaimOutcome> {
    Ok(ClaimOutcome::Claimed(Box::new(claimed(conn, w, task)?)))
}

fn check_claimer(w: &Worker) -> Result<(String, String)> {
    if w.kind == WorkerKind::Orchestrator.as_str() {
        bail!("the orchestrator does not claim tasks");
    }
    let status = w.status()?;
    let run_id = w.run_id.clone().context("this worker has no run")?;
    let persona = w.persona.clone().context("this worker has no persona")?;
    if !status.is_live() {
        bail!(
            "worker {} is {}; a worker that ended cannot claim",
            w.label(),
            w.status
        );
    }
    Ok((run_id, persona))
}

fn pick_task(conn: &Connection, w: &Worker, run_id: &str, persona: &str) -> Result<Option<Task>> {
    Ok(claimable(conn, w, run_id, persona)?.into_iter().next())
}

pub fn skills_to_claim(conn: &Connection, worker_id: &str) -> Result<Vec<String>> {
    let w = workers::get(conn, worker_id)?;
    let (run_id, persona) = check_claimer(&w)?;
    let skills: BTreeSet<String> = claimable(conn, &w, &run_id, &persona)?
        .into_iter()
        .flat_map(|t| t.skills)
        .collect();
    Ok(skills.into_iter().collect())
}

fn claimable(conn: &Connection, w: &Worker, run_id: &str, persona: &str) -> Result<Vec<Task>> {
    let mut choice = RunChoice::default();
    if let Some(target) = &w.target_task_id {
        let board = Board::load(conn, run_id)?;
        if let Some(t) = board.startable().into_iter().find(|t| &t.task_id == target) {
            return Ok(vec![t.clone()]);
        }
        choice = get(conn, target)?.run_choice();
    }
    let mut open = open_tasks_of(conn, w, run_id, persona)?;
    let predecessor = predecessor_task(conn, w)?;
    if let Some(left) = unended_task_of_the_session(conn, w)? {
        open.retain(|t| t.task_id == left.task_id);
        return Ok(open);
    }
    if w.resumed_from_session.is_some() {
        choice = choice_of_the_session(conn, w)?;
    }
    let left = open
        .iter()
        .find(|t| predecessor.as_ref() == Some(&t.task_id) && t.run_choice() == choice);
    Ok(match left {
        Some(t) => vec![t.clone()],
        None => open
            .into_iter()
            .filter(|t| t.run_choice() == choice)
            .collect(),
    })
}

fn open_tasks_of(conn: &Connection, w: &Worker, run_id: &str, persona: &str) -> Result<Vec<Task>> {
    let reserved = reserved_for_others(conn, w, run_id)?;
    Ok(Board::load(conn, run_id)?
        .startable()
        .into_iter()
        .filter(|t| t.claimable_by.as_deref() == Some(persona) && !reserved.contains(&t.task_id))
        .cloned()
        .collect())
}

fn reserved_for_others(conn: &Connection, w: &Worker, run_id: &str) -> Result<BTreeSet<String>> {
    Ok(reservations(conn, run_id, Some(&w.worker_id))?
        .into_values()
        .collect())
}

pub(super) fn reservations(
    conn: &Connection,
    run_id: &str,
    except: Option<&str>,
) -> Result<BTreeMap<String, String>> {
    Ok(workers::of_run(conn, run_id)?
        .into_iter()
        .filter(|o| Some(o.worker_id.as_str()) != except && o.claimed_at.is_none())
        .filter(|o| o.status().is_ok_and(WorkerStatus::is_live))
        .filter_map(|o| o.target_task_id.map(|t| (o.worker_id, t)))
        .collect())
}

fn predecessor_task(conn: &Connection, w: &Worker) -> Result<Option<String>> {
    let prev = match (&w.previous_worker_id, &w.resumed_from_session) {
        (Some(id), _) => Some(workers::get(conn, id)?),
        (None, Some(session)) => workers::of_session(conn, w, session)?,
        (None, None) => None,
    };
    Ok(prev.and_then(|p| p.task_id))
}

fn no_task(conn: &Connection, w: &Worker, persona: &str, run_id: &str) -> Result<ClaimOutcome> {
    let message = format!(
        "[{}] NOTE: No task for {}. I exit. PID {}.",
        w.label(),
        persona,
        w.supervisor_pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "unknown".into())
    );
    let tell = format!("horch tell orchestrator {}", shell_word(&message));
    let now = util::now();
    conn.execute(
        "UPDATE workers SET status = ?2, end_reason = ?3, ended_at = COALESCE(ended_at, ?4)
         WHERE worker_id = ?1",
        params![
            w.worker_id,
            WorkerStatus::NoTask.as_str(),
            format!("no task for persona {persona}"),
            now
        ],
    )?;
    no_task_wake(conn, w, persona, run_id, &now)?;
    util::event(
        conn,
        &About {
            run: Some(run_id),
            task: None,
            worker: Some(&w.worker_id),
        },
        Actor::Worker,
        EventKind::NoTask,
        &format!("No task for persona {persona}."),
    )?;
    Ok(ClaimOutcome::NoTask {
        persona: persona.to_string(),
        role: w.role.clone(),
        supervisor_pid: w.supervisor_pid,
        tell,
    })
}

fn no_task_wake(
    conn: &Connection,
    w: &Worker,
    persona: &str,
    run_id: &str,
    now: &str,
) -> Result<()> {
    let event = OutboxEvent::NoTask.as_str();
    conn.execute(
        "INSERT OR IGNORE INTO outbox (id, run_id, event, key, text, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            util::new_id(),
            run_id,
            event,
            format!("{run_id}:{event}:{}", w.worker_id),
            format!(
                "[horch] NOTE: Worker {} found no task for persona {persona} and ended. \
                 Run horch ledger plan-workers before you spawn again.",
                w.label()
            ),
            now
        ],
    )?;
    Ok(())
}

fn take_task(conn: &Connection, w: &Worker, run_id: &str, task: &Task) -> Result<()> {
    let worker_id = w.worker_id.as_str();
    let now = util::now();
    let attempt = task.attempts + 1;
    let n = conn.execute(
        &format!(
            "UPDATE tasks SET status = {running}, current_worker_id = ?2, attempts = ?3, updated_at = ?4
             WHERE task_id = ?1 AND status = {queued}",
            running = word(TaskStatus::Running),
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, worker_id, attempt, now],
    )?;
    if n != 1 {
        bail!("{} was claimed by another worker", task.short());
    }
    conn.execute(
        &format!(
            "UPDATE workers SET task_id = ?2, attempt = ?3, status = {working}, claimed_at = ?4,
                last_progress_at = ?4, last_progress_source = 'agent', stall_rounds = 0
             WHERE worker_id = ?1",
            working = word(WorkerStatus::Working)
        ),
        params![worker_id, task.task_id, attempt, now],
    )?;
    conn.execute(
        &format!(
            "UPDATE worktrees SET worker_id = ?2 WHERE task_id = ?1 AND status IN ({held})",
            held = sql_words::list(sql_words::WORKTREES_HELD)
        ),
        params![task.task_id, worker_id],
    )?;
    util::event(
        conn,
        &About {
            run: Some(run_id),
            task: Some(&task.task_id),
            worker: Some(worker_id),
        },
        Actor::Worker,
        EventKind::Claimed,
        &format!(
            "{} claimed {} (attempt {attempt}).",
            w.label(),
            task.short()
        ),
    )
}

fn claimed(conn: &Connection, w: &Worker, task: Task) -> Result<Claimed> {
    let attempts: Vec<Worker> = workers::attempts_at(conn, &task.task_id)?
        .into_iter()
        .filter(|a| a.worker_id != w.worker_id)
        .collect();
    let handoff_path = attempts
        .last()
        .filter(|a| a.end_reason.as_deref() == Some(EndReason::HandedOff.as_str()))
        .and_then(|a| a.handoff_path.clone());
    let prior = attempts
        .into_iter()
        .map(|a| PriorAttempt {
            worker_id: a.worker_id,
            role: a.role,
            attempt: a.attempt,
            status: a.status,
            end_reason: a.end_reason,
            summary: a.summary,
            session_id: a.session_id,
            transcript_path: a.transcript_path,
        })
        .collect();
    let wt: Option<(String, String, Option<String>)> = optional(conn.query_row(
        &format!(
            "SELECT path, branch, CASE WHEN status IN ({landed}) THEN landed_commit END
             FROM worktrees WHERE task_id = ?1 AND status IN ({held})
             ORDER BY created_at DESC LIMIT 1",
            landed = sql_words::list(sql_words::WORKTREES_LANDED),
            held = sql_words::list(sql_words::WORKTREES_HELD)
        ),
        [&task.task_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ))?;
    let steps = runs::get(conn, &task.run_id)?.steps()?;
    let steps_after_land = steps
        .iter()
        .skip_while(|s| **s != StepName::Land)
        .skip(1)
        .map(|s| s.as_str().to_string())
        .collect();
    Ok(Claimed {
        own: files(conn, &task.task_id, FileMode::Own)?,
        do_not_touch: files(conn, &task.task_id, FileMode::DoNotTouch)?,
        attempt: w.attempt.unwrap_or(task.attempts),
        prior,
        worktree: wt.as_ref().map(|(p, _, _)| p.clone()),
        reopened_from: import::reopened_from(conn, &task.task_id)?,
        landed_commit: wt.as_ref().and_then(|(_, _, l)| l.clone()),
        steps_after_land,
        worktree_branch: wt.map(|(_, b, _)| b),
        ticket_snapshot: task.ticket_snapshot.clone(),
        handoff_path,
        task,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandedOff {
    pub task: Task,
    pub worker: Worker,
    pub wake_id: Option<String>,
}

pub fn handoff(tx: &Transaction, worker_id: &str, path: &str) -> Result<HandedOff> {
    let w = workers::get(tx, worker_id)?;
    let task = handoff_task(tx, &w)?;
    let source = std::path::Path::new(path);
    if !source.is_file() {
        bail!("the handoff file {path} does not exist; write it first");
    }
    let copy = handoffs::archive_final(tx, &w, source)?;
    let copy = copy.to_string_lossy();
    workers::hand_off(tx, worker_id, &copy)?;
    tx.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, current_worker_id = NULL, held_reason = NULL,
                priority = MIN(priority, (SELECT COALESCE(MIN(o.priority), tasks.priority)
                    FROM tasks o WHERE o.run_id = tasks.run_id AND o.status = {queued}
                    AND o.task_id != tasks.task_id) - 1),
                updated_at = ?2
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, util::now()],
    )?;
    tx.execute(
        &format!(
            "UPDATE worktrees SET worker_id = NULL WHERE task_id = ?1 AND status IN ({held})",
            held = sql_words::list(sql_words::WORKTREES_HELD)
        ),
        [&task.task_id],
    )?;
    util::event(
        tx,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: Some(worker_id),
        },
        Actor::Worker,
        EventKind::Requeued,
        &format!(
            "{} handed off {}: it is queued again, first in line, with its worktree. Handoff: {copy}",
            w.label(),
            task.short()
        ),
    )?;
    let wake_id = outbox::write(tx, &task.run_id, &handoff_wake(&w, &task, &copy))?;
    Ok(HandedOff {
        task: get(tx, &task.task_id)?,
        worker: workers::get(tx, worker_id)?,
        wake_id,
    })
}

fn handoff_task(conn: &Connection, w: &Worker) -> Result<Task> {
    let Some(task_id) = &w.task_id else {
        bail!(
            "worker {} holds no task; only a worker with a running task hands off",
            w.label()
        );
    };
    let task = get(conn, task_id)?;
    if w.status()? != WorkerStatus::Working
        || task.status != TaskStatus::Running.as_str()
        || task.current_worker_id.as_deref() != Some(w.worker_id.as_str())
    {
        bail!(
            "{} is {} and worker {} is {}; only a worker with a running task hands off",
            task.short(),
            task.status,
            w.label(),
            w.status
        );
    }
    Ok(task)
}

fn handoff_wake(w: &Worker, task: &Task, path: &str) -> Wake {
    let persona = task.claimable_by.as_deref().unwrap_or("?");
    Wake::new(
        OutboxEvent::Startable,
        format!("handoff:{}", w.worker_id),
        format!(
            "[horch] NOTE: {} handed off {}. {} is queued first with its worktree. \
             The handoff is {path}. Spawn: {persona} x1 (--replaces {}).",
            w.label(),
            task.short(),
            task.short(),
            w.label()
        ),
    )
}

#[cfg(test)]
mod tests;
