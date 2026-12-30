pub mod check;
pub mod claim;
pub mod clean_copy;
pub mod cleanup;
pub mod codesweep;
pub mod comments;
pub mod complexity;
pub mod detach;
pub mod group;
pub mod hooks;
pub mod land;
pub mod locks;
pub mod pr;
pub mod prnote;
mod reuse;

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde::Serialize;

use self::detach::Detached;
use self::group::{Membership, Part};
use self::hooks::LedgerHooks;
use self::reuse::PassedCheck;
use super::evidence::{self, NewRunFile};
use super::git::Git;
use super::loops;
use super::model::{
    Actor, EventKind, HeldReason, RunFileKind, StepName, StepStatus, TaskStatus, WorkerStatus,
    WorktreeStatus,
};
use super::runs::{self, Run};
use super::sql_words::{self, word};
use super::store::{optional, Store};
use super::tasks::{self, Task};
use super::util::{self, About};
use super::workers::{self, Worker};
use super::worktree_ops::{add_recorded, insert_row, past_old_rows, taken, Place};
use crate::harness::pane_check::{self, CheckCommand, PaneCheck};
use crate::messaging::broker::Broker;
use crate::procid::{self, Identity};
use crate::workspace::paneshell::PaneShell;

#[derive(Debug, Clone)]
pub struct Tools {
    pub git: Git,
    pub gh: PathBuf,
    pub node: PathBuf,
    pub complexity_cli: Option<PathBuf>,
    pub gdcomplexity_cli: Option<PathBuf>,
    pub code_sweep_dir: Option<PathBuf>,
    pub evidence_root: PathBuf,
    pub shell: PathBuf,
    pub reviewers_down: Vec<(String, String)>,
    pub codex: CodexSandbox,
    pub broker: Option<Broker>,
    pub hooks: Option<LedgerHooks>,
}

#[derive(Debug, Clone, Default)]
pub struct CodexSandbox {
    pub bin: PathBuf,
    pub state_root: PathBuf,
    pub personas: Vec<String>,
    pub pane: Option<PaneCheck>,
}

impl CodexSandbox {
    pub fn runs(&self, worker: &Worker) -> bool {
        self.pane.is_some() || self.is_codex(worker)
    }

    fn is_codex(&self, worker: &Worker) -> bool {
        worker.harness.as_deref() == Some("codex")
            || worker
                .persona
                .as_ref()
                .is_some_and(|p| self.personas.contains(p))
    }

    fn command(&self, worker: &Worker, dir: &Path, inner: &Command) -> Result<CheckCommand> {
        if let Some(pane) = &self.pane {
            return Ok(pane.sandboxed(dir, inner)?.into());
        }
        let role = worker.role.as_deref().unwrap_or(&worker.worker_id);
        let tmpdir = crate::harness::codex::pane_tmpdir(&self.state_root, role);
        std::fs::create_dir_all(&tmpdir)
            .with_context(|| format!("creating {}", tmpdir.display()))?;
        let cargo_home = self.state_root.join("cargo");
        let uv_cache = tmpdir.join("uv");
        let mut env = vec![
            ("TMPDIR", tmpdir.as_path()),
            ("UV_CACHE_DIR", uv_cache.as_path()),
        ];
        if cargo_home.is_dir() {
            env.push(("CARGO_HOME", &cargo_home));
        }
        let mut cmd = CheckCommand::in_codex(&self.bin, &self.state_root, dir)?;
        cmd.current_dir(dir);
        pane_check::wrap(&mut cmd, &env, inner);
        Ok(cmd)
    }

    fn open_folders(&self) -> &'static str {
        match self.pane {
            Some(_) => "the folders that its pane may write",
            None => "the horch state dir",
        }
    }
}

const WAITING: &str = "waiting";

const INTERRUPTED: &str = "interrupted";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub seq: i64,
    pub name: String,
    pub status: String,
    pub rounds: i64,
    pub evidence_path: Option<String>,
    pub verdict: Option<String>,
    pub review_task_ids: Option<String>,
    pub judged_rev: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub status: StepStatus,
    pub verdict: Option<String>,
    pub evidence: Option<PathBuf>,
    pub note: String,
    pub judged_rev: Option<String>,
    pub review_task_ids: Option<Vec<String>>,
    pub stop_workers: Vec<String>,
}

impl Outcome {
    pub fn pass(verdict: &str, evidence: Option<PathBuf>, note: &str) -> Outcome {
        Outcome {
            status: StepStatus::Passed,
            verdict: Some(verdict.into()),
            evidence,
            note: note.into(),
            judged_rev: None,
            review_task_ids: None,
            stop_workers: Vec::new(),
        }
    }

    pub fn fail(verdict: &str, evidence: Option<PathBuf>, note: &str) -> Outcome {
        Outcome {
            status: StepStatus::Failed,
            ..Outcome::pass(verdict, evidence, note)
        }
    }

    pub fn not_applicable(note: &str) -> Outcome {
        Outcome {
            status: StepStatus::NotApplicable,
            ..Outcome::pass("not applicable", None, note)
        }
    }

    pub fn waiting(note: &str, reviews: Vec<String>) -> Outcome {
        Outcome {
            status: StepStatus::Running,
            review_task_ids: Some(reviews),
            ..Outcome::pass(WAITING, None, note)
        }
    }

    pub fn judged(mut self, rev: Option<String>) -> Outcome {
        self.judged_rev = rev;
        self
    }
}

pub struct Ctx<'a> {
    pub tools: &'a Tools,
    pub run: &'a Run,
    pub task: &'a Task,
    pub worker: &'a Worker,
    pub worktree: Option<WorktreeRow>,
    pub dir: PathBuf,
    pub root: PathBuf,
    pub evidence_dir: PathBuf,
    pub seq: i64,
    pub default_check: Option<String>,
    pub part: Part,
    pub passed_check: &'a PassedCheck,
}

impl Ctx<'_> {
    pub fn diff_base(&self) -> Result<String> {
        if let Part::Member(work) = &self.part {
            return Ok(work.base.clone());
        }
        if !self.task.uses_worktree() {
            if let Some(start) = shared_start(&self.tools.evidence_root, &self.task.task_id) {
                return Ok(start);
            }
        }
        self.run
            .run_branch
            .clone()
            .or(self.run.base_branch.clone())
            .context("the run has no run branch")
    }

    fn diff(&self, flags: &[&str], range: &[String]) -> Result<String> {
        let args = scoped_diff(flags, range, self.part.files());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.tools.git.run(&self.dir, &args)
    }

    fn tree(&self) -> Result<String> {
        self.part.tree(&self.tools.git, &self.dir)
    }

    pub fn without_worktree(&self) -> Option<Outcome> {
        (self.worktree.is_none() && self.task.uses_worktree() && self.task.allows_no_worktree())
            .then(|| Outcome::not_applicable("the task has no worktree and changed no file"))
    }
}

