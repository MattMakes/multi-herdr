use crate::clock::civil::{DateTime, TimeDelta, Utc};
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, Row};
use serde::Serialize;
use std::path::Path;

use super::model::{
    Actor, EndReason, EventKind, Origin, ProgressSource, RunStatus, WorkerKind, WorkerStatus,
};
use super::runs;
use super::sql_words::{self, word};
use super::store::{begin_write, optional};
use super::util::{self, About};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Worker {
    pub worker_id: String,
    pub run_id: Option<String>,
    pub kind: String,
    pub persona: Option<String>,
    pub role: Option<String>,
    pub harness: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub host: Option<String>,
    pub workspace_id: Option<String>,
    pub pane_id: Option<String>,
    pub supervisor_pid: Option<i64>,
    pub supervisor_started: Option<i64>,
    pub agent_pid: Option<i64>,
    pub agent_started: Option<i64>,
    pub previous_worker_id: Option<String>,
    pub resumed_from_session: Option<String>,
    pub session_id: Option<String>,
    pub transcript_path: Option<String>,
    pub legacy_record_id: Option<String>,
    pub last_checkin_at: Option<String>,
    pub last_progress_at: Option<String>,
    pub last_progress_source: Option<String>,
    pub stall_rounds: i64,
    pub task_id: Option<String>,
    pub attempt: Option<i64>,
    pub status: String,
    pub exit_code: Option<i64>,
    pub end_reason: Option<String>,
    pub summary: Option<String>,
    pub origin: String,
    pub spawned_at: Option<String>,
    pub started_at: Option<String>,
    pub claimed_at: Option<String>,
    pub ended_at: Option<String>,
    pub handoff_path: Option<String>,
    pub target_task_id: Option<String>,
    pub backend: crate::runtime::Backend,
    pub controller_worker_id: Option<String>,
    pub brief_path: Option<String>,
    pub requested_persona: Option<String>,
    pub substituted_from: Option<String>,
    pub substitution_reason: Option<String>,
    pub project_root: Option<String>,
}

impl Worker {
    pub fn status(&self) -> Result<WorkerStatus> {
        WorkerStatus::parse(&self.status)
    }

    pub fn label(&self) -> &str {
        self.role.as_deref().unwrap_or(&self.worker_id)
    }

    fn about(&self) -> About<'_> {
        About {
            run: self.run_id.as_deref(),
            task: self.task_id.as_deref(),
            worker: Some(&self.worker_id),
        }
    }

    pub(crate) fn from_row(r: &Row<'_>) -> rusqlite::Result<Worker> {
        let backend_raw: String = r.get("backend")?;
        let backend = backend_raw
            .parse::<crate::runtime::Backend>()
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
        Ok(Worker {
            worker_id: r.get("worker_id")?,
            run_id: r.get("run_id")?,
            kind: r.get("kind")?,
            persona: r.get("persona")?,
            role: r.get("role")?,
            harness: r.get("harness")?,
            model: r.get("model")?,
            effort: r.get("effort")?,
            host: r.get("host")?,
            workspace_id: r.get("workspace_id")?,
            pane_id: r.get("pane_id")?,
            supervisor_pid: r.get("supervisor_pid")?,
            supervisor_started: r.get("supervisor_started")?,
            agent_pid: r.get("agent_pid")?,
            agent_started: r.get("agent_started")?,
            previous_worker_id: r.get("previous_worker_id")?,
            resumed_from_session: r.get("resumed_from_session")?,
            session_id: r.get("session_id")?,
            transcript_path: r.get("transcript_path")?,
            legacy_record_id: r.get("legacy_record_id")?,
            last_checkin_at: r.get("last_checkin_at")?,
            last_progress_at: r.get("last_progress_at")?,
            last_progress_source: r.get("last_progress_source")?,
            stall_rounds: r.get("stall_rounds")?,
            task_id: r.get("task_id")?,
            attempt: r.get("attempt")?,
            status: r.get("status")?,
            exit_code: r.get("exit_code")?,
            end_reason: r.get("end_reason")?,
            summary: r.get("summary")?,
            origin: r.get("origin")?,
            spawned_at: r.get("spawned_at")?,
            started_at: r.get("started_at")?,
            claimed_at: r.get("claimed_at")?,
            ended_at: r.get("ended_at")?,
            handoff_path: r.get("handoff_path")?,
            target_task_id: r.get("target_task_id")?,
            backend,
            controller_worker_id: r.get("controller_worker_id")?,
            brief_path: r.get("brief_path")?,
            requested_persona: r.get("requested_persona")?,
            substituted_from: r.get("substituted_from")?,
            substitution_reason: r.get("substitution_reason")?,
            project_root: r.get("project_root")?,
        })
    }
}

pub fn get(conn: &Connection, worker_id: &str) -> Result<Worker> {
    find(conn, worker_id)?.with_context(|| format!("no worker {worker_id} in the task ledger"))
}

pub fn find(conn: &Connection, worker_id: &str) -> Result<Option<Worker>> {
    optional(conn.query_row(
        "SELECT * FROM workers WHERE worker_id = ?1",
        [worker_id],
        Worker::from_row,
    ))
}

pub fn find_by_record(conn: &Connection, record_id: &str) -> Result<Option<Worker>> {
    optional(conn.query_row(
        "SELECT * FROM workers WHERE legacy_record_id = ?1 ORDER BY rowid DESC LIMIT 1",
        [record_id],
        Worker::from_row,
    ))
}

pub fn find_live_orchestrator_in_workspace(
    conn: &Connection,
    workspace_id: &str,
) -> Result<Option<Worker>> {
    let live = sql_words::list(sql_words::WORKERS_LIVE);
    optional(conn.query_row(
        &format!(
            "SELECT * FROM workers WHERE kind = ?2 AND workspace_id = ?1 AND status IN ({live})
             ORDER BY rowid DESC LIMIT 1"
        ),
        params![workspace_id, WorkerKind::Orchestrator.as_str()],
        Worker::from_row,
    ))
}

pub fn resolve(conn: &Connection, run_id: &str, key: &str) -> Result<Worker> {
    if let Some(w) = find(conn, key)? {
        return Ok(w);
    }
    optional(conn.query_row(
        "SELECT * FROM workers WHERE run_id = ?1 AND role = ?2
         ORDER BY spawned_at DESC, rowid DESC LIMIT 1",
        params![run_id, key],
        Worker::from_row,
    ))?
    .with_context(|| format!("no worker '{key}' in this run"))
}

pub fn of_run(conn: &Connection, run_id: &str) -> Result<Vec<Worker>> {
    let mut stmt =
        conn.prepare("SELECT * FROM workers WHERE run_id = ?1 ORDER BY spawned_at, rowid")?;
    let rows = stmt
        .query_map([run_id], Worker::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn attempts_at(conn: &Connection, task_id: &str) -> Result<Vec<Worker>> {
    let mut stmt = conn
        .prepare("SELECT * FROM workers WHERE task_id = ?1 ORDER BY attempt, claimed_at, rowid")?;
    let rows = stmt
        .query_map([task_id], Worker::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Default)]
pub struct NewWorker {
    pub run_id: String,
    pub kind: Option<WorkerKind>,
    pub persona: String,
    pub role: Option<String>,
    pub harness: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub workspace_id: Option<String>,
    pub pane_id: Option<String>,
    pub previous_worker_id: Option<String>,
    pub resumed_from_session: Option<String>,
    pub legacy_record_id: Option<String>,
    pub target_task_id: Option<String>,
    pub backend: crate::runtime::Backend,
    pub controller_worker_id: Option<String>,
    pub requested_persona: Option<String>,
    pub substituted_from: Option<String>,
    pub substitution_reason: Option<String>,
    pub project_root: Option<String>,
    pub session_id: Option<String>,
    pub transcript_path: Option<String>,
}

pub fn insert(conn: &Connection, new: &NewWorker) -> Result<String> {
    refuse_links_to_other_runs(conn, new)?;
    let id = util::new_id();
    let project_root = new
        .project_root
        .as_deref()
        .map(Path::new)
        .map(runs::root_key);
    conn.execute(
        "INSERT INTO workers (worker_id, run_id, kind, persona, role, harness, model, effort,
            host, workspace_id, pane_id, previous_worker_id, resumed_from_session,
            legacy_record_id, status, origin, spawned_at, target_task_id, backend,
            controller_worker_id, requested_persona, substituted_from, substitution_reason,
            project_root, session_id, transcript_path)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19,
            ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
        params![
            id,
            new.run_id,
            new.kind.unwrap_or(WorkerKind::Worker).as_str(),
            new.persona,
            new.role,
            new.harness,
            new.model,
            new.effort,
            util::host_name(),
            new.workspace_id,
            new.pane_id,
            new.previous_worker_id,
            new.resumed_from_session,
            new.legacy_record_id,
            WorkerStatus::Spawning.as_str(),
            Origin::Native.as_str(),
            util::now(),
            new.target_task_id,
            new.backend.as_str(),
            new.controller_worker_id,
            new.requested_persona,
            new.substituted_from,
            new.substitution_reason,
            project_root,
            new.session_id,
            new.transcript_path,
        ],
    )?;
    Ok(id)
}

fn refuse_links_to_other_runs(conn: &Connection, new: &NewWorker) -> Result<()> {
    for linked in [&new.previous_worker_id, &new.controller_worker_id]
        .into_iter()
        .flatten()
    {
        if get(conn, linked)?.run_id.as_deref() != Some(new.run_id.as_str()) {
            bail!("worker {linked} belongs to another run");
        }
    }
    if let Some(target) = &new.target_task_id {
        let run: Option<String> = optional(conn.query_row(
            "SELECT run_id FROM tasks WHERE task_id = ?1",
            [target],
            |r| r.get(0),
        ))?;
        if run.as_deref() != Some(new.run_id.as_str()) {
            bail!("task {target} is not a task of this run");
        }
    }
    Ok(())
}

pub struct NewOrchestrator {
    pub project_root: String,
    pub persona: String,
    pub harness: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub workspace_id: Option<String>,
    pub pane_id: Option<String>,
    pub legacy_record_id: Option<String>,
    pub session_id: Option<String>,
    pub transcript_path: Option<String>,
    pub resumed_from_session: Option<String>,
    pub previous_worker_id: Option<String>,
    pub backend: crate::runtime::Backend,
}

pub fn insert_orchestrator(conn: &Connection, new: &NewOrchestrator) -> Result<String> {
    if new.project_root.is_empty() || new.persona.is_empty() {
        bail!("an orchestrator needs a project root and a persona");
    }
    let id = util::new_id();
    let root = runs::root_key(Path::new(&new.project_root));
    conn.execute(
        "INSERT INTO workers (worker_id, kind, persona, role, harness, model, effort, host,
            workspace_id, pane_id, backend, legacy_record_id, session_id, transcript_path,
            resumed_from_session, previous_worker_id, status, origin, spawned_at, started_at,
            project_root)
         VALUES (?1, ?2, ?3, ?2, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?18, ?19)",
        params![
            id,
            WorkerKind::Orchestrator.as_str(),
            new.persona,
            new.harness,
            new.model,
            new.effort,
            util::host_name(),
            new.workspace_id,
            new.pane_id,
            new.backend.as_str(),
            new.legacy_record_id,
            new.session_id,
            new.transcript_path,
            new.resumed_from_session,
            new.previous_worker_id,
            WorkerStatus::Working.as_str(),
            Origin::Native.as_str(),
            util::now(),
            root,
        ],
    )?;
    Ok(id)
}

