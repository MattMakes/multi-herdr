use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, Row};
use serde::Serialize;

use super::evidence;
use super::model::{Actor, EventKind, Origin, RunStatus, StepName, WorktreeStatus};
use super::sql_words::{self, word};
use super::status::Unsettled;
use super::store::optional;
use super::util::{self, About};
use crate::exeid::ExeIdentity;
use crate::workspace::paneshell::shell_word;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    pub run_id: String,
    pub project_id: String,
    pub project_root: String,
    pub slug: String,
    pub title: Option<String>,
    pub orchestrator_worker_id: Option<String>,
    pub workspace_id: Option<String>,
    pub base_branch: Option<String>,
    pub run_branch: Option<String>,
    pub remote: Option<String>,
    pub pr_number: Option<i64>,
    pub pr_url: Option<String>,
    pub finish_steps: Vec<String>,
    pub check_every_s: i64,
    pub stall_rounds: i64,
    pub heartbeat_every_s: i64,
    pub heartbeat_stale_s: i64,
    pub timer_tolerance_s: i64,
    pub max_attempts: i64,
    pub watchdog_pid: Option<i64>,
    pub watchdog_started: Option<i64>,
    pub watchdog_checkin_at: Option<String>,
    pub watchdog_version: Option<String>,
    pub watchdog_exe: Option<ExeIdentity>,
    pub status: String,
    pub origin: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub auto_spawn_paused: bool,
    pub auto_spawn_paused_reason: Option<String>,
    pub auto_merge: bool,
    pub merge_method: Option<String>,
    pub pr_merged_at: Option<String>,
    pub pr_merge_commit: Option<String>,
}

impl Run {
    pub fn steps(&self) -> Result<Vec<StepName>> {
        self.finish_steps
            .iter()
            .map(|s| StepName::parse(s))
            .collect()
    }

    pub fn reviews_code(&self) -> bool {
        let code_sweep = StepName::CodeSweep.as_str();
        self.finish_steps.iter().any(|step| step == code_sweep)
    }

    fn from_row(r: &Row<'_>) -> rusqlite::Result<Run> {
        Ok(Run {
            run_id: r.get("run_id")?,
            project_id: r.get("project_id")?,
            project_root: r.get("root")?,
            slug: r.get("slug")?,
            title: r.get("title")?,
            orchestrator_worker_id: r.get("orchestrator_worker_id")?,
            workspace_id: r.get("workspace_id")?,
            base_branch: r.get("base_branch")?,
            run_branch: r.get("run_branch")?,
            remote: r.get("remote")?,
            pr_number: r.get("pr_number")?,
            pr_url: r.get("pr_url")?,
            finish_steps: util::parse_json_list(
                r.get::<_, Option<String>>("finish_steps")?.as_deref(),
            ),
            check_every_s: r.get("check_every_s")?,
            stall_rounds: r.get("stall_rounds")?,
            heartbeat_every_s: r.get("heartbeat_every_s")?,
            heartbeat_stale_s: r.get("heartbeat_stale_s")?,
            timer_tolerance_s: r.get("timer_tolerance_s")?,
            max_attempts: r.get("max_attempts")?,
            watchdog_pid: r.get("watchdog_pid")?,
            watchdog_started: r.get("watchdog_started")?,
            watchdog_checkin_at: r.get("watchdog_checkin_at")?,
            watchdog_version: r.get("watchdog_version")?,
            watchdog_exe: r
                .get::<_, Option<String>>("watchdog_exe")?
                .and_then(|j| serde_json::from_str(&j).ok()),
            status: r.get("status")?,
            origin: r.get("origin")?,
            started_at: r.get("started_at")?,
            ended_at: r.get("ended_at")?,
            auto_spawn_paused: r.get("auto_spawn_paused")?,
            auto_spawn_paused_reason: r.get("auto_spawn_paused_reason")?,
            auto_merge: r.get("auto_merge")?,
            merge_method: r.get("merge_method")?,
            pr_merged_at: r.get("pr_merged_at")?,
            pr_merge_commit: r.get("pr_merge_commit")?,
        })
    }
}

const SELECT: &str =
    "SELECT r.*, p.root FROM runs r JOIN projects p ON p.project_id = r.project_id";

pub fn root_key(root: &Path) -> String {
    std::fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

pub fn ensure_project(conn: &Connection, root: &Path) -> Result<String> {
    let root = root_key(root);
    if let Some(id) = optional(conn.query_row(
        "SELECT project_id FROM projects WHERE root = ?1",
        [&root],
        |r| r.get::<_, String>(0),
    ))? {
        return Ok(id);
    }
    let id = util::new_id();
    conn.execute(
        "INSERT INTO projects (project_id, root, created_at) VALUES (?1, ?2, ?3)",
        params![id, root, util::now()],
    )?;
    Ok(id)
}

#[derive(Debug, Clone, Default)]
pub struct NewRun {
    pub slug: String,
    pub title: Option<String>,
    pub workspace_id: Option<String>,
    pub base_branch: Option<String>,
    pub run_branch: Option<String>,
    pub remote: Option<String>,
    pub base_commit: Option<String>,
    pub finish_steps: Vec<StepName>,
    pub thresholds: Thresholds,
    pub auto_merge: bool,
    pub merge_method: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Thresholds {
    pub check_every_s: Option<i64>,
    pub stall_rounds: Option<i64>,
    pub heartbeat_every_s: Option<i64>,
    pub heartbeat_stale_s: Option<i64>,
    pub timer_tolerance_s: Option<i64>,
    pub max_attempts: Option<i64>,
}

pub fn create(conn: &Connection, root: &Path, new: &NewRun) -> Result<Run> {
    if new.slug.trim().is_empty() {
        bail!("a run needs a slug");
    }
    if new.thresholds.max_attempts.is_some_and(|n| n < 1) {
        bail!("--max-attempts must be 1 or more");
    }
    let project = ensure_project(conn, root)?;
    let clash: Option<String> = optional(conn.query_row(
        &format!(
            "SELECT run_id FROM runs WHERE project_id = ?1 AND slug = ?2 AND status = {active}",
            active = word(RunStatus::Active)
        ),
        params![project, new.slug],
        |r| r.get(0),
    ))?;
    if let Some(id) = clash {
        bail!(
            "run '{}' is already active in this project ({id})",
            new.slug
        );
    }
    let steps = if new.finish_steps.is_empty() {
        super::model::default_finish_steps()
    } else {
        new.finish_steps.clone()
    };
    let words: Vec<String> = steps.iter().map(|s| s.as_str().to_string()).collect();
    let id = util::new_id();
    conn.execute(
        "INSERT INTO runs (run_id, project_id, slug, workspace_id, base_branch, run_branch,
            remote, finish_steps, status, origin, started_at, title, auto_merge, merge_method)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            id,
            project,
            new.slug,
            new.workspace_id,
            new.base_branch,
            new.run_branch,
            new.remote,
            util::json_list(&words),
            RunStatus::Active.as_str(),
            Origin::Native.as_str(),
            util::now(),
            new.title
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty()),
            new.auto_merge,
            new.merge_method,
        ],
    )?;
    let t = &new.thresholds;
    conn.execute(
        "UPDATE runs SET
            check_every_s = COALESCE(?2, check_every_s),
            stall_rounds = COALESCE(?3, stall_rounds),
            heartbeat_every_s = COALESCE(?4, heartbeat_every_s),
            heartbeat_stale_s = COALESCE(?5, heartbeat_stale_s),
            timer_tolerance_s = COALESCE(?6, timer_tolerance_s),
            max_attempts = COALESCE(?7, max_attempts)
         WHERE run_id = ?1",
        params![
            id,
            t.check_every_s,
            t.stall_rounds,
            t.heartbeat_every_s,
            t.heartbeat_stale_s,
            t.timer_tolerance_s,
            t.max_attempts
        ],
    )?;
    util::event(
        conn,
        &About {
            run: Some(&id),
            ..Default::default()
        },
        Actor::Orchestrator,
        EventKind::RunCreated,
        &format!(
            "Run {} created. Run branch: {}.{}",
            new.slug,
            new.run_branch.as_deref().unwrap_or("(none)"),
            new.base_commit
                .as_deref()
                .map(|c| format!("{BASE_COMMIT_LABEL}{c}."))
                .unwrap_or_default()
        ),
    )?;
    get(conn, &id)
}