fn scoped_diff(flags: &[&str], range: &[String], files: &[String]) -> Vec<String> {
    let mut args = vec!["diff".to_string()];
    args.extend(flags.iter().map(|f| f.to_string()));
    args.extend_from_slice(range);
    args.push("--".into());
    args.extend(files.iter().map(|f| group::literal(f)));
    args
}

pub fn default_check(conn: &Connection, run_id: &str) -> Result<Option<String>> {
    let check: Option<String> = conn
        .query_row(
            "SELECT default_check FROM runs WHERE run_id = ?1",
            [run_id],
            |r| r.get(0),
        )
        .with_context(|| format!("no run {run_id}"))?;
    Ok(check.filter(|c| !c.trim().is_empty()))
}

pub fn set_default_check(conn: &Connection, run_id: &str, check: &str) -> Result<()> {
    conn.execute(
        "UPDATE runs SET default_check = ?2 WHERE run_id = ?1",
        params![run_id, check],
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorktreeRow {
    pub worktree_id: String,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
    pub repo_root: String,
    pub path: String,
    pub branch: String,
    pub base: String,
    pub base_commit: Option<String>,
    pub status: String,
    pub landed_commit: Option<String>,
    pub bytes_on_disk: Option<i64>,
    pub reason: Option<String>,
    pub group_name: Option<String>,
}

pub(crate) const WORKTREE_COLUMNS: &str =
    "worktree_id, task_id, worker_id, repo_root, path, branch, base, \
     base_commit, status, landed_commit, bytes_on_disk, reason, group_name";

impl WorktreeRow {
    pub(crate) fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WorktreeRow> {
        Ok(WorktreeRow {
            worktree_id: r.get("worktree_id")?,
            task_id: r.get("task_id")?,
            worker_id: r.get("worker_id")?,
            repo_root: r.get("repo_root")?,
            path: r.get("path")?,
            branch: r.get("branch")?,
            base: r.get("base")?,
            base_commit: r.get("base_commit")?,
            status: r.get("status")?,
            landed_commit: r.get("landed_commit")?,
            bytes_on_disk: r.get("bytes_on_disk")?,
            reason: r.get("reason")?,
            group_name: r.get("group_name")?,
        })
    }
}

pub fn worktree_of(conn: &Connection, task_id: &str) -> Result<Option<WorktreeRow>> {
    optional(conn.query_row(
        &format!(
            "SELECT {WORKTREE_COLUMNS} FROM worktrees
             WHERE task_id = ?1 AND status NOT IN ({gone})
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            gone = sql_words::list(sql_words::WORKTREES_GONE)
        ),
        [task_id],
        WorktreeRow::from_row,
    ))
}

pub fn cleaned_worktree_of(conn: &Connection, task_id: &str) -> Result<Option<WorktreeRow>> {
    optional(conn.query_row(
        &format!(
            "SELECT {WORKTREE_COLUMNS} FROM worktrees
             WHERE task_id = ?1 AND status = {cleaned}
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            cleaned = sql_words::word(WorktreeStatus::Cleaned)
        ),
        [task_id],
        WorktreeRow::from_row,
    ))
}

fn live_worktree(conn: &Connection, task: &Task) -> Result<Option<WorktreeRow>> {
    if !task.is_grouped_worktree() {
        return worktree_of(conn, &task.task_id);
    }
    let is_live = |w: &WorktreeRow| {
        let gone = sql_words::WORKTREES_GONE;
        !gone.iter().any(|s| s.as_str() == w.status)
    };
    let shared = group::membership(conn, &task.task_id)?.map(|m| m.worktree);
    Ok(shared.filter(is_live))
}

fn cleaned_worktree(conn: &Connection, task: &Task) -> Result<Option<WorktreeRow>> {
    if !task.is_grouped_worktree() {
        return cleaned_worktree_of(conn, &task.task_id);
    }
    let is_cleaned = |w: &WorktreeRow| w.status == WorktreeStatus::Cleaned.as_str();
    let shared = group::membership(conn, &task.task_id)?.map(|m| m.worktree);
    Ok(shared.filter(is_cleaned))
}

pub fn worktree(conn: &Connection, id: &str) -> Result<WorktreeRow> {
    conn.query_row(
        &format!("SELECT {WORKTREE_COLUMNS} FROM worktrees WHERE worktree_id = ?1"),
        [id],
        WorktreeRow::from_row,
    )
    .with_context(|| format!("no worktree {id}"))
}

pub fn worktrees_with(conn: &Connection, status: WorktreeStatus) -> Result<Vec<WorktreeRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {WORKTREE_COLUMNS} FROM worktrees WHERE status = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt
        .query_map([status.as_str()], WorktreeRow::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn set_worktree(
    conn: &Connection,
    id: &str,
    status: WorktreeStatus,
    reason: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE worktrees SET status = ?2, reason = ?3 WHERE worktree_id = ?1",
        params![id, status.as_str(), reason],
    )?;
    Ok(())
}

pub fn task_dir(evidence_root: &Path, task_id: &str) -> PathBuf {
    evidence_root.join(task_id)
}

fn shared_start_path(evidence_root: &Path, task_id: &str) -> PathBuf {
    task_dir(evidence_root, task_id).join("shared-start")
}

pub(crate) fn shared_start(evidence_root: &Path, task_id: &str) -> Option<String> {
    std::fs::read_to_string(shared_start_path(evidence_root, task_id))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn held_task(conn: &Connection, worker_id: &str) -> Result<(Worker, Task)> {
    let w = workers::get(conn, worker_id)?;
    let Some(t) = &w.task_id else {
        bail!("this worker holds no task: run horch ledger claim first");
    };
    let task = tasks::get(conn, t)?;
    if !is_held_by(&task, worker_id) {
        bail!(advice_on_lost(&task));
    }
    Ok((w, task))
}

fn is_held_by(task: &Task, worker_id: &str) -> bool {
    task.status != TaskStatus::Cancelled.as_str()
        && task.current_worker_id.as_deref() == Some(worker_id)
}

fn advice_on_lost(task: &Task) -> String {
    if task.status == TaskStatus::Cancelled.as_str() {
        return format!(
            "{} was cancelled: {}. Stop work, then run horch done",
            task.short(),
            task.summary
                .as_deref()
                .map_or("no reason given", |s| s.trim_start_matches("cancelled: "))
        );
    }
    format!(
        "{} is no longer this worker's ({}); stop work and end your turn",
        task.short(),
        task.status
    )
}

pub fn advice_if_lost(conn: &Connection, worker_id: &str) -> Result<Option<String>> {
    let Some(task_id) = workers::get(conn, worker_id)?.task_id else {
        return Ok(None);
    };
    let task = tasks::get(conn, &task_id)?;
    let can_finish =
        is_held_by(&task, worker_id) || group::settled_member(conn, worker_id)?.is_some();
    Ok((!can_finish).then(|| advice_on_lost(&task)))
}

fn safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    s.trim_matches('-').chars().take(40).collect()
}

pub fn worktree_new_in(
    store: &mut Store,
    git: &Git,
    worker_id: &str,
    name: &str,
    outside: Option<&Path>,
) -> Result<WorktreeRow> {
    let (w, task) = held_task(store.conn(), worker_id)?;
    if !task.uses_worktree() {
        bail!(
            "{} works in the shared checkout; it has no worktree",
            task.short()
        );
    }
    match worktree_of(store.conn(), &task.task_id)? {
        Some(existing) => super::worktree_ops::take_over(store, git, &existing, worker_id, outside),
        None => create_worktree(store, git, &w, &task, name, outside),
    }
}

fn create_worktree(
    store: &mut Store,
    git: &Git,
    w: &Worker,
    task: &Task,
    name: &str,
    outside: Option<&Path>,
) -> Result<WorktreeRow> {
    runs::refuse_opaque_id(name)?;
    let run = runs::get(store.conn(), &task.run_id)?;
    let root = PathBuf::from(&run.project_root);
    let base = worktree_base(&run)?;
    let (path, branch) = worktree_place_in(&run, task, name, outside);
    let Place { path, branch, .. } = past_old_rows(store.conn(), git, &root, path, branch)?;
    if taken(&path) {
        bail!(
            "{} exists but the ledger has no row for it; pick another name",
            path.display()
        );
    }
    if git.branch_exists(&root, &branch) {
        bail!("a branch named {branch} already exists; pick another name");
    }
    let base_commit = git.rev(&root, &base)?;
    let row = WorktreeRow {
        worktree_id: util::new_id(),
        task_id: Some(task.task_id.clone()),
        worker_id: Some(w.worker_id.clone()),
        repo_root: root.to_string_lossy().into_owned(),
        path: path.to_string_lossy().into_owned(),
        branch,
        base,
        base_commit: Some(base_commit),
        status: WorktreeStatus::Open.as_str().to_string(),
        landed_commit: None,
        bytes_on_disk: None,
        reason: None,
        group_name: None,
    };
    add_recorded(store, git, row.clone(), None, insert_row, |tx| {
        record_new_worktree(tx, &row, &task.run_id, Actor::Worker)
    })
}

pub(crate) fn worktree_base(run: &Run) -> Result<String> {
    run.run_branch
        .clone()
        .or(run.base_branch.clone())
        .context("the run has no run branch: create runs in a git repository")
}

pub(crate) fn worktree_place(run: &Run, task: &Task, name: &str) -> (PathBuf, String) {
    worktree_place_in(run, task, name, None)
}

fn worktree_place_in(
    run: &Run,
    task: &Task,
    name: &str,
    outside: Option<&Path>,
) -> (PathBuf, String) {
    let slug = format!("T{}-{}", task.seq, safe(name));
    let path = super::worktree_ops::folder(Path::new(&run.project_root), outside).join(slug);
    let branch = format!(
        "{}-T{}-{}",
        run.run_branch.as_deref().unwrap_or("fleet"),
        task.seq,
        safe(name)
    );
    (path, branch)
}

pub(crate) fn record_new_worktree(
    conn: &Connection,
    row: &WorktreeRow,
    run_id: &str,
    actor: Actor,
) -> Result<()> {
    util::event(
        conn,
        &About {
            run: Some(run_id),
            task: row.task_id.as_deref(),
            worker: row.worker_id.as_deref(),
        },
        actor,
        EventKind::Progress,
        &format!(
            "Worktree {} on branch {} from {}.",
            row.path, row.branch, row.base
        ),
    )
}

impl Step {
    fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Step> {
        let (
            seq,
            name,
            status,
            rounds,
            evidence_path,
            verdict,
            review_task_ids,
            judged_rev,
            started_at,
            ended_at,
            note,
        ) = r.try_into()?;
        Ok(Step {
            seq,
            name,
            status,
            rounds,
            evidence_path,
            verdict,
            review_task_ids,
            judged_rev,
            started_at,
            ended_at,
            note,
        })
    }

    fn needs_its_finish(&self) -> bool {
        self.status == StepStatus::Running.as_str() && self.verdict.as_deref() != Some(WAITING)
    }

    fn is_interrupted(&self) -> bool {
        self.verdict.as_deref() == Some(INTERRUPTED)
    }
}

pub fn steps_of(conn: &Connection, task_id: &str, worker_id: &str) -> Result<Vec<Step>> {
    let mut stmt = conn.prepare(
        "SELECT seq, name, status, rounds, evidence_path, verdict, review_task_ids, judged_rev,
            started_at, ended_at, note
         FROM task_steps WHERE task_id = ?1 AND worker_id = ?2 ORDER BY seq",
    )?;
    let mut steps = stmt
        .query_map(params![task_id, worker_id], Step::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if steps.iter().any(Step::needs_its_finish) && finish_is_gone(conn, task_id, worker_id)? {
        for step in steps.iter_mut().filter(|step| step.needs_its_finish()) {
            step.verdict = Some(INTERRUPTED.into());
        }
    }
    Ok(steps)
}

fn finish_is_gone(conn: &Connection, task_id: &str, worker_id: &str) -> Result<bool> {
    let run_file = detach::run_path(&evidence::root_of(conn)?, task_id, worker_id);
    Ok(match detach::state(&run_file) {
        Detached::Running(_) => false,
        Detached::Lost(run) => procid::identity(run.pid, Some(run.started)) == Identity::Gone,
        Detached::Idle => !run_file.try_exists()?,
    })
}

fn through(status: &str) -> bool {
    StepStatus::parse(status).is_ok_and(|s| s.is_through())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FinishReport {
    pub task: String,
    pub steps: Vec<Step>,
    pub complete: bool,
    pub stopped_at: Option<String>,
    pub message: String,
    pub queued_reviews: Vec<String>,
    pub superseded_workers: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<String>,
    #[serde(skip)]
    pub orchestrator_note: Option<String>,
}

struct Attempt<'a> {
    tools: &'a Tools,
    run: Run,
    task: Task,
    w: Worker,
    names: Vec<StepName>,
    root: PathBuf,
    dir: PathBuf,
    evidence_dir: PathBuf,
    wt: Option<WorktreeRow>,
    membership: Option<Membership>,
    default_check: Option<String>,
    land_seq: Option<i64>,
    passed_check: &'a PassedCheck,
}

fn land_seq(names: &[StepName]) -> Option<i64> {
    names
        .iter()
        .position(|n| *n == StepName::Land)
        .map(|i| i as i64 + 1)
}

fn work_dir(wt: Option<&WorktreeRow>, root: &Path) -> PathBuf {
    wt.filter(|w| Path::new(&w.path).exists())
        .map(|w| PathBuf::from(&w.path))
        .unwrap_or_else(|| root.to_path_buf())
}

fn require_worktree(conn: &Connection, task: &Task, wt: Option<&WorktreeRow>) -> Result<()> {
    if task.uses_worktree()
        && wt.is_none()
        && !task.allows_no_worktree()
        && cleaned_worktree(conn, task)?.is_none()
    {
        bail!(
            "{} has no worktree. Make it with horch ledger worktree new <name>, work and commit there, then run finish",
            task.short()
        );
    }
    Ok(())
}

impl<'a> Attempt<'a> {
    fn open(
        store: &Store,
        tools: &'a Tools,
        worker_id: &str,
        passed_check: &'a PassedCheck,
    ) -> Result<Attempt<'a>> {
        let (w, task) = held_task(store.conn(), worker_id)?;
        if task.is_review() {
            bail!(
                "{} is a review task: it has no finish steps; run horch ledger done",
                task.short()
            );
        }
        Attempt::of(store, tools, w, task, passed_check)
    }

    fn of(
        store: &Store,
        tools: &'a Tools,
        w: Worker,
        task: Task,
        passed_check: &'a PassedCheck,
    ) -> Result<Attempt<'a>> {
        let run = runs::get(store.conn(), &task.run_id)?;
        let names = run.steps()?;
        let root = PathBuf::from(&run.project_root);
        let wt = live_worktree(store.conn(), &task)?;
        require_worktree(store.conn(), &task, wt.as_ref())?;
        let membership = group::membership(store.conn(), &task.task_id)?;
        let dir = work_dir(wt.as_ref(), &root);
        let evidence_dir = tools.evidence_root.join(&task.task_id).join(&w.worker_id);
        std::fs::create_dir_all(&evidence_dir)?;
        let default_check = default_check(store.conn(), &run.run_id)?;
        Ok(Attempt {
            tools,
            default_check,
            land_seq: land_seq(&names),
            run,
            task,
            w,
            names,
            root,
            dir,
            evidence_dir,
            wt,
            membership,
            passed_check,
        })
    }

    fn run_steps(&self, store: &mut Store, is_due: impl Fn(StepName) -> bool) -> Result<Ran> {
        let mut ran = Ran::default();
        for (seq, name) in (1..).zip(self.names.iter().copied()) {
            if ran.stopped_at.is_none() && is_due(name) && !self.still_passes(store, seq, name)? {
                let outcome = self.run_and_record(store, seq, name)?;
                ran.hooks
                    .extend(self.run_post_check(store, name, &outcome)?);
                ran.add(&self.task, name, outcome);
            }
        }
        Ok(ran)
    }

    fn part(&self, store: &Store, name: StepName) -> Result<Part> {
        let (conn, git, wt) = (store.conn(), &self.tools.git, self.wt.as_ref());
        if self.membership.is_some() && group::is_close_step(name) {
            Part::close(conn, git, &self.run, &self.task, wt)
        } else {
            Part::member(conn, git, &self.run, &self.task, wt)
        }
    }

    fn seed_steps(&self, store: &mut Store) -> Result<()> {
        store.immediate(|tx| {
            for (i, n) in self.names.iter().enumerate() {
                tx.execute(
                    &format!(
                        "INSERT OR IGNORE INTO task_steps (task_id, worker_id, seq, name, status)
                         VALUES (?1, ?2, ?3, ?4, {pending})",
                        pending = word(StepStatus::Pending)
                    ),
                    params![
                        self.task.task_id,
                        self.w.worker_id,
                        i as i64 + 1,
                        n.as_str()
                    ],
                )?;
            }
            if self.task.status == TaskStatus::Running.as_str() {
                tx.execute(
                    &format!(
                        "UPDATE tasks SET status = {landing}, updated_at = ?2
                         WHERE task_id = ?1 AND status = {running}",
                        landing = word(TaskStatus::Landing),
                        running = word(TaskStatus::Running)
                    ),
                    params![self.task.task_id, util::now()],
                )?;
            }
            Ok(())
        })
    }

    fn reopen_after_land(&self, store: &mut Store) -> Result<()> {
        let (Some(wt), Some(run_branch), Some(land_seq)) =
            (&self.wt, self.run.run_branch.as_deref(), self.land_seq)
        else {
            return Ok(());
        };
        if !self.has_commits_after_land(store, wt, run_branch)? {
            return Ok(());
        }
        store.immediate(|tx| {
            tx.execute(
                &format!(
                    "UPDATE task_steps SET status = {pending}
                     WHERE task_id = ?1 AND worker_id = ?2 AND (seq >= ?3 OR judged_rev IS NULL)",
                    pending = word(StepStatus::Pending)
                ),
                params![self.task.task_id, self.w.worker_id, land_seq],
            )?;
            Ok(())
        })
    }

    fn has_commits_after_land(
        &self,
        store: &Store,
        wt: &WorktreeRow,
        run_branch: &str,
    ) -> Result<bool> {
        let git = &self.tools.git;
        if land::is_landed(wt) {
            return land::reopen_if_new_commits(store, git, &self.root, wt, run_branch);
        }
        let steps = steps_of(store.conn(), &self.task.task_id, &self.w.worker_id)?;
        if self.land_that_is_through(&steps).is_none() {
            return Ok(false);
        }
        let unlanded = land::unlanded_commits(git, &self.root, wt, run_branch)?;
        Ok(!unlanded.is_empty())
    }

    fn still_passes(&self, store: &Store, seq: i64, name: StepName) -> Result<bool> {
        let rows = steps_of(store.conn(), &self.task.task_id, &self.w.worker_id)?;
        let row = rows.iter().find(|r| r.seq == seq).expect("inserted above");
        if !StepStatus::parse(&row.status)?.is_through() {
            return Ok(false);
        }
        if self.frozen(&rows, seq) {
            return Ok(true);
        }
        if let Some(gone) = self.gone_worktree(store.conn())? {
            if let Some(land) = self.land_that_is_through(&rows) {
                return Ok(self.run_branch_holds(&gone, land));
            }
        }
        if row.judged_rev.is_none() {
            return Ok(true);
        }
        let part = self.part(store, name)?;
        let tree = part.tree(&self.tools.git, &self.dir).ok();
        Ok(row.judged_rev == tree)
    }

    fn frozen(&self, rows: &[Step], seq: i64) -> bool {
        self.land_that_is_through(rows)
            .is_some_and(|land| seq < land.seq)
    }

    fn land_that_is_through<'r>(&self, rows: &'r [Step]) -> Option<&'r Step> {
        rows.iter()
            .find(|r| Some(r.seq) == self.land_seq && through(&r.status))
    }

    fn gone_worktree(&self, conn: &Connection) -> Result<Option<WorktreeRow>> {
        match live_worktree(conn, &self.task)? {
            Some(live) => Ok((!Path::new(&live.path).exists()).then_some(live)),
            None => cleaned_worktree(conn, &self.task),
        }
    }

    fn run_branch_holds(&self, gone: &WorktreeRow, land: &Step) -> bool {
        match (&gone.landed_commit, &self.run.run_branch) {
            (Some(landed), Some(run_branch)) => {
                self.tools.git.is_ancestor(&self.root, landed, run_branch)
            }
            _ => land.status == StepStatus::NotApplicable.as_str(),
        }
    }

    fn landed_work_of(&self, gone: &WorktreeRow) -> Option<String> {
        let ended = land::is_landed(gone) || gone.status == WorktreeStatus::Cleaned.as_str();
        let landed = gone.landed_commit.clone().filter(|_| ended)?;
        let run_branch = self.run.run_branch.as_deref()?;
        let holds = self.tools.git.is_ancestor(&self.root, &landed, run_branch);
        holds.then_some(landed)
    }

    fn without_the_folder(&self, gone: &WorktreeRow, name: StepName) -> Option<Outcome> {
        let is_cleaned = gone.status == WorktreeStatus::Cleaned.as_str();
        match self.landed_work_of(gone) {
            Some(landed) if judges_the_work_folder(name) => Some(Outcome::not_applicable(
                &format!("the work landed as {landed}, and its worktree is gone"),
            )),
            Some(landed) if name == StepName::Land && is_cleaned => {
                Some(Outcome::pass(&landed, None, "already landed"))
            }
            None if judges_the_work_folder(name) => Some(folder_is_gone(gone, name)),
            _ => None,
        }
    }

    fn task_with_its_check_now(&self, conn: &Connection, part: &Part) -> Result<Task> {
        if matches!(part, Part::Close(_)) {
            return Ok(self.task.clone());
        }
        let now = tasks::get(conn, &self.task.task_id)?;
        Ok(Task {
            land_check: now.land_check,
            check_none: now.check_none,
            ..self.task.clone()
        })
    }

    fn run_and_record(&self, store: &mut Store, seq: i64, name: StepName) -> Result<Outcome> {
        let part = self.part(store, name)?;
        let task = self.task_with_its_check_now(store.conn(), &part)?;
        let cx = Ctx {
            tools: self.tools,
            run: &self.run,
            task: &task,
            worker: &self.w,
            worktree: live_worktree(store.conn(), &self.task)?,
            dir: self.dir.clone(),
            root: self.root.clone(),
            evidence_dir: self.evidence_dir.clone(),
            seq,
            default_check: default_check(store.conn(), &self.run.run_id)?,
            part,
            passed_check: self.passed_check,
        };
        store.immediate(|tx| {
            tx.execute(
                &format!(
                    "UPDATE task_steps SET status = {running}, rounds = rounds + 1,
                        started_at = COALESCE(started_at, ?4)
                     WHERE task_id = ?1 AND worker_id = ?2 AND seq = ?3",
                    running = word(StepStatus::Running)
                ),
                params![self.task.task_id, self.w.worker_id, seq, util::now()],
            )?;
            Ok(())
        })?;
        let gone = self.gone_worktree(store.conn())?;
        let outcome = match gone.and_then(|gone| self.without_the_folder(&gone, name)) {
            Some(outcome) => outcome,
            None => run_step(store, &cx, name)
                .unwrap_or_else(|e| Outcome::fail("error", None, &format!("{e:#}"))),
        };
        record(store, &self.task, &self.w, seq, name, &outcome)?;
        Ok(outcome)
    }
}

