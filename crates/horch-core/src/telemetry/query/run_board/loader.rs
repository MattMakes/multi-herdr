use std::cell::Cell;
use std::collections::BTreeMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::types::Type;
use rusqlite::{params_from_iter, Connection, Row};

use super::types::{
    BoardParams, DepRow, EventRow, Fact, FileRow, GateRow, GroupMemberRow, OutboxRow,
    ProjectHistory, RunRow, RunSnapshot, StepRow, TaskRow, WorkerRow, WorktreeRow,
};
use crate::clock;
use crate::taskledger::{facts, run_state};

const RUN_COLUMNS: &str = "r.run_id, r.project_id, p.root, r.slug, r.title, r.workspace_id,
    r.run_branch, r.remote, r.pr_number, r.pr_declined_reason, r.orchestrator_worker_id,
    r.status, r.started_at, r.ended_at, r.pr_merged_at";

const RUNS_SLOT: &str = "{runs}";
const WORKTREE_GROUP_SLOT: &str = "{worktree_group}";

const TASKS_SQL: &str = "SELECT run_id, task_id, seq, title, task_file, spec_ref,
    primary_persona, work_kind, parallel, wave, worktree_mode, kind, parent_task_id, status,
    held_reason, attempts, summary, ticket_snapshot IS NOT NULL, created_at, finished_at,
    {worktree_group} FROM tasks WHERE run_id IN {runs} ORDER BY seq";
const DEPS_SQL: &str = "SELECT t.run_id, d.task_id, d.blocked_by FROM task_deps d
    JOIN tasks t ON t.task_id = d.task_id WHERE t.run_id IN {runs}
    ORDER BY d.task_id, d.blocked_by";
const FILES_SQL: &str = "SELECT t.run_id, f.task_id, f.path, f.mode FROM task_files f
    JOIN tasks t ON t.task_id = f.task_id WHERE t.run_id IN {runs}
    ORDER BY f.task_id, f.path, f.mode";
const WORKERS_SQL: &str = "SELECT run_id, worker_id, kind, persona, role, task_id, attempt,
    status, end_reason, handoff_path, legacy_record_id, claimed_at, ended_at
    FROM workers WHERE run_id IN {runs} ORDER BY worker_id";
const WORKTREES_SQL: &str = "SELECT t.run_id, w.worktree_id, w.task_id, w.path, w.branch,
    w.status, w.base_commit, w.landed_commit, w.landed_at, NULL FROM worktrees w
    JOIN tasks t ON t.task_id = w.task_id WHERE t.run_id IN {runs} ORDER BY w.worktree_id";
const WORKTREES_AND_GROUPS_SQL: &str = "SELECT t.run_id, w.worktree_id, w.task_id, w.path,
    w.branch, w.status, w.base_commit, w.landed_commit, w.landed_at, w.group_name
    FROM worktrees w JOIN tasks t ON t.task_id = w.task_id WHERE t.run_id IN {runs}
    UNION ALL SELECT m.run_id, w.worktree_id, NULL, w.path, w.branch, w.status, w.base_commit,
    w.landed_commit, w.landed_at, w.group_name FROM worktrees w
    JOIN worktree_modes m ON m.worktree_id = w.worktree_id
    WHERE w.task_id IS NULL AND w.group_name IS NOT NULL AND m.run_id IN {runs} ORDER BY 2";
const GROUP_MEMBERS_SQL: &str = "SELECT t.run_id, g.worktree_id, g.task_id, g.member_status,
    g.ready_at FROM worktree_group_tasks g JOIN tasks t ON t.task_id = g.task_id
    WHERE t.run_id IN {runs} ORDER BY g.worktree_id, t.seq";
const STEPS_SQL: &str = "SELECT t.run_id, s.task_id, s.worker_id, s.seq, s.name, s.status,
    s.evidence_path, s.started_at, s.ended_at, s.rounds FROM task_steps s
    JOIN tasks t ON t.task_id = s.task_id WHERE t.run_id IN {runs}
    ORDER BY s.task_id, s.worker_id, s.seq";
