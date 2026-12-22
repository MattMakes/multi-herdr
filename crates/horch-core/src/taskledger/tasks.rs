use std::collections::{BTreeMap, BTreeSet};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, Row, Transaction};
use serde::Serialize;

use super::handoffs;
use super::model::{
    Actor, EndReason, EventKind, FileMode, FindingStatus, HeldReason, Origin, OutboxEvent,
    ProgressSource, ReviewMode, SkillStepReport, SkillStepStatus, StepName, TaskKind, TaskStatus,
    WorkKind, WorkerKind, WorkerStatus, WorktreeMode, WorktreeStatus, MAX_TASK_SKILLS,
};
use super::outbox::{self, Wake};
use super::runs::{Run, SOLO_PREFIX};
use super::sql_words::{self, word};
use super::store::optional;
use super::util::{self, About};
use super::workers::{self, Worker};
use crate::skill_graph::Category;
use crate::skills::SkillCatalog;

pub const RETRY_PRIORITY_BOOST: i64 = 1000;

const TRIES_WITH_THE_SAME_PERSONA: usize = 2;

const REFRESHED_FROM: &str = "ticket refreshed by horch ledger refresh: sha256 ";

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

    pub fn is_review(&self) -> bool {
        self.kind == TaskKind::Review.as_str()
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

    fn is_held_for_failed_attempts(&self) -> bool {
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
    pub gate: Option<String>,
    pub supersedes_task_id: Option<String>,
    pub breaks_down: Vec<String>,
    pub worktree_group: Option<String>,
}

impl NewTask {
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

fn task_rows() -> String {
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
        "WITH RECURSIVE down(id) AS (
            SELECT task_id FROM task_deps WHERE blocked_by = ?1
            UNION SELECT d.task_id FROM task_deps d JOIN down ON d.blocked_by = down.id)
         SELECT t.* FROM {tasks} t JOIN down ON t.task_id = down.id
         WHERE t.status NOT IN ({ended}) ORDER BY t.seq",
        tasks = task_rows(),
        ended = sql_words::list(sql_words::TASKS_ENDED)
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

pub fn add(conn: &Connection, run: &Run, new: &NewTask, actor: Actor) -> Result<Task> {
    validate(new)?;
    let blockers: Vec<Task> = new
        .blocked_by
        .iter()
        .map(|b| resolve(conn, &run.run_id, b))
        .collect::<Result<_>>()?;
    let id = insert(conn, run, new)?;
    for b in &blockers {
        conn.execute(
            "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
            params![id, b.task_id],
        )?;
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
        for b in &new.blocked_by {
            let blocker = match keys.get(b.as_str()) {
                Some(&j) => ids[j].clone().expect("blockers insert first"),
                None => resolve(conn, &run.run_id, b)?.task_id,
            };
            conn.execute(
                "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
                params![id, blocker],
            )?;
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
    if new.fallback.as_deref() == Some(new.primary.as_str()) {
        bail!("the fallback persona is the primary persona");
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
            held_reason, supersedes_task_id, worktree_group)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?8, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
            ?18, ?19, ?20, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30)",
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
            new.gate
                .as_deref()
                .map(|q| format!("{}{q}", HeldReason::GATE_PREFIX)),
            superseded.map(|t| t.task_id),
            new.worktree_group,
        ],
    )?;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Wait {
    BlockedBy { task: String, status: String },
    BlockerCancelled { task: String },
    BlockerParked { task: String },
    Exclusive { running: String },
    FileHeld { path: String, by: String },
    SharedCheckout { running: String },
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

struct Board {
    tasks: Vec<Task>,
    own: BTreeMap<String, Vec<String>>,
    deps: BTreeMap<String, Vec<String>>,
    staffed: BTreeSet<String>,
}

impl Board {
    fn load(conn: &Connection, run_id: &str) -> Result<Board> {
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
        self.blocked_by(t).or_else(|| {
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

    fn startable(&self) -> Vec<&Task> {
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

pub fn waits(conn: &Connection, run_id: &str) -> Result<Vec<(Task, Wait)>> {
    let board = Board::load(conn, run_id)?;
    Ok(board
        .plan()
        .into_iter()
        .filter_map(|(t, w)| w.map(|w| (t.clone(), w)))
        .collect())
}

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
    reserve(conn, &w, |t| t.uses_worktree() && !t.is_grouped_worktree())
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
    conn.execute(
        "UPDATE workers SET target_task_id = ?2 WHERE worker_id = ?1",
        params![w.worker_id, task.task_id],
    )?;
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
    let board = Board::load(conn, run_id)?;
    let startable = board.startable();
    if let Some(target) = &w.target_task_id {
        if let Some(t) = startable.iter().find(|t| &t.task_id == target) {
            return Ok(vec![(*t).clone()]);
        }
    }
    let reserved = reserved_for_others(conn, w, run_id)?;
    let mine =
        |t: &&Task| t.claimable_by.as_deref() == Some(persona) && !reserved.contains(&t.task_id);
    let predecessor = predecessor_task(conn, w)?;
    let all: Vec<Task> = startable.iter().copied().filter(mine).cloned().collect();
    let left = all
        .iter()
        .find(|t| predecessor.as_deref() == Some(t.task_id.as_str()));
    Ok(match left {
        Some(t) => vec![t.clone()],
        None => all,
    })
}

fn reserved_for_others(conn: &Connection, w: &Worker, run_id: &str) -> Result<BTreeSet<String>> {
    Ok(reservations(conn, run_id, Some(&w.worker_id))?
        .into_values()
        .collect())
}

fn reservations(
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
    let prev = w.previous_worker_id.as_deref();
    Ok(prev
        .map(|p| workers::get(conn, p))
        .transpose()?
        .and_then(|p| p.task_id))
}

fn no_task(conn: &Connection, w: &Worker, persona: &str, run_id: &str) -> Result<ClaimOutcome> {
    let tell = format!(
        "horch tell orchestrator \"[{}] NOTE: No task for {}. I exit. PID {}.\"",
        w.label(),
        persona,
        w.supervisor_pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "unknown".into())
    );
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
    let steps = super::runs::get(conn, &task.run_id)?.steps()?;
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
        reopened_from: super::import::reopened_from(conn, &task.task_id)?,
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

pub fn fallback(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    move_to_fallback(conn, task, reason, Actor::Orchestrator)
}

fn move_to_fallback(conn: &Connection, task: &Task, reason: &str, by: Actor) -> Result<Task> {
    let Some(fb) = &task.fallback_persona else {
        bail!("{} has no fallback persona", task.short());
    };
    if task.status != TaskStatus::Queued.as_str() {
        bail!(
            "{} is {}; only a queued task moves to its fallback",
            task.short(),
            task.status
        );
    }
    conn.execute(
        "UPDATE tasks SET claimable_by = ?2, fallback_reason = ?3, updated_at = ?4 WHERE task_id = ?1",
        params![task.task_id, fb, reason, util::now()],
    )?;
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        by,
        EventKind::Fallback,
        &format!("{} moves to fallback {fb}: {reason}", task.short()),
    )?;
    get(conn, &task.task_id)
}

pub fn cancel(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    if matches!(task.status.as_str(), "done" | "cancelled") {
        bail!("{} is already {}", task.short(), task.status);
    }
    let why = format!("task cancelled: {reason}");
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {cancelled}, summary = COALESCE(summary, ?2), updated_at = ?3,
                finished_at = ?3, current_worker_id = NULL, held_reason = NULL
             WHERE task_id = ?1",
            cancelled = word(TaskStatus::Cancelled)
        ),
        params![task.task_id, format!("cancelled: {reason}"), util::now()],
    )?;
    if let Some(w) = &task.current_worker_id {
        workers::end(conn, w, WorkerStatus::Stopped, &why, None)?;
    }
    let open: Vec<String> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT worktree_id FROM worktrees WHERE task_id = ?1 AND status IN ({open})",
            open = sql_words::list(sql_words::WORKTREES_OPEN)
        ))?;
        let ids = stmt
            .query_map([&task.task_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ids
    };
    for id in open {
        super::finish::set_worktree(
            conn,
            &id,
            super::model::WorktreeStatus::Abandoned,
            Some(&why),
        )?;
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: task.current_worker_id.as_deref(),
        },
        Actor::Orchestrator,
        EventKind::Cancelled,
        &format!("{} cancelled: {reason}", task.short()),
    )?;
    get(conn, &task.task_id)
}

fn orchestrator_note(conn: &Connection, task: &Task, text: &str) -> Result<()> {
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: task.current_worker_id.as_deref(),
        },
        Actor::Orchestrator,
        EventKind::Note,
        text,
    )
}