impl Attempt<'_> {
    fn leave_worktree(&self) -> String {
        let root = self.root.to_string_lossy();
        if self.tools.codex.is_codex(&self.w) {
            format!("Set the working directory to {root} and run:")
        } else {
            format!(
                "Run `cd {}` alone first. Then run:",
                PaneShell::Posix.quote(&root)
            )
        }
    }
}

#[derive(Default)]
struct Ran {
    stopped_at: Option<String>,
    message: String,
    queued_reviews: Vec<String>,
    superseded_workers: Vec<String>,
    hooks: Vec<String>,
    orchestrator_note: Option<String>,
}

impl Ran {
    fn then(self, next: Ran) -> Ran {
        Ran {
            hooks: [self.hooks, next.hooks].concat(),
            ..next
        }
    }

    fn add(&mut self, task: &Task, name: StepName, o: Outcome) {
        if let Some(ids) = o.review_task_ids {
            self.queued_reviews = ids;
        }
        self.superseded_workers.extend(o.stop_workers);
        if !o.status.is_through() {
            self.stopped_at = Some(name.as_str().to_string());
            self.message = format!("{} {}: {}", task.short(), name.as_str(), o.note);
        }
    }

    fn report(self, store: &Store, a: &Attempt<'_>) -> Result<FinishReport> {
        let task = &a.task;
        let steps = steps_of(store.conn(), &task.task_id, &a.w.worker_id)?;
        let complete = self.stopped_at.is_none() && steps.iter().all(|s| through(&s.status));
        let message = if complete {
            format!(
                "{}: every finish step passed. {} horch ledger done \"<summary>\"",
                task.short(),
                a.leave_worktree()
            )
        } else {
            self.message
        };
        Ok(FinishReport {
            task: task.short(),
            steps,
            complete,
            stopped_at: self.stopped_at,
            message,
            queued_reviews: self.queued_reviews,
            superseded_workers: self.superseded_workers,
            hooks: self.hooks,
            orchestrator_note: self.orchestrator_note,
        })
    }
}

