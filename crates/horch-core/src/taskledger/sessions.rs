use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};

use super::model::{Actor, EventKind, RunStatus, TaskStatus, WorkerKind, WorkerStatus};
use super::session_liveness::{self, Evidence, Reason, State};
use super::workers::Worker;
use crate::clock::{
    self,
    civil::{DateTime, TimeDelta, Utc},
};
use crate::procid::Identity;
use crate::runtime::Backend;
use crate::telemetry::{
    context,
    readers::{self, Located, Unreadable},
};
use crate::usage::Locations;
use crate::workspace::model::Pane;

pub const RECENT_WINDOW_DAYS: i64 = 14;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskCounts {
    pub done: u64,
    pub active: u64,
    pub open: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ConversationState {
    Available {
        tokens: Option<u64>,
        window: Option<u64>,
        bytes: u64,
        transcript: PathBuf,
    },
    Missing(String),
    Unreadable(String),
    NoId,
    UnsupportedHarness(String),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub worker_id: String,
    pub project_root: String,
    pub harness: Option<String>,
    pub model: Option<String>,
    pub workspace_id: Option<String>,
    pub pane_id: Option<String>,
    pub backend: Backend,
    pub session_id: Option<String>,
    #[serde(with = "StateValue")]
    pub state: State,
    pub runs: Vec<String>,
    pub active_run_ids: Vec<String>,
    pub tasks: TaskCounts,
    pub last_activity_at: String,
    pub conversation: ConversationState,
    pub can_resume: bool,
}

pub struct ListQuery<'a> {
    pub project_root: Option<&'a Path>,
    pub include_all: bool,
    pub now: DateTime<Utc>,
    pub locations: &'a Locations,
    pub cache_dir: &'a Path,
}

impl ListQuery<'_> {
    const TOKEN_READ_LIMIT: usize = 10;
}

pub fn list(
    conn: &Connection,
    query: &ListQuery<'_>,
    evidence: &dyn Evidence,
) -> Result<Vec<SessionSummary>> {
    let root = query
        .project_root
        .filter(|_| !query.include_all)
        .map(super::runs::root_key);
    let cutoff = (!query.include_all).then(|| query.now - TimeDelta::days(RECENT_WINDOW_DAYS));
    let evidence = PaneSnapshots {
        evidence,
        herdr: OnceCell::new(),
        hc: OnceCell::new(),
    };
    let workers = candidates(conn, root.as_deref(), None)?;
    let legacy = LegacySessions::for_candidates(conn, &workers)?;
    let mut seen = HashSet::new();
    let mut summaries = Vec::new();
    for mut worker in workers {
        legacy.resolve(&mut worker);
        if worker
            .session_id
            .as_ref()
            .is_some_and(|id| !seen.insert(id.clone()))
        {
            continue;
        }
        let activity = last_activity(conn, &worker)?;
        if older_than(&activity, cutoff) {
            continue;
        }
        summaries.extend(summarize(conn, worker, activity, query, &evidence)?);
    }
    summaries.sort_by(session_order);
    for summary in summaries.iter_mut().take(ListQuery::TOKEN_READ_LIMIT) {
        read_tokens(summary, query);
    }
    Ok(summaries)
}

pub fn find_by_session_id(
    conn: &Connection,
    session_id: &str,
    query: &ListQuery<'_>,
    evidence: &dyn Evidence,
) -> Result<Option<SessionSummary>> {
    if session_id.is_empty() {
        return Ok(None);
    }
    let workers = candidates(conn, None, Some(session_id))?;
    let legacy = LegacySessions::for_candidates(conn, &workers)?;
    let found = workers
        .into_iter()
        .map(|mut worker| {
            legacy.resolve(&mut worker);
            worker
        })
        .find(|worker| worker.session_id.as_deref() == Some(session_id));
    let Some(worker) = found else {
        return Ok(None);
    };
    let activity = last_activity(conn, &worker)?;
    let mut summary = summarize(conn, worker, activity, query, evidence)?;
    if let Some(summary) = &mut summary {
        read_tokens(summary, query);
    }
    Ok(summary)
}