const BASE_COMMIT_LABEL: &str = " Base commit: ";

pub(crate) fn recorded_base_commit(conn: &Connection, run_id: &str) -> Result<Option<String>> {
    let text: Option<String> = optional(conn.query_row(
        "SELECT text FROM events WHERE run_id = ?1 AND kind = ?2 ORDER BY event_id LIMIT 1",
        params![run_id, EventKind::RunCreated.as_str()],
        |r| r.get(0),
    ))?;
    Ok(text.and_then(|t| {
        let (_, rest) = t.split_once(BASE_COMMIT_LABEL)?;
        Some(rest.trim_end_matches('.').to_string())
    }))
}

pub const SOLO_PREFIX: &str = "solo-";

pub fn solo_slug(name: &str) -> String {
    format!("{SOLO_PREFIX}{name}")
}

pub fn opaque_id(name: &str) -> Option<&str> {
    name.split(|c: char| !c.is_ascii_hexdigit())
        .find(|part| part.len() >= 12 && part.contains(|c: char| c.is_ascii_digit()))
}

pub fn refuse_opaque_id(name: &str) -> Result<()> {
    match opaque_id(name) {
        Some(part) => bail!(
            "the name '{name}' holds the opaque id '{part}'. Give a name that says what the work is"
        ),
        None => Ok(()),
    }
}

pub fn is_solo(run: &Run) -> bool {
    run.slug.starts_with(SOLO_PREFIX)
}

#[cfg(test)]
pub fn solo_new_run(workspace: &str) -> NewRun {
    solo_run_named(workspace, workspace)
}

pub fn solo_run_named(workspace: &str, name: &str) -> NewRun {
    NewRun {
        slug: solo_slug(name),
        workspace_id: Some(workspace.to_string()),
        finish_steps: super::model::VerifyProfile::Minimal.steps(),
        ..Default::default()
    }
}

pub fn active_solo(conn: &Connection, root: &Path, workspace: &str) -> Result<Option<Run>> {
    Ok(of_project(conn, root)?.into_iter().find(|r| {
        is_solo(r)
            && r.workspace_id.as_deref() == Some(workspace)
            && r.status == RunStatus::Active.as_str()
    }))
}

pub fn refuse_a_2nd_workspace_run(conn: &Connection, root: &Path, new: &NewRun) -> Result<()> {
    let Some(ws) = new.workspace_id.as_deref() else {
        return Ok(());
    };
    if new.slug.starts_with(SOLO_PREFIX) {
        return Ok(());
    }
    let taken = of_project(conn, root)?.into_iter().find(|r| {
        r.status == RunStatus::Active.as_str()
            && !is_solo(r)
            && r.workspace_id.as_deref() == Some(ws)
    });
    match taken {
        Some(r) => bail!(
            "workspace {ws} already has active run {} ({}). A run belongs to 1 workspace. Close it with horch ledger run close --run {}, or run horch ledger run new in another workspace",
            r.slug,
            r.run_id,
            shell_word(&r.slug)
        ),
        None => Ok(()),
    }
}

pub fn get(conn: &Connection, run_id: &str) -> Result<Run> {
    conn.query_row(
        &format!("{SELECT} WHERE r.run_id = ?1"),
        [run_id],
        Run::from_row,
    )
    .with_context(|| format!("no run {run_id}"))
}