pub fn finish(store: &mut Store, tools: &Tools, worker_id: &str) -> Result<FinishReport> {
    let passed_check = PassedCheck::default();
    if let Some((worker, task)) = group::settled_member(store.conn(), worker_id)? {
        if land::commits_after_finish(store, &tools.git, &worker, &task)?.is_none() {
            let a = Attempt::of(store, tools, worker, task, &passed_check)?;
            return Ran::default().report(store, &a);
        }
        group::reopen_landed_member(store, &worker, &task)?;
    }
    let a = Attempt::open(store, tools, worker_id, &passed_check)?;
    a.seed_steps(store)?;
    a.reopen_after_land(store)?;
    let is_member = a.membership.is_some();
    let mut ran = a.run_pre_finish(store)?;
    if ran.stopped_at.is_none() {
        ran = ran.then(a.run_steps(store, |name| !is_member || !group::is_close_step(name))?);
    }
    if ran.stopped_at.is_none() {
        if is_member {
            ran = ran.then(group::leave_or_close(store, &a)?);
        } else {
            ran.hooks.extend(a.run_post_finish(store)?);
        }
    }
    ran.report(store, &a)
}

pub fn rereview(store: &mut Store, tools: &Tools, worker_id: &str) -> Result<()> {
    let (w, task) = held_task(store.conn(), worker_id)?;
    codesweep::forget_tree(store.conn(), &tools.evidence_root, &task.task_id)?;
    store.immediate(|tx| {
        tx.execute(
            &format!(
                "UPDATE task_steps SET status = {pending} WHERE task_id = ?1 AND worker_id = ?2 AND name = 'code-sweep'",
                pending = word(StepStatus::Pending)
            ),
            params![task.task_id, w.worker_id],
        )?;
        Ok(())
    })
}

