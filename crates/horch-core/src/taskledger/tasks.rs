pub mod approval;
mod board;
mod cancel;
mod change;
mod claim;
mod expand;
mod gate;
mod plan;

use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, Row, Transaction};
use serde::Serialize;

use super::contention::grouping::WorktreeOverride;
use approval::{Approval, ShownApprovals};

use super::map::{self, runs_on::RunsOn};
use super::model::{
    Actor, EventKind, FileMode, HeldReason, Origin, ProgressSource, ReviewMode, SkillStepReport,
    SkillStepStatus, TaskKind, TaskStatus, WorkKind, WorktreeMode, MAX_TASK_SKILLS,
};
use super::runs::{Run, SOLO_PREFIX};
use super::sql_words;
use super::store::optional;
use super::teams;
use super::util::{self, About};
use super::workers;
use crate::roster::Roster;
use crate::routing::runs_on::{carry, RunChoice};
use crate::skill_graph::Category;

pub(crate) use board::waits_on;
pub use board::{startable, waits, Wait};
pub use cancel::{remove_empty_worktrees, CancelledWorktree, EmptyWorktreeRemoval};
pub(in crate::taskledger) use change::cancel_for_team;
pub use change::{
    attempt_ends, cancel, fallback, hold, refresh, repeat_by_operator, requeue,
    requeue_by_operator, set_check, ticket_text, Requeue,
};
pub use claim::{
    claim, handoff, reserve_for_choice, reserve_for_group, reserve_for_resume,
    reserve_for_worktree, skills_to_claim, ClaimOutcome, Claimed, PriorAttempt,
};
pub use gate::{GateAnswer, GateSpec};
pub use plan::{plan_workers, spawn_refusal, PersonaPlan};

pub const ONE_OFF_TICKET: &str = "(one-off: no ticket file)";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Task {
    pub task_id: String,
    pub run_id: String,
    pub seq: i64,
    pub title: String,
    pub task_file: Option<String>,
    pub issue_url: Option<String>,
    pub spec_ref: Option<String>,
    pub primary_persona: Option<String>,
    pub fallback_persona: Option<String>,
    pub claimable_by: Option<String>,
    pub fallback_reason: Option<String>,
    pub phase: Option<String>,
    pub parallel: bool,
    pub priority: i64,
    pub wave: Option<i64>,
    pub worktree_mode: String,
    pub worktree_group: Option<String>,
    pub land_check: Option<String>,
    pub kind: String,
    pub parent_task_id: Option<String>,
    pub status: String,
    pub attempts: i64,
    pub held_reason: Option<String>,
    pub attempt_floor: i64,
    pub current_worker_id: Option<String>,
    pub summary: Option<String>,
    pub origin: String,
    pub created_at: String,
    pub updated_at: String,
    pub finished_at: Option<String>,
    pub work_kind: Option<String>,
    pub review_mode: Option<String>,
    #[serde(skip_serializing)]
    pub ticket_snapshot: Option<String>,
    pub ticket_sha: Option<String>,
    pub check_none: bool,
    pub skills: Vec<String>,
    pub category: Option<String>,
    pub supersedes_task_id: Option<String>,
    #[serde(skip_serializing)]
    pub in_solo_run: bool,
}

impl Task {
    pub fn short(&self) -> String {
        format!("T-{}", self.seq)
    }

    pub fn status(&self) -> Result<TaskStatus> {
        TaskStatus::parse(&self.status)
    }

    pub fn run_choice(&self) -> RunChoice {
        let runs_on = self.runs_on();
        match self.is_on_fallback() {
            true => runs_on.fallback,
            false => runs_on.primary,
        }
    }

    pub fn is_on_fallback(&self) -> bool {
        self.fallback_reason.is_some() && self.claimable_by == self.fallback_persona
    }

    pub fn has_unused_fallback(&self) -> bool {
        let runs_on = self.runs_on();
        self.fallback_persona.is_some()
            && !self.is_on_fallback()
            && (self.fallback_persona != self.claimable_by || runs_on.primary != runs_on.fallback)
    }