pub fn set_check(
    conn: &Connection,
    task: &Task,
    command: Option<&str>,
    reason: &str,
) -> Result<Task> {
    if matches!(task.status()?, TaskStatus::Done | TaskStatus::Cancelled) {
        bail!(
            "{} is {}; set-check changes only an open task. Requeue it first with horch ledger requeue {} \"<reason>\"",
            task.short(),
            task.status,
            task.short()
        );
    }
    if command.is_some_and(|c| c.trim().is_empty()) {
        bail!("the check command is empty; give a command or the word none");
    }
    super::finish::reset_checks(conn, task)?;
    conn.execute(
        "UPDATE tasks SET land_check = ?2, check_none = ?3, updated_at = ?4 WHERE task_id = ?1",
        params![task.task_id, command, command.is_none() as i64, util::now()],
    )?;
    let new = get(conn, &task.task_id)?;
    orchestrator_note(
        conn,
        task,
        &format!(
            "{} check changed by horch ledger set-check from {} to {}: {reason}",
            task.short(),
            task.check_label(),
            new.check_label()
        ),
    )?;
    Ok(new)
}

fn ticket_path(conn: &Connection, task: &Task) -> Result<std::path::PathBuf> {
    let file = task
        .task_file
        .as_deref()
        .filter(|f| *f != ONE_OFF_TICKET)
        .with_context(|| format!("{} has no ticket file to read", task.short()))?;
    let root = super::runs::get(conn, &task.run_id)?.project_root;
    let path = std::path::Path::new(&root).join(file);
    if !path.is_file() {
        bail!(
            "the ticket file {} of {} does not exist",
            path.display(),
            task.short()
        );
    }
    Ok(path)
}

fn require_refreshable(task: &Task) -> Result<()> {
    match task.status()? {
        TaskStatus::Queued => Ok(()),
        TaskStatus::Running | TaskStatus::Landing => bail!(
            "{} is {}; its worker reads the old ticket. Stop the worker first with horch ledger stop <worker> \"<reason>\", then run horch ledger refresh {} again",
            task.short(),
            task.status,
            task.short()
        ),
        TaskStatus::Done | TaskStatus::Cancelled => bail!(
            "{} is {}; refresh changes only a queued or held task. Requeue it first with horch ledger requeue {} \"<reason>\"",
            task.short(),
            task.status,
            task.short()
        ),
    }
}

fn read_ticket(conn: &Connection, task: &Task, catalog: &SkillCatalog) -> Result<String> {
    let path = ticket_path(conn, task)?;
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let file = task.task_file.as_deref().unwrap_or_default();
    let root = std::path::PathBuf::from(super::runs::get(conn, &task.run_id)?.project_root);
    let problems: Vec<String> = super::map::ticket_problems_in(&text, catalog, Some(&root))
        .into_iter()
        .map(|(line, p)| format!("{file}:{line}: {p}"))
        .collect();
    if !problems.is_empty() {
        bail!(
            "the ticket of {} breaks the ticket format; nothing changed:\n{}",
            task.short(),
            problems.join("\n")
        );
    }
    Ok(text)
}

fn claimable_after(task: &Task, primary: &str, fallback: Option<&str>) -> String {
    let on_fallback = task.claimable_by.is_some() && task.claimable_by == task.fallback_persona;
    match fallback.filter(|_| on_fallback) {
        Some(f) => f.to_string(),
        None => primary.to_string(),
    }
}

fn store_ticket(conn: &Connection, task: &Task, text: &str) -> Result<()> {
    let f = super::map::ticket_facts(text);
    let primary = f
        .primary
        .clone()
        .context("the ticket names no primary persona")?;
    conn.execute(
        "UPDATE tasks SET title = ?2, primary_persona = ?3, fallback_persona = ?4,
            claimable_by = ?5, parallel = ?6, land_check = ?7, check_none = ?8, work_kind = ?9,
            review_mode = ?10, skills = ?11, ticket_snapshot = ?12, ticket_sha = ?13,
            updated_at = ?14
         WHERE task_id = ?1",
        params![
            task.task_id,
            f.title.clone().unwrap_or_else(|| task.title.clone()),
            primary,
            f.fallback,
            claimable_after(task, &primary, f.fallback.as_deref()),
            f.parallel.unwrap_or(task.parallel) as i64,
            f.check,
            f.check_none as i64,
            f.kind.map(WorkKind::as_str),
            f.review_mode().map(ReviewMode::as_str),
            util::json_list(&f.skills),
            text,
            ticket_sha(text),
            util::now()
        ],
    )?;
    conn.execute("DELETE FROM task_files WHERE task_id = ?1", [&task.task_id])?;
    for (paths, mode) in [(&f.own, FileMode::Own), (&f.no_touch, FileMode::DoNotTouch)] {
        for p in paths {
            conn.execute(
                "INSERT OR IGNORE INTO task_files (task_id, path, mode) VALUES (?1, ?2, ?3)",
                params![task.task_id, p.trim(), mode.as_str()],
            )?;
        }
    }
    Ok(())
}

pub fn refresh(conn: &Connection, task: &Task, catalog: &SkillCatalog) -> Result<Task> {
    require_refreshable(task)?;
    let text = read_ticket(conn, task, catalog)?;
    store_ticket(conn, task, &text)?;
    let new = get(conn, &task.task_id)?;
    orchestrator_note(
        conn,
        task,
        &format!(
            "{} {REFRESHED_FROM}{} -> {}",
            task.short(),
            short_ticket_sha(task),
            short_ticket_sha(&new)
        ),
    )?;
    Ok(new)
}

fn short_ticket_sha(task: &Task) -> &str {
    task.ticket_sha
        .as_deref()
        .map_or("none", |sha| &sha[..sha.len().min(12)])
}