pub(crate) fn reset_checks(conn: &Connection, task: &Task) -> Result<()> {
    let Some(w) = task.current_worker_id.as_deref() else {
        return Ok(());
    };
    let rows = steps_of(conn, &task.task_id, w)?;
    let is = |row: &Step, name: StepName, status: StepStatus| {
        row.name == name.as_str() && row.status == status.as_str()
    };
    for row in &rows {
        if [StepName::Check, StepName::Recheck, StepName::Land]
            .into_iter()
            .any(|n| is(row, n, StepStatus::Running))
            && !row.is_interrupted()
        {
            bail!(
                "the {} step is running for {}. Wait until its horch ledger finish ends, then run set-check again",
                row.name,
                task.short()
            );
        }
        if is(row, StepName::Land, StepStatus::Passed) {
            bail!(
                "{} already landed, so a new check cannot run. Queue a follow-up task for the check",
                task.short()
            );
        }
    }
    conn.execute(
        &format!(
            "UPDATE task_steps SET status = {pending}, judged_rev = NULL
             WHERE task_id = ?1 AND worker_id = ?2
               AND (name IN (?3, ?4) OR (name = ?5 AND status = {running}))",
            pending = word(StepStatus::Pending),
            running = word(StepStatus::Running)
        ),
        params![
            task.task_id,
            w,
            StepName::Check.as_str(),
            StepName::Recheck.as_str(),
            StepName::Land.as_str()
        ],
    )?;
    Ok(())
}