    pub(super) fn models_with_an_unshown_approval(&self, shown: &ShownApprovals) -> Vec<String> {
        let mut approved = Approval::all_of(self);
        approved.retain(|approval| !shown.shows(self.phase.as_deref(), approval));
        let approved = approved.into_iter();
        let mut models: Vec<String> = approved.map(|a| a.model).collect();
        models.dedup();
        models
    }

    pub fn losses(&self, roster: &Roster) -> Vec<String> {
        let RunsOn { primary, fallback } = self.runs_on();
        [
            ("primary", &self.primary_persona, primary),
            ("fallback", &self.fallback_persona, fallback),
        ]
        .into_iter()
        .filter_map(|(side, name, choice)| {
            let teammate = roster.get(name.as_deref()?)?;
            let chosen = carry(roster, teammate, &choice);
            (!chosen.falls_away.is_empty()).then(|| {
                format!(
                    "NOTE: {} runs its {side} {} on {} without: {}.",
                    self.short(),
                    teammate.name,
                    chosen.teammate.agent,
                    chosen.falls_away.join("; ")
                )
            })
        })
        .collect()
    }

    fn runs_on(&self) -> RunsOn {
        runs_on_of(self.ticket_snapshot.as_deref())
    }

    pub fn is_review(&self) -> bool {
        self.kind == TaskKind::Review.as_str()
    }

    pub fn asks_for_review(&self) -> bool {
        let no_review = ReviewMode::NoReview.as_str();
        self.review_mode
            .as_deref()
            .is_some_and(|mode| mode != no_review)
    }

    pub fn is_error_report(&self) -> bool {
        self.kind == TaskKind::Work.as_str() && self.parent_task_id.is_some()
    }

    pub(crate) fn lands_with(&self, other: &Task) -> bool {
        self.task_id == other.task_id
            || (self.worktree_group.is_some() && self.worktree_group == other.worktree_group)
    }

    pub fn uses_worktree(&self) -> bool {
        self.worktree_mode != WorktreeMode::Shared.as_str()
    }

    pub fn is_grouped_worktree(&self) -> bool {
        self.worktree_mode == WorktreeMode::Group.as_str()
    }

    pub fn is_no_change_one_off(&self) -> bool {
        self.check_none && self.task_file.as_deref() == Some(ONE_OFF_TICKET)
    }

    pub fn allows_no_worktree(&self) -> bool {
        self.is_no_change_one_off()
            || self.is_solo_brief_without_check()
            || (self.check_none && self.work_kind.as_deref() == Some(WorkKind::Report.as_str()))
            || self.declares_no_worktree()
    }

    pub fn declares_no_worktree(&self) -> bool {
        let ticket = self.ticket_snapshot.as_deref().unwrap_or_default();
        self.work_kind.as_deref() == Some(WorkKind::Report.as_str())
            && map::ticket_facts(ticket).worktree_override == Some(WorktreeOverride::NoWorktree)
    }

    fn is_solo_brief_without_check(&self) -> bool {
        self.in_solo_run
            && self.check_none
            && self.work_kind.is_none()
            && self.kind == TaskKind::Work.as_str()
    }

    pub fn check_label(&self) -> String {
        match self.land_check.as_deref().filter(|c| !c.trim().is_empty()) {
            Some(c) => format!("`{c}`"),
            None if self.check_none => "none".into(),
            None => "the run default check".into(),
        }
    }

    pub fn is_parked(&self) -> bool {
        self.status == TaskStatus::Queued.as_str()
            && self.held_reason.as_deref() == Some(HeldReason::Unlanded.as_str())
    }

    pub fn is_operator_hold(&self) -> bool {
        self.status == TaskStatus::Queued.as_str()
            && self
                .held_reason
                .as_deref()
                .is_some_and(|r| r.starts_with(HeldReason::OPERATOR_PREFIX))
    }

    pub fn is_held_for_failed_attempts(&self) -> bool {
        self.status == TaskStatus::Queued.as_str()
            && self.held_reason.is_some()
            && !self.is_parked()
            && !self.is_operator_hold()
            && !self.is_gate_hold()
    }

    pub fn gate_question(&self) -> Option<&str> {
        if self.status != TaskStatus::Queued.as_str() {
            return None;
        }
        self.held_reason
            .as_deref()
            .and_then(|r| r.strip_prefix(HeldReason::GATE_PREFIX))
    }

