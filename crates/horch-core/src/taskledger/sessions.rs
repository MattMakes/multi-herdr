use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use rusqlite::{params, Connection, Row};
use serde::Serialize;

use super::model::{Actor, EventKind, RunStatus, TaskStatus, WorkerKind};
use super::session_liveness::{self, Evidence, Reason, State};
use super::store::optional;
use super::workers::Worker;
use crate::clock::{
    self,
    civil::{DateTime, TimeDelta, Utc},
};
use crate::procid::Identity;
use crate::runtime::Backend;
use crate::telemetry::{context, readers::Unreadable};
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
    let mut seen = HashSet::new();
    let mut summaries = Vec::new();
    for mut worker in candidates(conn, root.as_deref(), None)? {
        worker.session_id = resolved_session_id(conn, &worker)?;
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
        summaries.push(summarize(conn, worker, activity, query, &evidence)?);
    }
    summaries.sort_by(session_order);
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
    for mut worker in candidates(conn, None, Some(session_id))? {
        worker.session_id = resolved_session_id(conn, &worker)?;
        if worker.session_id.as_deref() == Some(session_id) {
            let activity = last_activity(conn, &worker)?;
            return summarize(conn, worker, activity, query, evidence).map(Some);
        }
    }
    Ok(None)
}

fn candidates(
    conn: &Connection,
    root: Option<&str>,
    session_id: Option<&str>,
) -> Result<Vec<Worker>> {
    let mut stmt = conn.prepare(
        "SELECT w.*, COALESCE(p.root, w.project_root) AS resolved_root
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
    Ok(worker)
}

fn resolved_session_id(conn: &Connection, worker: &Worker) -> Result<Option<String>> {
    match worker.session_id.as_ref().filter(|id| !id.is_empty()) {
        Some(id) => Ok(Some(id.clone())),
        None => legacy_session_id(conn, worker),
    }
}

fn legacy_session_id(conn: &Connection, worker: &Worker) -> Result<Option<String>> {
    if worker.legacy_record_id.is_none() && worker.workspace_id.is_none() {
        return Ok(None);
    }
    optional(conn.query_row(
        "WITH records AS (
             SELECT rowid, updated_at,
                    CASE WHEN json_valid(record_json) THEN record_json END AS record
             FROM session_records
             WHERE ?1 IS NULL OR record_id = ?1
         )
         SELECT json_extract(record, '$.session_id') FROM records
         WHERE json_type(record, '$.session_id') = 'text'
           AND json_extract(record, '$.session_id') <> ''
           AND (?1 IS NOT NULL OR (json_extract(record, '$.kind') = ?3
               AND json_extract(record, '$.workspace_id') = ?2))
         ORDER BY updated_at DESC, rowid DESC
         LIMIT 1",
        params![
            worker.legacy_record_id,
            worker.workspace_id,
            WorkerKind::Orchestrator.as_str()
        ],
        |row| row.get(0),
    ))
}

fn last_activity(conn: &Connection, worker: &Worker) -> Result<String> {
    let at: Option<String> = conn
        .prepare_cached(
            "SELECT MAX(at) FROM events
         WHERE (worker_id = ?1 OR run_id IN (
             SELECT run_id FROM runs WHERE orchestrator_worker_id = ?1 OR run_id = ?2
         ))
         AND actor <> ?3 AND NOT (actor = ?4 AND kind IN (?5, ?6, ?7))",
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
) -> Result<SessionSummary> {
    super::store::assert_no_open_write("session liveness and conversation");
    let GroupedRuns {
        slugs,
        active_ids,
        tasks,
    } = grouped_runs(conn, &worker)?;
    let state = session_liveness::of(&worker, evidence);
    let conversation = conversation(&worker, query);
    let can_resume = matches!(conversation, ConversationState::Available { .. });
    Ok(SessionSummary {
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
    })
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
        "SELECT r.run_id, r.slug, r.status = ?3,
                COUNT(CASE WHEN t.status = ?4 THEN 1 END),
                COUNT(CASE WHEN t.status IN (?5, ?6) THEN 1 END),
                COUNT(CASE WHEN t.status = ?7 THEN 1 END)
         FROM runs r LEFT JOIN tasks t ON t.run_id = r.run_id
         WHERE r.orchestrator_worker_id = ?1 OR r.run_id = ?2
         GROUP BY r.run_id
         ORDER BY r.status = ?3 DESC, r.started_at DESC, r.rowid DESC",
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

fn conversation(worker: &Worker, query: &ListQuery<'_>) -> ConversationState {
    let harness = worker.harness.as_deref().unwrap_or("unknown");
    if !matches!(harness, "claude" | "codex") {
        return ConversationState::UnsupportedHarness(harness.into());
    }
    let Some(id) = worker.session_id.as_deref() else {
        return ConversationState::NoId;
    };
    match context::read_current(query.locations, query.cache_dir, harness, Some(id)) {
        Ok(reading) => ConversationState::Available {
            tokens: reading.tokens,
            window: reading.window,
            bytes: std::fs::metadata(&reading.transcript)
                .map(|meta| meta.len())
                .unwrap_or(0),
            transcript: reading.transcript,
        },
        Err(Unreadable::NoTranscript(message)) => {
            recorded_transcript(worker).unwrap_or(ConversationState::Missing(message))
        }
        Err(Unreadable::Failed(message) | Unreadable::NotRead(message)) => {
            ConversationState::Unreadable(message)
        }
        Err(error @ Unreadable::NoSessionId) => ConversationState::Unreadable(error.to_string()),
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
    use std::time::SystemTime;

    use rusqlite::params;

    use super::*;
    use crate::clock;
    use crate::procid::Identity;
    use crate::taskledger::model::{Origin, WorkerStatus};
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
}