pub fn of_project(conn: &Connection, root: &Path) -> Result<Vec<Run>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE p.root = ?1 ORDER BY r.started_at DESC, r.rowid DESC"
    ))?;
    let rows = stmt
        .query_map([root_key(root)], Run::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn active_in(conn: &Connection, workspace: &str) -> Result<Vec<Run>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} WHERE r.workspace_id = ?1 AND r.status = ?2 ORDER BY r.started_at DESC, r.rowid DESC"
    ))?;
    let rows = stmt
        .query_map([workspace, RunStatus::Active.as_str()], Run::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn resolve(
    conn: &Connection,
    root: &Path,
    explicit: Option<&str>,
    workspace: Option<&str>,
) -> Result<(Run, Option<String>)> {
    let runs = of_project(conn, root)?;
    match explicit.filter(|k| !k.is_empty()) {
        Some(key) => by_key(conn, root, &runs, key).map(|r| (r, None)),
        None => the_active(&runs, root, workspace),
    }
}

fn the_active(runs: &[Run], root: &Path, workspace: Option<&str>) -> Result<(Run, Option<String>)> {
    let active: Vec<&Run> = runs
        .iter()
        .filter(|r| r.status == RunStatus::Active.as_str())
        .collect();
    let own: Vec<&Run> = active
        .iter()
        .copied()
        .filter(|r| workspace.is_some() && r.workspace_id.as_deref() == workspace)
        .collect();
    let (own, active) = (planned_first(own), planned_first(active));
    match (own.as_slice(), active.as_slice()) {
        ([one], _) => Ok(((*one).clone(), None)),
        ([], [one]) => Ok(((*one).clone(), other_workspace_note(one, workspace))),
        (_, []) => bail!(
            "no active run in {}. Create one: horch ledger run new <slug>",
            root.display()
        ),
        (mine, all) => bail!(
            "{}",
            ambiguous_runs(if mine.is_empty() { all } else { mine }, root)
        ),
    }
}

pub fn planned_first(mut runs: Vec<&Run>) -> Vec<&Run> {
    if runs.iter().any(|r| !is_solo(r)) {
        runs.retain(|r| !is_solo(r));
    }
    runs
}

fn other_workspace_note(one: &Run, workspace: Option<&str>) -> Option<String> {
    workspace
        .filter(|ws| one.workspace_id.as_deref() != Some(*ws))
        .map(|ws| {
            format!(
                "NOTE: this command uses run {} of workspace {}, not of this workspace {ws}. Name a run with --run <slug>.",
                one.slug,
                one.workspace_id.as_deref().unwrap_or("(none)")
            )
        })
}

fn ambiguous_runs(many: &[&Run], root: &Path) -> String {
    format!(
        "{} active runs in {}: {}. Name one with --run <slug>, or close one with horch ledger run close --run <slug>",
        many.len(),
        root.display(),
        many.iter()
            .map(|r| match &r.workspace_id {
                Some(ws) => format!("{} (workspace {ws})", r.slug),
                None => r.slug.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn by_key(conn: &Connection, root: &Path, runs: &[Run], key: &str) -> Result<Run> {
    runs.iter()
        .find(|r| r.run_id == key)
        .cloned()
        .or_else(|| by_slug(runs, key))
        .or_else(|| get(conn, key).ok())
        .with_context(|| format!("no run '{key}' in {}", root.display()))
}

fn by_slug(runs: &[Run], key: &str) -> Option<Run> {
    let same: Vec<&Run> = runs.iter().filter(|r| r.slug == key).collect();
    same.iter()
        .find(|r| r.status == RunStatus::Active.as_str())
        .or(same.first())
        .map(|r| (*r).clone())
}

pub fn set_orchestrator(conn: &Connection, run_id: &str, worker_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE runs SET orchestrator_worker_id = ?2 WHERE run_id = ?1",
        params![run_id, worker_id],
    )?;
    Ok(())
}

pub fn set_pr(conn: &Connection, run_id: &str, number: i64, url: &str) -> Result<()> {
    conn.execute(
        "UPDATE runs SET pr_number = ?2, pr_url = ?3 WHERE run_id = ?1",
        params![run_id, number, url],
    )?;
    Ok(())
}

pub fn close(conn: &Connection, run_id: &str, status: RunStatus) -> Result<()> {
    conn.execute(
        "UPDATE runs SET status = ?2, ended_at = ?3 WHERE run_id = ?1",
        params![run_id, status.as_str(), util::now()],
    )?;
    Ok(())
}

const PARKED: &[WorktreeStatus] = &[
    WorktreeStatus::Landed,
    WorktreeStatus::CleanupFailed,
    WorktreeStatus::Unlanded,
    WorktreeStatus::Abandoned,
];

fn parked_on_disk(conn: &Connection, run_id: &str) -> Result<Vec<(String, Option<String>)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT w.path, w.decision FROM worktrees w LEFT JOIN tasks t ON t.task_id = w.task_id
         LEFT JOIN worktree_modes m ON m.worktree_id = w.worktree_id
         WHERE (t.run_id = ?1 OR m.run_id = ?1) AND w.status IN ({parked})
         ORDER BY w.created_at, w.rowid",
        parked = sql_words::list(PARKED)
    ))?;
    let rows = stmt
        .query_map([run_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, Option<String>)>>>()?;
    Ok(rows
        .into_iter()
        .filter(|(p, _)| std::path::Path::new(p).exists())
        .collect())
}

pub fn parked_worktrees(conn: &Connection, run_id: &str) -> Result<Vec<String>> {
    Ok(parked_on_disk(conn, run_id)?
        .into_iter()
        .map(|p| p.0)
        .collect())
}

pub fn parked_message(run: &Run, parked: &[String]) -> String {
    format!(
        "run {} has {} parked worktrees with no decision: {}. The run stays open until you decide about each worktree, also about an empty one, because run close does not check a worktree for work that would be lost. Run horch worktree triage, fill in its reply table, then run horch worktree triage apply <reply>",
        run.slug,
        parked.len(),
        parked.join(", ")
    )
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Closed {
    pub status: String,
    pub cancelled: Vec<(String, Option<String>)>,
    pub parked: Vec<String>,
    pub notes: Vec<String>,
}

pub fn close_run(conn: &Connection, run: &Run, abandon: Option<&str>) -> Result<Closed> {
    close_inner(conn, run, abandon, None)
}

fn abandon_open_work(
    conn: &Connection,
    run: &Run,
    reason: &str,
) -> Result<Vec<(String, Option<String>)>> {
    let mut cancelled = Vec::new();
    for t in super::tasks::of_run(conn, &run.run_id)? {
        if matches!(t.status.as_str(), "queued" | "running" | "landing") {
            let holder = t.current_worker_id.clone();
            super::tasks::cancel(conn, &t, &format!("run abandoned: {reason}"))?;
            cancelled.push((t.short(), holder));
        }
    }
    conn.execute(
        &format!(
            "UPDATE worktrees SET status = {abandoned}, reason = ?2
             WHERE status IN ({open}) AND task_id IN
                (SELECT task_id FROM tasks WHERE run_id = ?1)",
            abandoned = word(WorktreeStatus::Abandoned),
            open = sql_words::list(sql_words::WORKTREES_OPEN)
        ),
        params![run.run_id, format!("run abandoned: {reason}")],
    )?;
    Ok(cancelled)
}

fn close_inner(
    conn: &Connection,
    run: &Run,
    abandon: Option<&str>,
    guards: Option<&CloseGuards>,
) -> Result<Closed> {
    if run.status != RunStatus::Active.as_str() {
        bail!("run {} is already {}", run.slug, run.status);
    }
    let cancelled = match abandon {
        Some(reason) => abandon_open_work(conn, run, reason)?,
        None => Vec::new(),
    };
    let (parked, open): (Vec<Unsettled>, Vec<Unsettled>) =
        super::status::unsettled(conn, &run.run_id)?
            .into_iter()
            .partition(|u| matches!(u, Unsettled::Parked { .. }));
    if !open.is_empty() {
        let open: Vec<String> = open.iter().map(|u| u.to_string()).collect();
        bail!(
            "run {} still has open work: {}. Finish or cancel it, or run horch ledger run close --run {} --abandon \"<reason>\"",
            run.slug,
            open.join(", "),
            shell_word(&run.slug)
        );
    }
    let parked: Vec<String> = parked
        .into_iter()
        .filter_map(|u| match u {
            Unsettled::Parked { path, .. } => Some(path),
            _ => None,
        })
        .collect();
    if !parked.is_empty() {
        if abandon.is_none() {
            bail!("{}", parked_message(run, &parked));
        }
        return Ok(Closed {
            status: RunStatus::Active.as_str().to_string(),
            cancelled,
            parked,
            notes: Vec::new(),
        });
    }
    let notes = match (guards, abandon) {
        (Some(g), None) => {
            let notes = check_guards(conn, run, g)?;
            if let Some(reason) = &g.pr_declined {
                conn.execute(
                    "UPDATE runs SET pr_declined_reason = ?2 WHERE run_id = ?1",
                    params![run.run_id, reason],
                )?;
            }
            notes
        }
        (_, Some(_)) => open_pr_note(run).into_iter().collect(),
        (None, None) => Vec::new(),
    };
    let status = if abandon.is_some() {
        RunStatus::Abandoned
    } else {
        RunStatus::Done
    };
    close(conn, &run.run_id, status)?;
    super::orchestrator::record_stop(conn, &run.run_id)?;
    if let Some(orch) = &run.orchestrator_worker_id {
        super::workers::end(
            conn,
            orch,
            super::model::WorkerStatus::Done,
            "the run was closed",
            None,
        )?;
    }
    util::event(
        conn,
        &About {
            run: Some(&run.run_id),
            ..Default::default()
        },
        Actor::Orchestrator,
        EventKind::Note,
        &match abandon {
            Some(r) => format!("Run {} closed as abandoned: {r}", run.slug),
            None => format!("Run {} closed as done.", run.slug),
        },
    )?;
    Ok(Closed {
        status: status.as_str().to_string(),
        cancelled,
        parked: Vec::new(),
        notes,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gate {
    pub gate_id: i64,
    pub run_id: String,
    pub tip_sha: String,
    pub command: String,
    pub exit_code: Option<i64>,
    pub log_path: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
}

impl Gate {
    pub fn passed(&self) -> bool {
        self.exit_code == Some(0)
    }

    fn from_row(r: &Row<'_>) -> rusqlite::Result<Gate> {
        Ok(Gate {
            gate_id: r.get("gate_id")?,
            run_id: r.get("run_id")?,
            tip_sha: r.get("tip_sha")?,
            command: r.get("command")?,
            exit_code: r.get("exit_code")?,
            log_path: r.get("log_path")?,
            started_at: r.get("started_at")?,
            ended_at: r.get("ended_at")?,
        })
    }
}

pub fn record_gate(conn: &Connection, g: &Gate) -> Result<Gate> {
    conn.execute(
        "INSERT INTO run_gates (run_id, tip_sha, command, exit_code, log_path, started_at, ended_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            g.run_id,
            g.tip_sha,
            g.command,
            g.exit_code,
            g.log_path,
            g.started_at,
            g.ended_at
        ],
    )?;
    let id = conn.last_insert_rowid();
    gate_worktree_row(conn, &get(conn, &g.run_id)?, &g.tip_sha)?;
    util::event(
        conn,
        &About {
            run: Some(&g.run_id),
            ..Default::default()
        },
        Actor::Orchestrator,
        EventKind::Note,
        &format!(
            "Run gate on {}: `{}` exit {}.",
            g.tip_sha,
            g.command,
            g.exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "none".into())
        ),
    )?;
    conn.query_row(
        "SELECT * FROM run_gates WHERE gate_id = ?1",
        [id],
        Gate::from_row,
    )
    .context("reading the run gate back")
}

fn gate_name(run: &Run) -> String {
    format!("_gate-{}", run.slug)
}

fn gate_worktree_row(conn: &Connection, run: &Run, tip: &str) -> Result<()> {
    let path = gate_dir(run).to_string_lossy().into_owned();
    let base = run.run_branch.as_deref().unwrap_or_default();
    let open = word(WorktreeStatus::Open);
    let found: Option<String> = optional(conn.query_row(
        "SELECT worktree_id FROM worktrees WHERE path = ?1",
        [&path],
        |r| r.get(0),
    ))?;
    let id = match found {
        Some(id) => {
            conn.execute(
                &format!(
                    "UPDATE worktrees SET base = ?2, base_commit = ?3, status = {open},
                        cleaned_at = NULL, reason = NULL WHERE worktree_id = ?1"
                ),
                params![id, base, tip],
            )?;
            id
        }
        None => {
            let id = util::new_id();
            conn.execute(
                &format!(
                    "INSERT INTO worktrees (worktree_id, task_id, worker_id, repo_root, path,
                        branch, base, base_commit, status, origin, created_at)
                     VALUES (?1, NULL, NULL, ?2, ?3, '(detached)', ?4, ?5, {open}, 'native', ?6)"
                ),
                params![id, run.project_root, path, base, tip, util::now()],
            )?;
            id
        }
    };
    conn.execute(
        "INSERT INTO worktree_modes (worktree_id, run_id, name, scratch) VALUES (?1, ?2, ?3, 1)
         ON CONFLICT(worktree_id) DO UPDATE SET run_id = ?2, name = ?3, scratch = 1",
        params![id, run.run_id, gate_name(run)],
    )?;
    Ok(())
}

pub(super) fn open_gate_folder(conn: &Connection, run: &Run) -> Result<Option<String>> {
    optional(conn.query_row(
        &format!(
            "SELECT w.worktree_id FROM worktrees w
             JOIN worktree_modes m ON m.worktree_id = w.worktree_id
             WHERE m.run_id = ?1 AND m.name = ?2 AND m.scratch = 1 AND w.status = {open}",
            open = word(WorktreeStatus::Open)
        ),
        params![run.run_id, gate_name(run)],
        |r| r.get(0),
    ))
}

pub(super) fn record_gate_folder_removed(conn: &Connection, worktree_id: &str) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE worktrees SET status = {cleaned}, reason = NULL, cleaned_at = ?2
             WHERE worktree_id = ?1",
            cleaned = word(WorktreeStatus::Cleaned)
        ),
        params![worktree_id, util::now()],
    )?;
    Ok(())
}