    pub fn is_gate_hold(&self) -> bool {
        self.gate_question().is_some()
    }

    pub(crate) fn from_row(r: &Row<'_>) -> rusqlite::Result<Task> {
        Ok(Task {
            task_id: r.get("task_id")?,
            run_id: r.get("run_id")?,
            seq: r.get("seq")?,
            title: r.get("title")?,
            task_file: r.get("task_file")?,
            issue_url: r.get("issue_url")?,
            spec_ref: r.get("spec_ref")?,
            primary_persona: r.get("primary_persona")?,
            fallback_persona: r.get("fallback_persona")?,
            claimable_by: r.get("claimable_by")?,
            fallback_reason: r.get("fallback_reason")?,
            phase: r.get("phase")?,
            parallel: r.get::<_, i64>("parallel")? != 0,
            priority: r.get("priority")?,
            wave: r.get("wave")?,
            worktree_mode: r.get("worktree_mode")?,
            worktree_group: r.get("worktree_group")?,
            land_check: r.get("land_check")?,
            kind: r.get("kind")?,
            parent_task_id: r.get("parent_task_id")?,
            status: r.get("status")?,
            attempts: r.get("attempts")?,
            held_reason: r.get("held_reason")?,
            attempt_floor: r.get("attempt_floor")?,
            current_worker_id: r.get("current_worker_id")?,
            summary: r.get("summary")?,
            origin: r.get("origin")?,
            created_at: r.get("created_at")?,
            updated_at: r.get("updated_at")?,
            finished_at: r.get("finished_at")?,
            work_kind: r.get("work_kind")?,
            review_mode: r.get("review_mode")?,
            ticket_snapshot: r.get("ticket_snapshot")?,
            ticket_sha: r.get("ticket_sha")?,
            check_none: r.get::<_, i64>("check_none")? != 0,
            skills: util::parse_json_list(Some(&r.get::<_, String>("skills")?)),
            category: r.get("category")?,
            supersedes_task_id: r.get("supersedes_task_id")?,
            in_solo_run: r.get("in_solo_run")?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct NewTask {
    pub title: String,
    pub task_file: String,
    pub issue_url: Option<String>,
    pub spec_ref: Option<String>,
    pub primary: String,
    pub fallback: Option<String>,
    pub phase: Option<String>,
    pub parallel: bool,
    pub priority: i64,
    pub wave: Option<i64>,
    pub worktree_mode: WorktreeMode,
    pub land_check: Option<String>,
    pub kind: TaskKind,
    pub parent_task_id: Option<String>,
    pub blocked_by: Vec<String>,
    pub own: Vec<String>,
    pub no_touch: Vec<String>,
    pub work_kind: Option<WorkKind>,
    pub review_mode: Option<ReviewMode>,
    pub ticket_snapshot: Option<String>,
    pub check_none: bool,
    pub skills: Vec<String>,
    pub category: Option<Category>,
    pub gate: Option<GateSpec>,
    pub supersedes_task_id: Option<String>,
    pub breaks_down: Vec<String>,
    pub worktree_group: Option<String>,
}

impl NewTask {
    pub fn asks_for_review(&self) -> bool {
        self.review_mode
            .is_some_and(|mode| mode != ReviewMode::NoReview)
    }

    pub fn work(title: &str, task_file: &str, primary: &str) -> NewTask {
        NewTask {
            title: title.to_string(),
            task_file: task_file.to_string(),
            issue_url: None,
            spec_ref: None,
            primary: primary.to_string(),
            fallback: None,
            phase: None,
            parallel: true,
            priority: 100,
            wave: None,
            worktree_mode: WorktreeMode::Worktree,
            land_check: None,
            kind: TaskKind::Work,
            parent_task_id: None,
            blocked_by: Vec::new(),
            own: Vec::new(),
            no_touch: Vec::new(),
            work_kind: None,
            review_mode: None,
            ticket_snapshot: None,
            check_none: false,
            skills: Vec::new(),
            category: None,
            gate: None,
            supersedes_task_id: None,
            breaks_down: Vec::new(),
            worktree_group: None,
        }
    }
}

pub fn ticket_sha(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn already_queued(conn: &Connection, run_id: &str, files: &[&str]) -> Result<Vec<Task>> {
    Ok(of_run(conn, run_id)?
        .into_iter()
        .filter(|t| t.status != TaskStatus::Cancelled.as_str())
        .filter(|t| t.task_file.as_deref().is_some_and(|f| files.contains(&f)))
        .collect())
}

pub fn refuse_queued(conn: &Connection, run_id: &str, items: &[(String, NewTask)]) -> Result<()> {
    let files: Vec<&str> = items.iter().map(|(_, t)| t.task_file.as_str()).collect();
    let queued = already_queued(conn, run_id, &files)?;
    if queued.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = queued
        .iter()
        .map(|t| {
            format!(
                "{} is already {} ({}) in this run.",
                t.task_file.as_deref().unwrap_or("-"),
                t.short(),
                t.status
            )
        })
        .collect();
    bail!(
        "{}\nNothing was queued. To queue these tickets again, add --again.",
        lines.join("\n")
    )
}

pub(crate) fn task_rows() -> String {
    format!(
        "(SELECT tasks.*, EXISTS (SELECT 1 FROM runs WHERE runs.run_id = tasks.run_id
            AND runs.slug GLOB '{SOLO_PREFIX}*') AS in_solo_run FROM tasks)"
    )
}

pub fn get(conn: &Connection, task_id: &str) -> Result<Task> {
    optional(conn.query_row(
        &format!("SELECT * FROM {} WHERE task_id = ?1", task_rows()),
        [task_id],
        Task::from_row,
    ))?
    .with_context(|| format!("no task {task_id}"))
}

pub fn resolve(conn: &Connection, run_id: &str, key: &str) -> Result<Task> {
    let key = key.trim();
    let seq = key
        .strip_prefix("T-")
        .or_else(|| key.strip_prefix("t-"))
        .and_then(|n| n.parse::<i64>().ok());
    let found = match seq {
        Some(seq) => optional(conn.query_row(
            &format!(
                "SELECT * FROM {} WHERE run_id = ?1 AND seq = ?2",
                task_rows()
            ),
            params![run_id, seq],
            Task::from_row,
        ))?,
        None => optional(conn.query_row(
            &format!(
                "SELECT * FROM {} WHERE run_id = ?1 AND task_id = ?2",
                task_rows()
            ),
            params![run_id, key],
            Task::from_row,
        ))?,
    };
    found.with_context(|| format!("no task '{key}' in this run"))
}

pub fn of_run(conn: &Connection, run_id: &str) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT * FROM {} WHERE run_id = ?1 ORDER BY seq",
        task_rows()
    ))?;
    let rows = stmt
        .query_map([run_id], Task::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn blockers(conn: &Connection, task_id: &str) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.* FROM task_deps d JOIN {} t ON t.task_id = d.blocked_by
         WHERE d.task_id = ?1 ORDER BY t.seq",
        task_rows()
    ))?;
    let rows = stmt
        .query_map([task_id], Task::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn dependents(conn: &Connection, task_id: &str) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "WITH RECURSIVE waits(task_id, blocked_by) AS (
            SELECT d.task_id, d.blocked_by FROM task_deps d
            JOIN tasks waiting ON waiting.task_id = d.task_id
            JOIN tasks blocker ON blocker.task_id = d.blocked_by
            WHERE NOT (waiting.attempts > 0 AND blocker.status = {cancelled}
                AND blocker.kind = {work} AND blocker.parent_task_id IS NOT NULL)),
         down(id) AS (
            SELECT task_id FROM waits WHERE blocked_by = ?1
            UNION SELECT w.task_id FROM waits w JOIN down ON w.blocked_by = down.id)
         SELECT t.* FROM {tasks} t JOIN down ON t.task_id = down.id
         WHERE t.status NOT IN ({ended}) ORDER BY t.seq",
        tasks = task_rows(),
        ended = sql_words::list(sql_words::TASKS_ENDED),
        cancelled = sql_words::word(TaskStatus::Cancelled),
        work = sql_words::word(TaskKind::Work)
    ))?;
    let rows = stmt
        .query_map([task_id], Task::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn unblock(conn: &Connection, task: &Task, blocker: &Task) -> Result<()> {
    let n = conn.execute(
        "DELETE FROM task_deps WHERE task_id = ?1 AND blocked_by = ?2",
        params![task.task_id, blocker.task_id],
    )?;
    if n == 0 {
        bail!("{} does not wait for {}", task.short(), blocker.short());
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        Actor::Orchestrator,
        EventKind::Note,
        &format!("{} no longer waits for {}.", task.short(), blocker.short()),
    )?;
    Ok(())
}

pub fn files(conn: &Connection, task_id: &str, mode: FileMode) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT path FROM task_files WHERE task_id = ?1 AND mode = ?2 ORDER BY path")?;
    let rows = stmt
        .query_map(params![task_id, mode.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(rows)
}

pub(super) fn changed_files(conn: &Connection, task_id: &str) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT path FROM task_changed_files WHERE task_id = ?1 ORDER BY path")?;
    let rows = stmt
        .query_map([task_id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(rows)
}

pub fn add(conn: &Connection, run: &Run, new: &NewTask, actor: Actor) -> Result<Task> {
    validate(new)?;
    let blockers: Vec<Task> = new
        .blocked_by
        .iter()
        .map(|b| resolve(conn, &run.run_id, b))
        .collect::<Result<_>>()?;
    let id = insert(conn, run, new)?;
    for b in &teams::with_members(conn, blockers)? {
        gate::wait_for(conn, &id, &b.task_id)?;
    }
    let task = get(conn, &id)?;
    util::event(
        conn,
        &About {
            run: Some(&run.run_id),
            task: Some(&id),
            worker: None,
        },
        actor,
        EventKind::Added,
        &format!(
            "{} queued for {}: {}.",
            task.short(),
            new.primary,
            task.title
        ),
    )?;
    Ok(task)
}

pub fn add_many(
    conn: &Connection,
    run: &Run,
    items: &[(String, NewTask)],
    actor: Actor,
) -> Result<Vec<Task>> {
    let keys: BTreeMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(i, (k, _))| (k.as_str(), i))
        .collect();
    if keys.len() != items.len() {
        bail!("2 tickets in the map share a number");
    }
    let edges = dependency_edges(conn, run, items, &keys)?;
    if let Some(cycle) = find_cycle(&edges) {
        let names: Vec<&str> = cycle.iter().map(|&i| items[i].0.as_str()).collect();
        bail!("the map has a dependency cycle: {}", names.join(" -> "));
    }
    let ids = insert_in_order(conn, run, items, &keys, &topo_order(&edges))?;
    let mut out = queued_events(conn, run, items, ids, actor)?;
    out.sort_by_key(|t| t.seq);
    Ok(out)
}

fn dependency_edges(
    conn: &Connection,
    run: &Run,
    items: &[(String, NewTask)],
    keys: &BTreeMap<&str, usize>,
) -> Result<Vec<Vec<usize>>> {
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); items.len()];
    for (i, (_, new)) in items.iter().enumerate() {
        validate(new)?;
        for b in &new.blocked_by {
            match keys.get(b.as_str()) {
                Some(&j) => edges[i].push(j),
                None => {
                    resolve(conn, &run.run_id, b).with_context(|| {
                        format!("ticket {} is blocked by unknown '{b}'", items[i].0)
                    })?;
                }
            }
        }
    }
    Ok(edges)
}