pub fn bind_run(conn: &Connection, worker_id: &str, run_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE workers SET run_id = ?2 WHERE worker_id = ?1 AND run_id IS NULL",
        params![worker_id, run_id],
    )?;
    Ok(())
}

pub fn set_pane(conn: &Connection, worker_id: &str, pane_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE workers SET pane_id = ?2 WHERE worker_id = ?1",
        params![worker_id, pane_id],
    )?;
    Ok(())
}

pub fn set_launch(
    conn: &Connection,
    worker_id: &str,
    role: &str,
    harness: &str,
    model: &str,
    effort: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE workers SET role = COALESCE(role, ?2), harness = ?3, model = ?4, effort = ?5
         WHERE worker_id = ?1",
        params![worker_id, role, harness, model, effort],
    )?;
    Ok(())
}

pub fn launch_failed(conn: &Connection, worker_id: &str, reason: &str) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE workers SET status = ?2, end_reason = ?3, ended_at = ?4
             WHERE worker_id = ?1 AND status IN ({unclaimed})",
            unclaimed = sql_words::list(sql_words::WORKERS_UNCLAIMED)
        ),
        params![
            worker_id,
            WorkerStatus::LaunchFailed.as_str(),
            reason,
            util::now()
        ],
    )?;
    Ok(())
}

pub fn supervisor_started(
    conn: &Connection,
    worker_id: &str,
    pid: u32,
    started: Option<u64>,
) -> Result<()> {
    let now = util::now();
    let n = conn.execute(
        "UPDATE workers SET supervisor_pid = ?2, supervisor_started = ?3, status = ?4,
            started_at = ?5, last_checkin_at = ?5
         WHERE worker_id = ?1",
        params![
            worker_id,
            pid as i64,
            started.map(|s| s as i64),
            WorkerStatus::Starting.as_str(),
            now
        ],
    )?;
    if n == 0 {
        bail!("no worker {worker_id} in the task ledger");
    }
    Ok(())
}

pub fn agent_started(
    conn: &Connection,
    worker_id: &str,
    pid: u32,
    started: Option<u64>,
) -> Result<()> {
    let n = conn.execute(
        &format!(
            "UPDATE workers SET agent_pid = ?2, agent_started = ?3,
                status = CASE WHEN status = {starting} THEN {claiming} ELSE status END,
                last_checkin_at = ?4
             WHERE worker_id = ?1",
            starting = word(WorkerStatus::Starting),
            claiming = word(WorkerStatus::Claiming)
        ),
        params![
            worker_id,
            pid as i64,
            started.map(|s| s as i64),
            util::now()
        ],
    )?;
    if n == 0 {
        bail!("no worker {worker_id} in the task ledger");
    }
    Ok(())
}

pub fn checkin(conn: &Connection, worker_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE workers SET last_checkin_at = ?2 WHERE worker_id = ?1",
        params![worker_id, util::now()],
    )?;
    Ok(())
}

pub fn set_session(
    conn: &Connection,
    worker_id: &str,
    session_id: Option<&str>,
    transcript: Option<&str>,
) -> Result<bool> {
    let n = conn.execute(
        "UPDATE workers SET
            session_id = COALESCE(session_id, ?2),
            transcript_path = COALESCE(transcript_path, ?3)
         WHERE worker_id = ?1
           AND ((session_id IS NULL AND ?2 IS NOT NULL)
             OR (transcript_path IS NULL AND ?3 IS NOT NULL))",
        params![worker_id, session_id, transcript],
    )?;
    if n == 0 {
        return Ok(false);
    }
    let w = get(conn, worker_id)?;
    util::event(
        conn,
        &w.about(),
        Actor::Supervisor,
        EventKind::Session,
        &format!(
            "Session {} recorded. Transcript: {}.",
            w.session_id.as_deref().unwrap_or("(unknown)"),
            w.transcript_path.as_deref().unwrap_or("(unknown)")
        ),
    )?;
    Ok(true)
}

pub fn update_session(
    conn: &Connection,
    worker_id: &str,
    session_id: Option<&str>,
    transcript_path: Option<&str>,
) -> Result<bool> {
    let session_id = session_id.filter(|id| !id.is_empty());
    let transcript_path = transcript_path.filter(|path| !path.is_empty());
    if session_id.is_none() && transcript_path.is_none() {
        return Ok(false);
    }
    let tx = begin_write(conn)?;
    let worker = get(&tx, worker_id)?;
    let session = session_id.or(worker.session_id.as_deref());
    let transcript = transcript_path.or(worker.transcript_path.as_deref());
    if (session, transcript)
        == (
            worker.session_id.as_deref(),
            worker.transcript_path.as_deref(),
        )
    {
        return Ok(false);
    }
    tx.execute(
        "UPDATE workers SET session_id = ?2, transcript_path = ?3 WHERE worker_id = ?1",
        params![worker_id, session, transcript],
    )?;
    util::event(
        &tx,
        &worker.about(),
        Actor::Horch,
        EventKind::Session,
        &format!(
            "Session {} recorded. Transcript: {}.",
            session.unwrap_or("(unknown)"),
            transcript.unwrap_or("(unknown)")
        ),
    )?;
    tx.commit()?;
    Ok(true)
}

pub fn progress(
    conn: &Connection,
    worker_id: &str,
    source: ProgressSource,
    kind: EventKind,
    text: &str,
) -> Result<()> {
    let w = get(conn, worker_id)?;
    conn.execute(
        "UPDATE workers SET last_progress_at = ?2, last_progress_source = ?3, stall_rounds = 0
         WHERE worker_id = ?1",
        params![worker_id, util::now(), source.as_str()],
    )?;
    if source == ProgressSource::Agent {
        if let Some(reason) = wait_reason(text) {
            set_wait(conn, worker_id, "background", reason, &[], 24 * 3600)?;
        } else {
            clear_wait(conn, worker_id, "background")?;
        }
    }
    let actor = match source {
        ProgressSource::Agent => Actor::Worker,
        _ => Actor::Watchdog,
    };
    util::event(conn, &w.about(), actor, kind, text)
}

pub fn mentions_an_unrecorded_wait(text: &str) -> bool {
    let is_wait_word = |word: &str| {
        ["waits", "waiting", "awaits", "awaiting"]
            .iter()
            .any(|wait| word.eq_ignore_ascii_case(wait))
    };
    wait_reason(text).is_none() && text.split(|c: char| !c.is_alphanumeric()).any(is_wait_word)
}

fn wait_reason(text: &str) -> Option<&str> {
    text.to_ascii_lowercase()
        .match_indices("waiting:")
        .map(|(at, mark)| (&text[..at], text[at + mark.len()..].trim()))
        .find(|(before, reason)| {
            starts_a_sentence(before) && !is_inside_quotes(before) && !names_nothing(reason)
        })
        .map(|(_, reason)| reason)
}