const EVENTS_SQL: &str = "SELECT t.run_id, e.event_id, e.at, e.task_id, e.worker_id, e.kind,
    e.text, e.mail_id FROM events e JOIN tasks t ON t.task_id = e.task_id WHERE t.run_id IN {runs}
    UNION ALL SELECT run_id, event_id, at, task_id, worker_id, kind, text, mail_id FROM events
    WHERE task_id IS NULL AND run_id IN {runs} ORDER BY 3, 2";
const EVENT_KINDS_SQL: &str = "SELECT t.run_id, e.event_id, e.at, e.task_id, e.worker_id,
    e.kind, '', e.mail_id FROM events e JOIN tasks t ON t.task_id = e.task_id WHERE t.run_id IN {runs}
    UNION ALL SELECT run_id, event_id, at, task_id, worker_id, kind, '', mail_id FROM events
    WHERE task_id IS NULL AND run_id IN {runs} ORDER BY 3, 2";
const CLAIM_EVENTS_SQL: &str = "SELECT t.run_id, e.event_id, e.at, e.task_id, e.worker_id,
    e.kind, '', e.mail_id FROM events e JOIN tasks t ON t.task_id = e.task_id
    WHERE t.run_id IN {runs} AND e.kind = 'claimed' ORDER BY 3, 2";
const GATES_SQL: &str = "SELECT run_id, gate_id, tip_sha, exit_code, log_path, started_at,
    ended_at FROM run_gates WHERE run_id IN {runs} ORDER BY gate_id";
const OUTBOX_SQL: &str = "SELECT run_id, id, event, created_at, delivered_at FROM outbox
    WHERE run_id IN {runs} ORDER BY created_at, id";

pub(super) fn list_runs(conn: &Connection) -> Result<Vec<RunRow>> {
    let sql = format!(
        "SELECT {RUN_COLUMNS} FROM runs r JOIN projects p ON p.project_id = r.project_id
         ORDER BY r.started_at DESC, r.run_id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], run_row)?;
    let rows = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .context("reading runs")?;
    count_rows(rows.len());
    Ok(rows)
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

pub(super) fn load_run(conn: &Connection, run: RunRow, at: DateTime<Utc>) -> Result<RunSnapshot> {
    let mut loaded = load_runs(conn, vec![run], EventText::Full)?.remove(0);
    load_records(conn, &mut loaded, at)?;
    Ok(loaded)
}

pub(super) fn load_records(
    conn: &Connection,
    snapshot: &mut RunSnapshot,
    at: DateTime<Utc>,
) -> Result<()> {
    let run_id = snapshot.run.run_id.as_str();
    snapshot.states = run_state::spans(conn, run_id)?;
    snapshot.waits = facts::load_waits(conn, run_id)?;
    count_rows(snapshot.states.len() + snapshot.waits.len());
    snapshot.facts = match GroupTables::found_in(conn)? {
        GroupTables::Present => Some(facts::load_run_facts(conn, run_id, at)?),
        GroupTables::BeforeV15 => None,
    };
    Ok(())
}

pub(super) fn load_history(
    conn: &Connection,
    run: &RunRow,
    limit: usize,
) -> Result<ProjectHistory> {
    let mut histories = load_histories(conn, std::slice::from_ref(run), limit)?;
    Ok(histories.remove(0))
}

pub(super) fn load_histories(
    conn: &Connection,
    runs: &[RunRow],
    limit: usize,
) -> Result<Vec<ProjectHistory>> {
    let all = list_runs(conn)?;
    let pasts: Vec<Vec<&RunRow>> = runs.iter().map(|run| past_runs(&all, run, limit)).collect();
    let needed: BTreeMap<&str, &RunRow> = pasts
        .iter()
        .flatten()
        .map(|r| (r.run_id.as_str(), *r))
        .collect();
    let mut loaded = load_runs(
        conn,
        needed.values().map(|r| (*r).clone()).collect(),
        EventText::OnlyClaims,
    )?;
    for past in &mut loaded {
        past.waits = facts::load_waits(conn, &past.run.run_id)?;
        count_rows(past.waits.len());
    }
    let by_id: BTreeMap<&str, &RunSnapshot> =
        loaded.iter().map(|s| (s.run.run_id.as_str(), s)).collect();
    Ok(pasts
        .iter()
        .map(|past| ProjectHistory {
            runs: past
                .iter()
                .filter_map(|r| by_id.get(r.run_id.as_str()).map(|s| (*s).clone()))
                .collect(),
            ..ProjectHistory::default()
        })
        .collect())
}