fn judges_the_work_folder(name: StepName) -> bool {
    !matches!(name, StepName::Land | StepName::Pr | StepName::Cleanup)
}

fn folder_is_gone(gone: &WorktreeRow, name: StepName) -> Outcome {
    let why = format!(
        "the worktree folder {} is gone, so the {} step has no work to judge. Put the folder \
         back, or end with horch ledger done --unlanded \"<reason>\" \"<summary>\"",
        gone.path,
        name.as_str()
    );
    Outcome::fail("worktree gone", None, &why)
}

fn run_step(store: &mut Store, cx: &Ctx<'_>, name: StepName) -> Result<Outcome> {
    match name {
        StepName::Check | StepName::Recheck => match &cx.part {
            Part::Member(work) => group::check(cx, work),
            Part::Alone | Part::Close(_) => check::check(cx, name),
        },
        StepName::CommentSweep => comments::step(store, cx),
        StepName::CodeSweep => codesweep::step(store, cx),
        StepName::ComplexitySweep => complexity::step(cx),
        StepName::Land => land::land(store, cx),
        StepName::Pr => pr::step(store, cx),
        StepName::Cleanup => cleanup::cleanup(store, cx),
    }
}

fn record(
    store: &mut Store,
    task: &Task,
    w: &Worker,
    seq: i64,
    name: StepName,
    o: &Outcome,
) -> Result<()> {
    store.immediate(|tx| {
        tx.execute(
            &format!(
                "UPDATE task_steps SET status = ?4, verdict = ?5, evidence_path = ?6, note = ?7,
                    judged_rev = ?8, review_task_ids = COALESCE(?9, review_task_ids),
                    ended_at = CASE WHEN ?4 IN ({ended}) THEN ?10 ELSE ended_at END
                 WHERE task_id = ?1 AND worker_id = ?2 AND seq = ?3",
                ended = sql_words::list(&[
                    StepStatus::Passed,
                    StepStatus::Failed,
                    StepStatus::NotApplicable
                ])
            ),
            params![
                task.task_id,
                w.worker_id,
                seq,
                o.status.as_str(),
                o.verdict,
                o.evidence.as_ref().map(|p| p.to_string_lossy().into_owned()),
                o.note,
                o.judged_rev,
                o.review_task_ids.as_ref().map(|v| util::json_list(v)),
                util::now()
            ],
        )?;
        let kind = match o.status {
            StepStatus::Passed | StepStatus::NotApplicable => EventKind::StepPassed,
            StepStatus::Failed => EventKind::StepFailed,
            _ => EventKind::StepStarted,
        };
        util::event(
            tx,
            &About {
                run: Some(&task.run_id),
                task: Some(&task.task_id),
                worker: Some(&w.worker_id),
            },
            Actor::Worker,
            kind,
            &format!(
                "{} {}: {} ({})",
                task.short(),
                name.as_str(),
                o.verdict.as_deref().unwrap_or(o.status.as_str()),
                o.note
            ),
        )?;
        tx.execute(
            "UPDATE workers SET last_progress_at = ?2, last_progress_source = 'agent', stall_rounds = 0
             WHERE worker_id = ?1",
            params![w.worker_id, util::now()],
        )?;
        Ok(())
    })
}