fn starts_a_sentence(before: &str) -> bool {
    let earlier = before.trim_end();
    let gap = &before[earlier.len()..];
    earlier.is_empty()
        || gap.contains('\n')
        || (!gap.is_empty() && earlier.ends_with(['.', '!', '?']))
}

fn is_inside_quotes(before: &str) -> bool {
    let count = |quote: char| before.matches(quote).count();
    count('"') % 2 == 1 || count('`') % 2 == 1 || count('\u{201c}') > count('\u{201d}')
}

fn names_nothing(reason: &str) -> bool {
    let reason = reason.trim_end_matches('.');
    reason.eq_ignore_ascii_case("nothing") || reason.eq_ignore_ascii_case("none")
}

pub fn end(
    conn: &Connection,
    worker_id: &str,
    status: WorkerStatus,
    reason: &str,
    exit_code: Option<i32>,
) -> Result<bool> {
    let n = conn.execute(
        &format!(
            "UPDATE workers SET status = ?2, end_reason = COALESCE(end_reason, ?3),
                exit_code = COALESCE(?4, exit_code), ended_at = COALESCE(ended_at, ?5)
             WHERE worker_id = ?1 AND status IN ({live})",
            live = sql_words::list(sql_words::WORKERS_LIVE)
        ),
        params![worker_id, status.as_str(), reason, exit_code, util::now()],
    )?;
    Ok(n > 0)
}

pub fn hand_off(conn: &Connection, worker_id: &str, path: &str) -> Result<()> {
    let n = conn.execute(
        &format!(
            "UPDATE workers SET status = {incomplete}, end_reason = ?2, handoff_path = ?3,
                ended_at = COALESCE(ended_at, ?4)
             WHERE worker_id = ?1 AND status IN ({live})",
            incomplete = word(WorkerStatus::Incomplete),
            live = sql_words::list(sql_words::WORKERS_LIVE)
        ),
        params![worker_id, EndReason::HandedOff.as_str(), path, util::now()],
    )?;
    if n != 1 {
        bail!("worker {worker_id} already ended; an ended worker cannot hand off");
    }
    Ok(())
}

pub const LAUNCH_GRACE_S: i64 = 120;

const CLAIM_GRACE_S: i64 = 600;

pub fn is_stale(w: &Worker, heartbeat_stale_s: i64, now: &str) -> bool {
    if !w.status().is_ok_and(is_before_claim) {
        return false;
    }
    let older = |t: Option<&str>, limit: i64| {
        t.and_then(|t| util::seconds_between(t, now))
            .is_some_and(|age| age > limit)
    };
    match w.last_checkin_at.as_deref() {
        Some(t) => older(Some(t), heartbeat_stale_s),
        None => older(w.spawned_at.as_deref(), LAUNCH_GRACE_S),
    }
}

fn is_before_claim(status: WorkerStatus) -> bool {
    matches!(
        status,
        WorkerStatus::Spawning | WorkerStatus::Starting | WorkerStatus::Claiming
    )
}