fn insert_in_order(
    conn: &Connection,
    run: &Run,
    items: &[(String, NewTask)],
    keys: &BTreeMap<&str, usize>,
    order: &[usize],
) -> Result<Vec<Option<String>>> {
    let mut ids: Vec<Option<String>> = vec![None; items.len()];
    for &i in order {
        let (_, new) = &items[i];
        let id = insert(conn, run, new)?;
        let mut blockers = Vec::new();
        for b in &new.blocked_by {
            blockers.push(match keys.get(b.as_str()) {
                Some(&j) => get(conn, ids[j].as_ref().expect("blockers insert first"))?,
                None => resolve(conn, &run.run_id, b)?,
            });
        }
        for blocker in &teams::with_members(conn, blockers)? {
            gate::wait_for(conn, &id, &blocker.task_id)?;
        }
        ids[i] = Some(id);
    }
    Ok(ids)
}

fn queued_events(
    conn: &Connection,
    run: &Run,
    items: &[(String, NewTask)],
    ids: Vec<Option<String>>,
    actor: Actor,
) -> Result<Vec<Task>> {
    let mut out = Vec::new();
    for (i, id) in ids.into_iter().enumerate() {
        let task = get(conn, &id.expect("every item inserted"))?;
        util::event(
            conn,
            &About {
                run: Some(&run.run_id),
                task: Some(&task.task_id),
                worker: None,
            },
            actor,
            EventKind::Added,
            &format!(
                "{} queued from ticket {} for {}: {}.",
                task.short(),
                items[i].0,
                items[i].1.primary,
                task.title
            ),
        )?;
        out.push(task);
    }
    Ok(out)
}