fn candidates(
    conn: &Connection,
    root: Option<&str>,
    session_id: Option<&str>,
) -> Result<Vec<Worker>> {
    let mut stmt = conn.prepare(
        "SELECT w.*, COALESCE(p.root, w.project_root) AS resolved_root,
             CASE WHEN NULLIF(w.session_id, '') IS NOT NULL AND (w.harness IS NULL OR w.model IS NULL)
                  THEN (SELECT record_json FROM session_records WHERE record_id = w.legacy_record_id)
             END AS linked_metadata
         FROM workers w
         LEFT JOIN runs r ON r.run_id = w.run_id
         LEFT JOIN projects p ON p.project_id = r.project_id
         WHERE w.kind = ?1
           AND (?2 IS NULL OR COALESCE(p.root, w.project_root) = ?2)
           AND (?3 IS NULL OR w.session_id = ?3 OR NULLIF(w.session_id, '') IS NULL)
         ORDER BY w.rowid DESC",
    )?;
    let rows = stmt.query_map(
        params![WorkerKind::Orchestrator.as_str(), root, session_id],
        candidate_from_row,
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn candidate_from_row(row: &Row<'_>) -> rusqlite::Result<Worker> {
    let mut worker = Worker::from_row(row)?;
    worker.project_root = row.get("resolved_root")?;
    let metadata = row
        .get_ref("linked_metadata")?
        .as_str()
        .ok()
        .and_then(|json| serde_json::from_str::<LegacyMetadata>(json).ok());
    if let Some(metadata) = metadata {
        metadata.fill(&mut worker);
    }
    Ok(worker)
}

#[derive(Default)]
struct LegacySessions {
    by_id: HashMap<String, LegacySession>,
    by_workspace_and_root: HashMap<String, HashMap<String, String>>,
}

struct LegacySession {
    session_id: String,
    metadata: LegacyMetadata,
}

#[derive(Deserialize)]
struct LegacyMetadata {
    #[serde(rename = "agent")]
    harness: Option<String>,
    model: Option<String>,
}

impl LegacyMetadata {
    fn fill(&self, worker: &mut Worker) {
        worker.harness = worker.harness.take().or_else(|| self.harness.clone());
        worker.model = worker.model.take().or_else(|| self.model.clone());
    }
}

impl LegacySessions {
    fn for_candidates(conn: &Connection, workers: &[Worker]) -> Result<Self> {
        if workers.iter().any(needs_legacy_record) {
            return legacy_sessions(conn);
        }
        Ok(Self::default())
    }

    fn resolve(&self, worker: &mut Worker) {
        if !missing_session_id(worker) {
            return;
        }
        let record_id = worker
            .legacy_record_id
            .as_deref()
            .or_else(|| self.record_in_workspace(worker));
        let legacy = record_id.and_then(|id| self.by_id.get(id));
        worker.session_id = legacy.map(|record| record.session_id.clone());
        if let Some(record) = legacy {
            record.metadata.fill(worker);
        }
    }

    fn record_in_workspace(&self, worker: &Worker) -> Option<&str> {
        let workspace = worker.workspace_id.as_deref()?;
        let root = worker.project_root.as_deref()?;
        self.by_workspace_and_root
            .get(workspace)?
            .get(root)
            .map(String::as_str)
    }

    fn add_row(&mut self, row: &Row<'_>) -> rusqlite::Result<()> {
        let id: String = row.get(0)?;
        let workspace_and_root = text_field(row, 1)?.zip(text_field(row, 5)?);
        if let Some((workspace, root)) = workspace_and_root {
            let root = super::runs::root_key(Path::new(&root));
            self.by_workspace_and_root
                .entry(workspace)
                .or_default()
                .entry(root)
                .or_insert_with(|| id.clone());
        }
        self.by_id.insert(
            id,
            LegacySession {
                session_id: row.get(2)?,
                metadata: LegacyMetadata {
                    harness: text_field(row, 3)?,
                    model: text_field(row, 4)?,
                },
            },
        );
        Ok(())
    }
}

fn text_field(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<String>> {
    Ok(row.get_ref(column)?.as_str().ok().map(str::to_owned))
}

fn missing_session_id(worker: &Worker) -> bool {
    worker.session_id.as_deref().is_none_or(str::is_empty)
}

fn needs_legacy_record(worker: &Worker) -> bool {
    missing_session_id(worker)
        && (worker.legacy_record_id.is_some() || worker.workspace_id.is_some())
}

fn legacy_sessions(conn: &Connection) -> Result<LegacySessions> {
    let mut statement = conn.prepare(
        "WITH legacy_records AS (
             SELECT record_id, rowid, updated_at, project_root,
                    CASE WHEN json_valid(record_json) THEN record_json END AS record
             FROM session_records
         )
         SELECT record_id,
                CASE WHEN json_extract(record, '$.kind') = ?1
                     THEN json_extract(record, '$.workspace_id') END,
                json_extract(record, '$.session_id'),
                json_extract(record, '$.agent'),
                json_extract(record, '$.model'),
                COALESCE(NULLIF(json_extract(record, '$.workdir'), ''), NULLIF(project_root, ''))
         FROM legacy_records
         WHERE (json_extract(record, '$.kind') = ?1 OR record_id IN (
                    SELECT legacy_record_id FROM workers WHERE kind = ?1
                      AND legacy_record_id IS NOT NULL
                ))
           AND json_type(record, '$.session_id') = 'text'
           AND json_extract(record, '$.session_id') <> ''
         ORDER BY updated_at DESC, rowid DESC",
    )?;
    let mut rows = statement.query([WorkerKind::Orchestrator.as_str()])?;
    let mut sessions = LegacySessions::default();
    while let Some(row) = rows.next()? {
        sessions.add_row(row)?;
    }
    Ok(sessions)
}

fn last_activity(conn: &Connection, worker: &Worker) -> Result<String> {
    let at: Option<String> = conn
        .prepare_cached(
            "SELECT MAX(at) FROM (
                SELECT at, actor, kind FROM events e WHERE e.worker_id = ?1
                  AND NOT EXISTS (
                    SELECT 1 FROM runs r WHERE r.run_id = e.run_id
                      AND r.orchestrator_worker_id <> ?1
                  )
                UNION ALL
                SELECT at, actor, kind FROM events WHERE run_id IN (
                    SELECT run_id FROM runs
                    WHERE orchestrator_worker_id = ?1
                       OR (orchestrator_worker_id IS NULL AND run_id = ?2)
                )
             ) WHERE actor <> ?3 AND NOT (actor = ?4 AND kind IN (?5, ?6, ?7))",
        )?
        .query_row(
            params![
                worker.worker_id,
                worker.run_id,
                Actor::Watchdog.as_str(),
                Actor::Horch.as_str(),
                EventKind::CleanupFailed.as_str(),
                EventKind::Woke.as_str(),
                EventKind::Verdict.as_str(),
            ],
            |row| row.get(0),
        )?;
    Ok(at
        .or_else(|| worker.started_at.clone())
        .or_else(|| worker.spawned_at.clone())
        .unwrap_or_default())
}

fn older_than(activity: &str, cutoff: Option<DateTime<Utc>>) -> bool {
    cutoff
        .zip(clock::parse(activity))
        .is_some_and(|(cutoff, activity)| activity < cutoff)
}

fn summarize(
    conn: &Connection,
    worker: Worker,
    last_activity_at: String,
    query: &ListQuery<'_>,
    evidence: &dyn Evidence,
) -> Result<Option<SessionSummary>> {
    super::store::assert_no_open_write("session liveness and conversation");
    let conversation = conversation(&worker, query.locations);
    let can_resume = matches!(conversation, ConversationState::Available { .. });
    if worker.status == WorkerStatus::LaunchFailed.as_str() && !can_resume {
        return Ok(None);
    }
    let GroupedRuns {
        slugs,
        active_ids,
        tasks,
    } = grouped_runs(conn, &worker)?;
    let state = session_liveness::of(&worker, evidence);
    Ok(Some(SessionSummary {
        worker_id: worker.worker_id,
        project_root: worker.project_root.unwrap_or_default(),
        harness: worker.harness,
        model: worker.model,
        workspace_id: worker.workspace_id,
        pane_id: worker.pane_id,
        backend: worker.backend,
        session_id: worker.session_id,
        state,
        runs: slugs,
        active_run_ids: active_ids,
        tasks,
        last_activity_at,
        conversation,
        can_resume,
    }))
}

struct GroupedRuns {
    slugs: Vec<String>,
    active_ids: Vec<String>,
    tasks: TaskCounts,
}

struct RunFacts {
    id: String,
    slug: String,
    active: bool,
    counts: TaskCounts,
}

fn grouped_runs(conn: &Connection, worker: &Worker) -> Result<GroupedRuns> {
    let mut stmt = conn.prepare_cached(
        "SELECT r.run_id, r.slug, r.status = ?3
                    AND (r.orchestrator_worker_id = ?1 OR r.orchestrator_worker_id IS NULL),
                COUNT(CASE WHEN t.status = ?4 THEN 1 END),
                COUNT(CASE WHEN t.status IN (?5, ?6) THEN 1 END),
                COUNT(CASE WHEN t.status = ?7 THEN 1 END)
         FROM runs r LEFT JOIN tasks t ON t.run_id = r.run_id
              AND (r.orchestrator_worker_id = ?1 OR r.orchestrator_worker_id IS NULL)
         WHERE r.orchestrator_worker_id = ?1 OR r.run_id = ?2
         GROUP BY r.run_id
         ORDER BY 3 DESC, r.started_at DESC, r.rowid DESC",
    )?;
    let rows = stmt.query_map(
        params![
            worker.worker_id,
            worker.run_id,
            RunStatus::Active.as_str(),
            TaskStatus::Done.as_str(),
            TaskStatus::Running.as_str(),
            TaskStatus::Landing.as_str(),
            TaskStatus::Queued.as_str(),
        ],
        run_facts_from_row,
    )?;
    let mut group = GroupedRuns {
        slugs: Vec::new(),
        active_ids: Vec::new(),
        tasks: TaskCounts {
            done: 0,
            active: 0,
            open: 0,
        },
    };
    for run in rows {
        group.add(run?);
    }
    Ok(group)
}

fn run_facts_from_row(row: &Row<'_>) -> rusqlite::Result<RunFacts> {
    Ok(RunFacts {
        id: row.get(0)?,
        slug: row.get(1)?,
        active: row.get(2)?,
        counts: TaskCounts {
            done: row.get(3)?,
            active: row.get(4)?,
            open: row.get(5)?,
        },
    })
}

impl GroupedRuns {
    fn add(&mut self, run: RunFacts) {
        self.slugs.push(run.slug);
        if run.active {
            self.active_ids.push(run.id);
        }
        self.tasks.done += run.counts.done;
        self.tasks.active += run.counts.active;
        self.tasks.open += run.counts.open;
    }
}

fn conversation(worker: &Worker, locations: &Locations) -> ConversationState {
    let harness = worker.harness.as_deref().unwrap_or("unknown");
    if !matches!(harness, "claude" | "codex") {
        return ConversationState::UnsupportedHarness(harness.into());
    }
    let Some(id) = worker.session_id.as_deref() else {
        return ConversationState::NoId;
    };
    match readers::locate(locations, harness, id) {
        Ok(Located::Files(files)) => files.into_iter().next().map_or_else(
            || ConversationState::Unreadable(format!("no {harness} context reader")),
            transcript_size,
        ),
        Ok(Located::OpenCode(_)) => ConversationState::UnsupportedHarness(harness.into()),
        Err(Unreadable::NoTranscript(message)) => {
            recorded_transcript(worker).unwrap_or(ConversationState::Missing(message))
        }
        Err(Unreadable::Failed(message) | Unreadable::NotRead(message)) => {
            ConversationState::Unreadable(message)
        }
        Err(error @ Unreadable::NoSessionId) => ConversationState::Unreadable(error.to_string()),
    }
}

fn transcript_size(transcript: PathBuf) -> ConversationState {
    match std::fs::metadata(&transcript) {
        Ok(meta) => ConversationState::Available {
            tokens: None,
            window: None,
            bytes: meta.len(),
            transcript,
        },
        Err(error) => {
            ConversationState::Unreadable(format!("reading {}: {error}", transcript.display()))
        }
    }
}

fn read_tokens(summary: &mut SessionSummary, query: &ListQuery<'_>) {
    let ConversationState::Available {
        transcript,
        tokens,
        window,
        ..
    } = &mut summary.conversation
    else {
        return;
    };
    let Some(harness) = summary.harness.as_deref() else {
        return;
    };
    let reading = context::read_current(
        query.locations,
        query.cache_dir,
        harness,
        summary.session_id.as_deref(),
    );
    if let Some(reading) = reading
        .ok()
        .filter(|reading| reading.transcript == *transcript)
    {
        *tokens = reading.tokens;
        *window = reading.window;
    }
}

fn recorded_transcript(worker: &Worker) -> Option<ConversationState> {
    let transcript = PathBuf::from(worker.transcript_path.as_deref()?);
    let meta = std::fs::metadata(&transcript)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    Some(ConversationState::Available {
        tokens: None,
        window: None,
        bytes: meta.len(),
        transcript,
    })
}

fn session_order(left: &SessionSummary, right: &SessionSummary) -> Ordering {
    state_order(&left.state)
        .cmp(&state_order(&right.state))
        .then_with(|| right.last_activity_at.cmp(&left.last_activity_at))
}

fn state_order(state: &State) -> u8 {
    match state {
        State::Running { .. } => 0,
        State::RunningWithoutWindow { .. } => 1,
        State::Interrupted { .. } => 2,
        State::Unknown { .. } => 3,
    }
}

struct PaneSnapshots<'a> {
    evidence: &'a dyn Evidence,
    herdr: OnceCell<Result<Vec<Pane>, String>>,
    hc: OnceCell<Result<Vec<Pane>, String>>,
}