pub fn hold(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if reason.is_empty() {
        bail!("horch ledger hold needs a reason");
    }
    if let Some(held) = &task.held_reason {
        bail!("{} is already held: {held}", task.short());
    }
    if !matches!(task.status()?, TaskStatus::Queued | TaskStatus::Running) {
        bail!(
            "{} is {}; only a queued or running task is held",
            task.short(),
            task.status
        );
    }
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, current_worker_id = NULL, held_reason = ?2,
                updated_at = ?3
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued)
        ),
        params![
            task.task_id,
            format!("{}{reason}", HeldReason::OPERATOR_PREFIX),
            util::now()
        ],
    )?;
    if let Some(w) = &task.current_worker_id {
        let why = format!("task held by the operator: {reason}");
        workers::end(conn, w, WorkerStatus::Stopped, &why, None)?;
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: task.current_worker_id.as_deref(),
        },
        Actor::Orchestrator,
        EventKind::Blocked,
        &format!(
            "{t} is held by the operator: {reason}. Release it with horch ledger requeue {t} \"<reason>\".",
            t = task.short()
        ),
    )?;
    get(conn, &task.task_id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requeue {
    Skipped,
    Queued,
    Held,
}

pub fn requeue(conn: &Connection, task_id: &str, why: &str) -> Result<Requeue> {
    let task = get(conn, task_id)?;
    if !matches!(task.status.as_str(), "running" | "landing") {
        return Ok(Requeue::Skipped);
    }
    let max = super::runs::get(conn, &task.run_id)?.max_attempts;
    let failed = failed_attempts(conn, &task)?;
    match next_try(&task, &failed, max) {
        NextTry::None => {
            hold_after_failures(conn, &task, &failed)?;
            return Ok(Requeue::Held);
        }
        NextTry::SamePersona => queue_first_in_line(conn, &task, why)?,
        NextTry::Fallback { reason } => {
            queue_first_in_line(conn, &task, why)?;
            move_to_fallback(conn, &get(conn, task_id)?, &reason, Actor::Horch)?;
        }
    }
    Ok(Requeue::Queued)
}

enum NextTry {
    SamePersona,
    Fallback { reason: String },
    None,
}

fn next_try(task: &Task, failed: &[Worker], max_attempts: i64) -> NextTry {
    if failed.len() as i64 >= max_attempts {
        return NextTry::None;
    }
    let of_persona: Vec<&Worker> = failed
        .iter()
        .filter(|w| w.persona == task.claimable_by)
        .collect();
    if of_persona.len() < TRIES_WITH_THE_SAME_PERSONA {
        return NextTry::SamePersona;
    }
    if task.fallback_persona.is_none() || task.fallback_persona == task.claimable_by {
        return NextTry::None;
    }
    NextTry::Fallback {
        reason: format!(
            "{} attempts of {} failed: {}",
            of_persona.len(),
            task.claimable_by.as_deref().unwrap_or("?"),
            ends_of(of_persona).join("; ")
        ),
    }
}

fn failed_attempts(conn: &Connection, task: &Task) -> Result<Vec<Worker>> {
    let mut attempts = counted_attempts(conn, task)?;
    attempts.retain(|w| w.end_reason.as_deref() != Some(EndReason::HandedOff.as_str()));
    Ok(attempts)
}

fn hold_after_failures(conn: &Connection, task: &Task, failed: &[Worker]) -> Result<()> {
    let held = format!("{} attempts failed", failed.len());
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, current_worker_id = NULL, held_reason = ?2,
                updated_at = ?3
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, held, util::now()],
    )?;
    util::event(
        conn,
        &about_holder(task),
        Actor::Horch,
        EventKind::Blocked,
        &format!(
            "{t} is held for the operator: {held} ({}). Release it with horch ledger requeue {t} \"<reason>\".",
            ends_of(failed).join("; "),
            t = task.short()
        ),
    )
}

fn queue_first_in_line(conn: &Connection, task: &Task, why: &str) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, current_worker_id = NULL,
                priority = priority - ?2, updated_at = ?3
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, RETRY_PRIORITY_BOOST, util::now()],
    )?;
    util::event(
        conn,
        &about_holder(task),
        Actor::Horch,
        EventKind::Requeued,
        &format!("{} is queued again, first in line: {why}", task.short()),
    )
}

fn about_holder(task: &Task) -> About<'_> {
    About {
        run: Some(&task.run_id),
        task: Some(&task.task_id),
        worker: task.current_worker_id.as_deref(),
    }
}

pub fn attempt_ends(conn: &Connection, task: &Task) -> Result<Vec<String>> {
    Ok(ends_of(&counted_attempts(conn, task)?))
}

fn counted_attempts(conn: &Connection, task: &Task) -> Result<Vec<Worker>> {
    let mut attempts = workers::attempts_at(conn, &task.task_id)?;
    attempts.retain(|w| w.attempt.is_some_and(|a| a > task.attempt_floor));
    Ok(attempts)
}

fn ends_of<'a>(attempts: impl IntoIterator<Item = &'a Worker>) -> Vec<String> {
    attempts
        .into_iter()
        .map(|w| w.end_reason.as_ref().unwrap_or(&w.status).clone())
        .collect()
}

pub fn requeue_by_operator(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    if task.is_held_for_failed_attempts() && !changed_since_last_attempt(conn, task)? {
        bail!(needs_a_change(task));
    }
    release(conn, task, &format!("by the operator: {reason}"), reason)
}

pub fn repeat_by_operator(conn: &Connection, task: &Task, why: &str) -> Result<Task> {
    if why.trim().is_empty() {
        bail!("horch ledger requeue --same needs a reason");
    }
    release(
        conn,
        task,
        &format!("by the operator with no change: {why}"),
        why,
    )
}

fn changed_since_last_attempt(conn: &Connection, task: &Task) -> Result<bool> {
    let attempts = counted_attempts(conn, task)?;
    let Some(last) = attempts.last() else {
        return Ok(true);
    };
    if last.persona != task.claimable_by {
        return Ok(true);
    }
    let sha_then = ticket_sha_before_refreshes(conn, task, last)?;
    Ok(sha_then.is_some_and(|sha| sha != short_ticket_sha(task)))
}

fn ticket_sha_before_refreshes(
    conn: &Connection,
    task: &Task,
    attempt: &Worker,
) -> Result<Option<String>> {
    let first_refresh: Option<String> = optional(conn.query_row(
        &format!(
            "SELECT text FROM events
             WHERE task_id = ?1 AND kind = {note} AND actor = {orchestrator}
               AND instr(text, ?3) > 0
               AND event_id > (SELECT max(event_id) FROM events
                               WHERE task_id = ?1 AND worker_id = ?2 AND kind = {claimed})
             ORDER BY event_id LIMIT 1",
            note = word(EventKind::Note),
            orchestrator = word(Actor::Orchestrator),
            claimed = word(EventKind::Claimed)
        ),
        params![task.task_id, attempt.worker_id, REFRESHED_FROM],
        |r| r.get(0),
    ))?;
    Ok(first_refresh.and_then(|text| {
        let (_, shas) = text.split_once(REFRESHED_FROM)?;
        shas.split_once(" -> ").map(|(old, _)| old.to_string())
    }))
}