pub fn all_through(conn: &Connection, run: &Run, task_id: &str, worker_id: &str) -> Result<bool> {
    let names = run.steps()?;
    let steps = steps_of(conn, task_id, worker_id)?;
    Ok(names.iter().enumerate().all(|(i, _)| {
        steps
            .iter()
            .find(|s| s.seq == i as i64 + 1)
            .is_some_and(|s| through(&s.status))
    }))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Completed {
    pub task: String,
    pub task_id: String,
    pub run_id: String,
    pub review: bool,
    pub unlanded: bool,
    pub reviews_in_for: Option<(String, Option<String>)>,
    pub already: bool,
}

pub fn complete(
    store: &mut Store,
    worker_id: &str,
    summary: &str,
    unlanded: Option<&str>,
) -> Result<Completed> {
    complete_with_outputs(store, worker_id, summary, unlanded, &[])
}

pub fn complete_with_outputs(
    store: &mut Store,
    worker_id: &str,
    summary: &str,
    unlanded: Option<&str>,
    outputs: &[PathBuf],
) -> Result<Completed> {
    if let Some(done) = already_completed(store.conn(), worker_id)? {
        return Ok(done);
    }
    if let Some((worker, task)) = group::settled_member(store.conn(), worker_id)? {
        return group::complete_member(store, (&worker, &task), summary, unlanded, outputs);
    }
    let (_, task) = held_task(store.conn(), worker_id)?;
    check_completable(store.conn(), &task, worker_id, summary, unlanded)?;
    let review = match unlanded {
        Some(_) => None,
        None => loops::report_of(store.conn(), &task, outputs)?,
    };
    store.immediate(|tx| {
        let (status, text, kind) = final_state(tx, &task, summary, unlanded)?;
        mark_done(
            tx,
            &task,
            worker_id,
            (status, &text, kind),
            unlanded.is_some(),
        )?;
        for output in outputs {
            record_output(tx, &task, worker_id, output)?;
        }
        if let Some(report) = &review {
            loops::advance(tx, &task, report)?;
        }
        Ok(Completed {
            task: task.short(),
            task_id: task.task_id.clone(),
            run_id: task.run_id.clone(),
            review: task.is_review(),
            unlanded: unlanded.is_some(),
            reviews_in_for: reviews_in_for(tx, &task)?,
            already: false,
        })
    })
}

fn record_output(conn: &Connection, task: &Task, worker_id: &str, output: &Path) -> Result<()> {
    let project = PathBuf::from(runs::get(conn, &task.run_id)?.project_root);
    let inside: PathBuf = output
        .strip_prefix(&project)
        .unwrap_or(output)
        .components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .collect();
    let copy = evidence::root_of(conn)
        .and_then(|root| archive_beside(&root, task, &inside, output))
        .with_context(|| format!("recording the output {}", output.display()))?;
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &task.run_id,
            task_id: Some(&task.task_id),
            worker_id: Some(worker_id),
            kind: RunFileKind::Report,
            original_path: output,
            evidence_path: Some(&copy.path),
            sha256: &copy.sha256,
        },
    )?;
    Ok(())
}

fn archive_beside(
    evidence_root: &Path,
    task: &Task,
    inside: &Path,
    source: &Path,
) -> evidence::Result<evidence::Evidence> {
    let bytes = evidence::read_source(source)?;
    let wanted = Path::new(&task.task_id).join("artifacts").join(inside);
    let holds_other_text = |name: &PathBuf| match std::fs::read(evidence_root.join(name)) {
        Ok(kept) => kept != bytes,
        Err(_) => evidence_root.join(name).exists(),
    };
    let mut name = wanted.clone();
    let mut copy = 1;
    while holds_other_text(&name) {
        copy += 1;
        name = numbered(&wanted, copy);
    }
    evidence::write_evidence(evidence_root, &name, &bytes)
}

fn numbered(file: &Path, copy: u32) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let extension = file
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    file.with_file_name(format!("{stem}-{copy}{}", extension.unwrap_or_default()))
}

fn already_completed(conn: &Connection, worker_id: &str) -> Result<Option<Completed>> {
    let w = workers::get(conn, worker_id)?;
    if w.status != "done" {
        return Ok(None);
    }
    let t = w
        .task_id
        .clone()
        .context("this worker finished without a task")?;
    let task = tasks::get(conn, &t)?;
    Ok(Some(Completed {
        task: task.short(),
        task_id: task.task_id.clone(),
        run_id: task.run_id.clone(),
        review: task.is_review(),
        unlanded: w.end_reason.as_deref() == Some("unlanded"),
        reviews_in_for: None,
        already: true,
    }))
}

fn check_completable(
    conn: &Connection,
    task: &Task,
    worker_id: &str,
    summary: &str,
    unlanded: Option<&str>,
) -> Result<()> {
    let run = runs::get(conn, &task.run_id)?;
    require_summary(summary)?;
    if task.is_review() {
        require_findings(task)
    } else if unlanded.is_some() {
        Ok(())
    } else {
        require_through(conn, &run, task, worker_id)
    }
}

fn require_summary(summary: &str) -> Result<()> {
    if summary.trim().is_empty() {
        bail!("give a summary: horch ledger done \"<what you did, files, decisions, gotchas>\"");
    }
    Ok(())
}

fn require_findings(task: &Task) -> Result<()> {
    let findings = task.spec_ref.clone().unwrap_or_default();
    if findings.is_empty() || !Path::new(&findings).is_file() {
        bail!("write your findings file first: {findings}");
    }
    Ok(())
}

fn require_through(conn: &Connection, run: &Run, task: &Task, worker_id: &str) -> Result<()> {
    if all_through(conn, run, &task.task_id, worker_id)? {
        return Ok(());
    }
    let open: Vec<String> = steps_of(conn, &task.task_id, worker_id)?
        .iter()
        .filter(|s| !through(&s.status))
        .map(|s| format!("{} ({})", s.name, s.status))
        .collect();
    bail!(
        "{} is not finished: {}. Run horch ledger finish until every step passes. \
         Only if the work truly cannot land: horch ledger done --unlanded \"<reason>\" \"<summary>\"",
        task.short(),
        if open.is_empty() {
            "no finish step ran yet".to_string()
        } else {
            open.join(", ")
        }
    );
}

fn final_state(
    tx: &Connection,
    task: &Task,
    summary: &str,
    unlanded: Option<&str>,
) -> Result<(&'static str, String, EventKind)> {
    let Some(reason) = unlanded else {
        return Ok(("done", summary.to_string(), EventKind::Done));
    };
    if let Some(wt) = worktree_of(tx, &task.task_id)? {
        set_worktree(tx, &wt.worktree_id, WorktreeStatus::Unlanded, Some(reason))?;
    }
    Ok((
        "queued",
        format!("UNLANDED: {reason} | {summary}"),
        EventKind::Unlanded,
    ))
}

