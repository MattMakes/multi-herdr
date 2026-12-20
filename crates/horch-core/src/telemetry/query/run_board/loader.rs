use std::collections::BTreeMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::types::Type;
use rusqlite::{params_from_iter, Connection, Row};

use super::types::{
    DepRow, EventRow, FileRow, GateRow, OutboxRow, ProjectHistory, RunRow, RunSnapshot, StepRow,
    TaskRow, WorkerRow, WorktreeRow,
};
use crate::clock;

const RUN_COLUMNS: &str = "r.run_id, r.project_id, p.root, r.slug, r.title, r.workspace_id,
    r.run_branch, r.remote, r.pr_number, r.pr_declined_reason, r.orchestrator_worker_id,
    r.status, r.started_at, r.ended_at";

pub(super) fn list_runs(conn: &Connection) -> Result<Vec<RunRow>> {
    let sql = format!(
        "SELECT {RUN_COLUMNS} FROM runs r JOIN projects p ON p.project_id = r.project_id
         ORDER BY r.started_at DESC, r.run_id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], run_row)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("reading runs")
}

pub(super) fn find_run(conn: &Connection, key: &str) -> Result<Option<RunRow>> {
    let runs = list_runs(conn)?;
    let mut matching: Vec<RunRow> = runs
        .into_iter()
        .filter(|r| r.run_id == key || r.slug == key)
        .collect();
    matching.sort_by_key(|r| (!r.is_active(), std::cmp::Reverse(r.started_at)));
    Ok(matching.into_iter().next())
}

pub(super) fn load_run(conn: &Connection, run: RunRow) -> Result<RunSnapshot> {
    let mut loaded = load_runs(conn, vec![run])?;
    Ok(loaded.remove(0))
}

pub(super) fn load_history(
    conn: &Connection,
    run: &RunRow,
    limit: usize,
) -> Result<ProjectHistory> {
    let past: Vec<RunRow> = list_runs(conn)?
        .into_iter()
        .filter(|r| r.project_id == run.project_id && r.run_id != run.run_id)
        .filter(|r| r.started_at <= run.started_at)
        .take(limit)
        .collect();
    if past.is_empty() {
        return Ok(ProjectHistory::default());
    }
    Ok(ProjectHistory {
        runs: load_runs(conn, past)?,
    })
}

pub(super) fn load_runs(conn: &Connection, runs: Vec<RunRow>) -> Result<Vec<RunSnapshot>> {
    let ids: Vec<String> = runs.iter().map(|r| r.run_id.clone()).collect();
    let tables = Tables::read(conn, &ids)?;
    Ok(runs.into_iter().map(|run| tables.snapshot(run)).collect())
}

struct Tables {
    run_of_task: BTreeMap<String, String>,
    tasks: Vec<(String, TaskRow)>,
    deps: Vec<DepRow>,
    files: Vec<FileRow>,
    workers: Vec<(String, WorkerRow)>,
    worktrees: Vec<WorktreeRow>,
    steps: Vec<StepRow>,
    events: Vec<(Option<String>, EventRow)>,
    gates: Vec<(String, GateRow)>,
    outbox: Vec<(String, OutboxRow)>,
}