fn runs_on_of(ticket: Option<&str>) -> RunsOn {
    map::runs_on::read(ticket.unwrap_or_default())
}

fn validate(new: &NewTask) -> Result<()> {
    if new.title.trim().is_empty() {
        bail!("a task needs a title");
    }
    if new.task_file.trim().is_empty() {
        bail!("a task needs a ticket file");
    }
    if new.primary.trim().is_empty() {
        bail!("a task needs a primary persona");
    }
    let runs_on = runs_on_of(new.ticket_snapshot.as_deref());
    if new.fallback.as_deref() == Some(new.primary.as_str()) && runs_on.primary == runs_on.fallback
    {
        bail!(
            "the fallback persona is the primary persona; name another persona, or give the \
             fallback another harness, model or effort in the field Runs on"
        );
    }
    if new.skills.len() > MAX_TASK_SKILLS {
        bail!(
            "a task names {} skills; a task names at most {MAX_TASK_SKILLS}",
            new.skills.len()
        );
    }
    if new.worktree_mode == WorktreeMode::Group && new.worktree_group.is_none() {
        bail!("a task in a shared worktree needs the name of its group");
    }
    Ok(())
}

fn worktree_mode(new: &NewTask) -> WorktreeMode {
    match new.worktree_group {
        Some(_) => WorktreeMode::Group,
        None => new.worktree_mode,
    }
}

