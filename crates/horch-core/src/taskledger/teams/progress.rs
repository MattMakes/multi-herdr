use std::collections::BTreeSet;

use anyhow::Result;
use rusqlite::{params, Connection};

use super::{is_made_by_horch, known_team, members_of, values, IN_TEAM};
use crate::taskledger::finish::group;
use crate::taskledger::gates;
use crate::taskledger::model::TaskStatus;
use crate::taskledger::runs::Run;
use crate::taskledger::store::begin_write;
use crate::taskledger::tasks::{self, Task};
use crate::taskledger::Store;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub team: String,
    pub task: String,
    pub title: String,
    pub why: String,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "The team {} has no result of {} ({}): {}. Do not wait for it.",
            self.team, self.task, self.title, self.why
        )
    }
}

struct Unfinished {
    placeholder: Task,
    members: usize,
    done: usize,
    failed: Vec<Task>,
    cancelled: Vec<Task>,
}

pub fn make_ready(store: &Store, run: &Run) -> Result<Vec<Task>> {
    let teams = ready(store.conn(), run)?;
    each_alone(store, teams, |tx, team| {
        let team = tasks::get(tx, &team.task_id)?;
        match is_ready(tx, &team)? {
            true => Ok(vec![team.make_team(tx, run)?]),
            false => Ok(Vec::new()),
        }
    })
}

fn each_alone(
    store: &Store,
    teams: Vec<Task>,
    act: impl Fn(&Connection, Task) -> Result<Vec<Task>>,
) -> Result<Vec<Task>> {
    let mut changed = Vec::new();
    let mut failed = None;
    for team in teams {
        let tx = begin_write(store.conn())?;
        match act(&tx, team) {
            Ok(tasks) => {
                tx.commit()?;
                changed.extend(tasks);
            }
            Err(e) => {
                drop(tx);
                failed.get_or_insert(e);
            }
        }
    }
    failed.map_or(Ok(changed), Err)
}

pub(in crate::taskledger) fn ready(conn: &Connection, run: &Run) -> Result<Vec<Task>> {
    if !gates::is_active(conn, run)? {
        return Ok(Vec::new());
    }
    let mut ready = Vec::new();
    for task in tasks::of_run(conn, &run.run_id)? {
        if is_ready(conn, &task)? {
            ready.push(task);
        }
    }
    Ok(ready)
}

fn is_ready(conn: &Connection, task: &Task) -> Result<bool> {
    let is_free = task.status == TaskStatus::Queued.as_str() && task.held_reason.is_none();
    Ok(is_free && is_made_by_horch(task) && has_done_blockers(conn, task)?)
}

fn has_done_blockers(conn: &Connection, task: &Task) -> Result<bool> {
    let blockers = tasks::blockers(conn, &task.task_id)?;
    Ok(blockers.iter().all(is_done))
}

fn is_done(task: &Task) -> bool {
    task.status == TaskStatus::Done.as_str()
}

pub(super) fn is_finished(conn: &Connection, member: &Task) -> Result<bool> {
    Ok(is_done(member) || group::is_ready_to_land(conn, member)?)
}

fn is_cancelled(task: &Task) -> bool {
    task.status == TaskStatus::Cancelled.as_str()
}

pub fn go_on(store: &Store, run: &Run) -> Result<Vec<Task>> {
    let mut teams = Vec::new();
    for task in tasks::of_run(store.conn(), &run.run_id)? {
        if is_done(&task) && unfinished(store.conn(), task.clone())?.is_some() {
            teams.push(task);
        }
    }
    each_alone(store, teams, |tx, team| match unfinished(tx, team)? {
        Some(team) => team.go_on(tx),
        None => Ok(Vec::new()),
    })
}

fn unfinished(conn: &Connection, placeholder: Task) -> Result<Option<Unfinished>> {
    let Some(at_least) = known_team(&placeholder).and_then(|team| team.at_least) else {
        return Ok(None);
    };
    let members = members_of(conn, &placeholder)?;
    let total = members.len();
    let failed = cannot_finish(conn, &members)?;
    let unfinished = not_finished(conn, members)?;
    let done = total - unfinished.len();
    let (cancelled, open): (Vec<Task>, Vec<Task>) = unfinished.into_iter().partition(is_cancelled);
    let has_open_work = open.iter().any(|m| !failed.contains(&m.task_id));
    let team = Unfinished {
        placeholder,
        members: total,
        done,
        failed: open,
        cancelled,
    };
    let can_go_on = done >= at_least && !has_open_work && team.holds_back_a_step(conn)?;
    Ok(can_go_on.then_some(team))
}