impl Tables {
    fn read(conn: &Connection, ids: &[String]) -> Result<Tables> {
        let runs_in = placeholders(ids.len());
        let tasks_in = format!("(SELECT task_id FROM tasks WHERE run_id IN {runs_in})");
        let tasks = query(
            conn,
            &format!(
            "SELECT run_id, task_id, seq, title, task_file, spec_ref, primary_persona, work_kind,
                    parallel, wave, worktree_mode, kind, parent_task_id, status, held_reason,
                    attempts, summary, ticket_snapshot IS NOT NULL, created_at, finished_at
             FROM tasks WHERE run_id IN {runs_in} ORDER BY seq"
        ),
            ids,
            |r| Ok((r.get(0)?, task_row(r)?)),
        )?;
        let run_of_task = tasks
            .iter()
            .map(|(run, t): &(String, TaskRow)| (t.task_id.clone(), run.clone()))
            .collect();
        Ok(Tables {
            run_of_task,
            tasks,
            deps: query(
                conn,
                &format!(
                    "SELECT task_id, blocked_by FROM task_deps WHERE task_id IN {tasks_in}
                 ORDER BY task_id, blocked_by"
                ),
                ids,
                |r| {
                    Ok(DepRow {
                        task_id: r.get(0)?,
                        blocked_by: r.get(1)?,
                    })
                },
            )?,
            files: query(
                conn,
                &format!(
                    "SELECT task_id, path, mode FROM task_files WHERE task_id IN {tasks_in}
                 ORDER BY task_id, path, mode"
                ),
                ids,
                |r| {
                    Ok(FileRow {
                        task_id: r.get(0)?,
                        path: r.get(1)?,
                        mode: r.get(2)?,
                    })
                },
            )?,
            workers: query(
                conn,
                &format!(
                    "SELECT run_id, worker_id, kind, persona, role, task_id, attempt, status,
                        end_reason, handoff_path, legacy_record_id, claimed_at, ended_at
                 FROM workers WHERE run_id IN {runs_in} ORDER BY worker_id"
                ),
                ids,
                |r| Ok((r.get(0)?, worker_row(r)?)),
            )?,
            worktrees: query(
                conn,
                &format!(
                    "SELECT worktree_id, task_id, path, branch, status, landed_commit, landed_at
                 FROM worktrees WHERE task_id IN {tasks_in} ORDER BY worktree_id"
                ),
                ids,
                worktree_row,
            )?,
            steps: query(
                conn,
                &format!(
                "SELECT task_id, worker_id, seq, name, status, evidence_path, started_at, ended_at
                 FROM task_steps WHERE task_id IN {tasks_in} ORDER BY task_id, worker_id, seq"
            ),
                ids,
                step_row,
            )?,
            events: query(
                conn,
                &format!(
                    "SELECT run_id, event_id, at, task_id, worker_id, kind, text FROM events
                 WHERE run_id IN {runs_in} OR task_id IN {tasks_in} ORDER BY at, event_id"
                ),
                &[ids, ids].concat(),
                |r| Ok((r.get(0)?, event_row(r)?)),
            )?,
            gates: query(
                conn,
                &format!(
                    "SELECT run_id, gate_id, tip_sha, exit_code, log_path, started_at, ended_at
                 FROM run_gates WHERE run_id IN {runs_in} ORDER BY gate_id"
                ),
                ids,
                |r| Ok((r.get(0)?, gate_row(r)?)),
            )?,
            outbox: query(
                conn,
                &format!(
                    "SELECT run_id, id, event, created_at, delivered_at FROM outbox
                 WHERE run_id IN {runs_in} ORDER BY created_at, id"
                ),
                ids,
                |r| Ok((r.get(0)?, outbox_row(r)?)),
            )?,
        })
    }

    fn snapshot(&self, run: RunRow) -> RunSnapshot {
        let id = run.run_id.as_str();
        let in_run = |task: &str| self.run_of_task.get(task).is_some_and(|r| r == id);
        RunSnapshot {
            tasks: pick(&self.tasks, id),
            deps: self
                .deps
                .iter()
                .filter(|d| in_run(&d.task_id))
                .cloned()
                .collect(),
            files: self
                .files
                .iter()
                .filter(|f| in_run(&f.task_id))
                .cloned()
                .collect(),
            workers: pick(&self.workers, id),
            worktrees: self
                .worktrees
                .iter()
                .filter(|w| w.task_id.as_deref().is_some_and(in_run))
                .cloned()
                .collect(),
            steps: self
                .steps
                .iter()
                .filter(|s| in_run(&s.task_id))
                .cloned()
                .collect(),
            events: self
                .events
                .iter()
                .filter(|(run_id, e)| {
                    run_id.as_deref() == Some(id) || e.task_id.as_deref().is_some_and(in_run)
                })
                .map(|(_, e)| e.clone())
                .collect(),
            gates: pick(&self.gates, id),
            outbox: pick(&self.outbox, id),
            run,
        }
    }
}

fn pick<T: Clone>(rows: &[(String, T)], run_id: &str) -> Vec<T> {
    rows.iter()
        .filter(|(run, _)| run == run_id)
        .map(|(_, row)| row.clone())
        .collect()
}

fn placeholders(n: usize) -> String {
    format!("({})", vec!["?"; n].join(", "))
}

fn query<T>(
    conn: &Connection,
    sql: &str,
    params: &[String],
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn
        .prepare(sql)
        .with_context(|| format!("preparing {sql}"))?;
    let rows = stmt.query_map(params_from_iter(params.iter()), map)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .with_context(|| format!("reading {sql}"))
}

