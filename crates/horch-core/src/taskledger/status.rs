use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::Result;
use rusqlite::{params, Connection, Row};
use serde::Serialize;

use crate::exeid::{exe_identity, ExeIdentity};

use super::gates::{self, Gate};
use super::model::{HeldReason, SkillStepReport, TaskStatus, WorkerStatus, WorktreeStatus};
use super::runs::Run;
use super::sql_words;
use super::store::optional;
use super::tasks::{self, approval::ShownApprovals, Task};
use super::util;
use super::workers::{self, Worker};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorktreeLine {
    pub worktree_id: String,
    pub task: Option<String>,
    pub path: String,
    pub branch: String,
    pub base: String,
    pub scratch: bool,
    pub status: String,
    pub bytes_on_disk: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TaskLine {
    pub task: Task,
    pub worker: Option<String>,
    pub waits: Option<String>,
    pub attempt_ends: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkerLine {
    pub worker: Worker,
    pub task: Option<String>,
    pub checkin_age_s: Option<i64>,
    pub progress_age_s: Option<i64>,
    pub unwatched: bool,
    pub stale: bool,
    pub launch_pending: bool,
    pub waiting: Vec<workers::Wait>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub run: Run,
    pub tasks: Vec<TaskLine>,
    pub workers: Vec<WorkerLine>,
    pub worktrees: Vec<WorktreeLine>,
    pub complete: bool,
    pub unsettled: Vec<Unsettled>,
    pub counts: Counts,
    pub watchdog: Option<WatchdogLine>,
    pub parked: Parked,
    pub orchestrator: Option<String>,
    pub seat: Option<String>,
    #[serde(skip)]
    pub shown_approvals: ShownApprovals,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Parked {
    pub count: usize,
    pub bytes: u64,
    pub unmeasured: usize,
    pub measured_age_s: Option<i64>,
}

impl Parked {
    fn of(conn: &Connection, run_id: &str, now: &str) -> Result<Parked> {
        let paths = super::runs::parked_worktrees(conn, run_id)?;
        let mut measured = Vec::new();
        for path in &paths {
            measured.extend(stored_size(conn, path)?);
        }
        let oldest = measured.iter().map(|(_, at)| at.as_str()).min();
        Ok(Parked {
            count: paths.len(),
            bytes: measured.iter().map(|&(bytes, _)| bytes.max(0) as u64).sum(),
            unmeasured: paths.len() - measured.len(),
            measured_age_s: age_s(oldest, now),
        })
    }
}

fn stored_size(conn: &Connection, path: &str) -> Result<Option<(i64, String)>> {
    optional(conn.query_row(
        "SELECT bytes, bytes_measured_at FROM worktrees
             WHERE path = ?1 AND bytes IS NOT NULL AND bytes_measured_at IS NOT NULL",
        [path],
        |r| r.try_into(),
    ))
}

fn age_s(at: Option<&str>, now: &str) -> Option<i64> {
    at.and_then(|at| util::seconds_between(at, now))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WatchdogLine {
    pub version: String,
    pub exe: Option<ExeIdentity>,
    pub checkin_at: Option<String>,
    pub other_binary: bool,
}

impl WatchdogLine {
    fn of(run: &Run, current: Option<&ExeIdentity>) -> Option<WatchdogLine> {
        let version = run.watchdog_version.clone()?;
        Some(WatchdogLine {
            other_binary: run
                .watchdog_exe
                .as_ref()
                .zip(current)
                .is_some_and(|(a, b)| a != b),
            exe: run.watchdog_exe.clone(),
            checkin_at: run.watchdog_checkin_at.clone(),
            version,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub queued: i64,
    pub running: i64,
    pub landing: i64,
    pub done: i64,
    pub cancelled: i64,
}

const FROM_WORKTREES_OF_RUN: &str = "FROM worktrees w LEFT JOIN tasks t ON t.task_id = w.task_id
         LEFT JOIN worktree_modes m ON m.worktree_id = w.worktree_id
         WHERE t.run_id = ?1 OR m.run_id = ?1 ORDER BY w.created_at, w.rowid";

fn worktrees(conn: &Connection, run_id: &str) -> Result<Vec<WorktreeLine>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT w.worktree_id, t.seq, w.path, w.branch, w.base, COALESCE(m.scratch, 0) AS scratch,
             w.status, w.bytes_on_disk, w.reason {FROM_WORKTREES_OF_RUN}"
    ))?;
    let rows = stmt
        .query_map([run_id], WorktreeLine::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

impl WorktreeLine {
    fn from_row(r: &Row<'_>) -> rusqlite::Result<WorktreeLine> {
        let seq: Option<i64> = r.get("seq")?;
        Ok(WorktreeLine {
            worktree_id: r.get("worktree_id")?,
            task: seq.map(|s| format!("T-{s}")),
            path: r.get("path")?,
            branch: r.get("branch")?,
            base: r.get("base")?,
            scratch: r.get("scratch")?,
            status: r.get("status")?,
            bytes_on_disk: r.get("bytes_on_disk")?,
            reason: r.get("reason")?,
        })
    }
}

pub fn worktree_paths(conn: &Connection) -> Result<Vec<PathBuf>> {
    let mut stmt = conn.prepare("SELECT path FROM worktrees")?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(PathBuf::from).collect())
}

fn last_check_at(conn: &Connection, worker_id: &str) -> Result<Option<String>> {
    optional(conn.query_row(
        "SELECT at FROM checks WHERE worker_id = ?1 ORDER BY check_id DESC LIMIT 1",
        params![worker_id],
        |r| r.get(0),
    ))
}

impl Counts {
    fn add(&mut self, status: &str) {
        match status {
            "queued" => self.queued += 1,
            "running" => self.running += 1,
            "landing" => self.landing += 1,
            "done" => self.done += 1,
            "cancelled" => self.cancelled += 1,
            _ => {}
        }
    }
}

fn gate_wait(t: &Task, question: &str, with_default: Option<&Gate>) -> String {
    let next = match (with_default, gates::fan_out_map(t)) {
        (Some(gate), _) => default_wait(gate),
        (None, Some(map)) => format!(
            "Queue the tickets of its map with {}",
            gates::expansion_command(t, &map)
        ),
        (None, None) => format!(
            "Open it with horch ledger requeue {} \"<reason>\"",
            t.short()
        ),
    };
    format!("waits at an operator gate: {question}. {next}")
}

fn default_wait(gate: &Gate) -> String {
    let default = gate.default.as_str();
    let after = |event: &str| {
        format!(
            "It opens {event}. The default {default} applies {} s after that",
            gate.timeout_s
        )
    };
    match (gate.waits_for(), &gate.deadline_at) {
        (Some(blocker), _) => after(&format!("when {} is done", blocker.short())),
        (None, None) => after("at the next check of the watchdog"),
        (None, Some(deadline)) => format!(
            "The default {default} applies at {deadline}. Answer it with horch ledger gate answer {} yes|no",
            gate.task.short()
        ),
    }
}

fn task_wait(t: &Task, waits: &[(Task, tasks::Wait)], gates: &[Gate]) -> Option<String> {
    if let Some(question) = t.gate_question() {
        let gate = gates.iter().find(|g| g.task.task_id == t.task_id);
        return Some(gate_wait(t, question, gate));
    }
    match &t.held_reason {
        Some(r) if t.is_operator_hold() => Some(format!(
            "held by the operator: {}. Release it with horch ledger requeue {} \"<reason>\"",
            r.strip_prefix(HeldReason::OPERATOR_PREFIX).unwrap_or(r),
            t.short()
        )),
        Some(r) => Some(format!(
            "held: {r}. Ask the operator; release it with horch ledger requeue {} \"<reason>\"",
            t.short()
        )),
        None => waits
            .iter()
            .find(|(w, _)| w.task_id == t.task_id)
            .map(|(_, w)| w.to_string()),
    }
}

fn worker_line(
    conn: &Connection,
    run: &Run,
    w: Worker,
    lines: &[TaskLine],
    now: &str,
) -> Result<WorkerLine> {
    let task = w.task_id.as_ref().and_then(|id| {
        lines
            .iter()
            .find(|l| &l.task.task_id == id)
            .map(|l| l.task.short())
    });
    let launch_pending = w.kind == "orchestrator" && w.status == "spawning";
    Ok(WorkerLine {
        stale: !launch_pending && workers::is_stale(&w, run.heartbeat_stale_s, now),
        launch_pending,
        waiting: workers::waiting(conn, &w.worker_id)?,
        unwatched: is_unwatched(conn, run, &w, now)?,
        checkin_age_s: age_s(w.last_checkin_at.as_deref(), now),
        progress_age_s: age_s(w.last_progress_at.as_deref(), now),
        worker: w,
        task,
    })
}

fn is_unwatched(conn: &Connection, run: &Run, w: &Worker, now: &str) -> Result<bool> {
    if w.status != "working" {
        return Ok(false);
    }
    let since = last_check_at(conn, &w.worker_id)?.or_else(|| w.claimed_at.clone());
    Ok(age_s(since.as_deref(), now).is_some_and(|age| age > 2 * run.check_every_s))
}

fn task_line(
    conn: &Connection,
    t: Task,
    waits: &[(Task, tasks::Wait)],
    gates: &[Gate],
    roster: &[Worker],
) -> Result<TaskLine> {
    let attempt_ends = if t.attempts > 1 {
        tasks::attempt_ends(conn, &t)?
    } else {
        Vec::new()
    };
    let worker = t.current_worker_id.as_ref().and_then(|id| {
        roster
            .iter()
            .find(|w| &w.worker_id == id)
            .map(|w| w.label().to_string())
    });
    Ok(TaskLine {
        attempt_ends,
        worker,
        waits: task_wait(&t, waits, gates),
        task: t,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Unsettled {
    Task {
        task: String,
        status: String,
        held: Option<String>,
    },
    Worktree {
        path: String,
        status: String,
    },
    Parked {
        path: String,
        status: String,
    },
}

impl std::fmt::Display for Unsettled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unsettled::Task {
                task,
                held: Some(r),
                ..
            } => write!(f, "{task} (held: {r})"),
            Unsettled::Task { task, status, .. } => write!(f, "{task} ({status})"),
            Unsettled::Worktree { path, status } => write!(f, "worktree {path} ({status})"),
            Unsettled::Parked { path, status } => {
                write!(f, "worktree {path} ({status}, no triage decision)")
            }
        }
    }
}

fn worktree_unsettled(
    path: String,
    status: String,
    decision: Option<&str>,
    scratch: bool,
) -> Option<Unsettled> {
    if scratch {
        return None;
    }
    match WorktreeStatus::parse(&status) {
        Ok(WorktreeStatus::Cleaned | WorktreeStatus::Archived | WorktreeStatus::Trashed) => None,
        Ok(
            WorktreeStatus::Landed
            | WorktreeStatus::CleanupFailed
            | WorktreeStatus::Unlanded
            | WorktreeStatus::Abandoned,
        ) => (decision.is_none() && std::path::Path::new(&path).exists())
            .then_some(Unsettled::Parked { path, status }),
        Ok(WorktreeStatus::Open | WorktreeStatus::Landing) | Err(_) => {
            Some(Unsettled::Worktree { path, status })
        }
    }
}

pub fn unsettled(conn: &Connection, run_id: &str) -> Result<Vec<Unsettled>> {
    let mut out = unsettled_tasks(conn, run_id)?;
    out.extend(unsettled_worktrees(conn, run_id)?);
    Ok(out)
}

fn unsettled_tasks(conn: &Connection, run_id: &str) -> Result<Vec<Unsettled>> {
    Ok(tasks::of_run(conn, run_id)?
        .into_iter()
        .filter(|t| {
            !TaskStatus::parse(&t.status).is_ok_and(|s| sql_words::TASKS_ENDED.contains(&s))
        })
        .map(|t| Unsettled::Task {
            task: t.short(),
            status: t.status.clone(),
            held: t.held_reason.clone(),
        })
        .collect())
}

fn unsettled_worktrees(conn: &Connection, run_id: &str) -> Result<Vec<Unsettled>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT w.path, w.status, w.decision, COALESCE(m.scratch, 0) {FROM_WORKTREES_OF_RUN}"
    ))?;
    let rows = stmt
        .query_map([run_id], |r| r.try_into())?
        .collect::<rusqlite::Result<Vec<(String, String, Option<String>, bool)>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(path, status, decision, scratch)| {
            worktree_unsettled(path, status, decision.as_deref(), scratch)
        })
        .collect())
}