pub fn last_gate(conn: &Connection, run_id: &str, tip: &str) -> Result<Option<Gate>> {
    optional(conn.query_row(
        "SELECT * FROM run_gates WHERE run_id = ?1 AND tip_sha = ?2
         ORDER BY gate_id DESC LIMIT 1",
        params![run_id, tip],
        Gate::from_row,
    ))
}

pub fn gate_dir(run: &Run) -> std::path::PathBuf {
    Path::new(&run.project_root)
        .join(".worktrees")
        .join(format!("_gate-{}", run.slug))
}

fn checkout_tip(git: &super::git::Git, root: &Path, dir: &Path, tip: &str) -> Result<()> {
    if dir.join(".git").exists() {
        let dirty = git.dirty(dir)?;
        if !dirty.is_empty() {
            bail!(
                "the gate folder {} has changes: {}. A check must not leave changes. Remove them, then run horch ledger run gate again",
                dir.display(),
                dirty.join(", ")
            );
        }
        git.run(dir, &["checkout", "-q", "--detach", tip])?;
    } else {
        let d = dir.to_string_lossy();
        git.run(root, &["worktree", "add", "--detach", &d, tip])?;
    }
    Ok(())
}

pub fn run_gate(
    git: &super::git::Git,
    shell: &Path,
    run: &Run,
    command: &str,
    log_dir: &Path,
) -> Result<Gate> {
    use std::io::Write;
    let branch = run.run_branch.as_deref().with_context(|| {
        format!(
            "run {} has no run branch, so it has no tip to gate",
            run.slug
        )
    })?;
    let root = Path::new(&run.project_root);
    let tip = git.rev(root, branch)?;
    let dir = gate_dir(run);
    checkout_tip(git, root, &dir, &tip)?;
    std::fs::create_dir_all(log_dir).with_context(|| format!("creating {}", log_dir.display()))?;
    let log = log_dir.join(format!(
        "gate-{}-{}.log",
        run.slug,
        &tip[..tip.len().min(12)]
    ));
    let mut file =
        evidence::create_log(&log).with_context(|| format!("creating {}", log.display()))?;
    writeln!(file, "$ {command}\n# in {} at {tip}", dir.display())?;
    let started_at = util::now();
    let mut cmd = std::process::Command::new(shell);
    cmd.arg("-c")
        .arg(command)
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file.try_clone()?);
    crate::runtime::process::scrub_child_env(&mut cmd);
    let status = cmd
        .status()
        .with_context(|| format!("running the run check `{command}`"))?;
    writeln!(file, "\n# exit: {:?}", status.code())?;
    Ok(Gate {
        gate_id: 0,
        run_id: run.run_id.clone(),
        tip_sha: tip,
        command: command.to_string(),
        exit_code: status.code().map(i64::from),
        log_path: Some(log.to_string_lossy().into_owned()),
        started_at,
        ended_at: Some(util::now()),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum PrCheck {
    NotApplicable(String),
    Merged(i64),
    Unmerged { number: i64, state: String },
    Missing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CloseGuards {
    pub tip: Option<String>,
    pub pr: PrCheck,
    pub pr_declined: Option<String>,
}

fn no_landed_commits(conn: &Connection, run: &Run, tip: &str) -> Result<Option<String>> {
    let unmoved = recorded_base_commit(conn, &run.run_id)?.is_some_and(|base| base == tip);
    Ok(unmoved.then(|| {
        format!(
            "NOTE: no commits landed on {} beyond {} (tip {tip}), so the run gate is not applicable.",
            run.run_branch.as_deref().unwrap_or("(none)"),
            run.base_branch.as_deref().unwrap_or("its base commit")
        )
    }))
}

fn local_only_note(run: &Run, tip: Option<&str>) -> Option<String> {
    let (None, Some(branch), Some(tip)) = (&run.remote, &run.run_branch, tip) else {
        return None;
    };
    Some(format!(
        "NOTE: run {} is local only and pushed nothing. Its result is the local branch {branch} at {tip}.",
        run.slug
    ))
}

fn check_guards(conn: &Connection, run: &Run, g: &CloseGuards) -> Result<Vec<String>> {
    let mut notes: Vec<String> = gate_note(conn, run, g.tip.as_deref())?
        .into_iter()
        .collect();
    notes.extend(pr_note(run, g)?);
    notes.extend(local_only_note(run, g.tip.as_deref()));
    Ok(notes)
}

fn gate_note(conn: &Connection, run: &Run, tip: Option<&str>) -> Result<Option<String>> {
    let Some(tip) = tip else {
        return Ok(Some(format!(
            "NOTE: run {} has no run branch, so the run gate is not applicable.",
            run.slug
        )));
    };
    if let Some(note) = no_landed_commits(conn, run, tip)? {
        return Ok(Some(note));
    }
    match last_gate(conn, &run.run_id, tip)? {
        Some(gate) if gate.passed() => Ok(None),
        Some(gate) => bail!(
            "run {} has no passing gate on its tip {tip}: the last gate `{}` ended with exit {}; read {}. Fix the run branch, then run horch ledger run gate --run {}",
            run.slug,
            gate.command,
            gate.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "none".into()),
            gate.log_path.as_deref().unwrap_or("(no log)"),
            shell_word(&run.slug)
        ),
        None => bail!(
            "run {} has no gate on its tip {tip}. Run horch ledger run gate --run {}",
            run.slug,
            shell_word(&run.slug)
        ),
    }
}

fn pr_note(run: &Run, g: &CloseGuards) -> Result<Option<String>> {
    let mut note = None;
    let missing = match &g.pr {
        PrCheck::NotApplicable(why) => {
            note = Some(format!("NOTE: the PR condition is not applicable: {why}."));
            None
        }
        PrCheck::Merged(_) => None,
        PrCheck::Unmerged { number, state } => {
            Some(format!("its PR #{number} is {state}, not merged"))
        }
        PrCheck::Missing => Some("it has no PR".to_string()),
    };
    match (missing, &g.pr_declined) {
        (Some(why), None) => bail!(
            "run {} cannot close: {why}. Merge the PR, or run horch ledger run close --run {} --pr-declined \"<reason>\"",
            run.slug,
            shell_word(&run.slug)
        ),
        (Some(_), Some(reason)) => Ok(Some(format!("NOTE: the PR is declined: {reason}."))),
        (None, _) => Ok(note),
    }
}

fn open_pr_note(run: &Run) -> Option<String> {
    let (Some(number), Some(branch), None) = (run.pr_number, &run.run_branch, &run.pr_merged_at)
    else {
        return None;
    };
    let url = run.pr_url.as_deref().unwrap_or("no recorded URL");
    Some(format!(
        "NOTE: horch does not close PR #{number} ({url}) or delete its remote branch {branch}: they stay open. To close the PR and delete the remote and the local branch, run gh pr close {} --delete-branch",
        shell_word(branch)
    ))
}

pub fn close_run_with(
    conn: &Connection,
    run: &Run,
    abandon: Option<&str>,
    guards: &CloseGuards,
) -> Result<Closed> {
    close_inner(conn, run, abandon, Some(guards))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::git::Git;
    use crate::taskledger::store::Store;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn commit(root: &Path, file: &str) -> String {
        std::fs::write(root.join(file), file).unwrap();
        git(root, &["add", file]);
        git(root, &["commit", "-qm", file]);
        git(root, &["rev-parse", "HEAD"])
    }

    fn world() -> (tempfile::TempDir, Store, Run) {
        world_with(true)
    }

    fn world_with(record_base: bool) -> (tempfile::TempDir, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        let base = commit(&root, "a");
        git(&root, &["branch", "fleet/r1"]);
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some("fleet/r1".into()),
                        base_commit: record_base.then_some(base.clone()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        git(&root, &["checkout", "-q", "fleet/r1"]);
        commit(&root, "landed");
        git(&root, &["checkout", "-q", "main"]);
        (dir, store, run)
    }

    fn close_without_pr(store: &Store, run: &Run, tip: &str) -> Result<Closed> {
        let na = PrCheck::NotApplicable("the run has no remote".into());
        close_run_with(store.conn(), run, None, &guards(tip, na, None))
    }

    fn merge_run_branch(root: &Path) -> String {
        git(root, &["merge", "-q", "--no-ff", "-m", "merge", "fleet/r1"]);
        git(root, &["rev-parse", "fleet/r1"])
    }

    #[test]
    fn t262_a_merged_run_branch_with_commits_and_no_gate_is_refused() {
        let (_dir, store, run) = world();
        let tip = merge_run_branch(Path::new(&run.project_root));
        let err = close_without_pr(&store, &run, &tip).unwrap_err();
        assert!(err.to_string().contains("has no gate on its tip"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_of_a_refused_close_quote_the_run() {
        use crate::taskledger::tasks::{self, NewTask};
        let (dir, mut store, mut run) = world();
        run.slug = "a $(b) `c` d'e\nf".into();
        let quoted = "--run 'a $(b) `c` d'\\''e\nf'";
        let tip = merge_run_branch(Path::new(&run.project_root));
        let refused = |store: &Store, run: &Run| {
            let err = close_without_pr(store, run, &tip).unwrap_err();
            err.to_string()
        };

        let no_gate = refused(&store, &run);
        assert!(
            no_gate.ends_with(&format!("run gate {quoted}")),
            "{no_gate}"
        );
        gate(&mut store, &run, "false", &dir.path().join("logs"));
        let failed = refused(&store, &run);
        assert!(failed.ends_with(&format!("run gate {quoted}")), "{failed}");

        let no_pr = pr_note(&run, &guards(&tip, PrCheck::Missing, None)).unwrap_err();
        let close = format!("run close {quoted} --pr-declined");
        assert!(no_pr.to_string().contains(&close), "{no_pr}");

        let task = NewTask::work("a", "a.md", "dev");
        store
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        let open = close_run(store.conn(), &run, None).unwrap_err();
        let close = format!("run close {quoted} --abandon");
        assert!(open.to_string().contains(&close), "{open}");
    }

    #[cfg(unix)]
    #[test]
    fn the_refusal_of_a_2nd_run_quotes_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = |slug: &str| NewRun {
            slug: slug.into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        };
        store
            .immediate(|tx| create(tx, dir.path(), &new("a $(b) `c` d'e\nf")))
            .unwrap();
        let refused = refuse_a_2nd_workspace_run(store.conn(), dir.path(), &new("r2"));
        let refused = refused.unwrap_err().to_string();
        let command = "run close --run 'a $(b) `c` d'\\''e\nf', or";
        assert!(refused.contains(command), "{refused}");
    }

    #[test]
    fn t262_a_merged_run_branch_with_a_passing_gate_closes() {
        let (dir, mut store, run) = world();
        let tip = merge_run_branch(Path::new(&run.project_root));
        gate(&mut store, &run, "true", &dir.path().join("logs"));
        let closed = close_without_pr(&store, &run, &tip).unwrap();
        assert_eq!(closed.status, "done");
        assert!(
            !closed.notes.iter().any(|n| n.contains("no commits landed")),
            "{:?}",
            closed.notes
        );
    }

    #[test]
    fn t262_nothing_landed_closes_with_the_note_when_the_base_moved_on() {
        let (_dir, store, run) = world();
        let root = Path::new(&run.project_root);
        let base = git(root, &["rev-parse", "main"]);
        commit(root, "moved");
        git(root, &["branch", "-f", "fleet/r1", &base]);
        let closed = close_without_pr(&store, &run, &base).unwrap();
        assert_eq!(closed.status, "done");
        assert_eq!(
            closed.notes[0],
            format!("NOTE: no commits landed on fleet/r1 beyond main (tip {base}), so the run gate is not applicable.")
        );
    }

    #[test]
    fn t262_a_run_with_no_recorded_base_commit_needs_the_gate() {
        let (_dir, store, run) = world_with(false);
        let root = Path::new(&run.project_root);
        git(root, &["branch", "-f", "fleet/r1", "main"]);
        let tip = git(root, &["rev-parse", "fleet/r1"]);
        let err = close_without_pr(&store, &run, &tip).unwrap_err();
        assert!(err.to_string().contains("has no gate on its tip"), "{err}");
    }

    fn gate(store: &mut Store, run: &Run, command: &str, logs: &Path) -> Gate {
        let ran = run_gate(&Git::new("git"), Path::new("/bin/sh"), run, command, logs).unwrap();
        store.immediate(|tx| record_gate(tx, &ran)).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_run_gate_replaces_a_link_at_the_place_of_its_log() {
        let (dir, _store, run) = world();
        let logs = dir.path().join("logs");
        let other = dir.path().join("other-file");
        let gate = || run_gate(&Git::new("git"), Path::new("/bin/sh"), &run, "true", &logs);
        let log = std::path::PathBuf::from(gate().unwrap().log_path.unwrap());
        std::fs::remove_file(&log).unwrap();
        std::fs::write(&other, "keep").unwrap();
        std::os::unix::fs::symlink(&other, &log).unwrap();

        gate().unwrap();

        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
        assert!(std::fs::symlink_metadata(&log).unwrap().is_file());
    }

    fn guards(tip: &str, pr: PrCheck, declined: Option<&str>) -> CloseGuards {
        CloseGuards {
            tip: Some(tip.to_string()),
            pr,
            pr_declined: declined.map(str::to_string),
        }
    }

    #[test]
    fn trf_19_run_gate_runs_the_check_on_the_run_branch_tip_and_records_it() {
        let (dir, mut store, run) = world();
        let root = Path::new(&run.project_root);
        git(root, &["checkout", "-q", "fleet/r1"]);
        let tip = commit(root, "b");
        git(root, &["checkout", "-q", "main"]);
        let logs = dir.path().join("logs");
        let g = gate(&mut store, &run, "test -f b && echo gate-ran", &logs);
        assert_eq!(g.tip_sha, tip);
        assert_eq!(g.command, "test -f b && echo gate-ran");
        assert_eq!(g.exit_code, Some(0));
        assert!(g.passed());
        assert!(g.ended_at.is_some());
        let log = std::fs::read_to_string(g.log_path.as_deref().unwrap()).unwrap();
        assert!(log.contains("gate-ran"), "{log}");
        assert_eq!(
            last_gate(store.conn(), &run.run_id, &tip).unwrap(),
            Some(g.clone())
        );

        let red = gate(&mut store, &run, "exit 3", &logs);
        assert_eq!(red.exit_code, Some(3));
        assert!(!red.passed());
        assert_eq!(
            last_gate(store.conn(), &run.run_id, &tip)
                .unwrap()
                .unwrap()
                .gate_id,
            red.gate_id
        );
        let rows: i64 = store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM run_gates WHERE run_id = ?1",
                [&run.run_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2);
    }

    #[test]
    fn trf_20_close_refuses_without_a_passing_gate_on_the_current_tip() {
        let (dir, mut store, run) = world();
        let root = Path::new(&run.project_root);
        let na = || PrCheck::NotApplicable("the run has no remote".into());
        let tip = git(root, &["rev-parse", "fleet/r1"]);
        let err = close_run_with(store.conn(), &run, None, &guards(&tip, na(), None)).unwrap_err();
        assert!(err.to_string().contains("has no gate on its tip"), "{err}");

        let logs = dir.path().join("logs");
        gate(&mut store, &run, "false", &logs);
        let err = close_run_with(store.conn(), &run, None, &guards(&tip, na(), None)).unwrap_err();
        assert!(err.to_string().contains("no passing gate"), "{err}");

        gate(&mut store, &run, "true", &logs);
        git(root, &["checkout", "-q", "fleet/r1"]);
        let new_tip = commit(root, "c");
        let err =
            close_run_with(store.conn(), &run, None, &guards(&new_tip, na(), None)).unwrap_err();
        assert!(err.to_string().contains(&new_tip), "{err}");

        let closed = close_run_with(store.conn(), &run, None, &guards(&tip, na(), None)).unwrap();
        assert_eq!(closed.status, "done");
        assert_eq!(
            closed.notes,
            [
                "NOTE: the PR condition is not applicable: the run has no remote.".to_string(),
                format!("NOTE: run r1 is local only and pushed nothing. Its result is the local branch fleet/r1 at {tip}."),
            ]
        );
    }

    #[test]
    fn fu_a10_close_of_a_run_with_a_remote_prints_no_local_note() {
        let (dir, mut store, run) = world();
        store
            .conn()
            .execute(
                "UPDATE runs SET remote = 'origin' WHERE run_id = ?1",
                [&run.run_id],
            )
            .unwrap();
        let run = get(store.conn(), &run.run_id).unwrap();
        let tip = gate(&mut store, &run, "true", &dir.path().join("logs")).tip_sha;
        let closed = close_run_with(
            store.conn(),
            &run,
            None,
            &guards(&tip, PrCheck::Merged(3), None),
        )
        .unwrap();
        assert!(
            !closed.notes.iter().any(|n| n.contains("local only")),
            "{:?}",
            closed.notes
        );
    }

    #[test]
    fn fu_a32_close_of_a_run_with_no_landed_commits_needs_no_gate() {
        let (_dir, store, run) = world();
        let root = Path::new(&run.project_root);
        git(root, &["branch", "-f", "fleet/r1", "main"]);
        let tip = git(root, &["rev-parse", "fleet/r1"]);
        let na = PrCheck::NotApplicable("the run has no remote".into());
        let closed = close_run_with(store.conn(), &run, None, &guards(&tip, na, None)).unwrap();
        assert_eq!(closed.status, "done");
        assert_eq!(
            closed.notes[0],
            format!("NOTE: no commits landed on fleet/r1 beyond main (tip {tip}), so the run gate is not applicable.")
        );
    }

    #[test]
    fn trf_20_close_refuses_while_the_pr_is_neither_merged_nor_declined() {
        let (dir, mut store, run) = world();
        let logs = dir.path().join("logs");
        let tip = gate(&mut store, &run, "true", &logs).tip_sha;
        let open = || PrCheck::Unmerged {
            number: 7,
            state: "open".into(),
        };
        let err =
            close_run_with(store.conn(), &run, None, &guards(&tip, open(), None)).unwrap_err();
        assert!(
            err.to_string().contains("PR #7 is open, not merged"),
            "{err}"
        );
        assert!(err.to_string().contains("--pr-declined"), "{err}");
        let err = close_run_with(
            store.conn(),
            &run,
            None,
            &guards(&tip, PrCheck::Missing, None),
        )
        .unwrap_err();
        assert!(err.to_string().contains("it has no PR"), "{err}");
        assert_eq!(get(store.conn(), &run.run_id).unwrap().status, "active");

        let merged = close_run_with(
            store.conn(),
            &run,
            None,
            &guards(&tip, PrCheck::Merged(7), None),
        );
        assert_eq!(merged.unwrap().status, "done");

        let (dir, mut store, run) = world();
        let tip = gate(&mut store, &run, "true", &dir.path().join("logs")).tip_sha;
        let closed = close_run_with(
            store.conn(),
            &run,
            None,
            &guards(&tip, open(), Some("superseded by #9")),
        )
        .unwrap();
        assert_eq!(closed.status, "done");
        let reason: Option<String> = store
            .conn()
            .query_row(
                "SELECT pr_declined_reason FROM runs WHERE run_id = ?1",
                [&run.run_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(reason.as_deref(), Some("superseded by #9"));
    }

    fn gate_rows(store: &Store, run: &Run) -> Vec<(String, i64, String)> {
        let mut stmt = store
            .conn()
            .prepare(
                "SELECT w.status, m.scratch, m.run_id FROM worktrees w
                 JOIN worktree_modes m ON m.worktree_id = w.worktree_id WHERE w.path = ?1",
            )
            .unwrap();
        stmt.query_map([gate_dir(run).to_string_lossy()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    }

    fn run_with_a_gate_folder() -> (tempfile::TempDir, Store, Run, String) {
        let (dir, mut store, run) = world();
        let tip = gate(&mut store, &run, "true", &dir.path().join("logs")).tip_sha;
        assert!(gate_dir(&run).exists());
        (dir, store, run, tip)
    }

    fn remove_gate_folder(store: &mut Store, git: &Git, run: &Run) -> Result<()> {
        super::super::worktree_ops::remove_gate_folder(store, git, run)
    }

    #[test]
    fn trf_19_the_gate_folder_is_1_scratch_row_reused_and_removed_after_the_close() {
        let (dir, mut store, run, tip) = run_with_a_gate_folder();
        let row = |status: &str| vec![(status.to_string(), 1, run.run_id.clone())];
        assert_eq!(gate_rows(&store, &run), row("open"));
        gate(&mut store, &run, "true", &dir.path().join("logs"));
        assert_eq!(
            gate_rows(&store, &run),
            row("open"),
            "the next gate reuses the row"
        );
        assert!(super::super::status::unsettled(store.conn(), &run.run_id)
            .unwrap()
            .is_empty());

        let closed = close_without_pr(&store, &run, &tip).unwrap();
        assert_eq!(closed.status, "done");
        remove_gate_folder(&mut store, &Git::new("git"), &run).unwrap();
        assert!(!gate_dir(&run).exists());
        assert_eq!(gate_rows(&store, &run), row("cleaned"));
    }

    #[test]
    fn trf_52_a_git_spawn_error_keeps_the_gate_folder_and_the_next_removal_works() {
        let (dir, mut store, run, _) = run_with_a_gate_folder();
        let missing = Git::new(dir.path().join("no-such-git"));
        remove_gate_folder(&mut store, &missing, &run).unwrap_err();
        assert!(gate_dir(&run).exists(), "the gate folder stays");
        assert_eq!(gate_rows(&store, &run)[0].0, "open");

        remove_gate_folder(&mut store, &Git::new("git"), &run).unwrap();
        assert!(!gate_dir(&run).exists());
        assert_eq!(gate_rows(&store, &run)[0].0, "cleaned");
    }

    #[test]
    fn a_removal_that_died_halfway_is_finished_by_the_next_one() {
        use super::super::worktree_ops::intent::{self, Intent};
        let (_dir, mut store, run, _) = run_with_a_gate_folder();
        let id = open_gate_folder(store.conn(), &run).unwrap().unwrap();
        let row = super::super::finish::worktree(store.conn(), &id).unwrap();
        let begun = Intent::Drop {
            why: "the run was closed".into(),
            keep_branch: true,
            earlier_reason: None,
        };
        intent::record(store.conn(), &row, &begun).unwrap();
        std::fs::remove_file(gate_dir(&run).join("a")).unwrap();
        std::fs::remove_file(gate_dir(&run).join(".git")).unwrap();

        remove_gate_folder(&mut store, &Git::new("git"), &run).unwrap();
        assert!(!gate_dir(&run).exists());
        assert_eq!(gate_rows(&store, &run)[0].0, "cleaned");
    }

    #[test]
    fn a_gate_folder_with_a_new_file_stays() {
        let (_dir, mut store, run, _) = run_with_a_gate_folder();
        let kept = gate_dir(&run).join("notes.txt");
        std::fs::write(&kept, "mine").unwrap();
        let why = remove_gate_folder(&mut store, &Git::new("git"), &run).unwrap_err();
        assert!(why.to_string().contains("git worktree remove"), "{why:#}");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "mine");
        assert_eq!(gate_rows(&store, &run)[0].0, "open");
    }

    #[test]
    fn trf_20_abandon_skips_the_gate_and_pr_checks() {
        let (_dir, store, run) = world();
        let closed = close_run_with(
            store.conn(),
            &run,
            Some("stop"),
            &guards("0000", PrCheck::Missing, None),
        )
        .unwrap();
        assert_eq!(closed.status, "abandoned");
    }

    fn abandon(store: &mut Store, run: &Run) -> Closed {
        store
            .immediate(|tx| close_run(tx, run, Some("stop")))
            .unwrap()
    }

    #[test]
    fn an_abandoned_run_names_its_pull_request_only_while_it_is_open() {
        let (_dir, mut store, run) = world();
        let url = "https://github.com/o/r/pull/7";
        set_pr(store.conn(), &run.run_id, 7, url).unwrap();
        let run = get(store.conn(), &run.run_id).unwrap();
        let closed = abandon(&mut store, &run);
        assert_eq!(closed.status, "abandoned");
        assert_eq!(
            closed.notes,
            [format!("NOTE: horch does not close PR #7 ({url}) or delete its remote branch fleet/r1: they stay open. To close the PR and delete the remote and the local branch, run gh pr close fleet/r1 --delete-branch")]
        );

        let (_dir, mut store, without_pr) = world();
        assert!(abandon(&mut store, &without_pr).notes.is_empty());

        let (_dir, mut store, mut merged) = world();
        merged.pr_number = Some(7);
        merged.pr_merged_at = Some("2030-01-01T00:00:00Z".into());
        assert!(abandon(&mut store, &merged).notes.is_empty());
    }

    #[test]
    fn the_refusal_for_an_empty_worktree_says_why_the_run_stays_open() {
        let (dir, mut store, run) = world();
        let path = dir.path().join("empty");
        let path = path.to_str().unwrap();
        git(
            Path::new(&run.project_root),
            &["worktree", "add", "-q", "-b", "empty", path, "fleet/r1"],
        );
        store
            .conn()
            .execute(
                "INSERT INTO worktrees (worktree_id, repo_root, path, branch, base, status, created_at)
                 VALUES ('w', ?1, ?2, 'empty', 'fleet/r1', ?3, '2030-01-01T00:00:00Z')",
                params![run.project_root, path, WorktreeStatus::Abandoned.as_str()],
            )
            .unwrap();
        store
            .conn()
            .execute(
                "INSERT INTO worktree_modes (worktree_id, run_id, name) VALUES ('w', ?1, 'empty')",
                [&run.run_id],
            )
            .unwrap();

        let closed = abandon(&mut store, &run);
        assert_eq!(closed.status, "active");
        let refusal = parked_message(&run, &closed.parked);
        assert!(
            refusal.contains("also about an empty one, because run close does not check a worktree for work that would be lost"),
            "{refusal}"
        );
    }

    fn solo_world() -> (tempfile::TempDir, Store, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        (dir, store, root)
    }

    #[test]
    fn trf_42_a_solo_run_uses_the_minimal_profile_and_its_workspace() {
        let new = solo_new_run("w7");
        assert_eq!(new.slug, "solo-w7");
        assert_eq!(new.workspace_id.as_deref(), Some("w7"));
        assert_eq!(
            new.finish_steps,
            crate::taskledger::model::VerifyProfile::Minimal.steps()
        );
    }

    #[test]
    fn trf_42_active_solo_finds_only_the_workspaces_active_solo_run() {
        let (_dir, mut store, root) = solo_world();
        assert!(active_solo(store.conn(), &root, "w7").unwrap().is_none());
        let other = store
            .immediate(|tx| create(tx, &root, &solo_new_run("w8")))
            .unwrap();
        assert!(active_solo(store.conn(), &root, "w7").unwrap().is_none());
        let mine = store
            .immediate(|tx| create(tx, &root, &solo_new_run("w7")))
            .unwrap();
        let found = active_solo(store.conn(), &root, "w7").unwrap().unwrap();
        assert_eq!(found.run_id, mine.run_id);
        assert_ne!(found.run_id, other.run_id);
        store
            .immediate(|tx| close(tx, &mine.run_id, RunStatus::Done))
            .unwrap();
        assert!(active_solo(store.conn(), &root, "w7").unwrap().is_none());
    }

    #[test]
    fn trf_42_a_solo_run_never_makes_the_planned_run_ambiguous() {
        let (_dir, mut store, root) = solo_world();
        let planned = NewRun {
            slug: "plan".into(),
            workspace_id: Some("w7".into()),
            ..Default::default()
        };
        store.immediate(|tx| create(tx, &root, &planned)).unwrap();
        store
            .immediate(|tx| create(tx, &root, &solo_new_run("w7")))
            .unwrap();
        let (run, note) = resolve(store.conn(), &root, None, Some("w7")).unwrap();
        assert_eq!((run.slug.as_str(), note), ("plan", None));
        let (run, _) = resolve(store.conn(), &root, Some("solo-w7"), Some("w7")).unwrap();
        assert_eq!(run.slug, "solo-w7");
        store
            .immediate(|tx| create(tx, &root, &solo_new_run("w9")))
            .unwrap();
        let (run, note) = resolve(store.conn(), &root, None, Some("w9")).unwrap();
        assert_eq!((run.slug.as_str(), note), ("solo-w9", None));
    }

    fn planned(slug: &str, ws: Option<&str>) -> NewRun {
        NewRun {
            slug: slug.into(),
            workspace_id: ws.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn trf_34_refuses_a_2nd_active_run_in_a_workspace() {
        let (_dir, mut store, root) = solo_world();
        let first = store
            .immediate(|tx| create(tx, &root, &planned("plan", Some("w7"))))
            .unwrap();
        let err = refuse_a_2nd_workspace_run(store.conn(), &root, &planned("next", Some("w7")))
            .unwrap_err()
            .to_string();
        assert!(err.contains("plan"), "{err}");
        assert!(err.contains("horch ledger run close --run plan"), "{err}");
        assert!(err.contains("another workspace"), "{err}");
        refuse_a_2nd_workspace_run(store.conn(), &root, &planned("next", Some("w8"))).unwrap();
        store
            .immediate(|tx| close(tx, &first.run_id, RunStatus::Done))
            .unwrap();
        refuse_a_2nd_workspace_run(store.conn(), &root, &planned("next", Some("w7"))).unwrap();
    }

    #[test]
    fn trf_34_ignores_solo_and_workspaceless_runs() {
        let (_dir, mut store, root) = solo_world();
        store
            .immediate(|tx| create(tx, &root, &solo_new_run("w7")))
            .unwrap();
        store
            .immediate(|tx| create(tx, &root, &planned("loose", None)))
            .unwrap();
        refuse_a_2nd_workspace_run(store.conn(), &root, &planned("plan", Some("w7"))).unwrap();
        store
            .immediate(|tx| create(tx, &root, &planned("plan", Some("w7"))))
            .unwrap();
        refuse_a_2nd_workspace_run(store.conn(), &root, &solo_new_run("w7")).unwrap();
        refuse_a_2nd_workspace_run(store.conn(), &root, &planned("free", None)).unwrap();
    }

    #[test]
    fn a_run_reads_back_its_auto_merge_choice() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            auto_merge: true,
            merge_method: Some("rebase".into()),
            ..Default::default()
        };
        let run = create(store.conn(), dir.path(), &new).unwrap();
        assert!(run.auto_merge && !run.auto_spawn_paused);
        assert_eq!(run.merge_method.as_deref(), Some("rebase"));
    }
}
