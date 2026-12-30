use std::collections::BTreeMap;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use super::board::startable;
use super::claim::{predecessor_task, reservations};
use crate::taskledger::model::{WorkerKind, WorkerStatus};
use crate::taskledger::runs;
use crate::taskledger::util;
use crate::taskledger::workers::{self, Worker};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PersonaPlan {
    pub persona: String,
    pub startable: i64,
    #[serde(skip)]
    with_a_choice: i64,
    pub on_the_way: i64,
    pub spawn: i64,
    pub replaces: Vec<String>,
}

pub fn plan_workers(conn: &Connection, run_id: &str) -> Result<Vec<PersonaPlan>> {
    plan_workers_except(conn, run_id, None)
}

fn plan_workers_except(
    conn: &Connection,
    run_id: &str,
    except: Option<&str>,
) -> Result<Vec<PersonaPlan>> {
    let startable = startable(conn, run_id)?;
    let reserved: BTreeMap<String, String> = reservations(conn, run_id, except)?
        .into_iter()
        .filter(|(_, task)| startable.iter().any(|t| &t.task_id == task))
        .collect();
    let mut by: BTreeMap<String, OpenTasks> = BTreeMap::new();
    for t in &startable {
        let Some(p) = &t.claimable_by else { continue };
        if reserved.values().any(|r| r == &t.task_id) {
            continue;
        }
        let open = by.entry(p.clone()).or_default();
        match t.run_choice().is_default() {
            true => open.on_the_default += 1,
            false => open.with_a_choice += 1,
        }
        if let Some(last) = workers::attempts_at(conn, &t.task_id)?.last() {
            if last.status == WorkerStatus::Incomplete.as_str() {
                open.replaces.push(last.worker_id.clone());
            }
        }
    }
    let run = runs::get(conn, run_id)?;
    let now = util::now();
    let roster = workers::of_run(conn, run_id)?;
    let mut out = Vec::new();
    for (persona, open) in by {
        let on_the_way = roster
            .iter()
            .filter(|w| {
                !reserved.contains_key(&w.worker_id)
                    && is_on_the_way(w, &persona, run.heartbeat_stale_s, &now)
            })
            .count() as i64;
        out.push(PersonaPlan {
            spawn: open.with_a_choice + (open.on_the_default - on_the_way).max(0),
            persona,
            startable: open.on_the_default + open.with_a_choice,
            with_a_choice: open.with_a_choice,
            on_the_way,
            replaces: open.replaces,
        });
    }
    Ok(out)
}

#[derive(Default)]
struct OpenTasks {
    on_the_default: i64,
    with_a_choice: i64,
    replaces: Vec<String>,
}

pub(super) fn is_on_the_way(w: &Worker, persona: &str, stale_s: i64, now: &str) -> bool {
    w.kind == WorkerKind::Worker.as_str()
        && w.persona.as_deref() == Some(persona)
        && matches!(w.status.as_str(), "spawning" | "starting" | "claiming")
        && !workers::is_stale(w, stale_s, now)
}

fn takes_back_a_ticket_with_a_choice(conn: &Connection, run_id: &str, w: &Worker) -> Result<bool> {
    if w.resumed_from_session.is_none() {
        return Ok(false);
    }
    let Some(left) = predecessor_task(conn, w)? else {
        return Ok(false);
    };
    let is_reserved = reservations(conn, run_id, Some(&w.worker_id))?
        .values()
        .any(|task| *task == left);
    Ok(!is_reserved
        && startable(conn, run_id)?.iter().any(|t| {
            t.task_id == left && t.claimable_by == w.persona && !t.run_choice().is_default()
        }))
}

pub fn spawn_refusal(conn: &Connection, run_id: &str, worker_id: &str) -> Result<Option<String>> {
    let w = workers::get(conn, worker_id)?;
    let Some(persona) = w.persona.as_deref() else {
        return Ok(None);
    };
    if takes_back_a_ticket_with_a_choice(conn, run_id, &w)? {
        return Ok(None);
    }
    let plan = plan_workers_except(conn, run_id, Some(worker_id))?;
    let line = plan.iter().find(|p| p.persona == persona);
    let has_a_choice = match &w.target_task_id {
        Some(target) => !super::get(conn, target)?.run_choice().is_default(),
        None => false,
    };
    let mine = i64::from(matches!(
        w.status.as_str(),
        "spawning" | "starting" | "claiming"
    ));
    let (startable, others) = match line {
        Some(p) if has_a_choice => (p.with_a_choice, 0),
        Some(p) => (p.startable - p.with_a_choice, (p.on_the_way - mine).max(0)),
        None => (0, 0),
    };
    Ok((others >= startable).then(|| {
        format!(
            "persona {persona} has {startable} startable task(s), and {others} worker(s) \
             of it are already on their way. Run horch ledger plan-workers and spawn only \
             the count it prints."
        )
    }))
}

#[cfg(test)]
mod tests;