pub fn report(conn: &Connection, run: &Run) -> Result<Report> {
    let current = std::env::current_exe().ok().and_then(|p| exe_identity(&p));
    report_for(conn, run, current.as_ref())
}

pub fn report_for(conn: &Connection, run: &Run, current: Option<&ExeIdentity>) -> Result<Report> {
    let now = util::now();
    let waits = tasks::waits(conn, &run.run_id)?;
    let gates = gates::held(conn, run)?;
    let roster = workers::of_run(conn, &run.run_id)?;
    let mut counts = Counts::default();
    let mut task_lines = Vec::new();
    for t in tasks::of_run(conn, &run.run_id)? {
        counts.add(&t.status);
        task_lines.push(task_line(conn, t, &waits, &gates, &roster)?);
    }
    let worker_lines = roster
        .into_iter()
        .map(|w| worker_line(conn, run, w, &task_lines, &now))
        .collect::<Result<Vec<_>>>()?;
    let worktrees = worktrees(conn, &run.run_id)?;
    let unsettled = unsettled(conn, &run.run_id)?;
    Ok(Report {
        run: run.clone(),
        tasks: task_lines,
        workers: worker_lines,
        complete: unsettled.is_empty(),
        unsettled,
        worktrees,
        counts,
        watchdog: WatchdogLine::of(run, current),
        parked: Parked::of(conn, &run.run_id, &now)?,
        orchestrator: super::orchestrator::status_line(conn, &run.run_id)?,
        seat: None,
        shown_approvals: ShownApprovals::default(),
    })
}