fn stamp(row: &Row<'_>, idx: usize) -> rusqlite::Result<DateTime<Utc>> {
    let raw: String = row.get(idx)?;
    clock::parse(&raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            idx,
            Type::Text,
            format!("not an RFC 3339 time: `{raw}`").into(),
        )
    })
}

fn maybe_stamp(row: &Row<'_>, idx: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    match row.get::<_, Option<String>>(idx)? {
        None => Ok(None),
        Some(_) => stamp(row, idx).map(Some),
    }
}

fn run_row(r: &Row<'_>) -> rusqlite::Result<RunRow> {
    Ok(RunRow {
        run_id: r.get(0)?,
        project_id: r.get(1)?,
        project_root: r.get(2)?,
        slug: r.get(3)?,
        title: r.get(4)?,
        workspace_id: r.get(5)?,
        run_branch: r.get(6)?,
        remote: r.get(7)?,
        pr_number: r.get(8)?,
        pr_declined_reason: r.get(9)?,
        orchestrator_worker_id: r.get(10)?,
        status: r.get(11)?,
        started_at: stamp(r, 12)?,
        ended_at: maybe_stamp(r, 13)?,
    })
}

fn task_row(r: &Row<'_>) -> rusqlite::Result<TaskRow> {
    Ok(TaskRow {
        task_id: r.get(1)?,
        seq: r.get(2)?,
        title: r.get(3)?,
        task_file: r.get(4)?,
        spec_ref: r.get(5)?,
        primary_persona: r.get(6)?,
        work_kind: r.get(7)?,
        parallel: r.get(8)?,
        wave: r.get(9)?,
        worktree_mode: r.get(10)?,
        kind: r.get(11)?,
        parent_task_id: r.get(12)?,
        status: r.get(13)?,
        held_reason: r.get(14)?,
        attempts: r.get(15)?,
        summary: r.get(16)?,
        has_ticket_snapshot: r.get(17)?,
        created_at: stamp(r, 18)?,
        finished_at: maybe_stamp(r, 19)?,
    })
}

fn worker_row(r: &Row<'_>) -> rusqlite::Result<WorkerRow> {
    Ok(WorkerRow {
        worker_id: r.get(1)?,
        kind: r.get(2)?,
        persona: r.get(3)?,
        role: r.get(4)?,
        task_id: r.get(5)?,
        attempt: r.get(6)?,
        status: r.get(7)?,
        end_reason: r.get(8)?,
        handoff_path: r.get(9)?,
        legacy_record_id: r.get(10)?,
        claimed_at: maybe_stamp(r, 11)?,
        ended_at: maybe_stamp(r, 12)?,
    })
}

fn worktree_row(r: &Row<'_>) -> rusqlite::Result<WorktreeRow> {
    Ok(WorktreeRow {
        worktree_id: r.get(0)?,
        task_id: r.get(1)?,
        path: r.get(2)?,
        branch: r.get(3)?,
        status: r.get(4)?,
        landed_commit: r.get(5)?,
        landed_at: maybe_stamp(r, 6)?,
    })
}

fn step_row(r: &Row<'_>) -> rusqlite::Result<StepRow> {
    Ok(StepRow {
        task_id: r.get(0)?,
        worker_id: r.get(1)?,
        seq: r.get(2)?,
        name: r.get(3)?,
        status: r.get(4)?,
        evidence_path: r.get(5)?,
        started_at: maybe_stamp(r, 6)?,
        ended_at: maybe_stamp(r, 7)?,
    })
}

fn event_row(r: &Row<'_>) -> rusqlite::Result<EventRow> {
    Ok(EventRow {
        event_id: r.get(1)?,
        at: stamp(r, 2)?,
        task_id: r.get(3)?,
        worker_id: r.get(4)?,
        kind: r.get(5)?,
        text: r.get(6)?,
    })
}

fn gate_row(r: &Row<'_>) -> rusqlite::Result<GateRow> {
    Ok(GateRow {
        gate_id: r.get(1)?,
        tip_sha: r.get(2)?,
        exit_code: r.get(3)?,
        log_path: r.get(4)?,
        started_at: stamp(r, 5)?,
        ended_at: maybe_stamp(r, 6)?,
    })
}

fn outbox_row(r: &Row<'_>) -> rusqlite::Result<OutboxRow> {
    Ok(OutboxRow {
        id: r.get(1)?,
        event: r.get(2)?,
        created_at: stamp(r, 3)?,
        delivered_at: maybe_stamp(r, 4)?,
    })
}