fn needs_a_change(task: &Task) -> String {
    let t = task.short();
    let requeue = format!("then horch ledger requeue {t} \"<reason>\"");
    let ticket = task.task_file.as_deref().filter(|f| *f != ONE_OFF_TICKET);
    let fallback = task
        .fallback_persona
        .as_deref()
        .filter(|f| task.claimable_by.as_deref() != Some(f));
    let choices = [
        Some("find the cause: horch ledger add --file <ticket> --primary researcher".to_string()),
        ticket.map(|file| {
            format!("change the ticket: edit {file}, then horch ledger refresh {t}, {requeue}")
        }),
        fallback.map(|f| {
            format!(
                "move it to its fallback {f}: horch ledger fallback {t} \"<reason>\", {requeue}"
            )
        }),
        Some(format!("cancel it: horch ledger cancel {t} \"<reason>\"")),
        Some(format!(
            "repeat it with no change: horch ledger requeue {t} --same \"<why>\""
        )),
    ];
    let choices: Vec<String> = choices
        .into_iter()
        .flatten()
        .map(|choice| format!("- {choice}"))
        .collect();
    format!(
        "{t} is held: {}. Its ticket and its persona are those of the last attempt, so a requeue repeats the same try. Choose 1:\n{}",
        task.held_reason.as_deref().unwrap_or_default(),
        choices.join("\n")
    )
}