fn past_runs<'a>(all: &'a [RunRow], run: &RunRow, limit: usize) -> Vec<&'a RunRow> {
    all.iter()
        .filter(|r| r.project_id == run.project_id && r.run_id != run.run_id)
        .filter(|r| r.started_at <= run.started_at && !r.is_abandoned())
        .take(limit.min(BoardParams::MAX_PROJECT_RUNS))
        .collect()
}

#[derive(Clone, Copy)]
pub(super) enum EventText {
    Full,
    Skip,
    OnlyClaims,
}

impl EventText {
    fn sql(self) -> &'static str {
        match self {
            EventText::Full => EVENTS_SQL,
            EventText::Skip => EVENT_KINDS_SQL,
            EventText::OnlyClaims => CLAIM_EVENTS_SQL,
        }
    }
}

pub(super) fn load_runs(
    conn: &Connection,
    runs: Vec<RunRow>,
    text: EventText,
) -> Result<Vec<RunSnapshot>> {
    let ids: Vec<String> = runs.iter().map(|r| r.run_id.clone()).collect();
    let mut tables = Tables::read(conn, &ids, text)?;
    Ok(runs.into_iter().map(|run| tables.snapshot(run)).collect())
}

type ByRun<T> = BTreeMap<String, Vec<T>>;

struct Tables {
    tasks: ByRun<TaskRow>,
    deps: ByRun<DepRow>,
    files: ByRun<FileRow>,
    workers: ByRun<WorkerRow>,
    worktrees: ByRun<WorktreeRow>,
    group_members: ByRun<GroupMemberRow>,
    steps: ByRun<StepRow>,
    events: ByRun<EventRow>,
    gates: ByRun<GateRow>,
    outbox: ByRun<OutboxRow>,
}

impl Tables {
    fn read(conn: &Connection, ids: &[String], text: EventText) -> Result<Tables> {
        let groups = GroupTables::found_in(conn)?;
        Ok(Tables {
            tasks: by_run(conn, &groups.tasks_sql(), ids, task_row)?,
            deps: by_run(conn, DEPS_SQL, ids, dep_row)?,
            files: by_run(conn, FILES_SQL, ids, file_row)?,
            workers: by_run(conn, WORKERS_SQL, ids, worker_row)?,
            worktrees: by_run(conn, groups.worktrees_sql(), ids, worktree_row)?,
            group_members: match groups {
                GroupTables::Present => by_run(conn, GROUP_MEMBERS_SQL, ids, group_member_row)?,
                GroupTables::BeforeV15 => ByRun::new(),
            },
            steps: by_run(conn, STEPS_SQL, ids, step_row)?,
            events: by_run(conn, text.sql(), ids, event_row)?,
            gates: by_run(conn, GATES_SQL, ids, gate_row)?,
            outbox: by_run(conn, OUTBOX_SQL, ids, outbox_row)?,
        })
    }

    fn snapshot(&mut self, run: RunRow) -> RunSnapshot {
        let id = run.run_id.as_str();
        RunSnapshot {
            tasks: take(&mut self.tasks, id),
            deps: take(&mut self.deps, id),
            files: take(&mut self.files, id),
            workers: take(&mut self.workers, id),
            worktrees: take(&mut self.worktrees, id),
            group_members: take(&mut self.group_members, id),
            steps: take(&mut self.steps, id),
            events: take(&mut self.events, id),
            gates: take(&mut self.gates, id),
            outbox: take(&mut self.outbox, id),
            states: Vec::new(),
            waits: Vec::new(),
            facts: None,
            git: Fact::not_recorded("the board did not read git for this run"),
            run,
        }
    }
}

#[derive(Clone, Copy)]
enum GroupTables {
    Present,
    BeforeV15,
}