pub fn render(r: &Report) -> String {
    let mut out = String::new();
    render_run(&mut out, &r.run);
    render_watchdog(&mut out, r.watchdog.as_ref());
    render_orchestrator(&mut out, r);
    render_tasks(&mut out, &r.tasks);
    render_live(&mut out, &r.workers);
    render_open_worktrees(&mut out, &r.worktrees);
    render_parked(&mut out, &r.parked);
    render_unsettled(&mut out, &r.unsettled);
    if let Some(line) = missed_reviews(&r.run, r.tasks.iter().map(|l| &l.task)) {
        let _ = writeln!(out, "{line}");
    }
    if let Some(note) = unshown_approvals(r.tasks.iter().map(|l| &l.task), &r.shown_approvals) {
        let _ = writeln!(out, "{note}");
    }
    render_totals(&mut out, r);
    out
}

pub fn missed_reviews<'a>(run: &Run, tasks: impl IntoIterator<Item = &'a Task>) -> Option<String> {
    if run.reviews_code() {
        return None;
    }
    let missed: Vec<String> = tasks
        .into_iter()
        .filter(|t| t.asks_for_review() && t.status == TaskStatus::Done.as_str())
        .map(Task::short)
        .collect();
    let noun = match missed.len() {
        0 => return None,
        1 => "task",
        _ => "tasks",
    };
    Some(format!(
        "{} {noun} asked for a code review and got none: {}. The run has no code-sweep step.",
        missed.len(),
        missed.join(", ")
    ))
}