fn mark_done(
    tx: &Connection,
    task: &Task,
    worker_id: &str,
    (status, text, kind): (&str, &str, EventKind),
    unlanded: bool,
) -> Result<()> {
    let now = util::now();
    let n = tx.execute(
        &format!(
            "UPDATE tasks SET status = ?2, summary = ?3, updated_at = ?4,
                finished_at = CASE WHEN ?5 IS NULL THEN ?4 END,
                held_reason = ?5,
                current_worker_id = CASE WHEN ?5 IS NULL THEN current_worker_id END
             WHERE task_id = ?1 AND status IN ({in_flight})",
            in_flight = sql_words::list(sql_words::TASKS_IN_FLIGHT)
        ),
        params![
            task.task_id,
            status,
            text,
            now,
            unlanded.then_some(HeldReason::Unlanded.as_str())
        ],
    )?;
    if n == 0 {
        bail!(
            "{} is no longer running: stop work, then run horch done",
            task.short()
        );
    }
    let reason = if unlanded { "unlanded" } else { "done" };
    end_worker(tx, worker_id, text, reason)?;
    util::event(
        tx,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: Some(worker_id),
        },
        Actor::Worker,
        kind,
        &format!(
            "{} {}: {text}",
            task.short(),
            if unlanded { "parked unlanded" } else { status }
        ),
    )
}

fn end_worker(tx: &Connection, worker_id: &str, summary: &str, reason: &str) -> Result<()> {
    tx.execute(
        &format!(
            "UPDATE workers SET status = {done}, summary = ?2, end_reason = ?3, ended_at = ?4,
                last_progress_at = ?4
             WHERE worker_id = ?1",
            done = word(WorkerStatus::Done)
        ),
        params![worker_id, summary, reason, util::now()],
    )?;
    Ok(())
}

fn reviews_in_for(tx: &Connection, task: &Task) -> Result<Option<(String, Option<String>)>> {
    let Some(parent) = task.parent_task_id.as_deref().filter(|_| task.is_review()) else {
        return Ok(None);
    };
    let open: i64 = tx.query_row(
        &format!(
            "SELECT count(*) FROM tasks WHERE parent_task_id = ?1 AND kind = 'review'
               AND status NOT IN ({ended})",
            ended = sql_words::list(sql_words::TASKS_ENDED)
        ),
        [parent],
        |r| r.get(0),
    )?;
    if open > 0 {
        return Ok(None);
    }
    let p = tasks::get(tx, parent)?;
    let role = match &p.current_worker_id {
        Some(id) => workers::get(tx, id)?.role,
        None => None,
    };
    Ok(Some((p.short(), role)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::workers::NewWorker;

    #[test]
    fn a_codex_worker_is_known_by_its_harness_or_its_persona() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let worker = |store: &mut Store, persona: &str, harness: Option<&str>| {
            store
                .immediate(|tx| {
                    let run = runs::create(
                        tx,
                        Path::new("/repo"),
                        &NewRun {
                            slug: format!("r-{persona}-{}", harness.unwrap_or("none")),
                            ..Default::default()
                        },
                    )?;
                    let id = workers::insert(
                        tx,
                        &NewWorker {
                            run_id: run.run_id,
                            persona: persona.into(),
                            ..Default::default()
                        },
                    )?;
                    if let Some(h) = harness {
                        workers::set_launch(tx, &id, "r-1", h, "m", None)?;
                    }
                    workers::get(tx, &id)
                })
                .unwrap()
        };
        let codex = CodexSandbox {
            personas: vec!["codex-sol".into()],
            ..Default::default()
        };
        assert!(codex.runs(&worker(&mut store, "codex-sol", None)));
        assert!(codex.runs(&worker(&mut store, "custom", Some("codex"))));
        assert!(!codex.runs(&worker(&mut store, "opus", Some("claude"))));
        assert!(!codex.runs(&worker(&mut store, "opus", None)));
    }

    fn recorded_worktree() -> WorktreeRow {
        WorktreeRow {
            worktree_id: "wt-1".into(),
            task_id: None,
            worker_id: None,
            repo_root: "/repo".into(),
            path: "/repo/.worktrees/a".into(),
            branch: "fleet/a".into(),
            base: "fleet/run".into(),
            base_commit: Some("c0ffee".into()),
            status: WorktreeStatus::Open.as_str().into(),
            landed_commit: Some("f00d".into()),
            bytes_on_disk: Some(4096),
            reason: Some("kept".into()),
            group_name: Some("split".into()),
        }
    }

    fn insert_recorded(conn: &Connection, row: &WorktreeRow) {
        conn.execute(
            "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, base_commit,
                status, landed_commit, bytes_on_disk, reason, group_name, origin, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'native', ?12)",
            params![
                row.worktree_id,
                row.repo_root,
                row.path,
                row.branch,
                row.base,
                row.base_commit,
                row.status,
                row.landed_commit,
                row.bytes_on_disk,
                row.reason,
                row.group_name,
                util::now()
            ],
        )
        .unwrap();
    }

    #[test]
    fn a_worktree_row_is_read_by_column_name_not_by_position() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let want = recorded_worktree();
        insert_recorded(store.conn(), &want);
        let mut columns: Vec<&str> = WORKTREE_COLUMNS.split(',').map(str::trim).collect();
        columns.reverse();
        let reversed = columns.join(", ");
        let got = store
            .conn()
            .query_row(
                &format!("SELECT {reversed} FROM worktrees WHERE worktree_id = 'wt-1'"),
                [],
                WorktreeRow::from_row,
            )
            .unwrap();
        assert_eq!(got, want);
    }

    #[test]
    fn a_failed_create_worktree_leaves_no_branch_for_the_next_attempt() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let root = top.join("repo");
        let git = Git::new("git");
        std::fs::create_dir(&root).unwrap();
        git.run(&root, &["init", "-q", "-b", "main"]).unwrap();
        git.run(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "base",
            ],
        )
        .unwrap();
        git.run(&root, &["branch", "fleet/r1"]).unwrap();
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let (worker, task) = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some("fleet/r1".into()),
                        ..Default::default()
                    },
                )?;
                let task = tasks::add(
                    tx,
                    &run,
                    &tasks::NewTask::work("feature", "t.md", "opus"),
                    Actor::Orchestrator,
                )?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "opus".into(),
                        ..Default::default()
                    },
                )?;
                Ok((workers::get(tx, &id)?, task))
            })
            .unwrap();
        let admin = root.join(".git").join("worktrees");
        std::fs::create_dir(&admin).unwrap();
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::create_dir(admin.join("probe")).is_ok() {
            return;
        }

        let failed = create_worktree(&mut store, &git, &worker, &task, "feat", None);
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(failed.is_err());
        assert!(!git.branch_exists(&root, "fleet/r1-T1-feat"));

        let wt = create_worktree(&mut store, &git, &worker, &task, "feat", None).unwrap();
        assert_eq!(wt.branch, "fleet/r1-T1-feat");
    }
}