fn insert(conn: &Connection, run: &Run, new: &NewTask) -> Result<String> {
    let seq: i64 = conn.query_row(
        "SELECT COALESCE(MAX(seq), 0) + 1 FROM tasks WHERE run_id = ?1",
        [&run.run_id],
        |r| r.get(0),
    )?;
    let superseded = new
        .supersedes_task_id
        .as_deref()
        .map(|key| resolve(conn, &run.run_id, key).context("finding the superseded task"))
        .transpose()?;
    let id = util::new_id();
    let now = util::now();
    conn.execute(
        "INSERT INTO tasks (task_id, run_id, seq, title, task_file, issue_url, spec_ref,
            primary_persona, fallback_persona, claimable_by, phase, parallel, priority, wave,
            worktree_mode, land_check, kind, parent_task_id, status, origin, created_at, updated_at,
            work_kind, review_mode, ticket_snapshot, ticket_sha, check_none, skills, category,
            supersedes_task_id, worktree_group)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?8, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
            ?18, ?19, ?20, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29)",
        params![
            id,
            run.run_id,
            seq,
            new.title,
            new.task_file,
            new.issue_url,
            new.spec_ref,
            new.primary,
            new.fallback,
            new.phase,
            new.parallel as i64,
            new.priority,
            new.wave,
            worktree_mode(new).as_str(),
            new.land_check,
            new.kind.as_str(),
            new.parent_task_id,
            TaskStatus::Queued.as_str(),
            Origin::Native.as_str(),
            now,
            new.work_kind.map(WorkKind::as_str),
            new.review_mode.map(ReviewMode::as_str),
            new.ticket_snapshot,
            new.ticket_snapshot.as_deref().map(ticket_sha),
            new.check_none as i64,
            util::json_list(&new.skills),
            new.category.map(Category::as_str),
            superseded.map(|t| t.task_id),
            new.worktree_group,
        ],
    )?;
    if let Some(gate) = &new.gate {
        gate::record(conn, &id, gate)?;
    }
    for (paths, mode) in [
        (&new.own, FileMode::Own),
        (&new.no_touch, FileMode::DoNotTouch),
    ] {
        for p in paths {
            conn.execute(
                "INSERT OR IGNORE INTO task_files (task_id, path, mode) VALUES (?1, ?2, ?3)",
                params![id, p.trim(), mode.as_str()],
            )?;
        }
    }
    Ok(id)
}