impl GroupTables {
    fn found_in(conn: &Connection) -> Result<GroupTables> {
        let present = conn.column_exists(None, "tasks", "worktree_group")?
            && conn.column_exists(None, "worktrees", "group_name")?
            && conn.table_exists(None, "worktree_group_tasks")?;
        Ok(if present {
            GroupTables::Present
        } else {
            GroupTables::BeforeV15
        })
    }

    fn tasks_sql(self) -> String {
        let column = match self {
            GroupTables::Present => "worktree_group",
            GroupTables::BeforeV15 => "NULL",
        };
        TASKS_SQL.replace(WORKTREE_GROUP_SLOT, column)
    }

    fn worktrees_sql(self) -> &'static str {
        match self {
            GroupTables::Present => WORKTREES_AND_GROUPS_SQL,
            GroupTables::BeforeV15 => WORKTREES_SQL,
        }
    }
}

fn take<T>(rows: &mut ByRun<T>, run_id: &str) -> Vec<T> {
    rows.remove(run_id).unwrap_or_default()
}

fn by_run<T>(
    conn: &Connection,
    template: &str,
    ids: &[String],
    row: fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<ByRun<T>> {
    let rows = query(conn, template, ids, |r| {
        Ok((r.get::<_, String>(0)?, row(r)?))
    })?;
    let mut grouped: ByRun<T> = BTreeMap::new();
    for (run_id, value) in rows {
        grouped.entry(run_id).or_default().push(value);
    }
    Ok(grouped)
}

fn query<T>(
    conn: &Connection,
    template: &str,
    ids: &[String],
    map: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let runs_in = format!("({})", vec!["?"; ids.len()].join(", "));
    let slots = template.matches(RUNS_SLOT).count();
    let sql = template.replace(RUNS_SLOT, &runs_in);
    let params = ids.iter().cycle().take(ids.len() * slots);
    let mut stmt = conn
        .prepare(&sql)
        .with_context(|| format!("preparing {sql}"))?;
    let rows = stmt.query_map(params_from_iter(params), map)?;
    let rows = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .with_context(|| format!("reading {sql}"))?;
    count_rows(rows.len());
    Ok(rows)
}

thread_local! {
    static ROWS_READ: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn rows_read() -> u64 {
    ROWS_READ.with(Cell::get)
}

fn count_rows(rows: usize) {
    ROWS_READ.with(|count| count.set(count.get() + rows as u64));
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
        pr_merged_at: maybe_stamp(r, 14)?,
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
        worktree_group: r.get(20)?,
    })
}

fn dep_row(r: &Row<'_>) -> rusqlite::Result<DepRow> {
    Ok(DepRow {
        task_id: r.get(1)?,
        blocked_by: r.get(2)?,
    })
}

fn file_row(r: &Row<'_>) -> rusqlite::Result<FileRow> {
    Ok(FileRow {
        task_id: r.get(1)?,
        path: r.get(2)?,
        mode: r.get(3)?,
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
        worktree_id: r.get(1)?,
        task_id: r.get(2)?,
        path: r.get(3)?,
        branch: r.get(4)?,
        status: r.get(5)?,
        base_commit: r.get(6)?,
        landed_commit: r.get(7)?,
        landed_at: maybe_stamp(r, 8)?,
        group_name: r.get(9)?,
    })
}

fn group_member_row(r: &Row<'_>) -> rusqlite::Result<GroupMemberRow> {
    Ok(GroupMemberRow {
        worktree_id: r.get(1)?,
        task_id: r.get(2)?,
        member_status: r.get(3)?,
        ready_at: maybe_stamp(r, 4)?,
    })
}

fn step_row(r: &Row<'_>) -> rusqlite::Result<StepRow> {
    Ok(StepRow {
        task_id: r.get(1)?,
        worker_id: r.get(2)?,
        seq: r.get(3)?,
        name: r.get(4)?,
        status: r.get(5)?,
        evidence_path: r.get(6)?,
        started_at: maybe_stamp(r, 7)?,
        ended_at: maybe_stamp(r, 8)?,
        rounds: r.get(9)?,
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
        mail_id: r.get(7)?,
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