fn not_finished(conn: &Connection, members: Vec<Task>) -> Result<Vec<Task>> {
    let mut open = Vec::new();
    for member in members {
        if !is_finished(conn, &member)? {
            open.push(member);
        }
    }
    Ok(open)
}

fn cannot_finish(conn: &Connection, members: &[Task]) -> Result<BTreeSet<String>> {
    let is_failed = |m: &&Task| is_cancelled(m) || m.is_held_for_failed_attempts();
    let mut failed: BTreeSet<String> = members
        .iter()
        .filter(is_failed)
        .map(|m| m.task_id.clone())
        .collect();
    loop {
        let before = failed.len();
        for member in members {
            let is_free =
                member.status == TaskStatus::Queued.as_str() && member.held_reason.is_none();
            let blockers = tasks::blockers(conn, &member.task_id)?;
            if is_free && blockers.iter().any(|b| failed.contains(&b.task_id)) {
                failed.insert(member.task_id.clone());
            }
        }
        if failed.len() == before {
            return Ok(failed);
        }
    }
}

impl Unfinished {
    fn next_steps(&self, conn: &Connection) -> Result<Vec<Task>> {
        self.placeholder.direct_dependents(conn)
    }

    fn holds_back_a_step(&self, conn: &Connection) -> Result<bool> {
        for step in self.next_steps(conn)? {
            let blockers = tasks::blockers(conn, &step.task_id)?;
            let waits_for = |m: &Task| blockers.iter().any(|b| b.task_id == m.task_id);
            if self.failed.iter().chain(&self.cancelled).any(waits_for) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn go_on(&self, conn: &Connection) -> Result<Vec<Task>> {
        let next_steps = self.next_steps(conn)?;
        let mut cancelled = Vec::new();
        for member in &self.failed {
            let why = format!(
                "its team {} goes on with {} of {} members; {}",
                self.placeholder.short(),
                self.done,
                self.members,
                member
                    .held_reason
                    .as_deref()
                    .unwrap_or("it waits for a member that failed")
            );
            cancelled.push(tasks::cancel_for_team(conn, member, &why)?);
        }
        for member in self.failed.iter().chain(&self.cancelled) {
            for step in &next_steps {
                conn.execute(
                    "DELETE FROM task_deps WHERE task_id = ?1 AND blocked_by = ?2",
                    params![step.task_id, member.task_id],
                )?;
            }
        }
        Ok(cancelled)
    }
}

pub fn missing_before(conn: &Connection, task: &Task) -> Result<Vec<Missing>> {
    let mut missing = Vec::new();
    for placeholder in tasks::blockers(conn, &task.task_id)? {
        if known_team(&placeholder).is_none() {
            continue;
        }
        let members = members_of(conn, &placeholder)?;
        missing.extend(members.into_iter().filter(is_cancelled).map(|m| Missing {
            team: placeholder.short(),
            task: m.short(),
            why: m.summary.unwrap_or_default(),
            title: m.title,
        }));
    }
    Ok(missing)
}

pub(in crate::taskledger) fn members_done(
    conn: &Connection,
    member: &Task,
) -> Result<Option<String>> {
    let Some(placeholder) = placeholder_of(conn, member)? else {
        return Ok(None);
    };
    let members = members_of(conn, &placeholder)?;
    let total = members.len();
    let done = total - not_finished(conn, members)?.len();
    let needs = match known_team(&placeholder).and_then(|team| team.at_least) {
        Some(at_least) => format!("needs {at_least}"),
        None => "waits for all".to_string(),
    };
    Ok(Some(format!(
        "{done} of the {total} members of its team {} are done, and the next step {needs}",
        placeholder.short()
    )))
}

pub(in crate::taskledger) fn with_members(
    conn: &Connection,
    blockers: Vec<Task>,
) -> Result<Vec<Task>> {
    let mut all: Vec<Task> = Vec::new();
    for blocker in blockers {
        let members = match known_team(&blocker) {
            Some(_) => members_of(conn, &blocker)?,
            None => Vec::new(),
        };
        for task in std::iter::once(blocker).chain(members) {
            if all.iter().all(|t| t.task_id != task.task_id) {
                all.push(task);
            }
        }
    }
    Ok(all)
}

pub(in crate::taskledger) fn placeholder_of(
    conn: &Connection,
    member: &Task,
) -> Result<Option<Task>> {
    let ticket = member.ticket_snapshot.as_deref().unwrap_or_default();
    match values(ticket, IN_TEAM).first() {
        Some(name) => tasks::resolve(conn, &member.run_id, name.trim_matches('`')).map(Some),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests;