impl Evidence for PaneSnapshots<'_> {
    fn boot_time(&self) -> Option<SystemTime> {
        self.evidence.boot_time()
    }

    fn started_at(&self, started: u64) -> Option<SystemTime> {
        self.evidence.started_at(started)
    }

    fn process(&self, pid: u32, started: Option<u64>) -> Identity {
        self.evidence.process(pid, started)
    }

    fn pid_alive(&self, pid: u32) -> bool {
        self.evidence.pid_alive(pid)
    }

    fn panes(&self, backend: Backend) -> Result<Vec<Pane>> {
        let snapshot = match backend {
            Backend::Herdr => &self.herdr,
            Backend::Hc => &self.hc,
        };
        snapshot
            .get_or_init(|| {
                self.evidence
                    .panes(backend)
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .cloned()
            .map_err(|message| anyhow::anyhow!("{message}"))
    }
}

#[derive(Serialize)]
#[serde(remote = "State")]
enum StateValue {
    Running {
        workspace_id: String,
        pane_id: String,
        backend: Backend,
    },
    RunningWithoutWindow {
        pid: u32,
        started: u64,
    },
    Interrupted {
        #[serde(with = "ReasonValue")]
        reason: Reason,
    },
    Unknown {
        #[serde(with = "ReasonValue")]
        reason: Reason,
    },
}

#[derive(Serialize)]
#[serde(remote = "Reason")]
enum ReasonValue {
    ProcessGone,
    PidReused,
    BeforeBoot,
    PaneHoldsAnotherSession,
    ProcessUnreadable,
    PanesUnreadable,
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Instant, SystemTime};

    use rusqlite::params;
    use rusqlite::trace::{TraceEvent, TraceEventCodes};

    use super::*;
    use crate::clock;
    use crate::procid::Identity;
    use crate::taskledger::model::Origin;
    use crate::taskledger::schema;
    use crate::workspace::model::Pane;

    const PROJECT: &str = "/repo";
    const NOW: &str = "2026-12-31T12:00:00Z";
    const RECENT: &str = "2026-12-29T12:00:00Z";
    const OLD: &str = "2026-12-11T12:00:00Z";

    struct Fixture {
        conn: Connection,
        locations: Locations,
        dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let locations = Locations::under_home(dir.path(), &Default::default());
            let mut conn = Connection::open_in_memory().unwrap();
            schema::migrate(&mut conn).unwrap();
            Self {
                conn,
                locations,
                dir,
            }
        }

        fn query(&self, include_all: bool) -> ListQuery<'_> {
            ListQuery {
                project_root: Some(Path::new(PROJECT)),
                include_all,
                now: clock::parse(NOW).unwrap(),
                locations: &self.locations,
                cache_dir: self.dir.path(),
            }
        }

        fn list(&self, include_all: bool) -> Vec<SessionSummary> {
            list(&self.conn, &self.query(include_all), &LiveFacts::default()).unwrap()
        }

        fn insert_worker(&self, id: &str, started: &str) {
            self.conn
                .execute(
                    "INSERT INTO workers (worker_id, kind, persona, status, host,
                    project_root, started_at, harness, session_id)
                 VALUES (?1, ?2, ?2, ?3, 'host', ?4, ?5, 'claude', ?1)",
                    params![
                        id,
                        WorkerKind::Orchestrator.as_str(),
                        WorkerStatus::Working.as_str(),
                        PROJECT,
                        started
                    ],
                )
                .unwrap();
        }
    }

    #[derive(Default)]
    struct LiveFacts {
        panes: Vec<Pane>,
        pane_reads: Cell<u32>,
        fail_panes: bool,
    }

    impl Evidence for LiveFacts {
        fn boot_time(&self) -> Option<SystemTime> {
            None
        }

        fn started_at(&self, _: u64) -> Option<SystemTime> {
            None
        }

        fn process(&self, _: u32, _: Option<u64>) -> Identity {
            Identity::Same
        }

        fn pid_alive(&self, _: u32) -> bool {
            true
        }

        fn panes(&self, _: Backend) -> Result<Vec<Pane>> {
            self.pane_reads.set(self.pane_reads.get() + 1);
            anyhow::ensure!(!self.fail_panes, "pane list unavailable");
            Ok(self.panes.clone())
        }
    }

    fn done_run(fixture: &Fixture) {
        let conn = &fixture.conn;
        let started = "2026-12-26T12:00:00Z";
        conn.execute(
            "INSERT INTO projects VALUES ('project', ?1, ?2)",
            params![PROJECT, started],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO runs (run_id, project_id, slug, orchestrator_worker_id, status, started_at)
             VALUES ('run', 'project', 'finished', 'done-only', ?1, ?2)",
            params![RunStatus::Done.as_str(), started],
        ).unwrap();
        conn.execute(
            "INSERT INTO tasks (task_id, run_id, seq, title, status, origin, created_at, updated_at)
             SELECT n, 'run', n, 'task', ?1, ?2, ?3, ?3 FROM
             (SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3)",
            params![TaskStatus::Done.as_str(), Origin::Import.as_str(), started],
        ).unwrap();
    }

    fn event(fixture: &Fixture, at: &str, actor: Actor, kind: EventKind) {
        fixture
            .conn
            .execute(
                "INSERT INTO events (at, worker_id, actor, kind) VALUES (?1, 'old', ?2, ?3)",
                params![at, actor.as_str(), kind.as_str()],
            )
            .unwrap();
    }

    fn old_with_housekeeping() -> Fixture {
        let fixture = Fixture::new();
        fixture.insert_worker("old", OLD);
        let recent_event = "2026-12-31T11:00:00Z";
        event(&fixture, recent_event, Actor::Watchdog, EventKind::Verdict);
        event(&fixture, recent_event, Actor::Horch, EventKind::Woke);
        fixture
    }

    fn legacy_worker() -> Fixture {
        let fixture = Fixture::new();
        fixture.insert_worker("old", RECENT);
        fixture.conn.execute(
            "UPDATE workers SET session_id = NULL, legacy_record_id = 'rec-old' WHERE worker_id = 'old'",
            [],
        ).unwrap();
        fixture.conn.execute(
            "INSERT INTO session_records (record_id, project_root, slug, record_json, updated_at)
             VALUES ('rec-old', ?1, 'repo', ?2, ?3)",
            params![PROJECT, r#"{"session_id":"old-sid-1"}"#, RECENT],
        ).unwrap();
        fixture
    }

    fn create_legacy_transcript(fixture: &Fixture) -> PathBuf {
        let dir = fixture.locations.claude_projects.join("repo");
        std::fs::create_dir_all(&dir).unwrap();
        let transcript = dir.join("old-sid-1.jsonl");
        std::fs::write(&transcript, "{}\n").unwrap();
        transcript
    }

    fn live_pane() -> Pane {
        Pane {
            pane_id: "restored".into(),
            workspace_id: Some("workspace".into()),
            tab_id: None,
            agent_session: Some(serde_json::json!("running")),
            agent: Some("claude".into()),
            agent_status: None,
            state_change_seq: None,
        }
    }

    fn different_liveness() -> Fixture {
        let fixture = Fixture::new();
        fixture.insert_worker("stopped", RECENT);
        fixture.insert_worker("no-window", "2026-12-28T12:00:00Z");
        fixture.insert_worker("running", "2026-12-27T12:00:00Z");
        fixture.conn.execute(
            "UPDATE workers SET agent_pid = 4242, agent_started = 1000 WHERE worker_id = 'no-window'",
            [],
        ).unwrap();
        fixture
    }

    fn worker_ids(rows: &[SessionSummary]) -> Vec<&str> {
        rows.iter().map(|row| row.worker_id.as_str()).collect()
    }

    #[test]
    fn zero_run_and_done_only_sessions_stay_within_14_days() {
        let fixture = Fixture::new();
        fixture.insert_worker("zero-run", RECENT);
        fixture.insert_worker("done-only", "2026-12-26T12:00:00Z");
        done_run(&fixture);
        let rows = fixture.list(false);
        assert_eq!(worker_ids(&rows), ["zero-run", "done-only"]);
        assert!(rows[0].runs.is_empty());
        assert_eq!(
            rows[0].tasks,
            TaskCounts {
                done: 0,
                active: 0,
                open: 0
            }
        );
        assert_eq!(rows[1].runs, ["finished"]);
        assert_eq!(
            rows[1].tasks,
            TaskCounts {
                done: 3,
                active: 0,
                open: 0
            }
        );
    }

    #[test]
    fn fourteen_day_cutoff_boundary_and_include_all() {
        let fixture = Fixture::new();
        fixture.insert_worker("inside", "2026-12-17T12:01:00Z");
        fixture.insert_worker("outside", "2026-12-17T11:59:00Z");
        assert_eq!(worker_ids(&fixture.list(false)), ["inside"]);
        assert_eq!(worker_ids(&fixture.list(true)), ["inside", "outside"]);
    }

    #[test]
    fn watchdog_and_horch_housekeeping_events_do_not_advance_last_activity() {
        let fixture = old_with_housekeeping();
        assert_eq!(worker_ids(&fixture.list(true)), ["old"]);
        assert_eq!(fixture.list(true)[0].last_activity_at, OLD);
        assert!(fixture.list(false).is_empty());
    }

    #[test]
    fn worker_event_advances_last_activity() {
        let fixture = old_with_housekeeping();
        let last_activity = "2026-12-31T10:00:00Z";
        event(&fixture, last_activity, Actor::Worker, EventKind::Progress);
        let rows = fixture.list(false);
        assert_eq!(worker_ids(&rows), ["old"]);
        assert_eq!(rows[0].last_activity_at, last_activity);
    }

    #[test]
    fn legacy_fallback_reads_session_records_when_worker_session_id_null() {
        let fixture = legacy_worker();
        let transcript = create_legacy_transcript(&fixture);
        let rows = fixture.list(false);
        assert_eq!(worker_ids(&rows), ["old"]);
        assert_eq!(rows[0].session_id.as_deref(), Some("old-sid-1"));
        assert!(rows[0].can_resume);
        assert_eq!(
            rows[0].conversation,
            ConversationState::Available {
                tokens: None,
                window: None,
                bytes: 3,
                transcript,
            }
        );
    }

    #[test]
    fn legacy_fallback_missing_transcript_disables_resume() {
        let rows = legacy_worker().list(false);
        assert_eq!(worker_ids(&rows), ["old"]);
        assert_eq!(rows[0].session_id.as_deref(), Some("old-sid-1"));
        assert!(!rows[0].can_resume);
        assert!(matches!(
            rows[0].conversation,
            ConversationState::Missing(_)
        ));
    }

    #[test]
    fn unsupported_harness_disables_resume() {
        let fixture = Fixture::new();
        fixture.insert_worker("pi-1", RECENT);
        fixture
            .conn
            .execute(
                "UPDATE workers SET harness = 'pi' WHERE worker_id = 'pi-1'",
                [],
            )
            .unwrap();
        let rows = fixture.list(false);
        assert_eq!(worker_ids(&rows), ["pi-1"]);
        assert!(!rows[0].can_resume);
        assert_eq!(
            rows[0].conversation,
            ConversationState::UnsupportedHarness("pi".into())
        );
    }

    #[test]
    fn running_sorts_before_no_window_before_interrupted() {
        let fixture = different_liveness();
        let evidence = LiveFacts {
            panes: vec![live_pane()],
            ..Default::default()
        };
        let rows = list(&fixture.conn, &fixture.query(false), &evidence).unwrap();
        assert_eq!(worker_ids(&rows), ["running", "no-window", "stopped"]);
        assert!(matches!(rows[0].state, State::Running { .. }));
        assert!(matches!(rows[1].state, State::RunningWithoutWindow { .. }));
        assert!(matches!(rows[2].state, State::Interrupted { .. }));
        assert_eq!(evidence.pane_reads.get(), 1);
    }

    #[test]
    fn unreadable_panes_stay_unknown_in_the_summary() {
        let fixture = Fixture::new();
        fixture.insert_worker("unknown", RECENT);
        let evidence = LiveFacts {
            fail_panes: true,
            ..Default::default()
        };
        let rows = list(&fixture.conn, &fixture.query(false), &evidence).unwrap();
        assert_eq!(worker_ids(&rows), ["unknown"]);
        assert_eq!(
            rows[0].state,
            State::Unknown {
                reason: super::super::session_liveness::Reason::PanesUnreadable,
            }
        );
        assert_eq!(
            serde_json::to_value(&rows[0]).unwrap()["state"]["Unknown"]["reason"],
            "PanesUnreadable"
        );
    }

    #[test]
    fn explicit_id_finds_old_session_in_another_project() {
        let fixture = Fixture::new();
        fixture.insert_worker("old", OLD);
        fixture
            .conn
            .execute(
                "UPDATE workers SET project_root = '/another-repo' WHERE worker_id = 'old'",
                [],
            )
            .unwrap();
        let row = find_by_session_id(
            &fixture.conn,
            "old",
            &fixture.query(false),
            &LiveFacts::default(),
        )
        .unwrap()
        .expect("the exact session id is recorded");
        assert_eq!(row.project_root, "/another-repo");
        assert_eq!(row.last_activity_at, OLD);
    }

    #[test]
    fn project_list_deduplicates_after_filtering_by_project() {
        let fixture = Fixture::new();
        fixture.insert_worker("original", RECENT);
        fixture.insert_worker("replacement", RECENT);
        fixture.insert_worker("other-project", RECENT);
        fixture
            .conn
            .execute("UPDATE workers SET session_id = 'shared-session'", [])
            .unwrap();
        fixture.conn.execute(
            "UPDATE workers SET project_root = '/another-repo' WHERE worker_id = 'other-project'",
            [],
        ).unwrap();
        assert_eq!(worker_ids(&fixture.list(false)), ["replacement"]);
        assert_eq!(worker_ids(&fixture.list(true)), ["other-project"]);
    }

    fn legacy_with_metadata() -> Fixture {
        let fixture = legacy_worker();
        fixture
            .conn
            .execute("UPDATE workers SET harness = NULL", [])
            .unwrap();
        fixture.conn.execute(
            "UPDATE session_records SET record_json = ?1",
            [r#"{"kind":"orchestrator","session_id":"old-sid-1","agent":"claude","model":"sonnet"}"#],
        ).unwrap();
        create_legacy_transcript(&fixture);
        fixture
    }

    #[test]
    fn legacy_record_supplies_harness_and_model() {
        let fixture = legacy_with_metadata();
        let rows = fixture.list(false);
        assert_eq!(rows[0].harness.as_deref(), Some("claude"));
        assert_eq!(rows[0].model.as_deref(), Some("sonnet"));
        assert!(rows[0].can_resume);
    }

    fn transferred_run() -> Fixture {
        let fixture = Fixture::new();
        fixture.insert_worker("old", OLD);
        fixture.insert_worker("done-only", RECENT);
        done_run(&fixture);
        fixture
            .conn
            .execute("UPDATE runs SET status = ?1", [RunStatus::Active.as_str()])
            .unwrap();
        fixture
            .conn
            .execute(
                "UPDATE workers SET run_id = 'run' WHERE worker_id = 'old'",
                [],
            )
            .unwrap();
        fixture
            .conn
            .execute(
                "INSERT INTO events (at, run_id, worker_id, actor, kind)
             VALUES (?1, 'run', 'old', ?2, ?3)",
                params![NOW, Actor::Worker.as_str(), EventKind::Progress.as_str()],
            )
            .unwrap();
        fixture
    }

    #[test]
    fn transferred_run_stays_visible_but_only_owner_gets_tasks_and_activity() {
        let rows = transferred_run().list(true);
        assert_eq!(worker_ids(&rows), ["done-only", "old"]);
        let [owner, previous] = rows.as_slice() else {
            panic!("expected both sessions")
        };
        assert_eq!(owner.active_run_ids, ["run"]);
        assert_eq!(owner.tasks.done, 3);
        assert_eq!(owner.last_activity_at, NOW);
        assert_eq!(previous.runs, ["finished"]);
        assert!(previous.active_run_ids.is_empty());
        assert_eq!(
            previous.tasks,
            TaskCounts {
                done: 0,
                active: 0,
                open: 0
            }
        );
        assert_eq!(previous.last_activity_at, OLD);
    }

    #[test]
    fn failed_launch_requires_available_conversation() {
        let fixture = legacy_worker();
        create_legacy_transcript(&fixture);
        fixture.insert_worker("failed", RECENT);
        fixture
            .conn
            .execute(
                "UPDATE workers SET status = ?1",
                [WorkerStatus::LaunchFailed.as_str()],
            )
            .unwrap();
        assert_eq!(worker_ids(&fixture.list(true)), ["old"]);
    }

    #[test]
    fn linked_record_supplies_metadata_when_worker_already_has_session_id() {
        let fixture = legacy_with_metadata();
        fixture
            .conn
            .execute("UPDATE workers SET session_id = 'old-sid-1'", [])
            .unwrap();
        let rows = fixture.list(false);
        assert_eq!(rows[0].harness.as_deref(), Some("claude"));
        assert!(rows[0].can_resume);
    }

    fn shared_workspace() -> Fixture {
        let fixture = Fixture::new();
        fixture.insert_worker("local", RECENT);
        fixture.insert_worker("other", RECENT);
        fixture
            .conn
            .execute(
                "UPDATE workers SET session_id = NULL, workspace_id = 'shared',
                project_root = CASE worker_id WHEN 'local' THEN ?1 ELSE '/other-repo' END",
                [PROJECT],
            )
            .unwrap();
        fixture
    }

    fn workspace_record(fixture: &Fixture, id: &str, root: &str, workdir: Option<&str>, at: &str) {
        fixture.conn.execute(
            "INSERT INTO session_records (record_id, project_root, slug, record_json, updated_at)
             VALUES (?1, ?2, 'repo', json_object('kind', ?3, 'workspace_id', 'shared',
                    'session_id', ?1, 'workdir', ?4), ?5)",
            params![id, root, WorkerKind::Orchestrator.as_str(), workdir, at],
        ).unwrap();
    }

    #[test]
    fn workspace_fallback_keeps_session_in_recorded_workdir() {
        let fixture = shared_workspace();
        workspace_record(
            &fixture,
            "local-session",
            "/other-repo",
            Some(PROJECT),
            RECENT,
        );
        let rows = fixture.list(true);
        let local = rows
            .iter()
            .find(|row| row.worker_id == "local")
            .expect("local worker");
        let other = rows
            .iter()
            .find(|row| row.worker_id == "other")
            .expect("other worker");
        assert_eq!(local.session_id.as_deref(), Some("local-session"));
        assert_eq!(other.session_id, None);
        assert!(!other.can_resume);
    }

    #[test]
    fn newer_record_from_other_project_does_not_mask_local_record() {
        let fixture = shared_workspace();
        workspace_record(&fixture, "local-session", PROJECT, None, RECENT);
        workspace_record(&fixture, "other-session", "/other-repo", None, NOW);
        let rows = fixture.list(false);
        assert_eq!(worker_ids(&rows), ["local"]);
        assert_eq!(rows[0].session_id.as_deref(), Some("local-session"));
    }

    fn sessions_with_tokens() -> Fixture {
        let fixture = Fixture::new();
        let dir = fixture.locations.claude_projects.join("repo");
        std::fs::create_dir_all(&dir).unwrap();
        let line = r#"{"type":"assistant","message":{"usage":{"input_tokens":100}}}"#;
        for sequence in 0..11 {
            let session = format!("session-{sequence}");
            fixture.insert_worker(&session, RECENT);
            std::fs::write(dir.join(format!("{session}.jsonl")), format!("{line}\n")).unwrap();
        }
        fixture
    }

    fn token_count(row: &SessionSummary) -> Option<u64> {
        match &row.conversation {
            ConversationState::Available { tokens, .. } => *tokens,
            other => panic!("expected an available conversation, got {other:?}"),
        }
    }

    #[test]
    fn machine_list_reads_tokens_for_only_the_first_ten_rows() {
        let rows = sessions_with_tokens().list(true);
        assert_eq!(
            rows.iter().map(token_count).collect::<Vec<_>>(),
            [Some(100); 10]
                .into_iter()
                .chain([None])
                .collect::<Vec<_>>()
        );
        assert!(rows[10].can_resume);
    }

    thread_local! {
        static LEGACY_SCANS: Cell<usize> = const { Cell::new(0) };
    }

    fn count_legacy_scan(event: TraceEvent<'_>) {
        let TraceEvent::Stmt(statement, _) = event else {
            return;
        };
        if statement
            .expanded_sql()
            .is_some_and(|sql| sql.starts_with("WITH legacy_records AS"))
        {
            LEGACY_SCANS.set(LEGACY_SCANS.get() + 1);
        }
    }

    fn volume_fixture() -> Fixture {
        let fixture = Fixture::new();
        let conn = &fixture.conn;
        conn.execute(
            "WITH RECURSIVE seq(n) AS (VALUES (1) UNION ALL SELECT n+1 FROM seq WHERE n < 170)
             INSERT INTO workers (worker_id, kind, persona, status, host, project_root, started_at, workspace_id)
             SELECT 'w-' || n, ?1, ?1, ?2, 'host',
                    CASE WHEN n <= 85 THEN ?3 ELSE '/other-repo' END, ?4, 'workspace-' || n
             FROM seq",
            params![WorkerKind::Orchestrator.as_str(), WorkerStatus::Working.as_str(), PROJECT, RECENT],
        ).unwrap();
        conn.execute(
            "WITH RECURSIVE seq(n) AS (VALUES (1) UNION ALL SELECT n+1 FROM seq WHERE n < 30000)
             INSERT INTO session_records (record_id, project_root, slug, record_json, updated_at)
             SELECT 'rec-' || n, CASE WHEN n <= 85 THEN ?1 ELSE '/other-repo' END, 'repo',
                    json_object('session_id', 'sid-' || n,
                    'workspace_id', 'workspace-' || n, 'agent', 'claude',
                    'kind', CASE WHEN n <= 170 THEN ?2 ELSE ?3 END, 'padding', ?4), ?5
             FROM seq",
            params![
                PROJECT,
                WorkerKind::Orchestrator.as_str(),
                WorkerKind::Worker.as_str(),
                "x".repeat(2500),
                RECENT
            ],
        )
        .unwrap();
        populate_volume_events(conn);
        fixture
    }

    fn populate_volume_events(conn: &Connection) {
        conn.execute(
            "WITH RECURSIVE seq(n) AS (VALUES (1) UNION ALL SELECT n+1 FROM seq WHERE n < 350000)
             INSERT INTO events (at, worker_id, actor, kind)
             SELECT ?1, CASE WHEN n <= 170 THEN 'w-' || n ELSE 'other' END, ?2, ?3 FROM seq",
            params![RECENT, Actor::Worker.as_str(), EventKind::Progress.as_str()],
        )
        .unwrap();
    }

    fn assert_volume_list(fixture: &Fixture, include_all: bool, expected: usize) {
        LEGACY_SCANS.set(0);
        let started = Instant::now();
        let rows = fixture.list(include_all);
        eprintln!(
            "session list include_all={include_all}: {:.3} s",
            started.elapsed().as_secs_f64()
        );
        assert_eq!(rows.len(), expected);
        assert!(rows.iter().all(|row| row.session_id.is_some()));
        assert_eq!(LEGACY_SCANS.get(), 1);
    }

    #[test]
    fn volume_list_scans_legacy_records_once_per_call() {
        let mut fixture = volume_fixture();
        fixture
            .conn
            .trace_v2(TraceEventCodes::SQLITE_TRACE_STMT, Some(count_legacy_scan))
            .unwrap();
        assert_volume_list(&fixture, false, 85);
        assert_volume_list(&fixture, true, 170);
    }
}