fn release(conn: &Connection, task: &Task, how: &str, reason: &str) -> Result<Task> {
    let held = task.status == TaskStatus::Queued.as_str() && task.held_reason.is_some();
    if !held && task.status != TaskStatus::Cancelled.as_str() {
        bail!(
            "{} is {}; only a held or cancelled task is requeued",
            task.short(),
            task.status
        );
    }
    let now = util::now();
    if task.is_parked() {
        resume_parked_worktree(conn, task)?;
    }
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, held_reason = NULL, attempt_floor = attempts,
                current_worker_id = NULL, summary = CASE WHEN status = {cancelled} THEN NULL ELSE summary END,
                finished_at = NULL, updated_at = ?2
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued),
            cancelled = word(TaskStatus::Cancelled)
        ),
        params![task.task_id, now],
    )?;
    let kept: Option<(String, String)> = optional(conn.query_row(
        &format!(
            "SELECT worktree_id, path FROM worktrees WHERE task_id = ?1 AND status = {abandoned}
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            abandoned = word(WorktreeStatus::Abandoned)
        ),
        [&task.task_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    if let Some((id, _)) = kept.filter(|(_, p)| std::path::Path::new(p).exists()) {
        conn.execute(
            &format!(
                "UPDATE worktrees SET status = {open}, worker_id = NULL, reason = NULL WHERE worktree_id = ?1",
                open = word(WorktreeStatus::Open)
            ),
            [&id],
        )?;
        conn.execute(
            &format!(
                "UPDATE import_findings SET status = {requeued}, decided_by = 'orchestrator',
                    decided_at = ?2, decision_note = ?3
                 WHERE task_id = ?1 AND status = {open} AND kind = 'task_cancelled_open_worktree'",
                requeued = word(FindingStatus::Requeued),
                open = word(FindingStatus::Open)
            ),
            params![task.task_id, now, reason],
        )?;
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        Actor::Orchestrator,
        EventKind::Requeued,
        &format!("{} is queued again {how}", task.short()),
    )?;
    get(conn, &task.task_id)
}

fn resume_parked_worktree(conn: &Connection, task: &Task) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE worktrees SET status = {open}, worker_id = NULL, reason = NULL
             WHERE task_id = ?1 AND status = {unlanded}",
            open = word(WorktreeStatus::Open),
            unlanded = word(WorktreeStatus::Unlanded)
        ),
        [&task.task_id],
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PersonaPlan {
    pub persona: String,
    pub startable: i64,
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
    let mut by: BTreeMap<String, (i64, Vec<String>)> = BTreeMap::new();
    for t in &startable {
        let Some(p) = &t.claimable_by else { continue };
        if reserved.values().any(|r| r == &t.task_id) {
            continue;
        }
        let entry = by.entry(p.clone()).or_default();
        entry.0 += 1;
        if let Some(last) = workers::attempts_at(conn, &t.task_id)?.last() {
            if last.status == WorkerStatus::Incomplete.as_str() {
                entry.1.push(last.worker_id.clone());
            }
        }
    }
    let run = super::runs::get(conn, run_id)?;
    let now = util::now();
    let roster = workers::of_run(conn, run_id)?;
    let mut out = Vec::new();
    for (persona, (n, replaces)) in by {
        let on_the_way = roster
            .iter()
            .filter(|w| {
                w.kind == WorkerKind::Worker.as_str()
                    && !reserved.contains_key(&w.worker_id)
                    && w.persona.as_deref() == Some(persona.as_str())
                    && matches!(w.status.as_str(), "spawning" | "starting" | "claiming")
                    && !workers::is_stale(w, run.heartbeat_stale_s, &now)
            })
            .count() as i64;
        out.push(PersonaPlan {
            spawn: (n - on_the_way).max(0),
            persona,
            startable: n,
            on_the_way,
            replaces,
        });
    }
    Ok(out)
}

pub fn spawn_refusal(conn: &Connection, run_id: &str, worker_id: &str) -> Result<Option<String>> {
    let w = workers::get(conn, worker_id)?;
    let Some(persona) = w.persona.as_deref() else {
        return Ok(None);
    };
    let plan = plan_workers_except(conn, run_id, Some(worker_id))?;
    let line = plan.iter().find(|p| p.persona == persona);
    let startable = line.map_or(0, |p| p.startable);
    let mine = i64::from(matches!(
        w.status.as_str(),
        "spawning" | "starting" | "claiming"
    ));
    let others = line.map_or(0, |p| (p.on_the_way - mine).max(0));
    Ok((others >= startable).then(|| {
        format!(
            "persona {persona} has {startable} startable task(s), and {others} worker(s) \
             of it are already on their way. Run horch ledger plan-workers and spawn only \
             the count it prints."
        )
    }))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::taskledger::model::StepStatus;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::workers::NewWorker;
    use crate::taskledger::Store;

    fn store_with_run(dir: &std::path::Path) -> (Store, Run) {
        let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir, &new_run))
            .unwrap();
        (store, run)
    }

    const TEXT: &str = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n";

    fn spawn_for(store: &mut Store, run: &Run, persona: &str, target: Option<&str>) -> String {
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: persona.into(),
            target_task_id: target.map(str::to_string),
            ..Default::default()
        };
        store.immediate(|tx| workers::insert(tx, &new)).unwrap()
    }

    fn claim_id(store: &mut Store, worker: &str) -> Option<String> {
        match store.immediate(|tx| claim(tx, worker)).unwrap() {
            ClaimOutcome::Claimed(c) => Some(c.task.task_id),
            ClaimOutcome::NoTask { .. } => None,
        }
    }

    #[test]
    fn trf_24_auto_spawned_reviewer_claims_its_review_not_an_older_task() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let add_task = |store: &mut Store, title: &str, kind: TaskKind| {
            let mut new = NewTask::work(title, &format!("tickets/{title}.md"), "codex-reviewer");
            new.kind = kind;
            store
                .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
                .unwrap()
                .task_id
        };
        let older = add_task(&mut store, "older", TaskKind::Work);
        let review = add_task(&mut store, "review", TaskKind::Review);

        let reviewer = spawn_for(&mut store, &run, "codex-reviewer", Some(&review));
        let plain = spawn_for(&mut store, &run, "codex-reviewer", None);
        assert_eq!(claim_id(&mut store, &plain), Some(older.clone()));
        let late = spawn_for(&mut store, &run, "codex-reviewer", None);
        assert_eq!(claim_id(&mut store, &late), None, "the review is reserved");
        assert_eq!(claim_id(&mut store, &reviewer), Some(review.clone()));

        let review2 = add_task(&mut store, "review2", TaskKind::Review);
        let dead = spawn_for(&mut store, &run, "codex-reviewer", Some(&review2));
        store
            .conn()
            .execute(
                "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                params![dead, WorkerStatus::NoTask.as_str()],
            )
            .unwrap();
        let next = spawn_for(&mut store, &run, "codex-reviewer", None);
        assert_eq!(claim_id(&mut store, &next), Some(review2));

        let other = add_task(&mut store, "other", TaskKind::Work);
        let missed = spawn_for(&mut store, &run, "codex-reviewer", Some(&review));
        assert_eq!(claim_id(&mut store, &missed), Some(other));

        let (mut store2, run2) = store_with_run(&dir.path().join("b"));
        let new = NewWorker {
            run_id: run2.run_id.clone(),
            persona: "codex-reviewer".into(),
            target_task_id: Some(older),
            ..Default::default()
        };
        assert!(store2.immediate(|tx| workers::insert(tx, &new)).is_err());
    }

    #[test]
    fn a_spawn_takes_the_skills_of_its_target_or_of_each_task_it_can_claim() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut add_task = |title: &str, persona: &str, skills: &[&str], blocked_by: &[&str]| {
            let mut new = NewTask::work(title, &format!("tickets/{title}.md"), persona);
            new.skills = skills.iter().map(|s| s.to_string()).collect();
            new.blocked_by = blocked_by.iter().map(|s| s.to_string()).collect();
            store
                .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
                .unwrap()
                .task_id
        };
        add_task("a", "dev", &["tdd", "trace"], &[]);
        let target = add_task("b", "dev", &["check", "tdd"], &[]);
        add_task("c", "dev", &["debug"], &["T-1"]);
        add_task("d", "other", &["execute"], &[]);

        let plain = spawn_for(&mut store, &run, "dev", None);
        assert_eq!(
            skills_to_claim(store.conn(), &plain).unwrap(),
            ["check", "tdd", "trace"]
        );
        let aimed = spawn_for(&mut store, &run, "dev", Some(&target));
        assert_eq!(
            skills_to_claim(store.conn(), &aimed).unwrap(),
            ["check", "tdd"]
        );
        assert_eq!(
            skills_to_claim(store.conn(), &plain).unwrap(),
            ["tdd", "trace"],
            "the target is reserved"
        );
    }

    #[test]
    fn fu_b04_a_task_stores_its_category() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut new = NewTask::work("a", "tickets/a.md", "dev");
        new.category = Some(crate::skill_graph::Category::GameDesign);
        let with = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        assert_eq!(with.category.as_deref(), Some("game-design"));
        let json = serde_json::to_value(&with).unwrap();
        assert_eq!(json["category"], "game-design");
        let without = store
            .immediate(|tx| {
                add(
                    tx,
                    &run,
                    &NewTask::work("b", "tickets/b.md", "dev"),
                    Actor::Orchestrator,
                )
            })
            .unwrap();
        assert_eq!(without.category, None);
    }

    #[test]
    fn a_task_names_at_most_3_skills() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut new = NewTask::work("a", "tickets/a.md", "dev");
        new.skills = ["a", "b", "c", "d"].map(String::from).to_vec();
        let err = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap_err();
        assert!(err.to_string().contains("at most 3"), "{err}");
    }

    #[test]
    fn trf_51_a_reserved_task_needs_no_extra_worker() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut new = NewTask::work("review", "tickets/review.md", "codex-reviewer");
        new.kind = TaskKind::Review;
        let review = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap()
            .task_id;
        let spawn = |plan: &[PersonaPlan]| -> i64 { plan.iter().map(|p| p.spawn).sum() };
        assert_eq!(spawn(&plan_workers(store.conn(), &run.run_id).unwrap()), 1);

        let reviewer = spawn_for(&mut store, &run, "opus-reviewer", Some(&review));
        assert_eq!(
            spawn(&plan_workers(store.conn(), &run.run_id).unwrap()),
            0,
            "the review has its worker on the way"
        );
        let extra = spawn_for(&mut store, &run, "codex-reviewer", None);
        assert_eq!(claim_id(&mut store, &extra), None);

        store
            .conn()
            .execute(
                "UPDATE workers SET status = 'claiming', last_checkin_at = '2000-01-01T00:00:00Z'
                 WHERE worker_id = ?1",
                [&reviewer],
            )
            .unwrap();
        assert_eq!(spawn(&plan_workers(store.conn(), &run.run_id).unwrap()), 0);

        store
            .conn()
            .execute(
                "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                params![reviewer, WorkerStatus::NoTask.as_str()],
            )
            .unwrap();
        assert_eq!(spawn(&plan_workers(store.conn(), &run.run_id).unwrap()), 1);
        let mine = spawn_for(&mut store, &run, "codex-reviewer", Some(&review));
        assert_eq!(
            spawn_refusal(store.conn(), &run.run_id, &mine).unwrap(),
            None
        );
    }

    #[test]
    fn trf_12_add_stores_the_snapshot_and_its_sha_and_a_claim_gives_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut new = NewTask::work("A", "tickets/a.md", "dev");
        new.ticket_snapshot = Some(TEXT.to_string());
        let t = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        assert_eq!(t.ticket_snapshot.as_deref(), Some(TEXT));
        assert_eq!(t.ticket_sha, Some(ticket_sha(TEXT)));
        assert_eq!(
            ticket_sha("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        let wid = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &wid)).unwrap() else {
            panic!("the worker claims the task");
        };
        assert_eq!(c.ticket_snapshot.as_deref(), Some(TEXT));
        let task_json = serde_json::to_value(&c.task).unwrap();
        assert!(task_json.get("ticket_snapshot").is_none(), "{task_json}");
        assert_eq!(serde_json::to_value(&*c).unwrap()["ticket_snapshot"], TEXT);
    }

    #[test]
    fn trf_12_a_task_without_a_snapshot_stores_none() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let new = NewTask::work("A", "tickets/a.md", "dev");
        let t = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        assert_eq!((t.ticket_snapshot, t.ticket_sha), (None, None));
    }

    #[test]
    fn trf_13_a_ticket_already_queued_is_refused_and_a_cancelled_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let items = vec![
            ("1".to_string(), NewTask::work("A", "tickets/a.md", "dev")),
            ("2".to_string(), NewTask::work("B", "tickets/b.md", "dev")),
        ];
        store
            .immediate(|tx| refuse_queued(tx, &run.run_id, &items))
            .unwrap();
        let added = store
            .immediate(|tx| add_many(tx, &run, &items, Actor::Orchestrator))
            .unwrap();
        let e = store
            .immediate(|tx| refuse_queued(tx, &run.run_id, &items))
            .unwrap_err()
            .to_string();
        assert_eq!(
            e,
            "tickets/a.md is already T-1 (queued) in this run.\n\
             tickets/b.md is already T-2 (queued) in this run.\n\
             Nothing was queued. To queue these tickets again, add --again."
        );
        store.immediate(|tx| cancel(tx, &added[0], "test")).unwrap();
        let queued = store
            .immediate(|tx| already_queued(tx, &run.run_id, &["tickets/a.md", "tickets/b.md"]))
            .unwrap();
        assert_eq!(
            queued.iter().map(Task::short).collect::<Vec<_>>(),
            vec!["T-2"]
        );
    }

    #[test]
    fn trf_14_add_stores_kind_review_and_check_none() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut new = NewTask::work("A", "tickets/a.md", "dev");
        new.work_kind = Some(WorkKind::Refactor);
        new.review_mode = Some(ReviewMode::Full);
        new.check_none = true;
        let t = store
            .immediate(|tx| add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        assert_eq!(t.work_kind.as_deref(), Some("refactor"));
        assert_eq!(t.review_mode.as_deref(), Some("full"));
        assert!(t.check_none);
        assert_eq!(t.land_check, None);
    }

    fn queue(
        store: &mut Store,
        run: &Run,
        title: &str,
        persona: &str,
        edit: impl Fn(&mut NewTask),
    ) -> Task {
        let mut new = NewTask::work(title, &format!("tickets/{title}.md"), persona);
        edit(&mut new);
        store
            .immediate(|tx| add(tx, run, &new, Actor::Orchestrator))
            .unwrap()
    }

    fn hire(store: &mut Store, run: &Run, persona: &str) -> String {
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: persona.into(),
            ..Default::default()
        };
        store.immediate(|tx| workers::insert(tx, &new)).unwrap()
    }

    #[test]
    fn trf_31_a_task_with_no_worker_of_its_persona_holds_no_slot() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        queue(&mut store, &run, "x", "x", |n| {
            n.parallel = false;
            n.priority = 1;
            n.own = vec!["src/a.rs".into()];
        });
        queue(&mut store, &run, "y", "y", |n| {
            n.own = vec!["src/a.rs".into()]
        });
        let start: Vec<String> = startable(store.conn(), &run.run_id)
            .unwrap()
            .into_iter()
            .map(|t| t.title)
            .collect();
        assert_eq!(
            start,
            vec!["x", "y"],
            "both show, so plan-workers asks for both"
        );
        let wy = hire(&mut store, &run, "y");
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &wy)).unwrap() else {
            panic!("the y worker claims y: x holds no slot");
        };
        assert_eq!(c.task.title, "y");
    }

    #[test]
    fn trf_31_a_task_with_a_starting_worker_of_its_persona_holds_its_slot() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        queue(&mut store, &run, "x", "x", |n| {
            n.parallel = false;
            n.priority = 1;
        });
        queue(&mut store, &run, "y", "y", |_| {});
        hire(&mut store, &run, "x");
        let wy = hire(&mut store, &run, "y");
        let waits = waits(store.conn(), &run.run_id).unwrap();
        assert_eq!(waits.len(), 1, "{waits:?}");
        assert_eq!(waits[0].0.title, "y");
        assert!(matches!(
            store.immediate(|tx| claim(tx, &wy)).unwrap(),
            ClaimOutcome::NoTask { .. }
        ));
    }

    #[test]
    fn trf_31_a_spawn_is_refused_when_workers_on_their_way_cover_the_plan() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        queue(&mut store, &run, "a", "dev", |_| {});
        let first = hire(&mut store, &run, "dev");
        assert_eq!(
            spawn_refusal(store.conn(), &run.run_id, &first).unwrap(),
            None,
            "the first worker covers the 1 startable task"
        );
        let second = hire(&mut store, &run, "dev");
        let why = spawn_refusal(store.conn(), &run.run_id, &second)
            .unwrap()
            .expect("a second dev worker is over the plan");
        assert!(why.contains("horch ledger plan-workers"), "{why}");
        let other = hire(&mut store, &run, "idle");
        assert!(
            spawn_refusal(store.conn(), &run.run_id, &other)
                .unwrap()
                .is_some(),
            "a persona with no startable task gets no worker"
        );
    }

    #[test]
    fn trf_32_a_claim_with_no_task_ends_the_worker_and_tells_the_orchestrator() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let w = hire(&mut store, &run, "dev");
        assert!(matches!(
            store.immediate(|tx| claim(tx, &w)).unwrap(),
            ClaimOutcome::NoTask { .. }
        ));
        let worker = workers::get(store.conn(), &w).unwrap();
        assert_eq!(worker.status, WorkerStatus::NoTask.as_str());
        assert!(worker.ended_at.is_some(), "the worker ended");
        let (event, key, text, delivered): (String, String, String, Option<String>) = store
            .conn()
            .query_row(
                "SELECT event, key, text, delivered_at FROM outbox WHERE run_id = ?1",
                [&run.run_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(event, "no-task");
        assert_eq!(key, format!("{}:no-task:{w}", run.run_id));
        assert!(text.contains("found no task for persona dev"), "{text}");
        assert_eq!(delivered, None);
    }

    fn handing_off(store: &mut Store, run: &Run, dir: &std::path::Path) -> (String, Task, String) {
        queue(store, run, "a", "dev", |_| {});
        queue(store, run, "b", "dev", |n| n.priority = 50);
        let w = hire(store, run, "dev");
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &w)).unwrap() else {
            panic!("the worker claims b");
        };
        assert_eq!(c.task.title, "b");
        store
            .immediate(|tx| {
                tx.execute(
                    "INSERT INTO worktrees (worktree_id, task_id, worker_id, repo_root, path,
                        branch, base, status, origin, created_at)
                     VALUES ('wt1', ?1, ?2, '/repo', '/repo/.worktrees/b', 'fleet/b', 'main',
                        'open', 'native', ?3)",
                    params![c.task.task_id, w, util::now()],
                )?;
                Ok(())
            })
            .unwrap();
        let path = dir.join("opus-1-whats-next.md");
        std::fs::write(&path, "# Handoff\n").unwrap();
        (w, c.task.clone(), path.to_string_lossy().into_owned())
    }

    fn archived(dir: &Path, task: &Task, worker: &str) -> PathBuf {
        dir.canonicalize()
            .unwrap()
            .join("evidence")
            .join(&task.task_id)
            .join(format!("{worker}-handoff.md"))
    }

    #[test]
    fn trf_37_handoff_ends_the_worker_and_requeues_the_task_first_with_its_worktree() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (w, b, path) = handing_off(&mut store, &run, dir.path());
        let out = store.immediate(|tx| handoff(tx, &w, &path)).unwrap();
        assert_eq!(out.worker.status, WorkerStatus::Incomplete.as_str());
        assert_eq!(out.worker.end_reason.as_deref(), Some("handed_off"));
        let copy = out.worker.handoff_path.as_deref().unwrap();
        assert_eq!(Path::new(copy), archived(dir.path(), &b, &w));
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "# Handoff\n");
        assert!(out.worker.ended_at.is_some());
        assert_eq!(out.task.status, TaskStatus::Queued.as_str());
        assert_eq!(out.task.current_worker_id, None);
        let a = resolve(store.conn(), &run.run_id, "T-1").unwrap();
        assert!(
            out.task.priority < a.priority,
            "{} < {}",
            out.task.priority,
            a.priority
        );
        let (status, holder): (String, Option<String>) = store
            .conn()
            .query_row(
                "SELECT status, worker_id FROM worktrees WHERE worktree_id = 'wt1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((status.as_str(), holder), ("open", None));
        let (event, text): (String, String) = store
            .conn()
            .query_row(
                "SELECT event, text FROM outbox WHERE id = ?1",
                [out.wake_id.as_deref().expect("a new wake row")],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(event, "startable");
        assert!(
            text.contains(&format!("handed off {}", b.short())),
            "{text}"
        );
        assert!(text.contains("Spawn: dev x1"), "{text}");
        let plan = plan_workers(store.conn(), &run.run_id).unwrap();
        assert_eq!(plan[0].replaces, vec![w.clone()]);
    }

    #[test]
    fn trf_37_the_next_claim_takes_the_task_its_worktree_and_the_handoff_path() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (w, b, path) = handing_off(&mut store, &run, dir.path());
        store.immediate(|tx| handoff(tx, &w, &path)).unwrap();
        let next = hire(&mut store, &run, "dev");
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &next)).unwrap() else {
            panic!("the replacement claims");
        };
        assert_eq!(c.task.task_id, b.task_id, "the handed-off task comes first");
        assert_eq!(
            c.handoff_path.as_deref().map(Path::new),
            Some(archived(dir.path(), &b, &w).as_path())
        );
        assert_eq!(c.worktree.as_deref(), Some("/repo/.worktrees/b"));
        assert_eq!(c.attempt, 2);
    }

    #[test]
    fn trf_37_a_claim_after_an_attempt_that_did_not_hand_off_has_no_handoff_path() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (w, _, _) = handing_off(&mut store, &run, dir.path());
        store
            .immediate(|tx| {
                workers::end(tx, &w, WorkerStatus::Incomplete, "reaped", None)?;
                requeue(tx, &resolve(tx, &run.run_id, "T-2")?.task_id, "reaped")
            })
            .unwrap();
        let next = hire(&mut store, &run, "dev");
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| claim(tx, &next)).unwrap() else {
            panic!("the replacement claims");
        };
        assert_eq!(c.handoff_path, None);
    }

    #[test]
    fn trf_37_handoff_refuses_a_missing_file_and_a_worker_with_no_running_task() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (w, _, path) = handing_off(&mut store, &run, dir.path());
        let missing = dir.path().join("nope.md");
        let err = store
            .immediate(|tx| handoff(tx, &w, &missing.to_string_lossy()))
            .unwrap_err();
        assert!(format!("{err:#}").contains("does not exist"), "{err:#}");
        let worker = workers::get(store.conn(), &w).unwrap();
        assert_eq!(worker.status, WorkerStatus::Working.as_str());
        let idle = hire(&mut store, &run, "dev");
        let err = store.immediate(|tx| handoff(tx, &idle, &path)).unwrap_err();
        assert!(format!("{err:#}").contains("holds no task"), "{err:#}");
        store.immediate(|tx| handoff(tx, &w, &path)).unwrap();
        assert!(store.immediate(|tx| handoff(tx, &w, &path)).is_err());
    }

    fn task_of(edit: impl FnOnce(&mut Task)) -> Task {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let mut t = queue(&mut store, &run, "a", "dev", |_| {});
        edit(&mut t);
        t
    }

    #[test]
    fn fu_a15_only_a_report_with_check_none_or_a_one_off_may_skip_its_worktree() {
        let report = |t: &mut Task| {
            t.check_none = true;
            t.work_kind = Some(WorkKind::Report.as_str().into());
        };
        assert!(task_of(report).allows_no_worktree());
        assert!(!task_of(|t| t.check_none = true).allows_no_worktree());
        assert!(!task_of(|t| t.work_kind = Some("report".into())).allows_no_worktree());
        assert!(task_of(|t| {
            t.check_none = true;
            t.task_file = Some(ONE_OFF_TICKET.into());
        })
        .allows_no_worktree());
    }

    #[test]
    fn only_a_work_task_of_a_solo_run_with_check_none_and_no_kind_may_skip_its_worktree() {
        let brief = |t: &mut Task| {
            t.in_solo_run = true;
            t.check_none = true;
        };
        assert!(task_of(brief).allows_no_worktree());
        for spoil in [
            (|t| t.in_solo_run = false) as fn(&mut Task),
            |t| t.check_none = false,
            |t| t.work_kind = Some(WorkKind::Feature.as_str().into()),
            |t| t.kind = TaskKind::Review.as_str().into(),
        ] {
            let t = task_of(|t| {
                brief(t);
                spoil(t);
            });
            assert!(!t.allows_no_worktree(), "{t:?}");
        }
    }

    fn running_task(store: &mut Store, run: &Run) -> (Task, String) {
        queue(store, run, "a", "dev", |n| {
            n.land_check = Some("just old".into())
        });
        let w = hire(store, run, "dev");
        claim_id(store, &w).expect("the worker claims T-1");
        (resolve(store.conn(), &run.run_id, "T-1").unwrap(), w)
    }

    fn step_row(store: &Store, task: &Task, w: &str, seq: i64, name: StepName, s: StepStatus) {
        store
            .conn()
            .execute(
                "INSERT INTO task_steps (task_id, worker_id, seq, name, status, judged_rev)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'tree-1')",
                params![task.task_id, w, seq, name.as_str(), s.as_str()],
            )
            .unwrap();
    }

    fn steps(store: &Store, task: &Task) -> Vec<(String, String, Option<String>)> {
        let mut stmt = store
            .conn()
            .prepare(
                "SELECT name, status, judged_rev FROM task_steps WHERE task_id = ?1 ORDER BY seq",
            )
            .unwrap();
        let rows = stmt
            .query_map([&task.task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        rows
    }

    fn last_note(store: &Store, task: &Task) -> (String, String) {
        store
            .conn()
            .query_row(
                "SELECT actor, text FROM events WHERE task_id = ?1 AND kind = ?2
                 ORDER BY rowid DESC LIMIT 1",
                params![task.task_id, EventKind::Note.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    fn pending(name: &str) -> (String, String, Option<String>) {
        (name.into(), StepStatus::Pending.as_str().into(), None)
    }

    #[test]
    fn fu_a11_set_check_replaces_the_check_resets_the_check_steps_and_records_why() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (task, w) = running_task(&mut store, &run);
        step_row(&store, &task, &w, 1, StepName::Check, StepStatus::Passed);
        step_row(
            &store,
            &task,
            &w,
            2,
            StepName::CommentSweep,
            StepStatus::Passed,
        );
        step_row(&store, &task, &w, 3, StepName::Recheck, StepStatus::Failed);
        let t = store
            .immediate(|tx| {
                set_check(
                    tx,
                    &task,
                    Some("just new"),
                    "the old check names a gone test",
                )
            })
            .unwrap();
        assert_eq!(
            (t.land_check.as_deref(), t.check_none),
            (Some("just new"), false)
        );
        let passed = (
            "comment-sweep".into(),
            "passed".into(),
            Some("tree-1".into()),
        );
        assert_eq!(
            steps(&store, &task),
            vec![pending("check"), passed, pending("recheck")]
        );
        let (actor, text) = last_note(&store, &task);
        assert_eq!(actor, Actor::Orchestrator.as_str());
        for part in [
            "`just old`",
            "`just new`",
            "the old check names a gone test",
        ] {
            assert!(text.contains(part), "{text}");
        }
        let t = store
            .immediate(|tx| set_check(tx, &t, None, "a report"))
            .unwrap();
        assert_eq!((t.land_check, t.check_none), (None, true));
        assert!(
            last_note(&store, &task).1.contains("to none"),
            "{:?}",
            last_note(&store, &task)
        );
    }

    fn refusal(store: &mut Store, task: &Task) -> String {
        let e = store
            .immediate(|tx| set_check(tx, task, Some("true"), "why"))
            .unwrap_err();
        format!("{e:#}")
    }

    #[test]
    fn fu_a12_set_check_refuses_a_running_or_landed_step_and_a_closed_task() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let (task, w) = running_task(&mut store, &run);
        step_row(&store, &task, &w, 1, StepName::Check, StepStatus::Running);
        let e = refusal(&mut store, &task);
        assert!(
            e.contains("check step is running") && e.contains("finish"),
            "{e}"
        );
        store.conn().execute("DELETE FROM task_steps", []).unwrap();
        step_row(&store, &task, &w, 1, StepName::Land, StepStatus::Passed);
        let e = refusal(&mut store, &task);
        assert!(e.contains("already landed"), "{e}");
        let t = store.immediate(|tx| cancel(tx, &task, "gone")).unwrap();
        let e = refusal(&mut store, &t);
        assert!(e.contains("is cancelled") && e.contains("requeue"), "{e}");
        assert_eq!(
            get(store.conn(), &t.task_id).unwrap().land_check.as_deref(),
            Some("just old")
        );
    }

    const OLD_TICKET: &str = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n**Kind:** feature\n**Check:** `just old`\n**Own:** `src/a.rs`\n";

    const NEW_TICKET: &str = "# 01: Renamed\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus`, fallback `dev` · **Parallel:** no\n**Kind:** report\n**Review:** full\n**Check:** none\n**Skills:** `tdd`\n**Own:** `src/b.rs`\n**Do not touch:** `src/c.rs`\n";

    fn ticketed(store: &mut Store, run: &Run, dir: &std::path::Path) -> Task {
        std::fs::create_dir_all(dir.join("tickets")).unwrap();
        std::fs::write(dir.join("tickets/a.md"), OLD_TICKET).unwrap();
        queue(store, run, "a", "dev", |n| {
            n.ticket_snapshot = Some(OLD_TICKET.into());
            n.land_check = Some("just old".into());
            n.own = vec!["src/a.rs".into()];
        })
    }

    fn do_refresh(store: &mut Store, task: &Task) -> Result<Task> {
        let catalog = SkillCatalog::bundled().unwrap();
        store.immediate(|tx| refresh(tx, task, &catalog))
    }

    fn assert_new_ticket_fields(store: &Store, t: &Task) {
        assert_eq!(t.title, "Renamed");
        assert_eq!(t.primary_persona.as_deref(), Some("opus"));
        assert_eq!(t.fallback_persona.as_deref(), Some("dev"));
        assert_eq!(t.claimable_by.as_deref(), Some("opus"));
        assert!(!t.parallel);
        assert_eq!(t.work_kind.as_deref(), Some("report"));
        assert_eq!(t.review_mode.as_deref(), Some("full"));
        assert_eq!((t.land_check.as_deref(), t.check_none), (None, true));
        assert_eq!(t.skills, vec!["tdd"]);
        assert_eq!(
            files(store.conn(), &t.task_id, FileMode::Own).unwrap(),
            vec!["src/b.rs"]
        );
        let no_touch = files(store.conn(), &t.task_id, FileMode::DoNotTouch).unwrap();
        assert_eq!(no_touch, vec!["src/c.rs"]);
        assert_eq!(t.ticket_snapshot.as_deref(), Some(NEW_TICKET));
        assert_eq!(t.ticket_sha, Some(ticket_sha(NEW_TICKET)));
    }

    #[test]
    fn fu_a27_refresh_reads_the_edited_ticket_into_a_held_task_and_records_both_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let task = ticketed(&mut store, &run, dir.path());
        store
            .conn()
            .execute("UPDATE tasks SET held_reason = '3 attempts failed'", [])
            .unwrap();
        std::fs::write(dir.path().join("tickets/a.md"), NEW_TICKET).unwrap();
        let t = do_refresh(&mut store, &task).unwrap();
        assert_new_ticket_fields(&store, &t);
        assert_eq!(t.held_reason.as_deref(), Some("3 attempts failed"));
        let (actor, text) = last_note(&store, &task);
        assert_eq!(actor, Actor::Orchestrator.as_str());
        assert!(text.contains(&ticket_sha(OLD_TICKET)[..12]), "{text}");
        assert!(text.contains(&ticket_sha(NEW_TICKET)[..12]), "{text}");
    }

    #[test]
    fn fu_a27_refresh_refuses_an_invalid_ticket_a_missing_file_and_a_running_task() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let task = ticketed(&mut store, &run, dir.path());
        let file = dir.path().join("tickets/a.md");
        std::fs::write(&file, OLD_TICKET.replace("feature", "bogus")).unwrap();
        let e = format!("{:#}", do_refresh(&mut store, &task).unwrap_err());
        assert!(e.contains("tickets/a.md:5: Kind 'bogus'"), "{e}");
        let kept = get(store.conn(), &task.task_id).unwrap();
        assert_eq!(kept.ticket_sha, Some(ticket_sha(OLD_TICKET)));
        std::fs::remove_file(&file).unwrap();
        let e = format!("{:#}", do_refresh(&mut store, &task).unwrap_err());
        assert!(e.contains("does not exist"), "{e}");
        std::fs::write(&file, NEW_TICKET).unwrap();
        let w = hire(&mut store, &run, "dev");
        claim_id(&mut store, &w).unwrap();
        let running = get(store.conn(), &task.task_id).unwrap();
        let e = format!("{:#}", do_refresh(&mut store, &running).unwrap_err());
        assert!(
            e.contains("is running") && e.contains("horch ledger stop"),
            "{e}"
        );
    }

    fn queue_superseding(store: &mut Store, run: &Run, old: &str) -> Result<Task> {
        let new = NewTask {
            supersedes_task_id: Some(old.to_string()),
            ..NewTask::work("new", "new.md", "dev")
        };
        store.immediate(|tx| add(tx, run, &new, Actor::Orchestrator))
    }

    #[test]
    fn a_new_task_records_the_task_that_it_supersedes() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let old = NewTask::work("old", "old.md", "dev");
        let old = store
            .immediate(|tx| add(tx, &run, &old, Actor::Orchestrator))
            .unwrap();
        for key in [old.task_id.as_str(), "T-1"] {
            let new = queue_superseding(&mut store, &run, key).unwrap();
            assert_eq!(new.supersedes_task_id.as_ref(), Some(&old.task_id), "{key}");
        }
    }

    #[test]
    fn a_task_cannot_supersede_itself_or_a_task_of_another_run() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let other = NewRun {
            slug: "r2".into(),
            ..Default::default()
        };
        let foreign = store
            .immediate(|tx| {
                let other = runs::create(tx, dir.path(), &other)?;
                let task = NewTask::work("far", "far.md", "dev");
                add(tx, &other, &task, Actor::Orchestrator)
            })
            .unwrap();
        for key in ["T-1", foreign.task_id.as_str()] {
            assert!(queue_superseding(&mut store, &run, key).is_err(), "{key}");
        }
        assert!(of_run(store.conn(), &run.run_id).unwrap().is_empty());
    }
}