pub fn supervisor_alive(w: &Worker) -> bool {
    w.supervisor_pid
        .is_some_and(|p| crate::procid::alive(p as u32, w.supervisor_started.map(|s| s as u64)))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preclaim {
    pub worker: Worker,
    pub ended: Option<String>,
    pub note: String,
}

pub const NO_CLAIM: &str = "No claim:";

pub fn no_claim_flagged(conn: &Connection, worker_id: &str) -> Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM events WHERE worker_id = ?1 AND kind = ?2 AND text LIKE ?3",
        params![
            worker_id,
            EventKind::Verdict.as_str(),
            format!("{NO_CLAIM}%")
        ],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

pub fn sweep_preclaim(
    conn: &Connection,
    run: &super::runs::Run,
    alive: &dyn Fn(&Worker) -> bool,
) -> Result<Vec<Preclaim>> {
    let now = util::now();
    let mut swept = Vec::new();
    for w in of_run(conn, &run.run_id)? {
        if w.kind != WorkerKind::Worker.as_str() {
            continue;
        }
        let status = w.status()?;
        if !is_before_claim(status) {
            continue;
        }
        let gone = w.supervisor_pid.is_some() && !alive(&w);
        if gone || is_stale(&w, run.heartbeat_stale_s, &now) {
            swept.extend(end_preclaim(conn, w, status, gone)?);
        } else if status == WorkerStatus::Claiming {
            swept.extend(flag_slow_claim(conn, w, &now)?);
        }
    }
    Ok(swept)
}

fn end_preclaim(
    conn: &Connection,
    w: Worker,
    status: WorkerStatus,
    gone: bool,
) -> Result<Option<Preclaim>> {
    let (end_as, why) = match (status, gone) {
        (WorkerStatus::Claiming, true) => (
            WorkerStatus::NoTask,
            "its supervisor is gone before it claimed a task",
        ),
        (WorkerStatus::Claiming, false) => {
            (WorkerStatus::NoTask, "no checkin before it claimed a task")
        }
        (_, true) => (
            WorkerStatus::LaunchFailed,
            "its supervisor is gone before the agent ran",
        ),
        (_, false) => (
            WorkerStatus::LaunchFailed,
            "no horch worker checked in after the spawn",
        ),
    };
    if !end(conn, &w.worker_id, end_as, why, None)? {
        return Ok(None);
    }
    let text = format!("{} ended {end_as}: {why}.", w.label());
    preclaim_event(conn, &w, EventKind::Exited, &text)?;
    Ok(Some(Preclaim {
        worker: w,
        ended: Some(end_as.as_str().to_string()),
        note: why.to_string(),
    }))
}

fn flag_slow_claim(conn: &Connection, w: Worker, now: &str) -> Result<Option<Preclaim>> {
    let waited = w
        .started_at
        .as_deref()
        .or(w.spawned_at.as_deref())
        .and_then(|t| util::seconds_between(t, now))
        .unwrap_or(0);
    if waited <= CLAIM_GRACE_S || no_claim_flagged(conn, &w.worker_id)? {
        return Ok(None);
    }
    let note = format!("{} has not claimed a task in {waited}s", w.label());
    preclaim_event(conn, &w, EventKind::Verdict, &format!("{NO_CLAIM} {note}."))?;
    Ok(Some(Preclaim {
        worker: w,
        ended: None,
        note,
    }))
}

fn preclaim_event(conn: &Connection, w: &Worker, kind: EventKind, text: &str) -> Result<()> {
    let about = About {
        task: None,
        ..w.about()
    };
    util::event(conn, &about, Actor::Watchdog, kind, text)
}

pub fn set_exit_code(conn: &Connection, worker_id: &str, exit_code: Option<i32>) -> Result<()> {
    conn.execute(
        "UPDATE workers SET exit_code = COALESCE(?2, exit_code), ended_at = COALESCE(ended_at, ?3)
         WHERE worker_id = ?1",
        params![worker_id, exit_code, util::now()],
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Wait {
    pub kind: String,
    pub reason: String,
    pub started_at: String,
    pub deadline: String,
    pub task_ids: Vec<String>,
}

pub const REVIEWS_WAIT: &str = "reviewers";

pub const REVIEWS_WAIT_SECS: i64 = 7 * 24 * 3600;

pub fn holds_for_finish(wait: &Wait) -> bool {
    wait.kind == REVIEWS_WAIT && wait.task_ids.is_empty()
}

pub fn hold_for_finish(conn: &Connection, worker: &str) -> Result<()> {
    let deadline: Option<String> = optional(conn.query_row(
        "SELECT deadline FROM worker_waits WHERE worker_id = ?1 AND kind = ?2",
        params![worker, REVIEWS_WAIT],
        |r| r.get(0),
    ))?;
    let left = match deadline {
        None => REVIEWS_WAIT_SECS,
        Some(raw) => {
            let at = crate::clock::parse(&raw)
                .with_context(|| format!("the reviewers wait of {worker} has deadline {raw:?}"))?;
            (at - crate::clock::now()).num_seconds()
        }
    };
    if left <= 0 {
        return clear_wait(conn, worker, REVIEWS_WAIT);
    }
    set_wait(
        conn,
        worker,
        REVIEWS_WAIT,
        "the reviews are in; waiting for horch ledger finish",
        &[],
        left,
    )
}

pub fn set_wait(
    conn: &Connection,
    worker: &str,
    kind: &str,
    reason: &str,
    task_ids: &[String],
    seconds: i64,
) -> Result<()> {
    let now = crate::clock::now();
    let deadline = crate::clock::stamp(now + TimeDelta::seconds(seconds));
    conn.execute("INSERT INTO worker_waits(worker_id,kind,reason,started_at,deadline,task_ids)
        VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(worker_id,kind) DO UPDATE SET
        reason=excluded.reason,started_at=excluded.started_at,deadline=excluded.deadline,task_ids=excluded.task_ids",
        params![worker,kind,reason,crate::clock::stamp(now),deadline,serde_json::to_string(task_ids)?])?;
    conn.execute(
        "UPDATE workers SET stall_rounds=0 WHERE worker_id=?1",
        [worker],
    )?;
    Ok(())
}

pub fn clear_wait(conn: &Connection, worker: &str, kind: &str) -> Result<()> {
    if conn.execute(
        "DELETE FROM worker_waits WHERE worker_id=?1 AND kind=?2",
        params![worker, kind],
    )? > 0
    {
        conn.execute(
            "UPDATE workers SET stall_rounds=0 WHERE worker_id=?1",
            [worker],
        )?;
    }
    Ok(())
}

pub fn waiting(conn: &Connection, worker: &str) -> Result<Vec<Wait>> {
    let (open, over) = waits(conn, worker)?;
    for wait in over {
        clear_wait(conn, worker, &wait.kind)?;
    }
    Ok(open)
}

pub(crate) fn live_waits(conn: &Connection, worker: &str) -> Result<Vec<Wait>> {
    waits(conn, worker).map(|(open, _)| open)
}

fn waits(conn: &Connection, worker: &str) -> Result<(Vec<Wait>, Vec<Wait>)> {
    let mut stmt=conn.prepare("SELECT kind,reason,started_at,deadline,task_ids FROM worker_waits WHERE worker_id=?1 ORDER BY kind")?;
    let rows = stmt
        .query_map([worker], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let (mut open, mut over) = (Vec::new(), Vec::new());
    for (kind, reason, started_at, deadline, ids) in rows {
        let wait = Wait {
            kind,
            reason,
            started_at,
            deadline,
            task_ids: serde_json::from_str(&ids)?,
        };
        if wait.deadline <= util::now() || reviews_are_closed(conn, &wait) {
            over.push(wait);
        } else {
            open.push(wait);
        }
    }
    Ok((open, over))
}

fn reviews_are_closed(conn: &Connection, wait: &Wait) -> bool {
    wait.kind == REVIEWS_WAIT
        && !wait.task_ids.is_empty()
        && wait.task_ids.iter().all(|id| {
            super::tasks::get(conn, id)
                .is_ok_and(|t| matches!(t.status.as_str(), "done" | "cancelled"))
        })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
    pub run_id: String,
    pub task_id: Option<String>,
    pub worker_id: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct MessageEnds<'a> {
    pub workspace: &'a str,
    pub sender_worker: Option<&'a str>,
    pub from: &'a str,
    pub to: &'a str,
    pub answers: Option<&'a str>,
}

pub fn message_subject(conn: &Connection, ends: &MessageEnds<'_>) -> Result<Option<Subject>> {
    if let Some(mail_id) = ends.answers {
        if let Some(asked) = question_subject(conn, ends.workspace, mail_id)? {
            return Ok(Some(asked));
        }
    }
    for role in [ends.from, ends.to] {
        let Some(worker) = worker_in_role(conn, ends, role)? else {
            continue;
        };
        if let Some(subject) = worker_subject(conn, &worker)? {
            return Ok(Some(subject));
        }
    }
    orchestrator_subject(conn, ends.workspace)
}

fn worker_in_role(conn: &Connection, ends: &MessageEnds<'_>, role: &str) -> Result<Option<Worker>> {
    if role == super::orchestrator::ROLE {
        return Ok(None);
    }
    match ends.sender_worker {
        Some(id) if role == ends.from => find(conn, id),
        _ => latest_of_role(conn, ends.workspace, role),
    }
}

pub fn worker_subject(conn: &Connection, worker: &Worker) -> Result<Option<Subject>> {
    let Some(run_id) = &worker.run_id else {
        return Ok(None);
    };
    if runs::get(conn, run_id)?.status != RunStatus::Active.as_str() {
        return Ok(None);
    }
    let controller = match &worker.controller_worker_id {
        Some(id) => find(conn, id)?,
        None => None,
    };
    Ok(Some(Subject {
        run_id: run_id.clone(),
        task_id: controller
            .and_then(|c| c.task_id)
            .or_else(|| worker.task_id.clone()),
        worker_id: Some(worker.worker_id.clone()),
    }))
}

pub fn orchestrator_subject(conn: &Connection, workspace: &str) -> Result<Option<Subject>> {
    let active = runs::active_in(conn, workspace)?;
    Ok(runs::planned_first(active.iter().collect())
        .first()
        .map(|run| Subject {
            run_id: run.run_id.clone(),
            task_id: None,
            worker_id: run.orchestrator_worker_id.clone(),
        }))
}

fn question_subject(conn: &Connection, workspace: &str, mail_id: &str) -> Result<Option<Subject>> {
    optional(conn.query_row(
        "SELECT e.run_id, e.task_id, e.worker_id FROM events e JOIN runs r ON r.run_id = e.run_id
         WHERE r.workspace_id = ?1 AND r.status = ?2 AND e.mail_id = ?3 AND e.kind IN (?4, ?5)
         ORDER BY e.event_id DESC LIMIT 1",
        params![
            workspace,
            RunStatus::Active.as_str(),
            mail_id,
            EventKind::Question.as_str(),
            EventKind::Blocked.as_str()
        ],
        |r| {
            Ok(Subject {
                run_id: r.get(0)?,
                task_id: r.get(1)?,
                worker_id: r.get(2)?,
            })
        },
    ))
}

#[derive(Debug, Clone, Copy)]
pub struct MessageEvent<'a> {
    pub subject: &'a Subject,
    pub actor: Actor,
    pub kind: EventKind,
    pub mail_id: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub text: &'a str,
    pub ref_path: Option<&'a str>,
}

pub fn record_message(conn: &Connection, message: &MessageEvent<'_>) -> Result<()> {
    conn.execute(
        "INSERT INTO events (at, run_id, task_id, worker_id, actor, kind, text, mail_id,
            from_role, to_role, ref_path)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11
         WHERE ?6 <> ?12 OR NOT EXISTS (
            SELECT 1 FROM events WHERE run_id = ?2 AND mail_id = ?8 AND kind = ?12)",
        params![
            util::now(),
            message.subject.run_id,
            message.subject.task_id,
            message.subject.worker_id,
            message.actor.as_str(),
            message.kind.as_str(),
            message.text,
            message.mail_id,
            message.from,
            message.to,
            message.ref_path,
            EventKind::Answered.as_str()
        ],
    )?;
    Ok(())
}

pub fn closing_event(verb: &str) -> Option<EventKind> {
    match verb {
        "requeue" => Some(EventKind::Requeued),
        "cancel" => Some(EventKind::Cancelled),
        "hold" => Some(EventKind::Blocked),
        _ => None,
    }
}

fn close_acted_questions(
    conn: &Connection,
    mail: &crate::messaging::mail::Mail,
    workspace: &str,
) -> Result<()> {
    let mut questions = mail.open_questions()?;
    questions.retain(|q| !q.closes_on.is_empty());
    if questions.is_empty() {
        return Ok(());
    }
    let runs = conn
        .prepare("SELECT run_id FROM runs WHERE workspace_id = ?1")?
        .query_map([workspace], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    for q in questions {
        let asked = crate::clock::stamp(q.created_at.into());
        let Some((subject, action)) = acted_since(conn, &runs, &q.closes_on, &asked)? else {
            continue;
        };
        record_message(
            conn,
            &MessageEvent {
                subject: &subject,
                actor: Actor::Horch,
                kind: EventKind::Answered,
                mail_id: &q.id.short(),
                from: "horch",
                to: &q.from,
                text: &format!("Closed by horch ledger {action}."),
                ref_path: None,
            },
        )?;
        mail.close_question(&q.id.short())?;
    }
    Ok(())
}

fn acted_since(
    conn: &Connection,
    runs: &[String],
    actions: &[String],
    since: &str,
) -> Result<Option<(Subject, String)>> {
    for action in actions {
        let Some((verb, key)) = action.split_once(' ') else {
            continue;
        };
        let Some(kind) = closing_event(verb) else {
            continue;
        };
        for run in runs {
            let Ok(task) = super::tasks::resolve(conn, run, key) else {
                continue;
            };
            if ledger_acted_since(conn, &task.task_id, kind, since)? {
                let subject = Subject {
                    run_id: run.clone(),
                    task_id: Some(task.task_id),
                    worker_id: task.current_worker_id,
                };
                return Ok(Some((subject, action.clone())));
            }
        }
    }
    Ok(None)
}

fn ledger_acted_since(
    conn: &Connection,
    task_id: &str,
    kind: EventKind,
    since: &str,
) -> Result<bool> {
    let actions: i64 = conn.query_row(
        "SELECT COUNT(*) FROM events
         WHERE task_id = ?1 AND kind = ?2 AND at >= ?3 AND mail_id IS NULL",
        params![task_id, kind.as_str(), since],
        |r| r.get(0),
    )?;
    Ok(actions > 0)
}

pub fn sync_questions(conn: &Connection, state: &std::path::Path, workspace: &str) -> Result<()> {
    let mail = crate::messaging::mail::Mail::under(state, workspace);
    close_acted_questions(conn, &mail, workspace)?;
    let questions = mail.open_questions()?;
    let mut stmt = conn.prepare(&format!(
        "SELECT * FROM workers WHERE workspace_id=?1 AND status={working}",
        working = word(WorkerStatus::Working)
    ))?;
    let roster = stmt
        .query_map([workspace], Worker::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for w in roster {
        let question = questions
            .iter()
            .find(|q| w.role.as_deref() == Some(q.from.as_str()));
        match question {
            Some(q) => set_question_wait(conn, &w.worker_id, q)?,
            None => clear_wait(conn, &w.worker_id, "question")?,
        }
    }
    Ok(())
}

fn set_question_wait(
    conn: &Connection,
    worker_id: &str,
    question: &crate::messaging::mail::Message,
) -> Result<()> {
    let asked: DateTime<Utc> = question.created_at.into();
    let deadline = crate::clock::stamp(asked + TimeDelta::days(7));
    let reason = format!("#{} {}", question.id.short(), question.text);
    conn.execute("INSERT INTO worker_waits(worker_id,kind,reason,started_at,deadline) VALUES(?1,'question',?2,?3,?4)
        ON CONFLICT(worker_id,kind) DO UPDATE SET reason=excluded.reason,started_at=excluded.started_at,deadline=excluded.deadline",
        params![worker_id,reason,crate::clock::stamp(asked),deadline])?;
    Ok(())
}

fn latest_of_role(conn: &Connection, workspace: &str, role: &str) -> Result<Option<Worker>> {
    optional(conn.query_row(
        "SELECT * FROM workers WHERE workspace_id=?1 AND role=?2 ORDER BY rowid DESC LIMIT 1",
        params![workspace, role],
        Worker::from_row,
    ))
}

pub fn role_ended(conn: &Connection, workspace: &str, role: &str) -> Result<bool> {
    let Some(w) = latest_of_role(conn, workspace, role)? else {
        return Ok(false);
    };
    Ok(!w.status()?.is_live())
}

pub fn role_state(conn: &Connection, workspace: &str, role: &str) -> Result<String> {
    let Some(w) = latest_of_role(conn, workspace, role)? else {
        return Ok(String::new());
    };
    let verdict: Option<String> = optional(conn.query_row(
        "SELECT verdict FROM checks WHERE worker_id=?1 ORDER BY check_id DESC LIMIT 1",
        [&w.worker_id],
        |r| r.get(0),
    ))?;
    let waits = waiting(conn, &w.worker_id)?;
    Ok(format!(
        " watchdog={}{}",
        verdict.as_deref().unwrap_or("unchecked"),
        waits
            .iter()
            .map(|w| format!(
                " waiting: {} ({}s ago)",
                w.reason,
                util::seconds_between(&w.started_at, &util::now()).unwrap_or(0)
            ))
            .collect::<String>()
    ))
}

pub(super) fn of_session(conn: &Connection, next: &Worker, key: &str) -> Result<Option<Worker>> {
    let Some(run_id) = next.run_id.as_deref() else {
        return Ok(None);
    };
    Ok(of_run(conn, run_id)?.into_iter().rfind(|w| {
        w.worker_id != next.worker_id
            && w.task_id.is_some()
            && [&w.legacy_record_id, &w.session_id]
                .into_iter()
                .any(|id| id.as_deref() == Some(key))
    }))
}

pub fn set_record(conn: &Connection, worker_id: &str, record_id: &str) -> Result<()> {
    let changed = conn.execute(
        "UPDATE workers SET legacy_record_id=?2 WHERE worker_id=?1",
        params![worker_id, record_id],
    )?;
    if changed == 0 {
        bail!("no worker {worker_id} in the task ledger");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::store::Store;

    fn session_database() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        super::super::schema::migrate(&mut conn).unwrap();
        conn
    }

    fn new_orchestrator() -> NewOrchestrator {
        NewOrchestrator {
            project_root: "/repo".into(),
            persona: "dev".into(),
            harness: Some("codex".into()),
            model: None,
            effort: None,
            workspace_id: Some("ws-1".into()),
            pane_id: None,
            legacy_record_id: Some("rec-1".into()),
            session_id: Some("sid-1".into()),
            transcript_path: Some("/t/1.jsonl".into()),
            resumed_from_session: None,
            previous_worker_id: None,
            backend: crate::runtime::Backend::Hc,
        }
    }

    #[test]
    fn insert_orchestrator_records_zero_run_session() {
        let conn = session_database();
        let id = insert_orchestrator(&conn, &new_orchestrator()).unwrap();
        let worker = find_by_record(&conn, "rec-1").unwrap().unwrap();

        assert_eq!(worker.worker_id, id);
        assert_eq!(worker.run_id, None);
        assert_eq!(worker.kind, WorkerKind::Orchestrator.as_str());
        assert_eq!(worker.status, WorkerStatus::Working.as_str());
        assert_eq!(worker.session_id.as_deref(), Some("sid-1"));
        assert_eq!(worker.transcript_path.as_deref(), Some("/t/1.jsonl"));
        assert_eq!(worker.project_root.as_deref(), Some("/repo"));
        assert_eq!(worker.started_at, worker.spawned_at);
        assert_eq!(
            find_live_orchestrator_in_workspace(&conn, "ws-1").unwrap(),
            Some(worker)
        );
    }

    fn session_event_actors(conn: &Connection, id: &str) -> Vec<String> {
        conn.prepare("SELECT actor FROM events WHERE worker_id = ?1 AND kind = ?2")
            .unwrap()
            .query_map(params![id, EventKind::Session.as_str()], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn update_session_overwrites_previous_id_and_emits_event() {
        let conn = session_database();
        let id = insert_orchestrator(&conn, &new_orchestrator()).unwrap();
        assert!(update_session(&conn, &id, Some("sid-2"), Some("/t/2.jsonl")).unwrap());
        let worker = get(&conn, &id).unwrap();
        assert_eq!(worker.session_id.as_deref(), Some("sid-2"));
        assert_eq!(worker.transcript_path.as_deref(), Some("/t/2.jsonl"));
        assert!(!update_session(&conn, &id, Some("sid-2"), Some("/t/2.jsonl")).unwrap());
        assert_eq!(session_event_actors(&conn, &id), [Actor::Horch.as_str()]);
    }

    #[test]
    fn update_session_missing_worker_errors() {
        let conn = session_database();
        let error = update_session(&conn, "no-such-worker", Some("sid-2"), None).unwrap_err();
        assert_eq!(
            error.to_string(),
            "no worker no-such-worker in the task ledger"
        );
    }

    fn session_run(conn: &Connection, slug: &str) -> String {
        runs::create(
            conn,
            Path::new("/repo"),
            &NewRun {
                slug: slug.into(),
                ..Default::default()
            },
        )
        .unwrap()
        .run_id
    }

    #[test]
    fn bind_run_sets_first_run_without_overwriting_existing() {
        let conn = session_database();
        let id = insert_orchestrator(&conn, &new_orchestrator()).unwrap();
        let first = session_run(&conn, "first");
        let second = session_run(&conn, "second");

        bind_run(&conn, &id, &first).unwrap();
        assert_eq!(
            get(&conn, &id).unwrap().run_id.as_deref(),
            Some(first.as_str())
        );
        bind_run(&conn, &id, &second).unwrap();
        assert_eq!(get(&conn, &id).unwrap().run_id, Some(first));
    }

    fn author(store: &mut Store) -> String {
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/r"),
                    &NewRun {
                        slug: "s".into(),
                        ..Default::default()
                    },
                )?;
                insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "opus".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap()
    }

    fn asker(store: &mut Store) -> (String, String) {
        use crate::taskledger::tasks::{self, NewTask};
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/r"),
                    &NewRun {
                        slug: "q".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("t", "t.md", "opus"),
                    Actor::Orchestrator,
                )?;
                let worker = insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "opus".into(),
                        role: Some("worker-1".into()),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    &format!(
                        "UPDATE workers SET status = {} WHERE worker_id = ?1",
                        word(WorkerStatus::Working)
                    ),
                    [&worker],
                )?;
                Ok((run.run_id, worker))
            })
            .unwrap()
    }

    fn question_wait(conn: &Connection, worker: &str) -> Option<Wait> {
        waiting(conn, worker)
            .unwrap()
            .into_iter()
            .find(|w| w.kind == "question")
    }

    #[test]
    fn trf_25_a_question_wait_is_keyed_by_question_id() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (_, worker) = asker(&mut s);
        let mail = Mail::under(dir.path(), "w1");
        let first = mail.enqueue("worker-1", "QUESTION: which?").unwrap();
        let second = mail.enqueue("worker-1", "QUESTION: where?").unwrap();
        let open = mail.open_questions().unwrap();

        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        let wait = question_wait(s.conn(), &worker).expect("a question wait");
        assert_eq!(wait.reason, format!("#{} QUESTION: which?", first.short()));

        mail.close_question(&first.short()).unwrap().unwrap();
        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        let wait = question_wait(s.conn(), &worker).expect("a question wait");
        assert_eq!(wait.reason, format!("#{} QUESTION: where?", second.short()));
        assert_eq!(
            wait.started_at,
            crate::clock::stamp(open[1].created_at.into())
        );

        mail.close_question(&second.short()).unwrap().unwrap();
        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        assert!(question_wait(s.conn(), &worker).is_none());
    }

    fn held_question(mail: &crate::messaging::mail::Mail, task: &str) {
        mail.enqueue(
            "horch",
            &format!(
                "[horch] QUESTION: {task} is held. Ask the operator: requeue it \
                 (horch ledger requeue {task} \"<reason>\"), or cancel it \
                 (horch ledger cancel {task} \"<reason>\")."
            ),
        )
        .unwrap();
    }

    fn hold(conn: &Connection, run: &str) -> crate::taskledger::tasks::Task {
        conn.execute(
            "UPDATE tasks SET held_reason = '3 attempts failed' WHERE run_id = ?1",
            [run],
        )
        .unwrap();
        crate::taskledger::tasks::resolve(conn, run, "T-1").unwrap()
    }

    #[test]
    fn a_closing_action_answers_the_question_1_time_and_names_the_action() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, _) = asker(&mut s);
        let task = hold(s.conn(), &run);
        let mail = Mail::under(dir.path(), "w1");
        held_question(&mail, "T-1");
        let question = mail.open_questions().unwrap().remove(0);
        crate::taskledger::tasks::requeue_by_operator(s.conn(), &task, "go").unwrap();

        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        mail.put_question(question.id.as_str(), &question.text, question.created_at)
            .unwrap();
        sync_questions(s.conn(), dir.path(), "w1").unwrap();

        let answers: Vec<[String; 5]> = s
            .conn()
            .prepare(
                "SELECT actor, run_id, task_id, mail_id, text FROM events WHERE kind = 'answered'",
            )
            .unwrap()
            .query_map([], |r| {
                Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            answers,
            [[
                "horch".to_string(),
                run,
                task.task_id,
                question.id.short(),
                "Closed by horch ledger requeue T-1.".to_string()
            ]]
        );
    }

    #[test]
    fn a_blocked_message_about_a_task_is_not_a_hold_of_it() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, worker) = asker(&mut s);
        let mail = Mail::under(dir.path(), "w1");
        mail.enqueue(
            "horch",
            "[horch] QUESTION: Hold it (horch ledger hold T-1 \"<reason>\")?",
        )
        .unwrap();
        let task = crate::taskledger::tasks::resolve(s.conn(), &run, "T-1").unwrap();
        record_message(
            s.conn(),
            &MessageEvent {
                subject: &Subject {
                    run_id: run,
                    task_id: Some(task.task_id),
                    worker_id: Some(worker),
                },
                actor: Actor::Worker,
                kind: EventKind::Blocked,
                mail_id: "0a1b2c3d",
                from: "worker-1",
                to: "orchestrator",
                text: "BLOCKED: no key",
                ref_path: None,
            },
        )
        .unwrap();

        sync_questions(s.conn(), dir.path(), "w1").unwrap();

        assert_eq!(mail.open_questions().unwrap().len(), 1);
    }

    #[test]
    fn trf_26_a_requeue_closes_the_held_question() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, _) = asker(&mut s);
        let task = hold(s.conn(), &run);
        let mail = Mail::under(dir.path(), "w1");
        held_question(&mail, "T-1");
        held_question(&mail, "T-9");

        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        assert_eq!(mail.open_questions().unwrap().len(), 2);

        crate::taskledger::tasks::requeue_by_operator(s.conn(), &task, "go").unwrap();
        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        let open = mail.open_questions().unwrap();
        assert_eq!(open.len(), 1, "only the T-1 question closes");
        assert!(open[0].text.contains("T-9 is held"));
    }

    #[test]
    fn trf_26_a_cancel_closes_the_held_question() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, _) = asker(&mut s);
        let task = hold(s.conn(), &run);
        let mail = Mail::under(dir.path(), "w1");
        held_question(&mail, "T-1");

        crate::taskledger::tasks::cancel(s.conn(), &task, "drop").unwrap();
        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        assert!(mail.open_questions().unwrap().is_empty());
    }

    #[test]
    fn trf_26_only_requeue_cancel_and_hold_close_a_question() {
        assert_eq!(closing_event("requeue"), Some(EventKind::Requeued));
        assert_eq!(closing_event("cancel"), Some(EventKind::Cancelled));
        assert_eq!(closing_event("hold"), Some(EventKind::Blocked));
        assert_eq!(closing_event("status"), None);
    }

    #[test]
    fn fu_a05_a_hold_closes_the_question_that_names_it() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, _) = asker(&mut s);
        let mail = Mail::under(dir.path(), "w1");
        for task in ["T-1", "T-9"] {
            mail.enqueue(
                "horch",
                &format!(
                    "[horch] QUESTION: {task} waits for an API. Hold it \
                     (horch ledger hold {task} \"<reason>\")?"
                ),
            )
            .unwrap();
        }
        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        assert_eq!(mail.open_questions().unwrap().len(), 2);

        let task = crate::taskledger::tasks::resolve(s.conn(), &run, "T-1").unwrap();
        crate::taskledger::tasks::hold(s.conn(), &task, "the API is down").unwrap();
        sync_questions(s.conn(), dir.path(), "w1").unwrap();
        let open = mail.open_questions().unwrap();
        assert_eq!(open.len(), 1, "only the T-1 question closes");
        assert!(open[0].text.contains("T-9 waits"));
    }

    #[test]
    fn agent_started_refuses_an_unknown_worker() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let err = agent_started(s.conn(), "w-missing", 4243, Some(2)).unwrap_err();
        assert_eq!(err.to_string(), "no worker w-missing in the task ledger");
    }

    #[test]
    fn agent_started_records_the_pid_and_moves_a_starting_worker_on() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);
        supervisor_started(s.conn(), &id, 4242, Some(1)).unwrap();

        agent_started(s.conn(), &id, 4243, Some(2)).unwrap();

        let w = get(s.conn(), &id).unwrap();
        assert_eq!(w.agent_pid, Some(4243));
        assert_eq!(w.status().unwrap(), WorkerStatus::Claiming);
    }

    fn seconds_left(wait: &Wait) -> i64 {
        (crate::clock::parse(&wait.deadline).unwrap() - crate::clock::now()).num_seconds()
    }

    #[test]
    fn a_held_wait_keeps_its_deadline_and_survives_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);
        set_wait(
            s.conn(),
            &id,
            REVIEWS_WAIT,
            "reviews",
            &["T-9".into()],
            7200,
        )
        .unwrap();

        hold_for_finish(s.conn(), &id).unwrap();

        let waits = waiting(s.conn(), &id).unwrap();
        assert_eq!(waits.len(), 1, "{waits:?}");
        assert!(holds_for_finish(&waits[0]), "{waits:?}");
        assert!(
            (7195..=7200).contains(&seconds_left(&waits[0])),
            "{waits:?}"
        );
    }

    #[test]
    fn a_held_wait_with_no_earlier_wait_lasts_7_days() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);

        hold_for_finish(s.conn(), &id).unwrap();

        let waits = waiting(s.conn(), &id).unwrap();
        assert_eq!(waits.len(), 1, "{waits:?}");
        let left = seconds_left(&waits[0]);
        assert!(
            (7 * 24 * 3600 - 5..=7 * 24 * 3600).contains(&left),
            "{left}"
        );
    }

    #[test]
    fn a_wait_past_its_deadline_is_not_held() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);
        set_wait(s.conn(), &id, REVIEWS_WAIT, "reviews", &["T-9".into()], -60).unwrap();

        hold_for_finish(s.conn(), &id).unwrap();

        let rows: i64 = s
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM worker_waits WHERE worker_id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn a_worker_reads_back_its_controller_and_its_substitution() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let controller = author(&mut store);
        let run_id = get(store.conn(), &controller).unwrap().run_id.unwrap();
        let new = NewWorker {
            run_id,
            persona: "sonnet".into(),
            controller_worker_id: Some(controller.clone()),
            requested_persona: Some("opus".into()),
            substituted_from: Some("claude".into()),
            substitution_reason: Some("usage limit".into()),
            ..Default::default()
        };
        let id = store.immediate(|tx| insert(tx, &new)).unwrap();
        let w = get(store.conn(), &id).unwrap();
        assert_eq!(w.controller_worker_id, Some(controller));
        assert_eq!(w.requested_persona.as_deref(), Some("opus"));
        assert_eq!(w.substituted_from.as_deref(), Some("claude"));
        assert_eq!(w.substitution_reason.as_deref(), Some("usage limit"));
    }

    #[test]
    fn a_controller_of_another_run_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let controller = author(&mut store);
        let (other_run, _) = asker(&mut store);
        let new = NewWorker {
            run_id: other_run,
            persona: "opus".into(),
            controller_worker_id: Some(controller),
            ..Default::default()
        };
        assert!(store.immediate(|tx| insert(tx, &new)).is_err());
    }

    fn worker_as(
        store: &mut Store,
        run: &str,
        role: &str,
        status: WorkerStatus,
        spawned_s_ago: i64,
        checked_in_s_ago: Option<i64>,
    ) -> String {
        let ago = |s: i64| crate::clock::stamp(crate::clock::now() - TimeDelta::seconds(s));
        let new = NewWorker {
            run_id: run.into(),
            persona: "opus".into(),
            role: Some(role.into()),
            workspace_id: Some("w1".into()),
            ..Default::default()
        };
        store
            .immediate(|tx| {
                let id = insert(tx, &new)?;
                tx.execute(
                    "UPDATE workers SET status = ?2, spawned_at = ?3, last_checkin_at = ?4,
                        supervisor_pid = 4242 WHERE worker_id = ?1",
                    params![
                        id,
                        status.as_str(),
                        ago(spawned_s_ago),
                        checked_in_s_ago.map(ago)
                    ],
                )?;
                Ok(id)
            })
            .unwrap()
    }

    fn give_task(conn: &Connection, run: &str, key: &str, worker: &str) -> String {
        let task = crate::taskledger::tasks::resolve(conn, run, key).unwrap();
        conn.execute(
            "UPDATE workers SET task_id = ?1 WHERE worker_id = ?2",
            [&task.task_id, worker],
        )
        .unwrap();
        task.task_id
    }

    fn events_of(conn: &Connection, worker: &str) -> Vec<[Option<String>; 5]> {
        conn.prepare(
            "SELECT run_id, task_id, actor, kind, text FROM events WHERE worker_id = ?1
             ORDER BY event_id",
        )
        .unwrap()
        .query_map([worker], |r| {
            Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    fn assert_preclaim_end(status: WorkerStatus, alive: bool, end_as: WorkerStatus, why: &str) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run_id, _) = asker(&mut s);
        let checked_in_s_ago = (!alive).then_some(0);
        let id = worker_as(&mut s, &run_id, "late", status, 5000, checked_in_s_ago);
        let run = runs::get(s.conn(), &run_id).unwrap();

        let swept = sweep_preclaim(s.conn(), &run, &|_| alive).unwrap();

        assert_eq!(swept.len(), 1, "{status} {alive}: {swept:?}");
        assert_eq!(swept[0].worker.worker_id, id);
        assert_eq!(swept[0].worker.status, status.as_str());
        assert_eq!(swept[0].ended.as_deref(), Some(end_as.as_str()));
        assert_eq!(swept[0].note, why);
        let w = get(s.conn(), &id).unwrap();
        assert_eq!(w.status, end_as.as_str());
        assert_eq!(w.end_reason.as_deref(), Some(why));
        assert_eq!(
            events_of(s.conn(), &id),
            [[
                Some(run_id),
                None,
                Some("watchdog".into()),
                Some("exited".into()),
                Some(format!("late ended {end_as}: {why}.")),
            ]]
        );
    }

    #[test]
    fn a_worker_that_dies_or_goes_silent_before_its_claim_is_ended_with_the_reason() {
        use WorkerStatus::{Claiming, LaunchFailed, NoTask, Spawning, Starting};
        for (status, alive, end_as, why) in [
            (
                Claiming,
                false,
                NoTask,
                "its supervisor is gone before it claimed a task",
            ),
            (
                Claiming,
                true,
                NoTask,
                "no checkin before it claimed a task",
            ),
            (
                Starting,
                false,
                LaunchFailed,
                "its supervisor is gone before the agent ran",
            ),
            (
                Spawning,
                true,
                LaunchFailed,
                "no horch worker checked in after the spawn",
            ),
        ] {
            assert_preclaim_end(status, alive, end_as, why);
        }
    }

    #[test]
    fn a_live_worker_that_claims_for_too_long_is_flagged_1_time_and_not_ended() {
        use WorkerStatus::{Claiming, Starting};
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run_id, _) = asker(&mut s);
        let slow = worker_as(&mut s, &run_id, "slow", Claiming, 6100, Some(0));
        worker_as(&mut s, &run_id, "in-grace", Claiming, 500, Some(0));
        worker_as(&mut s, &run_id, "not-claiming", Starting, 6100, Some(0));
        let run = runs::get(s.conn(), &run_id).unwrap();

        let swept = sweep_preclaim(s.conn(), &run, &|_| true).unwrap();

        assert_eq!(swept.len(), 1, "{swept:?}");
        assert_eq!(swept[0].worker.worker_id, slow);
        assert_eq!(swept[0].ended, None);
        let note = &swept[0].note;
        assert!(
            note.starts_with("slow has not claimed a task in 61"),
            "{note}"
        );
        assert_eq!(
            events_of(s.conn(), &slow),
            [[
                Some(run_id),
                None,
                Some("watchdog".into()),
                Some("verdict".into()),
                Some(format!("No claim: {note}.")),
            ]]
        );
        assert_eq!(get(s.conn(), &slow).unwrap().status, "claiming");
        let again = sweep_preclaim(s.conn(), &run, &|_| true).unwrap();
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn the_preclaim_sweep_leaves_a_claimed_worker_and_the_orchestrator() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run_id, _) = asker(&mut s);
        worker_as(&mut s, &run_id, "busy", WorkerStatus::Working, 5000, None);
        let boss = worker_as(&mut s, &run_id, "boss", WorkerStatus::Claiming, 5000, None);
        s.conn()
            .execute(
                "UPDATE workers SET kind = ?2 WHERE worker_id = ?1",
                params![boss, WorkerKind::Orchestrator.as_str()],
            )
            .unwrap();
        let run = runs::get(s.conn(), &run_id).unwrap();

        let swept = sweep_preclaim(s.conn(), &run, &|_| false).unwrap();

        assert!(swept.is_empty(), "{swept:?}");
    }

    #[test]
    fn the_claim_time_counts_from_the_start_of_the_worker_and_not_from_its_spawn() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run_id, _) = asker(&mut s);
        let id = worker_as(&mut s, &run_id, "w", WorkerStatus::Claiming, 6100, Some(0));
        s.conn()
            .execute(
                "UPDATE workers SET started_at = ?2 WHERE worker_id = ?1",
                [&id, &util::now()],
            )
            .unwrap();
        let run = runs::get(s.conn(), &run_id).unwrap();

        let swept = sweep_preclaim(s.conn(), &run, &|_| true).unwrap();

        assert!(swept.is_empty(), "{swept:?}");
    }

    #[test]
    fn a_worker_with_no_recorded_supervisor_is_not_ended_as_gone() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run_id, _) = asker(&mut s);
        worker_as(&mut s, &run_id, "w", WorkerStatus::Spawning, 5, Some(0));
        s.conn()
            .execute("UPDATE workers SET supervisor_pid = NULL", [])
            .unwrap();
        let run = runs::get(s.conn(), &run_id).unwrap();

        let swept = sweep_preclaim(s.conn(), &run, &|_| false).unwrap();

        assert!(swept.is_empty(), "{swept:?}");
    }

    #[test]
    fn a_message_of_the_orchestrator_is_about_the_worker_that_receives_it() {
        let role = crate::taskledger::orchestrator::ROLE;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, worker) = asker(&mut s);
        worker_as(&mut s, &run, role, WorkerStatus::Working, 10, Some(0));

        assert_eq!(
            subject_of(s.conn(), role, "worker-1"),
            about(&run, Some(&worker), None)
        );
    }

    #[test]
    fn only_a_reviews_wait_ends_when_each_of_its_tasks_is_closed() {
        use crate::taskledger::tasks;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, worker) = asker(&mut s);
        let task = tasks::resolve(s.conn(), &run, "T-1").unwrap();
        let open_waits = |kind: &str, ids: &[&str]| {
            let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            set_wait(s.conn(), &worker, kind, "reviews", &ids, 60).unwrap();
            waiting(s.conn(), &worker).unwrap().len()
        };

        assert_eq!(open_waits(REVIEWS_WAIT, &[&task.task_id]), 1);
        tasks::cancel(s.conn(), &task, "drop").unwrap();
        let with_unknown = [task.task_id.as_str(), "no-such-task"];
        assert_eq!(open_waits(REVIEWS_WAIT, &with_unknown), 1);
        assert_eq!(open_waits(REVIEWS_WAIT, &[&task.task_id]), 0);
        assert_eq!(open_waits("background", &[&task.task_id]), 1);
    }

    #[test]
    fn a_wait_past_its_deadline_is_removed_and_the_others_stay() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);
        set_wait(s.conn(), &id, "background", "build", &[], -60).unwrap();
        set_wait(s.conn(), &id, REVIEWS_WAIT, "reviews", &["T-9".into()], 60).unwrap();
        s.conn()
            .execute("UPDATE workers SET stall_rounds = 2", [])
            .unwrap();

        let open = waiting(s.conn(), &id).unwrap();

        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(open[0].kind, REVIEWS_WAIT);
        assert_eq!(open[0].reason, "reviews");
        assert_eq!(open[0].task_ids, ["T-9"]);
        let rows: i64 = s
            .conn()
            .query_row("SELECT COUNT(*) FROM worker_waits", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        assert_eq!(get(s.conn(), &id).unwrap().stall_rounds, 0);
    }

    #[test]
    fn a_question_wait_lasts_7_days_from_the_question_and_keeps_the_stall_count() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (_, worker) = asker(&mut s);
        let mail = Mail::under(dir.path(), "w1");
        mail.enqueue("worker-1", "QUESTION: which?").unwrap();
        s.conn()
            .execute("UPDATE workers SET stall_rounds = 2", [])
            .unwrap();

        sync_questions(s.conn(), dir.path(), "w1").unwrap();

        let wait = question_wait(s.conn(), &worker).expect("a question wait");
        let lasts = util::seconds_between(&wait.started_at, &wait.deadline);
        assert_eq!(lasts, Some(7 * 24 * 3600));
        assert_eq!(get(s.conn(), &worker).unwrap().stall_rounds, 2);
    }

    #[test]
    fn an_action_from_before_the_question_does_not_close_it() {
        use crate::messaging::mail::Mail;
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, _) = asker(&mut s);
        let task = hold(s.conn(), &run);
        crate::taskledger::tasks::requeue_by_operator(s.conn(), &task, "go").unwrap();
        s.conn()
            .execute("UPDATE events SET at = '2020-01-01T00:00:00Z'", [])
            .unwrap();
        let mail = Mail::under(dir.path(), "w1");
        held_question(&mail, "T-1");

        sync_questions(s.conn(), dir.path(), "w1").unwrap();

        assert_eq!(mail.open_questions().unwrap().len(), 1);
    }

    fn subject_of(conn: &Connection, from: &str, to: &str) -> Option<Subject> {
        let ends = MessageEnds {
            workspace: "w1",
            sender_worker: None,
            from,
            to,
            answers: None,
        };
        message_subject(conn, &ends).unwrap()
    }

    fn about(run: &str, worker: Option<&str>, task: Option<&str>) -> Option<Subject> {
        Some(Subject {
            run_id: run.into(),
            task_id: task.map(Into::into),
            worker_id: worker.map(Into::into),
        })
    }

    #[test]
    fn a_message_is_about_the_worker_that_sends_or_receives_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, first) = asker(&mut s);
        let task = give_task(s.conn(), &run, "T-1", &first);
        let second = worker_as(&mut s, &run, "worker-2", WorkerStatus::Working, 10, Some(0));
        let conn = s.conn();

        let first_subject = about(&run, Some(&first), Some(&task));
        let second_subject = about(&run, Some(&second), None);
        assert_eq!(subject_of(conn, "worker-1", "worker-2"), first_subject);
        assert_eq!(subject_of(conn, "orchestrator", "worker-2"), second_subject);
        assert_eq!(subject_of(conn, "nobody", "worker-2"), second_subject);
        assert_eq!(
            subject_of(conn, "nobody", "orchestrator"),
            about(&run, None, None)
        );
        let known_sender = MessageEnds {
            workspace: "w1",
            sender_worker: Some(&second),
            from: "worker-1",
            to: "worker-1",
            answers: None,
        };
        let subject = message_subject(conn, &known_sender).unwrap();
        assert_eq!(subject, second_subject);
    }

    #[test]
    fn a_message_of_a_controlled_worker_is_about_the_task_of_its_controller() {
        use crate::taskledger::tasks::{self, NewTask};
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, controller) = asker(&mut s);
        let controlled = worker_as(&mut s, &run, "helper", WorkerStatus::Working, 10, Some(0));
        let own = NewTask::work("own", "own.md", "opus");
        let run_row = runs::get(s.conn(), &run).unwrap();
        tasks::add(s.conn(), &run_row, &own, Actor::Orchestrator).unwrap();
        let task = give_task(s.conn(), &run, "T-1", &controller);
        let own_task = give_task(s.conn(), &run, "T-2", &controlled);

        assert_eq!(
            subject_of(s.conn(), "helper", "orchestrator"),
            about(&run, Some(&controlled), Some(&own_task))
        );
        s.conn()
            .execute(
                "UPDATE workers SET controller_worker_id = ?1 WHERE worker_id = ?2",
                [&controller, &controlled],
            )
            .unwrap();
        assert_eq!(
            subject_of(s.conn(), "helper", "orchestrator"),
            about(&run, Some(&controlled), Some(&task))
        );
    }

    #[test]
    fn an_answer_is_about_its_question_and_an_ended_run_has_no_subject() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, worker) = asker(&mut s);
        let asked = about(&run, Some("asker-9"), Some("task-q"));
        let question = MessageEvent {
            subject: asked.as_ref().unwrap(),
            actor: Actor::Worker,
            kind: EventKind::Question,
            mail_id: "0a1b2c3d",
            from: "worker-9",
            to: "orchestrator",
            text: "QUESTION: which?",
            ref_path: None,
        };
        record_message(s.conn(), &question).unwrap();
        let answer_to = |mail_id| {
            let ends = MessageEnds {
                workspace: "w1",
                sender_worker: None,
                from: "orchestrator",
                to: "worker-1",
                answers: Some(mail_id),
            };
            message_subject(s.conn(), &ends).unwrap()
        };

        assert_eq!(answer_to("0a1b2c3d"), asked);
        assert_eq!(answer_to("ffffffff"), about(&run, Some(&worker), None));
        s.conn()
            .execute("UPDATE runs SET status = ?1", [RunStatus::Done.as_str()])
            .unwrap();
        assert_eq!(answer_to("0a1b2c3d"), None);
    }

    #[test]
    fn a_link_that_is_not_of_the_run_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let outsider = author(&mut s);
        let outside_run = get(s.conn(), &outsider).unwrap().run_id.unwrap();
        let (run, _) = asker(&mut s);
        let task = hold(s.conn(), &run).task_id;
        let refused = |run_id: &str, previous: Option<&str>, target: Option<&str>| {
            let new = NewWorker {
                run_id: run_id.into(),
                previous_worker_id: previous.map(Into::into),
                target_task_id: target.map(Into::into),
                ..Default::default()
            };
            insert(s.conn(), &new).unwrap_err().to_string()
        };

        assert_eq!(
            refused(&run, Some(&outsider), Some("no-such-task")),
            format!("worker {outsider} belongs to another run")
        );
        assert_eq!(
            refused(&run, Some("w-missing"), None),
            "no worker w-missing in the task ledger"
        );
        assert_eq!(
            refused(&outside_run, None, Some(&task)),
            format!("task {task} is not a task of this run")
        );
    }

    #[test]
    fn a_waiting_line_of_the_agent_opens_a_background_wait_for_1_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);
        let say = |source, text| progress(s.conn(), &id, source, EventKind::Progress, text);

        say(ProgressSource::Agent, " waiting: the build ").unwrap();
        say(ProgressSource::Transcript, "new tokens").unwrap();
        let waits = waiting(s.conn(), &id).unwrap();
        assert_eq!(waits.len(), 1, "{waits:?}");
        assert_eq!(waits[0].kind, "background");
        assert_eq!(waits[0].reason, "the build");
        let left = seconds_left(&waits[0]);
        assert!((24 * 3600 - 5..=24 * 3600).contains(&left), "{left}");

        say(ProgressSource::Agent, "built").unwrap();
        assert!(waiting(s.conn(), &id).unwrap().is_empty());
    }

    fn wait_after(text: &str) -> Option<String> {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let id = author(&mut s);
        let agent = ProgressSource::Agent;
        progress(s.conn(), &id, agent, EventKind::Progress, text).unwrap();
        let waits = waiting(s.conn(), &id).unwrap();
        waits.into_iter().next().map(|wait| wait.reason)
    }

    #[test]
    fn a_wait_that_starts_a_later_sentence_or_line_is_recorded() {
        for (text, reason) in [
            (
                "2 of 4 graders differ, so 8 pairs are needed. waiting: 12 more web-qa runs in the background",
                "12 more web-qa runs in the background",
            ),
            ("review done\n  waiting: the runner", "the runner"),
            ("Fix sent. Waiting: the answer. Then I land.", "the answer. Then I land."),
            ("I read \"a.md\" and `b`. waiting: the build", "the build"),
        ] {
            assert_eq!(wait_after(text).as_deref(), Some(reason), "{text}");
        }
    }

    #[test]
    fn a_quoted_or_negated_wait_is_not_recorded() {
        for text in [
            "\"waiting: the build\" was my last line",
            "I wrote \"Tests ran. waiting: the build\" before",
            "I wrote \u{201c}Tests ran. waiting: the build\u{201d} before",
            "The brief says `Run it. waiting: <what>` here",
            "I am not waiting: the build passed",
            "Build passed. No longer waiting: I continue",
            "Build passed. waiting: nothing",
            "waiting: none.",
        ] {
            assert_eq!(wait_after(text), None, "{text}");
        }
    }

    #[test]
    fn a_session_and_a_progress_line_are_events_of_the_worker_and_its_task() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, worker) = asker(&mut s);
        let task = give_task(s.conn(), &run, "T-1", &worker);
        let conn = s.conn();
        let say = |source, text| progress(conn, &worker, source, EventKind::Progress, text);

        assert!(set_session(conn, &worker, Some("s-1"), None).unwrap());
        assert!(!set_session(conn, &worker, Some("s-2"), None).unwrap());
        say(ProgressSource::Agent, "built").unwrap();
        say(ProgressSource::Transcript, "new tokens").unwrap();

        let session = "Session s-1 recorded. Transcript: (unknown).";
        let expected = [
            ["supervisor", "session", session],
            ["worker", "progress", "built"],
            ["watchdog", "progress", "new tokens"],
        ]
        .map(|[actor, kind, text]| [&run, &task, actor, kind, text].map(|v| Some(v.into())));
        assert_eq!(events_of(conn, &worker), expected);
    }
}