pub fn unshown_approvals<'a>(
    tasks: impl IntoIterator<Item = &'a Task>,
    shown: &ShownApprovals,
) -> Option<String> {
    let found: Vec<String> = tasks
        .into_iter()
        .filter(|t| {
            !TaskStatus::parse(&t.status).is_ok_and(|s| sql_words::TASKS_ENDED.contains(&s))
        })
        .filter_map(|t| {
            let models = t.models_with_an_unshown_approval(shown);
            (!models.is_empty()).then(|| format!("{} ({})", t.short(), models.join(", ")))
        })
        .collect();
    (!found.is_empty()).then(|| {
        format!(
            "NOTE: a ticket says that the operator approved its model, but no workflow of the \
             operator shows it: {}. Ask the operator.",
            found.join(", ")
        )
    })
}

fn render_run(out: &mut String, run: &Run) {
    let _ = writeln!(
        out,
        "Run {} ({}). Branch: {} -> {}. PR: {}.",
        run.slug,
        run.status,
        run.run_branch.as_deref().unwrap_or("(none)"),
        run.base_branch.as_deref().unwrap_or("(none)"),
        run.pr_url.as_deref().unwrap_or("none")
    );
    let _ = writeln!(
        out,
        "Remote: {}.",
        run.remote.as_deref().unwrap_or("none (local only)")
    );
}

fn render_watchdog(out: &mut String, w: Option<&WatchdogLine>) {
    let Some(w) = w else { return };
    let _ = writeln!(
        out,
        "Watchdog: horch {}, last checkin {}.{}",
        w.version,
        w.checkin_at.as_deref().unwrap_or("-"),
        if w.other_binary {
            " OLD BINARY: it runs another binary than this horch. Restart it with horch install."
        } else {
            ""
        }
    );
}

fn render_orchestrator(out: &mut String, r: &Report) {
    for line in r.orchestrator.iter().chain(&r.seat) {
        let _ = writeln!(out, "{line}");
    }
    for w in r.workers.iter().filter(|w| w.launch_pending) {
        let _ = writeln!(out, "Orchestrator {}: launch pending.", w.worker.label());
    }
}

fn render_tasks(out: &mut String, lines: &[TaskLine]) {
    if lines.is_empty() {
        let _ = writeln!(out, "No tasks.");
    }
    for l in lines {
        render_task(out, l);
    }
}

fn render_task(out: &mut String, l: &TaskLine) {
    let t = &l.task;
    let _ = write!(
        out,
        "{:<5} {:<9} {:<18} {:<20} {}",
        t.short(),
        t.status,
        t.claimable_by.as_deref().unwrap_or("-"),
        l.worker.as_deref().unwrap_or("-"),
        t.title
    );
    if let Some(w) = &l.waits {
        let _ = write!(out, "  [{w}]");
    }
    if t.attempts > 1 {
        let _ = write!(out, "  [{} attempts", t.attempts);
        if !l.attempt_ends.is_empty() {
            let _ = write!(out, "; ends: {}", l.attempt_ends.join("; "));
        }
        let _ = write!(out, "]");
    }
    let _ = writeln!(out);
}

fn render_live(out: &mut String, workers: &[WorkerLine]) {
    let live: Vec<&WorkerLine> = workers.iter().filter(|w| is_live(&w.worker)).collect();
    if live.is_empty() {
        return;
    }
    let _ = writeln!(out, "Live workers:");
    for w in live {
        render_waits(out, w);
        render_worker(out, w);
    }
}

fn is_live(w: &Worker) -> bool {
    w.kind == "worker" && WorkerStatus::parse(&w.status).is_ok_and(WorkerStatus::is_live)
}

fn render_waits(out: &mut String, w: &WorkerLine) {
    for wait in &w.waiting {
        let _ = writeln!(
            out,
            "  {} waiting: {} ({} ago; until {})",
            w.worker.label(),
            wait.reason,
            age_to_the_minute(util::seconds_between(&wait.started_at, &util::now())),
            wait.deadline
        );
    }
}

fn render_worker(out: &mut String, w: &WorkerLine) {
    let warning = if w.unwatched {
        "  UNWATCHED"
    } else if w.stale {
        "  STALE"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "  {:<20} {:<9} {:<5} checkin {} ago, progress {} ago{warning}",
        w.worker.label(),
        w.worker.status,
        w.task.as_deref().unwrap_or("-"),
        age_to_the_minute(w.checkin_age_s),
        age_to_the_minute(w.progress_age_s),
    );
}

fn age_to_the_minute(s: Option<i64>) -> String {
    match s {
        None => "-".into(),
        Some(s) if s < 60 => format!("{s}s"),
        Some(s) if s < 3600 => format!("{}m", s / 60),
        Some(s) => format!("{}h{}m", s / 3600, (s % 3600) / 60),
    }
}

fn render_parked(out: &mut String, p: &Parked) {
    if p.count == 0 {
        return;
    }
    let _ = writeln!(
        out,
        "Parked worktrees: {} ({}). Decide about them with horch worktree triage.",
        p.count,
        parked_disk(p)
    );
}

fn parked_disk(p: &Parked) -> String {
    let Some(age) = p.measured_age_s else {
        return "disk not measured; run horch worktree triage".into();
    };
    let unmeasured = match p.unmeasured {
        0 => String::new(),
        n => format!("; {n} not measured"),
    };
    format!(
        "{}, measured {} ago{unmeasured}",
        super::triage::human_bytes(p.bytes),
        age_in_one_unit(age)
    )
}

