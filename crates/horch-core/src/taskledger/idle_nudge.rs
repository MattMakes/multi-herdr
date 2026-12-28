use anyhow::Result;
use rusqlite::{params, Connection};

use super::model::{Actor, EventKind, Verdict};
use super::runs::Run;
use super::util::{self, About};
use super::watchdog::Observation;
use super::workers::Worker;

pub const IDLE_NUDGE_TEXT: &str =
    "talk to the orch, let him know where you are, and see what he wants you to do next";

pub const IDLE_NUDGE_AFTER_S: i64 = 600;

const IDLE: &str = "idle";

const SCREEN_TAIL_LINES: usize = 10;

const USAGE_LIMIT_LINES: &[&str] = &[
    "you've hit your limit",
    "you've hit your usage limit",
    "you've hit your weekly limit",
    "you've hit your session limit",
    "usage limit reached",
    "5-hour limit reached",
    "weekly limit reached",
];

pub(super) struct Idle<'a> {
    pub w: &'a Worker,
    pub run: &'a Run,
    pub o: &'a Observation,
    pub waiting: bool,
    pub verdict: Verdict,
    pub now: &'a str,
}

pub(super) fn nudge_due(tx: &Connection, idle: &Idle) -> Result<bool> {
    if held_back(idle) {
        return Ok(false);
    }
    let Some(since) = stretch_start(tx, &idle.w.worker_id, idle.o.herdr_seq)? else {
        return Ok(false);
    };
    let idle_s = util::seconds_between(&since, idle.now).unwrap_or(0);
    if idle_s < IDLE_NUDGE_AFTER_S || nudged_since(tx, &idle.w.worker_id, &since)? {
        return Ok(false);
    }
    record(tx, idle)?;
    Ok(true)
}

pub(super) fn is_idle(o: &Observation) -> bool {
    o.herdr_status.as_deref() == Some(IDLE)
}

fn held_back(idle: &Idle) -> bool {
    let is_orchestrator = idle.run.orchestrator_worker_id.as_deref() == Some(&idle.w.worker_id);
    !idle.o.agent_alive
        || !is_idle(idle.o)
        || idle.verdict == Verdict::Dead
        || idle.waiting
        || is_orchestrator
        || usage_limited(idle.o.screen.as_deref())
}

pub(super) fn usage_limited(screen: Option<&str>) -> bool {
    let Some(screen) = screen else {
        return false;
    };
    let lines: Vec<&str> = screen.lines().collect();
    let tail = &lines[lines.len().saturating_sub(SCREEN_TAIL_LINES)..];
    tail.iter().any(|line| {
        let line = line.to_lowercase().replace('’', "'");
        USAGE_LIMIT_LINES.iter().any(|p| line.contains(p))
    })
}

fn stretch_start(tx: &Connection, worker_id: &str, seq: Option<i64>) -> Result<Option<String>> {
    let mut stmt = tx.prepare(
        "SELECT at, pid_alive, herdr_status, herdr_seq FROM checks
         WHERE worker_id = ?1 ORDER BY check_id DESC",
    )?;
    let mut rows = stmt.query([worker_id])?;
    let mut since = None;
    while let Some(r) = rows.next()? {
        let alive = r.get::<_, i64>(1)? == 1;
        let status: Option<String> = r.get(2)?;
        let row_seq: Option<i64> = r.get(3)?;
        if !alive || status.as_deref() != Some(IDLE) || row_seq != seq {
            break;
        }
        since = Some(r.get::<_, String>(0)?);
    }
    Ok(since)
}

fn event_text() -> String {
    format!("Idle nudge: {IDLE_NUDGE_TEXT}")
}

pub(super) fn nudged_since(tx: &Connection, worker_id: &str, since: &str) -> Result<bool> {
    let n: i64 = tx.query_row(
        "SELECT count(*) FROM events
         WHERE worker_id = ?1 AND actor = ?2 AND kind = ?3 AND text = ?4 AND at >= ?5",
        params![
            worker_id,
            Actor::Watchdog.as_str(),
            EventKind::Note.as_str(),
            event_text(),
            since
        ],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn record(tx: &Connection, idle: &Idle) -> Result<()> {
    util::event_at(
        tx,
        idle.now,
        &About {
            run: idle.w.run_id.as_deref(),
            task: idle.w.task_id.as_deref(),
            worker: Some(&idle.w.worker_id),
        },
        Actor::Watchdog,
        EventKind::Note,
        &event_text(),
    )
}