pub fn find_cycle(edges: &[Vec<usize>]) -> Option<Vec<usize>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Closed,
    }
    fn visit(n: usize, edges: &[Vec<usize>], mark: &mut [Mark], path: &mut Vec<usize>) -> bool {
        mark[n] = Mark::Open;
        path.push(n);
        let found = edges[n].iter().any(|&m| match mark[m] {
            Mark::Open => {
                let at = path.iter().position(|&p| p == m).unwrap_or(0);
                path.drain(..at);
                path.push(m);
                true
            }
            Mark::New => visit(m, edges, mark, path),
            Mark::Closed => false,
        });
        if !found {
            path.pop();
            mark[n] = Mark::Closed;
        }
        found
    }
    let mut mark = vec![Mark::New; edges.len()];
    for n in 0..edges.len() {
        if mark[n] == Mark::New {
            let mut path = Vec::new();
            if visit(n, edges, &mut mark, &mut path) {
                return Some(path);
            }
        }
    }
    None
}

fn topo_order(edges: &[Vec<usize>]) -> Vec<usize> {
    fn visit(n: usize, edges: &[Vec<usize>], done: &mut [bool], out: &mut Vec<usize>) {
        if done[n] {
            return;
        }
        done[n] = true;
        for &m in &edges[n] {
            visit(m, edges, done, out);
        }
        out.push(n);
    }
    let mut done = vec![false; edges.len()];
    let mut out = Vec::new();
    for n in 0..edges.len() {
        visit(n, edges, &mut done, &mut out);
    }
    out
}

pub struct NewSkillStep<'a> {
    pub skill_id: &'a str,
    pub step_id: &'a str,
    pub status: SkillStepStatus,
    pub note: Option<&'a str>,
}

pub fn record_skill_step(
    tx: &Transaction,
    worker_id: &str,
    step: &NewSkillStep,
) -> Result<SkillStepReport> {
    let w = workers::get(tx, worker_id)?;
    let Some(task_id) = w.task_id.as_deref() else {
        bail!("worker {worker_id} holds no task; run horch ledger claim first");
    };
    let attempt = match w.attempt {
        Some(a) => a,
        None => get(tx, task_id)?.attempts,
    };
    let values = params![
        task_id,
        attempt,
        step.skill_id,
        step.step_id,
        worker_id,
        w.persona,
        step.status.as_str(),
        step.note,
        util::now()
    ];
    let updated = tx.execute(
        "UPDATE skill_steps SET worker_id = ?5, persona = ?6, status = ?7, note = ?8, recorded_at = ?9
         WHERE task_id = ?1 AND attempt = ?2 AND skill_id = ?3 AND step_id = ?4",
        values,
    )?;
    if updated == 0 {
        tx.execute(
            "INSERT INTO skill_steps (task_id, attempt, skill_id, step_id, worker_id, persona,
                status, note, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            values,
        )?;
    }
    let note = step.note.map(|n| format!(" ({n})")).unwrap_or_default();
    let text = format!(
        "Step {} {}: {}{note}.",
        step.skill_id, step.step_id, step.status
    );
    workers::progress(
        tx,
        worker_id,
        ProgressSource::Agent,
        EventKind::Progress,
        &text,
    )?;
    let report = tx.query_row(
        &format!(
            "SELECT {} FROM skill_steps
             WHERE task_id = ?1 AND attempt = ?2 AND skill_id = ?3 AND step_id = ?4",
            super::status::SKILL_STEP_COLUMNS
        ),
        params![task_id, attempt, step.skill_id, step.step_id],
        super::status::skill_step_row,
    )?;
    Ok(report)
}

#[cfg(test)]
pub(super) mod tests;