fn age_in_one_unit(s: i64) -> String {
    match s.max(0) {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86_400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86_400),
    }
}

fn render_open_worktrees(out: &mut String, worktrees: &[WorktreeLine]) {
    let open: Vec<&WorktreeLine> = worktrees
        .iter()
        .filter(|w| {
            !WorktreeStatus::parse(&w.status).is_ok_and(|s| super::triage::SETTLED.contains(&s))
        })
        .collect();
    if open.is_empty() {
        return;
    }
    let _ = writeln!(out, "Worktrees:");
    for w in open {
        let _ = writeln!(
            out,
            "  {:<5} {:<14} {} (base {}){}{}",
            w.task.as_deref().unwrap_or("-"),
            w.status,
            w.path,
            w.base,
            if w.scratch { " [scratch]" } else { "" },
            w.reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default()
        );
    }
}

fn render_unsettled(out: &mut String, unsettled: &[Unsettled]) {
    if unsettled.is_empty() {
        return;
    }
    let items: Vec<String> = unsettled.iter().map(|u| u.to_string()).collect();
    let _ = writeln!(out, "Unsettled: {}.", items.join(", "));
}

fn render_totals(out: &mut String, r: &Report) {
    let c = &r.counts;
    let _ = writeln!(
        out,
        "{} tasks: {} done, {} running, {} landing, {} queued, {} cancelled. {}",
        r.tasks.len(),
        c.done,
        c.running,
        c.landing,
        c.queued,
        c.cancelled,
        if r.complete {
            "Complete."
        } else {
            "Not complete."
        }
    );
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventLine {
    pub at: String,
    pub actor: String,
    pub kind: String,
    pub text: String,
}

pub fn events(conn: &Connection, column: &str, id: &str) -> Result<Vec<EventLine>> {
    let column = match column {
        "task_id" => "task_id",
        "run_id" => "run_id",
        _ => "worker_id",
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT at, actor, kind, text FROM events WHERE {column} = ?1 ORDER BY event_id"
    ))?;
    let rows = stmt
        .query_map([id], |r| {
            r.try_into().map(|(at, actor, kind, text)| EventLine {
                at,
                actor,
                kind,
                text,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) const SKILL_STEP_COLUMNS: &str =
    "task_id, attempt, worker_id, persona, skill_id, step_id, status, note, recorded_at";

pub(crate) fn skill_step_row(r: &Row<'_>) -> rusqlite::Result<SkillStepReport> {
    Ok(SkillStepReport {
        task_id: r.get("task_id")?,
        attempt: r.get("attempt")?,
        worker_id: r.get("worker_id")?,
        persona: r.get("persona")?,
        skill_id: r.get("skill_id")?,
        step_id: r.get("step_id")?,
        status: r.get("status")?,
        note: r.get("note")?,
        recorded_at: r.get("recorded_at")?,
    })
}

pub fn list_skill_steps(conn: &Connection, task_id: &str) -> Result<Vec<SkillStepReport>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SKILL_STEP_COLUMNS} FROM skill_steps WHERE task_id = ?1 ORDER BY id"
    ))?;
    let rows = stmt
        .query_map([task_id], skill_step_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StopLine {
    pub at: String,
    pub requested_by: String,
    pub reason: String,
    pub target: String,
    pub pid: Option<i64>,
    pub pid_started: Option<i64>,
    pub signal: Option<String>,
    pub pane_id: Option<String>,
    pub result: String,
}

impl StopLine {
    fn from_row(r: &Row<'_>) -> rusqlite::Result<StopLine> {
        Ok(StopLine {
            at: r.get("at")?,
            requested_by: r.get("requested_by")?,
            reason: r.get("reason")?,
            target: r.get("target")?,
            pid: r.get("pid")?,
            pid_started: r.get("pid_started")?,
            signal: r.get("signal")?,
            pane_id: r.get("pane_id")?,
            result: r.get("result")?,
        })
    }
}

pub fn stops(conn: &Connection, worker_id: &str) -> Result<Vec<StopLine>> {
    let mut stmt = conn.prepare(
        "SELECT at, requested_by, reason, target, pid, pid_started, signal, pane_id, result
         FROM stops WHERE worker_id = ?1 ORDER BY stop_id",
    )?;
    let rows = stmt
        .query_map([worker_id], StopLine::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod trf_15_tests {
    use std::path::Path;

    use super::*;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::Store;

    pub(crate) const CASES: &[(&str, bool, Option<&str>, bool, bool)] = &[
        ("open", true, None, false, false),
        ("landing", true, None, false, false),
        ("landed", true, None, false, false),
        ("landed", false, None, false, true),
        ("cleanup_failed", true, None, false, false),
        ("cleanup_failed", true, Some("ARCHIVE"), false, true),
        ("unlanded", true, None, false, false),
        ("unlanded", true, Some("KEEP"), false, true),
        ("unlanded", false, None, false, true),
        ("abandoned", true, None, false, false),
        ("abandoned", false, None, false, true),
        ("cleaned", false, None, false, true),
        ("archived", false, None, false, true),
        ("trashed", false, None, false, true),
        ("open", true, None, true, true),
    ];

    fn fixture(case: (&str, bool, Option<&str>, bool, bool)) -> (tempfile::TempDir, Store, Run) {
        let (status, on_disk, decision, scratch, _) = case;
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let t = NewTask::work("alpha", "tickets/alpha.md", "dev");
        let task = store
            .immediate(|tx| tasks::add(tx, &run, &t, Actor::Orchestrator))
            .unwrap();
        let wt = dir.path().join("wt");
        if on_disk {
            std::fs::create_dir(&wt).unwrap();
        }
        let conn = store.conn();
        conn.execute(
            "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
            [&task.task_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, decision, origin, created_at)
             VALUES ('wt1', ?1, '/repo', ?2, 'fleet/a', 'main', ?3, ?4, 'native', '2000-01-01T00:00:00Z')",
            params![
                (!scratch).then_some(&task.task_id),
                wt.to_string_lossy(),
                status,
                decision
            ],
        )
        .unwrap();
        if scratch {
            conn.execute(
                "INSERT INTO worktree_modes (worktree_id, run_id, name, scratch) VALUES ('wt1', ?1, 'wt', 1)",
                [&run.run_id],
            )
            .unwrap();
        }
        (dir, store, run)
    }

    #[test]
    fn trf_15_status_and_run_close_agree_on_every_worktree_state() {
        for &case in CASES {
            let (_d, store, run) = fixture(case);
            let settled = case.4;
            let items = unsettled(store.conn(), &run.run_id).unwrap();
            assert_eq!(items.is_empty(), settled, "{case:?}: {items:?}");
            let r = report(store.conn(), &run).unwrap();
            assert_eq!(r.complete, settled, "{case:?}");
            assert_eq!(r.unsettled, items, "{case:?}");
            assert_eq!(
                render(&r).contains("Unsettled: worktree "),
                !settled,
                "{case:?}"
            );
            let closed = runs::close_run(store.conn(), &run, None);
            assert_eq!(closed.is_ok(), settled, "{case:?}: {closed:?}");
        }
    }

    #[test]
    fn trf_15_an_open_or_held_task_keeps_the_run_unsettled() {
        let (_d, store, run) = fixture(("cleaned", false, None, false, true));
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = 'queued', held_reason = 'two failures'",
                [],
            )
            .unwrap();
        let items = unsettled(store.conn(), &run.run_id).unwrap();
        assert_eq!(
            items.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
            ["T-1 (held: two failures)"]
        );
        assert!(!report(store.conn(), &run).unwrap().complete);
        let err = runs::close_run(store.conn(), &run, None).unwrap_err();
        assert!(
            err.to_string().contains("T-1 (held: two failures)"),
            "{err}"
        );
    }
}

#[cfg(test)]
mod trf_39_tests {
    use std::path::Path;

    use super::*;
    use crate::taskledger::model::WorkerKind;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::workers::NewWorker;
    use crate::taskledger::Store;

    #[test]
    fn trf_39_a_pending_orchestrator_row_is_not_stale() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        for (kind, role) in [
            (WorkerKind::Orchestrator, "orchestrator"),
            (WorkerKind::Worker, "dev-1"),
        ] {
            store
                .immediate(|tx| {
                    workers::insert(
                        tx,
                        &NewWorker {
                            run_id: run.run_id.clone(),
                            kind: Some(kind),
                            persona: "opus".into(),
                            role: Some(role.into()),
                            ..Default::default()
                        },
                    )
                })
                .unwrap();
        }
        store
            .conn()
            .execute(
                "UPDATE workers SET status = 'spawning', last_checkin_at = NULL,
                 spawned_at = '2000-01-01T00:00:00Z'",
                [],
            )
            .unwrap();

        let r = report(store.conn(), &run).unwrap();
        let line = |role: &str| r.workers.iter().find(|w| w.worker.label() == role).unwrap();
        let orchestrator = line("orchestrator");
        assert!(!orchestrator.stale, "a pending orchestrator is not stale");
        assert!(orchestrator.launch_pending);
        let worker = line("dev-1");
        assert!(worker.stale, "a silent worker row stays stale");
        assert!(!worker.launch_pending);

        let text = render(&r);
        assert!(
            text.contains("Orchestrator orchestrator: launch pending."),
            "{text}"
        );
        assert!(text.contains("dev-1"), "{text}");
        assert_eq!(text.matches("STALE").count(), 1, "{text}");
    }
}

#[cfg(test)]
mod board_tests {
    use std::path::Path;

    use super::*;
    use crate::clock;
    use crate::clock::civil::TimeDelta;
    use crate::taskledger::model::{Actor, WorkerStatus};
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;
    use crate::taskledger::Store;

    fn board() -> (tempfile::TempDir, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                let new = NewRun {
                    slug: "r1".into(),
                    ..Default::default()
                };
                let run = runs::create(tx, Path::new("/repo"), &new)?;
                let task = NewTask::work("alpha", "tickets/alpha.md", "dev");
                tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                let worker = NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "dev".into(),
                    role: Some("dev-1".into()),
                    ..Default::default()
                };
                workers::insert(tx, &worker)?;
                Ok(run)
            })
            .unwrap();
        (dir, store, run)
    }

    fn sql(store: &Store, text: &str) {
        store.conn().execute_batch(text).unwrap();
    }

    fn board_report() -> Report {
        let (_dir, store, run) = board();
        report(store.conn(), &run).unwrap()
    }

    fn line_with(report: &Report, needle: &str) -> String {
        render(report)
            .lines()
            .find(|l| l.contains(needle))
            .unwrap_or("no such line")
            .to_string()
    }

    fn before_now(seconds: i64) -> String {
        clock::stamp(clock::now() - TimeDelta::seconds(seconds))
    }

    #[test]
    fn a_live_worker_line_shows_ages_in_seconds_minutes_and_hours() {
        let mut r = board_report();
        r.workers[0].progress_age_s = Some(7);
        for (age, shown) in [
            (None, "-"),
            (Some(-5), "-5s"),
            (Some(0), "0s"),
            (Some(59), "59s"),
            (Some(60), "1m"),
            (Some(3599), "59m"),
            (Some(3600), "1h0m"),
            (Some(90_061), "25h1m"),
        ] {
            r.workers[0].checkin_age_s = age;
            assert_eq!(
                line_with(&r, "checkin"),
                format!(
                    "  dev-1                spawning  -     checkin {shown} ago, progress 7s ago"
                )
            );
        }
    }

    #[test]
    fn only_a_worker_with_a_live_status_is_on_the_board() {
        let mut r = board_report();
        let mut live = Vec::new();
        for status in WorkerStatus::ALL {
            r.workers[0].worker.status = status.to_string();
            if render(&r).contains("Live workers:") {
                live.push(status.as_str());
            }
        }
        assert_eq!(live, ["spawning", "starting", "claiming", "working"]);
        r.workers[0].worker.status = "working".into();
        r.workers[0].worker.kind = "orchestrator".into();
        assert!(!render(&r).contains("Live workers:"));
    }

    #[test]
    fn unwatched_hides_stale_on_a_worker_line() {
        let mut r = board_report();
        let mut ends = Vec::new();
        for (unwatched, stale) in [(false, false), (false, true), (true, false), (true, true)] {
            r.workers[0].unwatched = unwatched;
            r.workers[0].stale = stale;
            let line = line_with(&r, "checkin");
            ends.push(line.rsplit("ago").next().unwrap().to_string());
        }
        assert_eq!(ends, ["", "  STALE", "  UNWATCHED", "  UNWATCHED"]);
    }

    #[test]
    fn each_wait_of_a_worker_has_a_line_above_the_worker() {
        let mut r = board_report();
        r.workers[0].task = Some("T-1".into());
        r.workers[0].waiting = [("build", 5430), ("reviews", 150)]
            .map(|(reason, started)| workers::Wait {
                kind: "background".into(),
                reason: reason.into(),
                started_at: before_now(started),
                deadline: "2999-01-01T00:00:00Z".into(),
                task_ids: Vec::new(),
            })
            .to_vec();
        let text = render(&r);
        let live: Vec<&str> = text
            .lines()
            .skip_while(|l| *l != "Live workers:")
            .take(4)
            .collect();
        assert_eq!(
            live,
            [
                "Live workers:",
                "  dev-1 waiting: build (1h30m ago; until 2999-01-01T00:00:00Z)",
                "  dev-1 waiting: reviews (2m ago; until 2999-01-01T00:00:00Z)",
                "  dev-1                spawning  T-1   checkin - ago, progress - ago",
            ]
        );
    }

    #[test]
    fn a_task_line_shows_its_wait_then_its_attempts_and_their_ends() {
        let mut r = board_report();
        r.tasks[0].worker = Some("dev-1".into());
        r.tasks[0].waits = Some("waits on T-9".into());
        r.tasks[0].task.attempts = 3;
        let no_ends = line_with(&r, "alpha");
        r.tasks[0].attempt_ends = vec!["dead".into(), "stopped".into()];
        let with_ends = line_with(&r, "alpha");
        r.tasks[0].task.attempts = 1;
        let first_attempt = line_with(&r, "alpha");
        let line = "T-1   queued    dev                dev-1                alpha  [waits on T-9]";
        assert_eq!(no_ends, format!("{line}  [3 attempts]"));
        assert_eq!(
            with_ends,
            format!("{line}  [3 attempts; ends: dead; stopped]")
        );
        assert_eq!(first_attempt, line);
    }

    #[test]
    fn a_parked_line_rounds_its_age_down_to_1_unit() {
        let mut r = board_report();
        r.parked.count = 1;
        for (age, shown) in [
            (-5, "0s"),
            (59, "59s"),
            (60, "1m"),
            (3599, "59m"),
            (3600, "1h"),
            (86_399, "23h"),
            (86_400, "1d"),
            (200_000, "2d"),
        ] {
            r.parked.measured_age_s = Some(age);
            assert_eq!(
                line_with(&r, "Parked worktrees:"),
                format!("Parked worktrees: 1 (0 B, measured {shown} ago). Decide about them with horch worktree triage.")
            );
        }
    }

    #[test]
    fn parked_adds_the_sizes_and_takes_the_oldest_measurement() {
        let (dir, store, run) = board();
        let now = "2026-01-02T00:00:00Z";
        for (name, bytes, at) in [
            ("a", "100", "'2026-01-01T23:00:00Z'"),
            ("b", "-7", "'2026-01-01T22:00:00Z'"),
            ("c", "30", "'2026-01-01T23:30:00Z'"),
            ("d", "5", "NULL"),
            ("e", "NULL", "'2025-01-01T00:00:00Z'"),
        ] {
            let path = dir.path().join(name);
            std::fs::create_dir(&path).unwrap();
            sql(&store, &format!(
                "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, origin, created_at, bytes, bytes_measured_at)
                 VALUES ('{name}', '/repo', '{}', '{name}', 'main', 'landed', 'native', '2000-01-01T00:00:00Z', {bytes}, {at});
                 INSERT INTO worktree_modes (worktree_id, run_id, name) VALUES ('{name}', '{}', '{name}');",
                path.display(), run.run_id
            ));
        }
        let parked = Parked::of(store.conn(), &run.run_id, now).unwrap();
        assert_eq!(
            parked,
            Parked {
                count: 5,
                bytes: 130,
                unmeasured: 2,
                measured_age_s: Some(7200),
            }
        );
    }

    fn board_with_worktrees() -> (tempfile::TempDir, Store, Run) {
        let (dir, store, run) = board();
        sql(&store, &format!(
            "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, origin, created_at, bytes_on_disk, reason)
                SELECT 'second', task_id, '/repo', '/wt/second', 'fleet/b', 'main', 'unlanded', 'native', '2000-01-02T00:00:00Z', 42, 'conflict' FROM tasks;
             INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, origin, created_at)
                VALUES ('first', '/repo', '/wt/first', 'fleet/a', 'dev', 'open', 'native', '2000-01-01T00:00:00Z'),
                       ('gone', '/repo', '/wt/gone', 'fleet/c', 'main', 'cleaned', 'native', '2000-01-03T00:00:00Z'),
                       ('foreign', '/repo', '/wt/foreign', 'fleet/d', 'main', 'open', 'native', '2000-01-04T00:00:00Z');
             INSERT INTO worktree_modes (worktree_id, run_id, name, scratch)
                VALUES ('first', '{run}', 'first', 1), ('gone', '{run}', 'gone', 0);",
            run = run.run_id
        ));
        (dir, store, run)
    }

    #[test]
    fn worktrees_read_every_column_of_the_run_in_creation_order() {
        let (_dir, store, run) = board_with_worktrees();
        let r = report(store.conn(), &run).unwrap();
        let rows: Vec<String> = r
            .worktrees
            .iter()
            .map(|w| serde_json::to_string(w).unwrap())
            .collect();
        assert_eq!(
            rows,
            [
                r#"{"worktree_id":"first","task":null,"path":"/wt/first","branch":"fleet/a","base":"dev","scratch":true,"status":"open","bytes_on_disk":null,"reason":null}"#,
                r#"{"worktree_id":"second","task":"T-1","path":"/wt/second","branch":"fleet/b","base":"main","scratch":false,"status":"unlanded","bytes_on_disk":42,"reason":"conflict"}"#,
                r#"{"worktree_id":"gone","task":null,"path":"/wt/gone","branch":"fleet/c","base":"main","scratch":false,"status":"cleaned","bytes_on_disk":null,"reason":null}"#,
            ]
        );
    }

    #[test]
    fn the_board_lists_each_worktree_that_is_not_settled() {
        let (_dir, store, run) = board_with_worktrees();
        let text = render(&report(store.conn(), &run).unwrap());
        let listed: Vec<&str> = text.lines().skip_while(|l| *l != "Worktrees:").collect();
        assert_eq!(
            listed,
            [
                "Worktrees:",
                "  -     open           /wt/first (base dev) [scratch]",
                "  T-1   unlanded       /wt/second (base main) (conflict)",
                "Unsettled: T-1 (queued).",
                "1 tasks: 0 done, 0 running, 0 landing, 1 queued, 0 cancelled. Not complete.",
            ]
        );
    }

    #[test]
    fn a_working_worker_is_unwatched_after_2_missed_checks() {
        let (_dir, store, run) = board();
        let limit = 2 * run.check_every_s;
        let unwatched = |claimed: i64, checked: Option<i64>| {
            sql(
                &store,
                &format!(
                    "UPDATE workers SET status = 'working', claimed_at = '{}'; DELETE FROM checks;",
                    before_now(claimed)
                ),
            );
            if let Some(age) = checked {
                sql(&store, &format!(
                    "INSERT INTO checks (worker_id, at, verdict, round) SELECT worker_id, '{}', 'progress', 1 FROM workers;",
                    before_now(age)
                ));
            }
            report(store.conn(), &run).unwrap().workers[0].unwatched
        };
        assert_eq!(
            [
                unwatched(limit - 30, None),
                unwatched(limit + 30, None),
                unwatched(limit + 30, Some(5)),
                unwatched(5, Some(limit + 30)),
            ],
            [false, true, false, true]
        );
    }

    #[test]
    fn a_worker_line_has_the_age_of_the_last_checkin_and_of_the_last_progress() {
        let (_dir, store, run) = board();
        sql(
            &store,
            &format!(
                "UPDATE workers SET last_checkin_at = '{}', last_progress_at = '{}';",
                before_now(100),
                before_now(2000)
            ),
        );
        let r = report(store.conn(), &run).unwrap();
        let (checkin, progress) = (r.workers[0].checkin_age_s, r.workers[0].progress_age_s);
        assert!(
            checkin.is_some_and(|age| (100..200).contains(&age)),
            "{checkin:?}"
        );
        assert!(
            progress.is_some_and(|age| (2000..2100).contains(&age)),
            "{progress:?}"
        );
    }
}
