use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, Context, Result};

use crate::clock::civil::{DateTime, TimeDelta, Utc};

use crate::execution::legacy::{
    HistoryEntry, LedgerRecordV1, LedgerWindow, KIND_ORCHESTRATOR, KIND_WORKER, STATUS_WORKING,
};
use crate::execution::model::{
    Execution, ExecutionKind, ExecutionStatus, FailureKind, LaunchStage, SessionState, Task,
};
use crate::execution::plan::PlanError;
use crate::execution::records::push_event;
use crate::ids::{IdError, PaneId, WorkspaceId};
use crate::runtime::Paths;
use crate::skills::activation::ResolvedSkillRef;
use crate::taskledger::runs::root_key;
use crate::taskledger::store::refused_write;
use crate::taskledger::workers::Worker;
use crate::taskledger::Store;
use crate::telemetry::cursor::file_identity;
use crate::workspace::client::WorkspaceClient;

pub const PANE_CLOSED: &str = "pane closed without horch done";

pub fn slug(project: &str) -> String {
    project
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                b as char
            } else {
                '-'
            }
        })
        .collect()
}

pub(crate) fn ledger_paths(state_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(state_root) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()) == Some("json")
                && p.file_name().and_then(|n| n.to_str()) != Some("policy.json")
        })
        .collect();
    paths.sort();
    paths
}

pub(crate) fn read_ledger_file(path: &Path) -> Option<Vec<LedgerRecordV1>> {
    let text = std::fs::read_to_string(path).ok()?;
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    serde_json::from_str(&text).ok()
}

pub fn read_all_ledgers(state_root: &Path) -> Vec<(PathBuf, Vec<LedgerRecordV1>)> {
    ledger_paths(state_root)
        .into_iter()
        .filter_map(|p| read_ledger_file(&p).map(|records| (p, records)))
        .collect()
}

const JUDGE_LABEL: &str = "judge:";

pub const ABANDONED_AFTER: TimeDelta = TimeDelta::minutes(5);

pub(crate) fn is_abandoned(r: &LedgerRecordV1, now: DateTime<Utc>) -> bool {
    r.state == Some(ExecutionStatus::Planned) && r.pane_id.is_none() && spawner_gone(r, now)
}

fn spawner_gone(r: &LedgerRecordV1, now: DateTime<Utc>) -> bool {
    match (r.spawner_pid, r.spawner_started) {
        (Some(pid), Some(started)) => {
            !crate::procid::is_same(pid, started) && !crate::procid::is_same_sandboxed(pid, started)
        }
        _ => crate::clock::parse(&r.updated_at).is_some_and(|t| now - t >= ABANDONED_AFTER),
    }
}

fn works_for(lw: &LedgerWorker, r: &LedgerRecordV1) -> bool {
    let w = &lw.worker;
    w.legacy_record_id.as_ref() == Some(&r.record_id)
        || (w.role.as_ref() == Some(&r.role)
            && w.workspace_id.is_some()
            && w.workspace_id == r.workspace_id)
}

fn is_running(w: &Worker) -> bool {
    let (pid, started) = match w.supervisor_pid {
        Some(pid) => (Some(pid), w.supervisor_started),
        None => (w.agent_pid, w.agent_started),
    };
    pid.and_then(|pid| u32::try_from(pid).ok())
        .is_some_and(|pid| {
            let started = started.and_then(|s| u64::try_from(s).ok());
            crate::procid::identity(pid, started) != crate::procid::Identity::Gone
        })
}

#[derive(Debug)]
pub enum LegacyError {
    Id(IdError),
    Agent(String),
    Kind { record: String, reason: String },
}

impl std::fmt::Display for LegacyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Id(e) => write!(f, "{e}"),
            Self::Agent(e) => f.write_str(e),
            Self::Kind { record, reason } => write!(f, "record {record}: {reason}"),
        }
    }
}

impl std::error::Error for LegacyError {}

impl From<IdError> for LegacyError {
    fn from(e: IdError) -> Self {
        Self::Id(e)
    }
}

fn kind_error(r: &LedgerRecordV1, reason: &str) -> LegacyError {
    LegacyError::Kind {
        record: r.record_id.clone(),
        reason: reason.to_string(),
    }
}

fn kind_of(r: &LedgerRecordV1) -> Result<ExecutionKind, LegacyError> {
    match r.kind.as_str() {
        KIND_ORCHESTRATOR => orchestrator_kind(r),
        KIND_WORKER => worker_kind(r),
        other => Err(kind_error(r, &format!("unknown kind '{other}'"))),
    }
}

fn orchestrator_kind(r: &LedgerRecordV1) -> Result<ExecutionKind, LegacyError> {
    match (&r.experiment_id, &r.round_id, &r.label) {
        (None, None, None) => Ok(ExecutionKind::Orchestrator),
        _ => Err(kind_error(
            r,
            "an orchestrator has no experiment, round or label",
        )),
    }
}

fn worker_kind(r: &LedgerRecordV1) -> Result<ExecutionKind, LegacyError> {
    match (&r.experiment_id, &r.round_id, &r.label) {
        (None, None, None) => Ok(ExecutionKind::Worker),
        (None, Some(round), Some(label)) if label.starts_with(JUDGE_LABEL) => {
            judge_kind(r, round, label)
        }
        (Some(experiment), Some(round), Some(label)) => Ok(ExecutionKind::Candidate {
            experiment: experiment.parse()?,
            round: round.parse()?,
            label: label.clone(),
        }),
        _ => Err(kind_error(
            r,
            "experiment_id, round_id and label do not name a kind",
        )),
    }
}

fn judge_kind(r: &LedgerRecordV1, round: &str, label: &str) -> Result<ExecutionKind, LegacyError> {
    let attempt = label[JUDGE_LABEL.len()..]
        .parse()
        .map_err(|_| kind_error(r, &format!("judge label '{label}' has no attempt number")))?;
    Ok(ExecutionKind::Judge {
        round: round.parse()?,
        attempt,
    })
}

pub fn to_execution(r: &LedgerRecordV1) -> Result<Execution, LegacyError> {
    let (workspace, pane) = placement(r)?;
    Ok(Execution {
        id: r.record_id.parse()?,
        kind: kind_of(r)?,
        teammate: r.tier.parse()?,
        harness: r.agent.parse().map_err(LegacyError::Agent)?,
        model: r.model.clone(),
        model_override: r.model_override,
        effort: r.effort.clone(),
        phase: r.phase,
        role: r.role.parse()?,
        task: task_of(r)?,
        status: r.execution_status(),
        typed_status: r.state.is_some(),
        session: session_state(r.session_id.as_deref())?,
        exit_code: r.exit_code,
        project: r.project.as_ref().map(std::path::PathBuf::from),
        workdir: r.workdir.as_ref().map(std::path::PathBuf::from),
        workspace,
        pane,
        backend: r.backend,
        skills: r.skills.clone(),
        routing: r.routing.clone(),
        via: r.via.clone(),
        substitution_reason: r.substitution_reason.clone(),
        history: r.history.clone(),
        created_at: r.created_at.clone(),
        updated_at: r.updated_at.clone(),
        finished_at: r.finished_at.clone(),
        run: r.run.clone(),
    })
}

fn session_state(id: Option<&str>) -> Result<SessionState, LegacyError> {
    match id {
        None => Ok(SessionState::Pending),
        Some("") => Ok(SessionState::Unavailable),
        Some(id) => Ok(SessionState::Known(id.parse()?)),
    }
}

fn placement(r: &LedgerRecordV1) -> Result<(Option<WorkspaceId>, Option<PaneId>), LegacyError> {
    Ok((
        r.workspace_id.as_deref().map(str::parse).transpose()?,
        r.pane_id.as_deref().map(str::parse).transpose()?,
    ))
}

fn task_of(r: &LedgerRecordV1) -> Result<Task, LegacyError> {
    Ok(Task {
        id: r.task_id.as_deref().map(str::parse).transpose()?,
        text: r.task.clone(),
        plan: r.plan.clone(),
    })
}

pub fn from_execution(e: &Execution) -> LedgerRecordV1 {
    let text =
        |p: &Option<std::path::PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
    let (experiment_id, round_id, label) = match &e.kind {
        ExecutionKind::Worker | ExecutionKind::Orchestrator => (None, None, None),
        ExecutionKind::Candidate {
            experiment,
            round,
            label,
        } => (
            Some(experiment.to_string()),
            Some(round.to_string()),
            Some(label.clone()),
        ),
        ExecutionKind::Judge { round, attempt } => (
            None,
            Some(round.to_string()),
            Some(format!("{JUDGE_LABEL}{attempt}")),
        ),
    };
    LedgerRecordV1 {
        record_id: e.id.to_string(),
        session_id: match &e.session {
            SessionState::Pending => None,
            SessionState::Unavailable => Some(String::new()),
            SessionState::Known(id) => Some(id.to_string()),
        },
        agent: e.harness.as_str().to_string(),
        tier: e.teammate.to_string(),
        model: e.model.clone(),
        effort: e.effort.clone(),
        phase: e.phase,
        role: e.role.to_string(),
        status: e.status.legacy_status().to_string(),
        task: e.task.text.clone(),
        history: e.history.clone(),
        created_at: e.created_at.clone(),
        updated_at: e.updated_at.clone(),
        kind: e.kind.legacy_kind().to_string(),
        project: text(&e.project),
        plan: e.task.plan.clone(),
        workspace_id: e.workspace.as_ref().map(|w| w.to_string()),
        via: e.via.clone(),
        substitution_reason: e.substitution_reason.clone(),
        routing: e.routing.clone(),
        pane_id: e.pane.as_ref().map(|p| p.to_string()),
        task_id: e.task.id.as_ref().map(|t| t.to_string()),
        workdir: text(&e.workdir),
        experiment_id,
        round_id,
        label,
        state: e.typed_status.then(|| e.status.clone()),
        exit_code: e.exit_code,
        finished_at: e.finished_at.clone(),
        skills: e.skills.clone(),
        compact_window: None,
        model_override: e.model_override,
        backend: e.backend,
        run: e.run.clone(),
        spawner_pid: None,
        spawner_started: None,
        brief: None,
    }
}

pub const STATE_DB: &str = "ledger.sqlite3";

pub fn session_db(paths: &Paths) -> PathBuf {
    if paths.state_root == paths.default_state_root {
        paths.ledger_db.clone()
    } else {
        paths.state_root.join(STATE_DB)
    }
}

pub fn session_files(state_root: &Path) -> (PathBuf, Option<PathBuf>) {
    let paths = Paths::from_env(&crate::runtime::ProcessEnv);
    if paths.state_root == state_root {
        (session_db(&paths), Some(paths.ledger_db))
    } else {
        (state_root.join(STATE_DB), None)
    }
}

struct RawRow {
    project_root: String,
    slug: String,
    json: String,
}

impl RawRow {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawRow> {
        Ok(RawRow {
            project_root: row.get("project_root")?,
            slug: row.get("slug")?,
            json: row.get("record_json")?,
        })
    }
}

struct SessionRow {
    project_root: String,
    slug: String,
    json: String,
    record: LedgerRecordV1,
}

impl SessionRow {
    fn parse(raw: RawRow) -> Option<SessionRow> {
        Some(SessionRow {
            record: serde_json::from_str(&raw.json).ok()?,
            project_root: raw.project_root,
            slug: raw.slug,
            json: raw.json,
        })
    }

    fn is_stored_as(&self, row: &rusqlite::Row<'_>) -> Result<bool> {
        Ok(row.get_ref("record_json")?.as_str()? == self.json
            && row.get_ref("project_root")?.as_str()? == self.project_root
            && row.get_ref("slug")?.as_str()? == self.slug)
    }

    fn into_stored(self) -> Result<(StoredRow, LedgerRecordV1)> {
        let mut written = self.record.clone();
        written.sync_legacy_status();
        let stored = StoredRow {
            project_root: self.project_root,
            json: self.json,
            written_json: serde_json::to_string(&written)?,
            written,
        };
        Ok((stored, self.record))
    }
}

struct StoredRow {
    project_root: String,
    json: String,
    written: LedgerRecordV1,
    written_json: String,
}

impl StoredRow {
    fn record_id(&self) -> &str {
        &self.written.record_id
    }
}

struct RecordRow<'a> {
    record_id: &'a str,
    json: Cow<'a, str>,
    updated_at: &'a str,
}

struct Snapshot {
    data_version: i64,
    stored: Vec<StoredRow>,
    records: Vec<LedgerRecordV1>,
}

impl Snapshot {
    fn read(conn: &rusqlite::Connection, slug: &str) -> Result<Snapshot> {
        let data_version = data_version(conn)?;
        let (stored, records) = session_rows(conn, Some(slug))?
            .into_iter()
            .map(SessionRow::into_stored)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .unzip();
        Ok(Snapshot {
            data_version,
            stored,
            records,
        })
    }

    fn refresh(self, tx: &rusqlite::Transaction, slug: &str) -> Result<Snapshot> {
        let data_version = data_version(tx)?;
        if data_version == self.data_version {
            return Ok(self);
        }
        let mut known: HashMap<String, (StoredRow, LedgerRecordV1)> = self
            .stored
            .into_iter()
            .zip(self.records)
            .map(|(stored, record)| (stored.record_id().to_string(), (stored, record)))
            .collect();
        let mut stmt = tx.prepare(SESSION_ROWS)?;
        let mut rows = stmt.query([slug])?;
        let (mut stored, mut records) = (Vec::new(), Vec::new());
        while let Some(row) = rows.next()? {
            #[cfg(test)]
            trf_45_tests::count_locked(tx, 1);
            let kept = known
                .remove(row.get_ref("record_id")?.as_str()?)
                .filter(|(old, _)| is_same_row(old, row).unwrap_or(false));
            let current = match kept {
                Some(kept) => Some(kept),
                None => SessionRow::parse(RawRow::from_row(row)?)
                    .map(SessionRow::into_stored)
                    .transpose()?,
            };
            if let Some((row, record)) = current {
                stored.push(row);
                records.push(record);
            }
        }
        Ok(Snapshot {
            data_version,
            stored,
            records,
        })
    }
}

fn is_same_row(old: &StoredRow, row: &rusqlite::Row<'_>) -> Result<bool> {
    Ok(row.get_ref("record_json")?.as_str()? == old.json
        && row.get_ref("project_root")?.as_str()? == old.project_root)
}

fn data_version(conn: &rusqlite::Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA data_version", [], |r| r.get(0))?)
}

const SESSION_ROWS: &str = "SELECT record_id, project_root, slug, record_json
     FROM session_records WHERE ?1 IS NULL OR slug = ?1 ORDER BY rowid";

const WORKER_OF_RECORD: &str = "(SELECT worker_id FROM workers
     WHERE worker_id = ?1 OR legacy_record_id = ?1
     ORDER BY rowid DESC LIMIT 1)";

fn record_rows<'a>(
    stored: &'a [StoredRow],
    records: &'a mut [LedgerRecordV1],
) -> Result<Vec<RecordRow<'a>>> {
    records
        .iter_mut()
        .for_each(LedgerRecordV1::sync_legacy_status);
    let by_id: HashMap<&str, &StoredRow> = stored.iter().map(|s| (s.record_id(), s)).collect();
    records
        .iter()
        .map(|r| {
            let json = match by_id.get(r.record_id.as_str()) {
                Some(s) if s.written == *r => Cow::Borrowed(s.written_json.as_str()),
                _ => Cow::Owned(serde_json::to_string(r)?),
            };
            Ok(RecordRow {
                record_id: &r.record_id,
                json,
                updated_at: &r.updated_at,
            })
        })
        .collect()
}

fn keeps_order(stored: &[StoredRow], rows: &[RecordRow]) -> bool {
    let written: std::collections::HashSet<&str> = rows.iter().map(|r| r.record_id).collect();
    if written.len() != rows.len() {
        return false;
    }
    let kept: Vec<&str> = stored
        .iter()
        .map(StoredRow::record_id)
        .filter(|id| written.contains(id))
        .collect();
    rows[..kept.len()].iter().map(|r| r.record_id).eq(kept)
}

fn session_rows(conn: &rusqlite::Connection, slug: Option<&str>) -> Result<Vec<SessionRow>> {
    let mut stmt = conn.prepare(SESSION_ROWS)?;
    let rows = stmt
        .query_map([slug], RawRow::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    #[cfg(test)]
    trf_45_tests::count_locked(conn, rows.len());
    Ok(rows.into_iter().filter_map(SessionRow::parse).collect())
}

fn session_row(conn: &rusqlite::Connection, slug: &str, id: &str) -> Result<Option<SessionRow>> {
    let row = crate::taskledger::store::optional(conn.query_row(
        "SELECT project_root, slug, record_json FROM session_records
         WHERE record_id = ?1 AND slug = ?2",
        [id, slug],
        RawRow::from_row,
    ))?;
    #[cfg(test)]
    trf_45_tests::count_locked(conn, row.iter().len());
    Ok(row.and_then(SessionRow::parse))
}

fn read_session_rows(db: &Path, slug: Option<&str>) -> Result<Vec<SessionRow>> {
    read_ledger(db, |conn| session_rows(conn, slug))
        .with_context(|| format!("reading the session records in {}", db.display()))
}

fn read_ledger<T: Default>(
    db: &Path,
    read: impl Fn(&rusqlite::Connection) -> Result<T>,
) -> Result<T> {
    if !db.is_file() {
        return Ok(T::default());
    }
    match Store::open(db) {
        Err(e) if refused_write(&e) => Store::read_closed(db, |store| read(store.conn())),
        opened => read(opened?.conn()),
    }
}

fn or_reported<T: Default>(read: Result<T>) -> T {
    read.unwrap_or_else(|e| {
        eprintln!("horch: {e:#}");
        T::default()
    })
}

fn merge_legacy(legacy: Vec<LedgerRecordV1>, rows: Vec<LedgerRecordV1>) -> Vec<LedgerRecordV1> {
    let stored: std::collections::HashSet<&str> =
        rows.iter().map(|r| r.record_id.as_str()).collect();
    let mut out: Vec<LedgerRecordV1> = legacy
        .into_iter()
        .filter(|r| !stored.contains(r.record_id.as_str()))
        .collect();
    out.extend(rows);
    out
}

pub struct ProjectRecords {
    pub path: PathBuf,
    pub project: Option<String>,
    pub records: Vec<LedgerRecordV1>,
}

pub fn read_all_projects(
    state_root: &Path,
    db: &Path,
    task_ledger: Option<&Path>,
) -> Vec<ProjectRecords> {
    let rows: Vec<Arc<SessionRow>> = or_reported(read_session_rows(db, None))
        .into_iter()
        .map(Arc::new)
        .collect();
    let workers = task_ledger
        .map(|db| or_reported(read_workers(db, None)))
        .unwrap_or_default();
    merge_projects(state_root, read_all_ledgers(state_root), &rows, &workers)
}

pub(crate) struct WholeRecords {
    pub(crate) projects: Vec<ProjectRecords>,
    pub(crate) stored: HashSet<String>,
    pub(crate) only_in_old_files: HashSet<String>,
}

impl WholeRecords {
    pub(crate) fn read(
        state_root: &Path,
        db: &Path,
        task_ledger: Option<&Path>,
    ) -> Result<WholeRecords> {
        let old_files = whole_old_files(state_root)?;
        let rows = read_ledger(db, whole_session_rows)
            .with_context(|| format!("reading the session records in {}", db.display()))?;
        let workers = task_ledger
            .map(|db| read_workers(db, None))
            .transpose()?
            .unwrap_or_default();
        let stored: HashSet<String> = rows.iter().map(|r| r.record.record_id.clone()).collect();
        let only_in_old_files = old_files
            .iter()
            .flat_map(|(_, records)| records)
            .map(|r| r.record_id.clone())
            .filter(|id| !stored.contains(id))
            .collect();
        Ok(WholeRecords {
            projects: merge_projects(state_root, old_files, &rows, &workers),
            stored,
            only_in_old_files,
        })
    }
}

fn whole_old_files(state_root: &Path) -> Result<Vec<(PathBuf, Vec<LedgerRecordV1>)>> {
    let mut files = Vec::new();
    for path in ledger_paths(state_root) {
        match read_ledger_file(&path) {
            Some(records) => files.push((path, records)),
            None if is_named_after_a_project(&path) => {
                bail!("the old session file {} is not readable", path.display())
            }
            None => {}
        }
    }
    Ok(files)
}

fn is_named_after_a_project(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('-'))
}

fn whole_session_rows(conn: &rusqlite::Connection) -> Result<Vec<Arc<SessionRow>>> {
    let mut stmt = conn.prepare(SESSION_ROWS)?;
    let mut rows = stmt.query([None::<&str>])?;
    let mut whole = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get("record_id")?;
        let parsed = SessionRow::parse(RawRow::from_row(row)?)
            .with_context(|| format!("record {id} is not readable"))?;
        whole.push(Arc::new(parsed));
    }
    Ok(whole)
}

#[derive(Default)]
pub struct LedgerWatch {
    open: Option<WatchedLedger>,
    has_read: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum LedgerFile {
    Known,
    New,
}

struct WatchedLedger {
    file: (u64, u64),
    store: Store,
    read_version: Option<i64>,
}

impl LedgerWatch {
    pub fn read_if_changed<T: Default>(
        &mut self,
        db: &Path,
        read: impl FnOnce(&rusqlite::Connection) -> Result<T>,
    ) -> Result<Option<T>> {
        self.read_file_if_changed(db, |conn, _| read(conn))
    }

    fn read_again(&mut self) {
        if let Some(open) = &mut self.open {
            open.read_version = None;
        }
    }

    fn read_file_if_changed<T: Default>(
        &mut self,
        db: &Path,
        read: impl FnOnce(&rusqlite::Connection, LedgerFile) -> Result<T>,
    ) -> Result<Option<T>> {
        let Ok(meta) = std::fs::metadata(db) else {
            self.open = None;
            return Ok(std::mem::take(&mut self.has_read).then(T::default));
        };
        let file = file_identity(&meta);
        let (watched, opened) = match self.open.take().filter(|open| open.file == file) {
            Some(open) => (open, LedgerFile::Known),
            None => {
                let new = WatchedLedger {
                    file,
                    store: Store::open(db)?,
                    read_version: None,
                };
                (new, LedgerFile::New)
            }
        };
        let watched = self.open.insert(watched);
        let version = data_version(watched.store.conn())?;
        if watched.read_version == Some(version) {
            return Ok(None);
        }
        let value = read(watched.store.conn(), opened)?;
        watched.read_version = Some(version);
        self.has_read = true;
        Ok(Some(value))
    }
}

#[derive(Default)]
pub struct SessionCache {
    sessions: RowCache<SessionRow>,
    workers: RowCache<LedgerWorker>,
    workers_by_root: WorkersByRoot,
    pub rows_read: u64,
    pub records_parsed: u64,
}

impl SessionCache {
    pub fn refresh(&mut self, db: &Path, task_ledger: Option<&Path>, now: DateTime<Utc>) -> bool {
        let sessions = self.sessions.refresh(db, now).unwrap_or(false);
        let workers = task_ledger.is_some_and(|db| self.workers.refresh(db, now).unwrap_or(false));
        if workers {
            self.workers_by_root = by_root(self.workers.rows().cloned());
        }
        self.rows_read = self.sessions.rows_read + self.workers.rows_read;
        self.records_parsed = self.sessions.rows_parsed;
        sessions || workers
    }

    pub fn merge(
        &self,
        state_root: &Path,
        legacy: Vec<(PathBuf, Vec<LedgerRecordV1>)>,
    ) -> Vec<ProjectRecords> {
        merge_projects(
            state_root,
            legacy,
            self.sessions.rows(),
            &self.workers_by_root,
        )
    }
}

const COLD_AFTER_H: i64 = 24;
const COLD_ROWS_PER_SECOND: i64 = 1000;
const COLD_WAIT_MAX_S: i64 = 30;

trait LedgerRow: Sized {
    const SELECT: &'static str;
    const ROW_NUMBER: &'static str;
    const COUNT: &'static str;

    fn read(row: &rusqlite::Row<'_>, known: Option<&Arc<Self>>) -> Result<Option<Arc<Self>>>;
    fn may_change(&self, cold_before: &str) -> bool;
}

struct RowCache<T> {
    watch: LedgerWatch,
    rows: BTreeMap<i64, Option<Arc<T>>>,
    stored: i64,
    all_read_at: Option<DateTime<Utc>>,
    owes_cold_rows: bool,
    rows_read: u64,
    rows_parsed: u64,
}

impl<T> Default for RowCache<T> {
    fn default() -> Self {
        RowCache {
            watch: LedgerWatch::default(),
            rows: BTreeMap::new(),
            stored: 0,
            all_read_at: None,
            owes_cold_rows: false,
            rows_read: 0,
            rows_parsed: 0,
        }
    }
}

impl<T: LedgerRow> RowCache<T> {
    fn rows(&self) -> impl Iterator<Item = &Arc<T>> {
        self.rows.values().flatten()
    }

    fn refresh(&mut self, db: &Path, now: DateTime<Utc>) -> Result<bool> {
        let cold_due = self.cold_rows_are_due(now);
        if self.owes_cold_rows && cold_due {
            self.watch.read_again();
        }
        let (known, stored) = (&self.rows, self.stored);
        let read = self.watch.read_file_if_changed(db, |conn, file| {
            let tx = conn.unchecked_transaction()?;
            let warm = if cold_due || file == LedgerFile::New {
                None
            } else {
                read_warm_rows(&tx, known, stored, now)?
            };
            warm.map_or_else(|| read_all_rows(&tx, known), Ok).map(Some)
        })?;
        Ok(match read {
            None => false,
            Some(None) => {
                *self = RowCache {
                    watch: std::mem::take(&mut self.watch),
                    rows_read: self.rows_read,
                    rows_parsed: self.rows_parsed,
                    ..RowCache::default()
                };
                true
            }
            Some(Some(read)) => self.keep(read, now),
        })
    }

    fn cold_rows_are_due(&self, now: DateTime<Utc>) -> bool {
        let wait = TimeDelta::milliseconds(self.stored * 1000 / COLD_ROWS_PER_SECOND)
            .min(TimeDelta::seconds(COLD_WAIT_MAX_S));
        self.all_read_at.is_none_or(|at| (now - at).abs() >= wait)
    }

    fn keep(&mut self, read: RowsRead<T>, now: DateTime<Utc>) -> bool {
        self.rows_read += read.rows.len() as u64;
        self.stored = read.stored;
        self.owes_cold_rows = !read.is_all;
        if read.is_all {
            self.all_read_at = Some(now);
        }
        let is_known: Vec<bool> = (read.rows.iter())
            .map(|(number, row)| is_same_row_kept(self.rows.get(number), row.as_ref()))
            .collect();
        let new = is_known.iter().filter(|known| !**known).count();
        self.rows_parsed += new as u64;
        let known = self.rows.len();
        if read.is_all {
            self.rows = read.rows.into_iter().collect();
        } else {
            read.gone.iter().for_each(|number| {
                self.rows.remove(number);
            });
            self.rows.extend(read.rows);
        }
        new > 0 || !read.gone.is_empty() || self.rows.len() != known
    }
}

struct RowsRead<T> {
    rows: Vec<(i64, Option<Arc<T>>)>,
    gone: Vec<i64>,
    stored: i64,
    is_all: bool,
}

fn is_same_row_kept<T>(known: Option<&Option<Arc<T>>>, read: Option<&Arc<T>>) -> bool {
    match (known, read) {
        (Some(Some(known)), Some(read)) => Arc::ptr_eq(known, read),
        (Some(None), None) => true,
        _ => false,
    }
}

fn read_all_rows<T: LedgerRow>(
    conn: &rusqlite::Connection,
    known: &BTreeMap<i64, Option<Arc<T>>>,
) -> Result<RowsRead<T>> {
    let mut stmt = conn.prepare(&format!("{} ORDER BY {}", T::SELECT, T::ROW_NUMBER))?;
    let rows = rows_of(stmt.query([])?, known)?;
    Ok(RowsRead {
        rows,
        gone: Vec::new(),
        stored: conn.query_row(T::COUNT, [], |r| r.get(0))?,
        is_all: true,
    })
}

fn read_warm_rows<T: LedgerRow>(
    conn: &rusqlite::Connection,
    known: &BTreeMap<i64, Option<Arc<T>>>,
    stored: i64,
    now: DateTime<Utc>,
) -> Result<Option<RowsRead<T>>> {
    let newest = known.keys().next_back().copied().unwrap_or(0);
    let cold_before = crate::clock::stamp(now - TimeDelta::hours(COLD_AFTER_H));
    let warm = known.iter().filter(|(number, row)| {
        **number == newest || row.as_ref().is_none_or(|row| row.may_change(&cold_before))
    });
    let mut one = conn.prepare(&format!("{} WHERE {} = ?1", T::SELECT, T::ROW_NUMBER))?;
    let (mut rows, mut gone) = (Vec::new(), Vec::new());
    for (number, _) in warm {
        match rows_of(one.query([number])?, known)?.pop() {
            Some(row) => rows.push(row),
            None => gone.push(*number),
        }
    }
    let mut later = conn.prepare(&format!("{} WHERE {} > ?1", T::SELECT, T::ROW_NUMBER))?;
    let new = rows_of(later.query([newest])?, known)?;
    let expected = stored + new.len() as i64 - gone.len() as i64;
    rows.extend(new);
    let stored: i64 = conn.query_row(T::COUNT, [], |r| r.get(0))?;
    Ok((stored == expected).then_some(RowsRead {
        rows,
        gone,
        stored,
        is_all: false,
    }))
}

fn rows_of<T: LedgerRow>(
    mut rows: rusqlite::Rows<'_>,
    known: &BTreeMap<i64, Option<Arc<T>>>,
) -> Result<Vec<(i64, Option<Arc<T>>)>> {
    let mut read = Vec::new();
    while let Some(row) = rows.next()? {
        let number: i64 = row.get("row_number")?;
        let known = known.get(&number).and_then(Option::as_ref);
        read.push((number, T::read(row, known)?));
    }
    Ok(read)
}

impl LedgerRow for SessionRow {
    const SELECT: &'static str = "SELECT rowid AS row_number, project_root, slug, record_json
         FROM session_records";
    const ROW_NUMBER: &'static str = "rowid";
    const COUNT: &'static str = "SELECT count(*) FROM session_records";

    fn read(row: &rusqlite::Row<'_>, known: Option<&Arc<Self>>) -> Result<Option<Arc<Self>>> {
        if let Some(known) = known.filter(|known| known.is_stored_as(row).unwrap_or(false)) {
            return Ok(Some(Arc::clone(known)));
        }
        Ok(SessionRow::parse(RawRow::from_row(row)?).map(Arc::new))
    }

    fn may_change(&self, cold_before: &str) -> bool {
        self.record.execution_status().is_live() || self.record.updated_at.as_str() >= cold_before
    }
}

impl LedgerRow for LedgerWorker {
    const SELECT: &'static str = WORKER_ROWS;
    const ROW_NUMBER: &'static str = "w.rowid";
    const COUNT: &'static str = "SELECT count(*) FROM workers";

    fn read(row: &rusqlite::Row<'_>, known: Option<&Arc<Self>>) -> Result<Option<Arc<Self>>> {
        let Some(project_root) = row.get("effective_project_root")? else {
            return Ok(None);
        };
        let mut read = LedgerWorker::from_row(row, project_root)?;
        read.worker.last_checkin_at = None;
        read.worker.last_progress_source = None;
        read.worker.stall_rounds = 0;
        Ok(Some(match known.filter(|known| ***known == read) {
            Some(known) => Arc::clone(known),
            None => Arc::new(read),
        }))
    }

    fn may_change(&self, cold_before: &str) -> bool {
        worker_state(&self.worker).is_live()
            || worker_updated(&self.worker).is_none_or(|at| at.as_str() >= cold_before)
    }
}

fn merge_projects<'a>(
    state_root: &Path,
    legacy: Vec<(PathBuf, Vec<LedgerRecordV1>)>,
    session_rows: impl IntoIterator<Item = &'a Arc<SessionRow>>,
    workers: &WorkersByRoot,
) -> Vec<ProjectRecords> {
    let mut by_path: std::collections::BTreeMap<PathBuf, (Option<String>, Vec<LedgerRecordV1>)> =
        legacy
            .into_iter()
            .map(|(p, records)| (p, (None, records)))
            .collect();
    let mut rows: std::collections::BTreeMap<PathBuf, (String, Vec<LedgerRecordV1>)> =
        Default::default();
    for row in session_rows {
        let path = state_root.join(format!("{}.json", row.slug));
        rows.entry(path)
            .or_insert_with(|| (row.project_root.clone(), Vec::new()))
            .1
            .push(row.record.clone());
    }
    for (path, (project, records)) in rows {
        let entry = by_path.entry(path).or_default();
        entry.0 = Some(project);
        entry.1 = merge_legacy(std::mem::take(&mut entry.1), records);
    }
    by_path
        .into_iter()
        .map(|(path, (project, mut records))| {
            let project = project.or_else(|| records.iter().find_map(|r| r.project.clone()));
            if let Some(project) = project.as_deref().filter(|_| !workers.is_empty()) {
                overlay_workers(&mut records, workers, &root_key(Path::new(project)));
            }
            ProjectRecords {
                path,
                project,
                records,
            }
        })
        .collect()
}

pub fn read_all_sessions(
    state_root: &Path,
    db: &Path,
    task_ledger: Option<&Path>,
) -> Vec<(PathBuf, Vec<LedgerRecordV1>)> {
    read_all_projects(state_root, db, task_ledger)
        .into_iter()
        .map(|p| (p.path, p.records))
        .collect()
}

#[derive(Debug, Clone)]
pub struct ExecutionStore {
    path: PathBuf,
    db: PathBuf,
    pub(super) project: String,
    slug: String,
    task_ledger: Option<(PathBuf, PathBuf)>,
    pub(super) workspace_id: Option<String>,
    ledger_wait: Option<std::time::Duration>,
}

impl ExecutionStore {
    pub fn in_db(state_root: &Path, db: &Path, project: &str) -> Self {
        let slug = slug(project);
        Self {
            path: state_root.join(format!("{slug}.json")),
            db: db.to_path_buf(),
            project: project.to_string(),
            slug,
            task_ledger: None,
            workspace_id: None,
            ledger_wait: None,
        }
    }

    pub fn open(paths: &Paths, project: &Path) -> Self {
        Self::in_db(
            &paths.state_root,
            &session_db(paths),
            &project.to_string_lossy(),
        )
        .with_task_ledger(&paths.ledger_db, project)
    }

    pub fn open_in(ctx: &crate::runtime::RuntimeContext) -> Result<Self> {
        let workspace = ctx.herdr.workspace.as_ref().map(|w| w.to_string());
        let store = Self::open(&ctx.paths, &ctx.paths.project()?).with_workspace(workspace);
        Ok(Self {
            ledger_wait: ctx.settings.ledger_wait,
            ..store
        })
    }

    pub fn with_workspace(mut self, workspace_id: Option<String>) -> Self {
        self.workspace_id = workspace_id;
        self
    }

    pub fn with_task_ledger(mut self, db: &Path, project: &Path) -> Self {
        self.task_ledger = Some((db.to_path_buf(), project.to_path_buf()));
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn db(&self) -> &Path {
        &self.db
    }

    pub fn read(&self) -> Result<Vec<LedgerRecordV1>> {
        let mut records = self.read_file()?;
        if let Some((db, project)) = &self.task_ledger {
            overlay_task_ledger(&mut records, db, project)?;
        }
        Ok(records)
    }

    pub fn old_file_refusal(&self, key: &str) -> Result<Option<PlanError>> {
        let mut stored = self.read_stored()?;
        if let Some((db, project)) = &self.task_ledger {
            overlay_task_ledger(&mut stored, db, project)?;
        }
        let is_stored = stored.iter().any(|r| r.matches(key));
        let is_old_worker = |r: &LedgerRecordV1| r.matches(key) && !r.is_orchestrator();
        let old = self.read_legacy()?;
        Ok(
            (!is_stored && old.iter().any(is_old_worker)).then(|| PlanError::NotResumable {
                id: key.to_string(),
                reason: format!(
                "only the old session file {} has a record for {key}, and horch resumes only a \
                 session of its ledger. If you trust that file, run `horch ledger import`, then \
                 resume again",
                self.path.display()
            ),
            }),
        )
    }

    fn read_stored(&self) -> Result<Vec<LedgerRecordV1>> {
        let rows = read_session_rows(&self.db, Some(&self.slug))?;
        Ok(rows.into_iter().map(|r| r.record).collect())
    }

    pub(super) fn read_file(&self) -> Result<Vec<LedgerRecordV1>> {
        Ok(merge_legacy(self.read_legacy()?, self.read_stored()?))
    }

    pub fn stored_json(&self) -> Result<String> {
        Self::render_json(&self.read_file()?)
    }

    fn read_legacy(&self) -> Result<Vec<LedgerRecordV1>> {
        let raw = std::fs::read_to_string(&self.path).unwrap_or_default();
        if raw.trim().is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_str(&raw)
            .with_context(|| format!("parsing ledger {}", self.path.display()))
    }

    pub fn render_json(records: &[LedgerRecordV1]) -> Result<String> {
        Ok(serde_json::to_string_pretty(records)?)
    }

    pub fn render_text(records: &[LedgerRecordV1]) -> String {
        let mut records = records.to_vec();
        if records.is_empty() {
            return "no sessions recorded for this project yet\n".to_string();
        }
        records.sort_by(|a, b| a.updated_at.cmp(&b.updated_at));
        records.reverse();
        let (orchestrators, workers): (Vec<LedgerRecordV1>, Vec<LedgerRecordV1>) = records
            .into_iter()
            .partition(LedgerRecordV1::is_orchestrator);
        let mut out = String::new();
        if !orchestrators.is_empty() {
            out.push_str("== orchestrators (restart with horch fleet, never resume) ==\n\n");
            render_records(&orchestrators, &mut out);
            out.push_str("== workers ==\n\n");
        }
        render_records(&workers, &mut out);
        out
    }

    fn write(
        &self,
        tx: &rusqlite::Transaction,
        stored: &[StoredRow],
        records: &mut [LedgerRecordV1],
    ) -> Result<()> {
        let rows = record_rows(stored, records)?;
        if keeps_order(stored, &rows) {
            self.write_changed(tx, stored, &rows)
        } else {
            self.rewrite(tx, &rows)
        }
    }

    fn rewrite(&self, tx: &rusqlite::Transaction, rows: &[RecordRow]) -> Result<()> {
        tx.execute("DELETE FROM session_records WHERE slug = ?1", [&self.slug])?;
        rows.iter().try_for_each(|row| self.insert_row(tx, row))
    }

    fn write_changed(
        &self,
        tx: &rusqlite::Transaction,
        stored: &[StoredRow],
        rows: &[RecordRow],
    ) -> Result<()> {
        let written: std::collections::HashSet<&str> = rows.iter().map(|r| r.record_id).collect();
        for gone in stored.iter().filter(|s| !written.contains(s.record_id())) {
            tx.execute(
                "DELETE FROM session_records WHERE record_id = ?1",
                [gone.record_id()],
            )?;
        }
        let by_id: std::collections::HashMap<&str, &StoredRow> =
            stored.iter().map(|s| (s.record_id(), s)).collect();
        for row in rows {
            match by_id.get(row.record_id) {
                None => self.insert_row(tx, row)?,
                Some(s) if s.json != row.json || s.project_root != self.project => {
                    self.update_row(tx, row)?
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    fn insert_row(&self, tx: &rusqlite::Transaction, row: &RecordRow) -> Result<()> {
        let sql = format!(
            "INSERT OR REPLACE INTO session_records
                 (record_id, worker_id, project_root, slug, record_json, updated_at)
             VALUES (?1, {WORKER_OF_RECORD}, ?2, ?3, ?4, ?5)"
        );
        self.execute_row(tx, &sql, row)
    }

    fn update_row(&self, tx: &rusqlite::Transaction, row: &RecordRow) -> Result<()> {
        let sql = format!(
            "UPDATE session_records
             SET worker_id = {WORKER_OF_RECORD}, project_root = ?2, slug = ?3,
                 record_json = ?4, updated_at = ?5
             WHERE record_id = ?1"
        );
        self.execute_row(tx, &sql, row)
    }

    fn execute_row(&self, tx: &rusqlite::Transaction, sql: &str, row: &RecordRow) -> Result<()> {
        tx.prepare_cached(sql)?.execute(rusqlite::params![
            row.record_id,
            self.project,
            self.slug,
            row.json,
            row.updated_at,
        ])?;
        Ok(())
    }

    fn open_db(&self) -> Result<crate::taskledger::Store> {
        if let Some(dir) = self.db.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let store = crate::taskledger::Store::open(&self.db)
            .with_context(|| format!("opening the session records in {}", self.db.display()))?;
        if let Some(wait) = self.ledger_wait {
            store.wait_for_lock(wait)?;
        }
        Ok(store)
    }

    pub fn update<T>(&self, f: impl FnOnce(&mut Vec<LedgerRecordV1>) -> Result<T>) -> Result<T> {
        let mut store = self.open_db()?;
        let snapshot = Snapshot::read(store.conn(), &self.slug)?;
        store.immediate(|tx| {
            let Snapshot {
                stored,
                mut records,
                ..
            } = snapshot.refresh(tx, &self.slug)?;
            let out = f(&mut records)?;
            self.write(tx, &stored, &mut records)?;
            Ok(out)
        })
    }

    pub(crate) fn update_key(
        &self,
        key: &str,
        mut f: impl FnMut(&mut LedgerRecordV1),
    ) -> Result<()> {
        if self.update_stored(key, &mut f)? {
            return Ok(());
        }
        self.update(|records| {
            if !records.iter().any(|r| r.matches(key)) {
                bail!("no record matches '{key}' in {}", self.db.display())
            }
            records
                .iter_mut()
                .filter(|r| r.matches(key))
                .for_each(&mut f);
            Ok(())
        })
    }

    fn update_stored(&self, id: &str, f: &mut impl FnMut(&mut LedgerRecordV1)) -> Result<bool> {
        self.open_db()?.immediate(|tx| {
            let Some(row) = session_row(tx, &self.slug, id)? else {
                return Ok(false);
            };
            let (stored, mut record) = row.into_stored()?;
            f(&mut record);
            self.write(tx, &[stored], &mut [record])?;
            Ok(true)
        })
    }

    pub(crate) fn insert(&self, record: LedgerRecordV1) -> Result<()> {
        let mut records = [record];
        let is_new = self.open_db()?.immediate(|tx| {
            let taken: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM session_records WHERE record_id = ?1)",
                [&records[0].record_id],
                |r| r.get(0),
            )?;
            if !taken {
                self.write(tx, &[], &mut records)?;
            }
            Ok(!taken)
        })?;
        if is_new {
            return Ok(());
        }
        self.update(|all| {
            all.extend(records);
            Ok(())
        })
    }

    pub fn get(&self, key: &str) -> Result<LedgerRecordV1> {
        self.read()?
            .into_iter()
            .rfind(|r| r.matches(key))
            .with_context(|| format!("no record matches {key}"))
    }

    pub fn set_skills(&self, key: &str, skills: Vec<ResolvedSkillRef>) -> Result<()> {
        self.update_key(key, |r| r.skills = skills.clone())
    }

    pub fn set_compact_window(&self, key: &str, window: &LedgerWindow) -> Result<()> {
        self.update_key(key, |r| r.compact_window = Some(window.clone()))
    }

    pub fn mark_starting(&self, key: &str, pane: &str) -> Result<()> {
        let at = crate::clock::now_stamp();
        self.update_key(key, |r| {
            r.pane_id = Some(pane.to_string());
            if matches!(
                r.execution_status(),
                ExecutionStatus::Planned | ExecutionStatus::LaunchFailed { .. }
            ) {
                r.finished_at = None;
                r.set_state(ExecutionStatus::Starting);
            }
            r.updated_at = at.clone();
        })
    }

    pub fn mark_running(&self, key: &str) -> Result<()> {
        let at = crate::clock::now_stamp();
        self.update_key(key, |r| {
            if matches!(
                r.execution_status(),
                ExecutionStatus::Done | ExecutionStatus::Failed { .. }
            ) {
                return;
            }
            r.finished_at = None;
            r.set_state(ExecutionStatus::Running);
            r.updated_at = at.clone();
        })
    }

    pub fn end_live(&self, key: &str, state: ExecutionStatus) -> Result<ExecutionStatus> {
        debug_assert!(state.is_terminal(), "end_live needs a terminal state");
        let at = crate::clock::now_stamp();
        self.update(|records| {
            let mut last = None;
            for r in records.iter_mut().filter(|r| r.matches(key)) {
                if !r.execution_status().is_terminal() {
                    r.finished_at.get_or_insert_with(|| at.clone());
                    r.set_state(state.clone());
                    r.updated_at = at.clone();
                }
                last = Some(r.execution_status());
            }
            last.with_context(|| format!("no record matches '{key}' in {}", self.db.display()))
        })
    }

    pub fn record_exit(&self, key: &str, code: Option<i32>) -> Result<bool> {
        let at = crate::clock::now_stamp();
        let mut ended = false;
        self.update_key(key, |r| {
            r.exit_code = code;
            r.updated_at = at.clone();
            if r.is_orchestrator() || !r.execution_status().is_live() {
                return;
            }
            let state = match code {
                Some(0) => ExecutionStatus::Done,
                code => ExecutionStatus::Failed {
                    failure: FailureKind::AgentExited { code },
                },
            };
            r.finished_at.get_or_insert_with(|| at.clone());
            r.set_state(state);
            ended = true;
        })?;
        Ok(ended)
    }

    pub fn recover_abandoned(&self, now: DateTime<Utc>) -> Result<Vec<LedgerRecordV1>> {
        let mut reserved = self.read_stored()?;
        reserved.retain(|r| is_abandoned(r, now));
        if reserved.is_empty() {
            return Ok(Vec::new());
        }
        let live = self.live_workers()?;
        let abandoned =
            |r: &LedgerRecordV1| is_abandoned(r, now) && !live.iter().any(|w| works_for(w, r));
        if !reserved.iter().any(abandoned) {
            return Ok(Vec::new());
        }
        let at = crate::clock::stamp(now);
        self.update(|records| {
            let mut closed = Vec::new();
            for r in records.iter_mut().filter(|r| abandoned(r)) {
                r.set_state(ExecutionStatus::LaunchFailed {
                    stage: LaunchStage::Split,
                    reason: "abandoned: the spawner stopped before the worker's pane ran"
                        .to_string(),
                });
                r.finished_at = Some(at.clone());
                r.updated_at = at.clone();
                closed.push(r.clone());
            }
            Ok(closed)
        })
    }

    pub(crate) fn has_live_worker(&self, key: &str) -> Result<bool> {
        let record = self.get(key)?;
        Ok(self.live_workers()?.iter().any(|w| works_for(w, &record)))
    }

    fn live_workers(&self) -> Result<Vec<Arc<LedgerWorker>>> {
        let Some((db, project)) = &self.task_ledger else {
            return Ok(Vec::new());
        };
        let root = root_key(project);
        let mut workers = read_workers(db, Some(&root))?
            .remove(&root)
            .unwrap_or_default();
        workers.retain(|lw| is_running(&lw.worker));
        Ok(workers)
    }

    pub fn end_if_pane_closed(&self, key: &str, ws: &dyn WorkspaceClient) -> Result<bool> {
        let at = crate::clock::now_stamp();
        match self.closed_working_record(key, ws) {
            None => Ok(false),
            Some(record) => self.update(|rs| Ok(mark_pane_vanished(rs, &record.record_id, &at))),
        }
    }

    fn closed_working_record(&self, key: &str, ws: &dyn WorkspaceClient) -> Option<LedgerRecordV1> {
        let record = self.get(key).ok()?;
        if record.status != STATUS_WORKING || record.is_orchestrator() {
            return None;
        }
        let pane = record.pane_id.as_deref()?;
        let gone = ws.pane_get(pane).is_err() && ws.server_reachable();
        gone.then_some(record)
    }

    pub fn live(&self) -> Result<Vec<LedgerRecordV1>> {
        Ok(self
            .read()?
            .into_iter()
            .filter(|r| r.execution_status().is_live())
            .collect())
    }

    pub fn backend_of_workspace(&self, workspace: &str) -> Result<Option<crate::runtime::Backend>> {
        Ok(self
            .read()?
            .into_iter()
            .rev()
            .find(|r| r.workspace_id.as_deref() == Some(workspace))
            .map(|r| r.backend))
    }
}

pub fn workspace_backend(paths: &Paths, workspace: &str) -> Option<crate::runtime::Backend> {
    read_all_projects(
        &paths.state_root,
        &session_db(paths),
        Some(&paths.ledger_db),
    )
    .into_iter()
    .flat_map(|p| p.records.into_iter())
    .rfind(|r| r.workspace_id.as_deref() == Some(workspace))
    .map(|r| r.backend)
}

fn mark_pane_vanished(records: &mut [LedgerRecordV1], record_id: &str, at: &str) -> bool {
    let mut ended = false;
    for r in records.iter_mut() {
        if r.record_id != record_id || r.status != STATUS_WORKING {
            continue;
        }
        r.set_state(ExecutionStatus::Failed {
            failure: FailureKind::PaneVanished,
        });
        if r.finished_at.is_none() {
            r.finished_at = Some(at.to_string());
        }
        push_event(r, at, "ended", PANE_CLOSED);
        ended = true;
    }
    ended
}

fn render_records(records: &[LedgerRecordV1], out: &mut String) {
    for r in records {
        let session = r.session_id.as_deref().unwrap_or("not-yet-known");
        out.push_str(&format!(
            "[{}] {} ({})  session={}  record={}\n",
            r.status, r.tier, r.role, session, r.record_id
        ));
        let effort = r
            .effort
            .as_deref()
            .map(|e| format!(" effort={e}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "  agent={} model={}{effort}  updated={}\n",
            r.agent, r.model, r.updated_at
        ));
        if let Some(phase) = r.phase {
            out.push_str(&format!("  phase={phase}\n"));
        }
        if let Some(via) = &r.via {
            out.push_str(&format!(
                "  ran via {via}: {}\n",
                r.substitution_reason.as_deref().unwrap_or("substituted")
            ));
        }
        out.push_str(&format!("  task: {}\n", r.task.replace('\n', "\n        ")));
        let notable: Vec<&HistoryEntry> = r
            .history
            .iter()
            .filter(|h| {
                h.event == "done"
                    || h.event == "note"
                    || h.event == "verdict"
                    || h.event == crate::execution::lifecycle::EVENT_STARTUP_FAILED
            })
            .collect();
        for h in notable.iter().rev().take(3).rev() {
            out.push_str(&format!(
                "  {} @ {}: {}\n",
                h.event,
                h.at,
                h.text.replace(
                    '\n',
                    &format!("\n  {}", " ".repeat(h.event.len() + h.at.len() + 5))
                )
            ));
        }
        out.push('\n');
    }
}

#[derive(PartialEq)]
struct LedgerWorker {
    project_root: String,
    worker: crate::taskledger::workers::Worker,
    task: Option<String>,
    run: Option<String>,
    row_number: i64,
}

impl LedgerWorker {
    fn from_row(row: &rusqlite::Row<'_>, project_root: String) -> Result<LedgerWorker> {
        let seq: Option<i64> = row.get("task_seq")?;
        let title: Option<String> = row.get("task_title")?;
        Ok(LedgerWorker {
            project_root,
            worker: Worker::from_row(row)?,
            task: seq.zip(title).map(|(s, t)| format!("T-{s}: {t}")),
            run: row.get("run_slug")?,
            row_number: row.get("row_number")?,
        })
    }

    fn age_key(&self) -> (Option<&str>, i64) {
        (self.worker.spawned_at.as_deref(), self.row_number)
    }
}

type WorkersByRoot = HashMap<String, Vec<Arc<LedgerWorker>>>;

fn read_workers(db: &Path, root: Option<&str>) -> Result<WorkersByRoot> {
    read_ledger(db, |conn| workers_by_root(conn, root))
        .with_context(|| format!("reading the workers in {}", db.display()))
}

const WORKER_ROWS: &str = "SELECT w.*, t.seq AS task_seq, t.title AS task_title,
        r.slug AS run_slug, COALESCE(p.root, w.project_root) AS effective_project_root,
        w.rowid AS row_number
     FROM workers w
     LEFT JOIN runs r ON r.run_id = w.run_id
     LEFT JOIN projects p ON p.project_id = r.project_id
     LEFT JOIN tasks t ON t.task_id = w.task_id";

fn workers_by_root(conn: &rusqlite::Connection, root: Option<&str>) -> Result<WorkersByRoot> {
    let mut stmt = conn.prepare(&format!(
        "{WORKER_ROWS} WHERE COALESCE(p.root, w.project_root) IS NOT NULL
         AND (?1 IS NULL OR COALESCE(p.root, w.project_root) = ?1)"
    ))?;
    let mut rows = stmt.query([root])?;
    let mut workers = Vec::new();
    while let Some(row) = rows.next()? {
        let project_root = row.get("effective_project_root")?;
        workers.push(Arc::new(LedgerWorker::from_row(row, project_root)?));
    }
    Ok(by_root(workers))
}

fn by_root(workers: impl IntoIterator<Item = Arc<LedgerWorker>>) -> WorkersByRoot {
    let mut by_root = WorkersByRoot::new();
    for worker in workers {
        match by_root.get_mut(&worker.project_root) {
            Some(rows) => rows.push(worker),
            None => {
                by_root.insert(worker.project_root.clone(), vec![worker]);
            }
        }
    }
    for rows in by_root.values_mut() {
        rows.sort_unstable_by(|a, b| b.age_key().cmp(&a.age_key()));
    }
    by_root
}

fn worker_state(w: &crate::taskledger::workers::Worker) -> ExecutionStatus {
    use crate::taskledger::model::WorkerStatus as W;
    let reason = || w.end_reason.clone().unwrap_or_else(|| w.status.clone());
    match W::parse(&w.status) {
        Ok(W::Spawning | W::Starting) => ExecutionStatus::Starting,
        Ok(W::Claiming | W::Working) => ExecutionStatus::Running,
        Ok(W::Done | W::NoTask) => ExecutionStatus::Done,
        Ok(W::LaunchFailed) => ExecutionStatus::LaunchFailed {
            stage: LaunchStage::Run,
            reason: reason(),
        },
        Ok(W::Stopped) => ExecutionStatus::Failed {
            failure: FailureKind::Cancelled { reason: reason() },
        },
        Ok(W::Incomplete) | Err(_) => ExecutionStatus::Failed {
            failure: FailureKind::AgentExited {
                code: w.exit_code.and_then(|c| i32::try_from(c).ok()),
            },
        },
    }
}

fn worker_updated(w: &crate::taskledger::workers::Worker) -> Option<String> {
    [
        &w.spawned_at,
        &w.started_at,
        &w.claimed_at,
        &w.last_progress_at,
        &w.ended_at,
    ]
    .into_iter()
    .flatten()
    .max()
    .cloned()
}

#[cfg(test)]
thread_local! {
    static RECORD_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count_record_visit() {
    #[cfg(test)]
    RECORD_VISITS.with(|count| count.set(count.get() + 1));
}

struct RecordIndex {
    linked: HashMap<String, usize>,
    unlinked: HashMap<Seat, Vec<usize>>,
    orchestrators: Vec<usize>,
}

impl RecordIndex {
    fn new(records: &[LedgerRecordV1], linked_ids: &HashSet<&str>) -> Self {
        let mut index = RecordIndex {
            linked: HashMap::new(),
            unlinked: HashMap::new(),
            orchestrators: Vec::new(),
        };
        for (i, r) in records.iter().enumerate() {
            count_record_visit();
            if r.is_orchestrator() {
                index.orchestrators.push(i);
            }
            if linked_ids.contains(r.record_id.as_str()) {
                index.linked.insert(r.record_id.clone(), i);
            } else if let Some(seat) = Seat::of_record(r) {
                index.unlinked.entry(seat).or_default().push(i);
            }
        }
        for positions in index.unlinked.values_mut() {
            positions.sort_by(|a, b| records[*a].updated_at.cmp(&records[*b].updated_at));
        }
        index
    }

    fn take_match(&mut self, w: &Worker) -> Option<usize> {
        match &w.legacy_record_id {
            Some(id) => self.linked.get(id).copied(),
            None => self.unlinked.get_mut(&Seat::of_worker(w)?)?.pop(),
        }
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Seat {
    kind: String,
    role: String,
    workspace_id: String,
    live: bool,
}

impl Seat {
    fn of_record(r: &LedgerRecordV1) -> Option<Self> {
        Some(Seat {
            kind: r.kind.clone(),
            role: r.role.clone(),
            workspace_id: r.workspace_id.clone()?,
            live: r.execution_status().is_live(),
        })
    }

    fn of_worker(w: &Worker) -> Option<Self> {
        Some(Seat {
            kind: record_kind(w).to_string(),
            role: w.role.clone()?,
            workspace_id: w.workspace_id.clone()?,
            live: worker_state(w).is_live(),
        })
    }
}

fn record_kind(w: &Worker) -> &'static str {
    if w.kind == KIND_ORCHESTRATOR {
        KIND_ORCHESTRATOR
    } else {
        KIND_WORKER
    }
}

fn overlay_record(r: &mut LedgerRecordV1, lw: &LedgerWorker) {
    let w = &lw.worker;
    if let Some(task) = &lw.task {
        r.task = task.clone();
    }
    let state = worker_state(w);
    if state.is_live() != r.execution_status().is_live() {
        r.set_state(state.clone());
    }
    if state.is_terminal() {
        if r.finished_at.is_none() {
            r.finished_at = w.ended_at.clone();
        }
    } else {
        r.finished_at = None;
    }
    let fill = |field: &mut Option<String>, value: &Option<String>| {
        if value.is_some() {
            *field = value.clone();
        }
    };
    fill(&mut r.session_id, &w.session_id);
    fill(&mut r.pane_id, &w.pane_id);
    fill(&mut r.workspace_id, &w.workspace_id);
    fill(&mut r.run, &lw.run);
    if w.backend != crate::runtime::Backend::Herdr {
        r.backend = w.backend;
    }
    if r.effort.is_none() {
        r.effort = w.effort.clone();
    }
    if r.agent.is_empty() {
        r.agent = w.harness.clone().unwrap_or_default();
    }
    if r.model.is_empty() {
        r.model = w.model.clone().unwrap_or_default();
    }
    if r.exit_code.is_none() {
        r.exit_code = w.exit_code.and_then(|c| i32::try_from(c).ok());
    }
    if let (Some(summary), Some(at)) = (&w.summary, &w.ended_at) {
        if !r
            .history
            .iter()
            .any(|h| h.event == "done" && &h.text == summary)
        {
            r.history.push(HistoryEntry {
                at: at.clone(),
                event: "done".to_string(),
                text: summary.clone(),
            });
        }
    }
    if let Some(at) = worker_updated(w).filter(|at| *at > r.updated_at) {
        r.updated_at = at;
    }
}

fn synthesized_record(
    lw: &LedgerWorker,
    records: &[LedgerRecordV1],
    orchestrators: &[usize],
) -> LedgerRecordV1 {
    let w = &lw.worker;
    let orchestrator = w.kind == KIND_ORCHESTRATOR;
    let agent = w.harness.clone().or_else(|| {
        let same_kind = if orchestrator { orchestrators } else { &[] };
        same_kind
            .iter()
            .map(|i| &records[*i])
            .filter(|r| {
                count_record_visit();
                r.workspace_id == w.workspace_id
            })
            .max_by(|a, b| a.updated_at.cmp(&b.updated_at))
            .map(|r| r.agent.clone())
    });
    let spawned = w.spawned_at.clone().unwrap_or_default();
    let mut r = LedgerRecordV1 {
        record_id: w.worker_id.clone(),
        session_id: w.session_id.clone(),
        agent: agent.unwrap_or_default(),
        tier: w.persona.clone().unwrap_or_default(),
        model: w.model.clone().unwrap_or_default(),
        effort: w.effort.clone(),
        role: w.label().to_string(),
        task: lw.task.clone().unwrap_or_else(|| {
            if orchestrator {
                crate::execution::records::ORCHESTRATING_TASK.to_string()
            } else {
                crate::execution::records::IDLE_TASK.to_string()
            }
        }),
        history: vec![HistoryEntry {
            at: spawned.clone(),
            event: "spawned".to_string(),
            text: format!("task-ledger worker {}", w.worker_id),
        }],
        created_at: spawned.clone(),
        updated_at: spawned,
        kind: record_kind(w).to_string(),
        workspace_id: w.workspace_id.clone(),
        pane_id: w.pane_id.clone(),
        backend: w.backend,
        run: lw.run.clone(),
        ..LedgerRecordV1::default()
    };
    r.set_state(worker_state(w));
    overlay_record(&mut r, lw);
    r
}

pub fn overlay_task_ledger(
    records: &mut Vec<LedgerRecordV1>,
    db: &Path,
    project: &Path,
) -> Result<()> {
    let root = root_key(project);
    overlay_workers(records, &read_workers(db, Some(&root))?, &root);
    Ok(())
}

fn overlay_workers(records: &mut Vec<LedgerRecordV1>, workers: &WorkersByRoot, root: &str) {
    let rows = workers.get(root).map(Vec::as_slice).unwrap_or_default();
    if rows.is_empty() {
        return;
    }
    let linked_ids: HashSet<&str> = rows
        .iter()
        .filter_map(|lw| lw.worker.legacy_record_id.as_deref())
        .collect();
    let mut index = RecordIndex::new(records, &linked_ids);
    let mut taken = HashSet::new();
    let mut added = Vec::new();
    for lw in rows {
        match index.take_match(&lw.worker) {
            Some(i) if taken.insert(i) => overlay_record(&mut records[i], lw),
            Some(_) => {}
            None => added.push(synthesized_record(lw, records, &index.orchestrators)),
        }
    }
    added.reverse();
    records.extend(added);
}

#[cfg(test)]
mod trf_44_tests {
    use super::*;
    use crate::execution::legacy::Record;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::{self, NewTask};
    use crate::taskledger::workers::{self, NewWorker};
    use crate::taskledger::Store;

    struct Fixture {
        _tmp: tempfile::TempDir,
        project: PathBuf,
        db: PathBuf,
        ledger: ExecutionStore,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("repo");
        std::fs::create_dir_all(&project).unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        let ledger = ExecutionStore::in_db(
            &tmp.path().join("state"),
            &tmp.path().join("state").join(STATE_DB),
            project.to_str().unwrap(),
        )
        .with_task_ledger(&db, &project);
        Fixture {
            _tmp: tmp,
            project,
            db,
            ledger,
        }
    }

    fn add_record(f: &Fixture, id: &str, role: &str, task: &str) {
        f.ledger
            .start(Record {
                record_id: id.into(),
                agent: "claude".into(),
                tier: "opus".into(),
                model: "opus".into(),
                role: role.into(),
                task: task.into(),
                ..Default::default()
            })
            .unwrap();
        f.ledger
            .update_key(id, |r| r.workspace_id = Some("w1".into()))
            .unwrap();
    }

    fn add_worker(f: &Fixture, new: NewWorker, set: &str) -> String {
        let mut store = Store::open(&f.db).unwrap();
        store
            .immediate(|tx| {
                let run = match runs::of_project(tx, &f.project)?.into_iter().next() {
                    Some(run) => run,
                    None => runs::create(
                        tx,
                        &f.project,
                        &NewRun {
                            slug: "r1".into(),
                            ..Default::default()
                        },
                    )?,
                };
                let task = match tasks::resolve(tx, &run.run_id, "T-1") {
                    Ok(t) => t,
                    Err(_) => tasks::add(
                        tx,
                        &run,
                        &NewTask::work("Fix the parser", "t.md", "opus"),
                        Actor::Orchestrator,
                    )?,
                };
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        workspace_id: Some("w1".into()),
                        ..new
                    },
                )?;
                let sql = format!("UPDATE workers SET {set} WHERE worker_id = ?1");
                if sql.contains("?2") {
                    tx.execute(&sql, rusqlite::params![id, task.task_id])?;
                } else {
                    tx.execute(&sql, [&id])?;
                }
                Ok(id)
            })
            .unwrap()
    }

    fn worker(role: &str, record: Option<&str>) -> NewWorker {
        NewWorker {
            persona: "opus".into(),
            role: Some(role.into()),
            legacy_record_id: record.map(str::to_string),
            ..Default::default()
        }
    }

    fn add_records(f: &Fixture, added: impl Iterator<Item = LedgerRecordV1>) {
        f.ledger
            .update(|records| {
                records.extend(added);
                Ok(())
            })
            .unwrap();
    }

    fn worker_record(id: &str, role: &str, updated_at: &str) -> LedgerRecordV1 {
        LedgerRecordV1 {
            record_id: id.into(),
            role: role.into(),
            status: STATUS_WORKING.into(),
            workspace_id: Some("w1".into()),
            updated_at: updated_at.into(),
            ..LedgerRecordV1::default()
        }
    }

    fn reserved(id: &str, role: &str) -> LedgerRecordV1 {
        let mut record = worker_record(id, role, "2026-01-01T00:00:00Z");
        record.set_state(ExecutionStatus::Planned);
        record
    }

    fn closed_by_recovery(f: &Fixture) -> Vec<String> {
        let closed = f.ledger.recover_abandoned(crate::clock::now()).unwrap();
        closed.into_iter().map(|r| r.record_id).collect()
    }

    fn process(name: &str, started: u64) -> String {
        let pid = std::process::id();
        format!("{name}_pid = {pid}, {name}_started = {started}")
    }

    fn live(name: &str) -> String {
        process(name, crate::procid::start_time(std::process::id()).unwrap())
    }

    fn dead(name: &str) -> String {
        process(name, 1)
    }

    #[test]
    fn recovery_keeps_an_old_reserved_record_while_its_supervisor_is_alive() {
        let f = fixture();
        add_records(&f, [reserved("r1", "opus-1")].into_iter());
        add_worker(&f, worker("opus-1", None), &live("supervisor"));

        assert_eq!(closed_by_recovery(&f), [""; 0]);
        let stored = f.ledger.read_stored().unwrap();
        assert_eq!(stored[0].execution_status(), ExecutionStatus::Planned);
    }

    #[test]
    fn recovery_keeps_the_record_of_a_live_agent_whose_supervisor_was_not_recorded() {
        let f = fixture();
        add_records(&f, [reserved("r1", "opus-1")].into_iter());
        add_worker(&f, worker("opus-1", None), &live("agent"));

        assert_eq!(closed_by_recovery(&f), [""; 0]);
    }

    #[test]
    fn recovery_closes_the_record_of_a_dead_supervisor_also_when_its_agent_still_runs() {
        let f = fixture();
        add_records(&f, [reserved("r1", "opus-1")].into_iter());
        let set = format!("{}, {}", dead("supervisor"), live("agent"));
        add_worker(&f, worker("opus-1", None), &set);

        assert_eq!(closed_by_recovery(&f), ["r1"]);
    }

    #[test]
    fn a_live_worker_of_another_role_or_workspace_does_not_keep_a_reserved_record() {
        let f = fixture();
        add_records(&f, [reserved("r1", "opus-1")].into_iter());
        add_worker(&f, worker("opus-2", None), &live("supervisor"));
        let elsewhere = format!("workspace_id = 'w2', {}", live("supervisor"));
        add_worker(&f, worker("opus-1", None), &elsewhere);

        assert_eq!(closed_by_recovery(&f), ["r1"]);
    }

    #[test]
    fn the_workers_of_a_project_do_not_each_scan_its_records() {
        const RECORDS: usize = 300;
        let f = fixture();
        add_records(
            &f,
            (0..RECORDS).map(|i| worker_record(&format!("r{i}"), &format!("opus-{i}"), "")),
        );
        add_worker(&f, worker("opus-0", Some("r0")), "status = 'working'");
        Store::open(&f.db)
            .unwrap()
            .immediate(|tx| {
                let run = runs::of_project(tx, &f.project)?.remove(0);
                for i in 1..RECORDS {
                    let role = format!("opus-{i}");
                    let new = match i % 3 {
                        0 => worker(&role, Some(&format!("r{i}"))),
                        1 => worker(&role, None),
                        _ => worker("no-record", None),
                    };
                    let new = NewWorker {
                        run_id: run.run_id.clone(),
                        workspace_id: Some("w1".into()),
                        ..new
                    };
                    workers::insert(tx, &new)?;
                }
                Ok(())
            })
            .unwrap();

        RECORD_VISITS.with(|count| count.set(0));
        let sessions = f.ledger.read().unwrap().len();
        let visits = RECORD_VISITS.with(std::cell::Cell::get);

        assert_eq!(sessions, RECORDS + RECORDS / 3);
        assert!(
            visits <= 4 * RECORDS,
            "{visits} record visits for {RECORDS} workers and {RECORDS} records"
        );
    }

    #[test]
    fn unlinked_workers_take_the_free_records_of_their_seat_from_the_latest_down() {
        let f = fixture();
        add_records(
            &f,
            [
                worker_record("middle", "opus-1", "2026-01-02T00:00:00Z"),
                worker_record("latest", "opus-1", "2026-01-03T00:00:00Z"),
                worker_record("latest-tie", "opus-1", "2026-01-03T00:00:00Z"),
                worker_record("oldest", "opus-1", "2026-01-01T00:00:00Z"),
                worker_record("linked", "opus-1", "2026-01-04T00:00:00Z"),
                worker_record("other-role", "opus-2", "2026-01-05T00:00:00Z"),
            ]
            .into_iter(),
        );
        for (day, record) in [(1, Some("linked")), (2, None), (3, None), (4, None)] {
            add_worker(
                &f,
                worker("opus-1", record),
                &format!("status = 'working', session_id = 's-{day}', spawned_at = '2026-01-0{day}T00:00:00Z'"),
            );
        }
        let sessions: Vec<(String, Option<String>)> = f
            .ledger
            .read()
            .unwrap()
            .into_iter()
            .map(|r| (r.record_id, r.session_id))
            .collect();
        let expected = [
            ("middle", Some("s-2")),
            ("latest", Some("s-3")),
            ("latest-tie", Some("s-4")),
            ("oldest", None),
            ("linked", Some("s-1")),
            ("other-role", None),
        ]
        .map(|(id, session)| (id.to_string(), session.map(str::to_string)));
        assert_eq!(sessions, expected);
    }

    #[test]
    fn trf_44_without_the_ledger_file_records_read_as_written() {
        let f = fixture();
        add_record(&f, "r1", "opus-1", "Run horch ledger claim.");
        assert!(!f.db.exists());
        let read = f.ledger.read().unwrap();
        let raw = f.ledger.read_file().unwrap();
        assert_eq!(
            ExecutionStore::render_json(&read).unwrap(),
            ExecutionStore::render_json(&raw).unwrap()
        );
        assert!(!f.db.exists(), "a read must not create the task ledger");
    }

    #[test]
    fn trf_44_a_linked_worker_shows_its_claimed_task() {
        let f = fixture();
        add_record(&f, "r1", "opus-1", "Run horch ledger claim.");
        add_worker(
            &f,
            worker("opus-1", Some("r1")),
            "status = 'working', task_id = ?2, session_id = 's-1'",
        );
        let records = f.ledger.read().unwrap();
        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(records[0].task, "T-1: Fix the parser");
        assert_eq!(records[0].session_id.as_deref(), Some("s-1"));
        assert!(records[0].execution_status().is_live());
        let text = ExecutionStore::render_text(&records);
        assert!(text.contains("task: T-1: Fix the parser"), "{text}");
        assert_eq!(
            f.ledger.read_file().unwrap()[0].task,
            "Run horch ledger claim."
        );
    }

    #[test]
    fn a_linked_worker_has_the_run_of_its_worker_row() {
        let f = fixture();
        add_record(&f, "r1", "opus-1", "Run horch ledger claim.");
        add_record(&f, "r2", "opus-2", "no run");
        add_worker(&f, worker("opus-1", Some("r1")), "status = 'working'");
        assert_eq!(f.ledger.get("r1").unwrap().run.as_deref(), Some("r1"));
        assert_eq!(f.ledger.get("r2").unwrap().run, None);
    }

    #[test]
    fn a_worker_row_without_a_record_has_its_run() {
        let f = fixture();
        let id = add_worker(&f, worker("opus-1", None), "status = 'working'");
        assert_eq!(f.ledger.get(&id).unwrap().run.as_deref(), Some("r1"));
    }

    #[test]
    fn trf_44_an_ended_worker_row_ends_its_record_with_its_summary() {
        let f = fixture();
        add_record(&f, "r1", "opus-1", "Run horch ledger claim.");
        add_worker(
            &f,
            worker("opus-1", Some("r1")),
            "status = 'done', task_id = ?2, summary = 'fixed it', ended_at = '2099-01-01T00:00:00Z'",
        );
        let r = f.ledger.get("r1").unwrap();
        assert_eq!(r.status, "done");
        assert_eq!(r.finished_at.as_deref(), Some("2099-01-01T00:00:00Z"));
        assert!(r
            .history
            .iter()
            .any(|h| h.event == "done" && h.text == "fixed it"));
    }

    #[test]
    fn the_end_of_a_worker_row_does_not_record_that_its_done_was_reported() {
        let f = fixture();
        add_record(&f, "r1", "opus-1", "Run horch ledger claim.");
        add_worker(
            &f,
            worker("opus-1", Some("r1")),
            "status = 'done', task_id = ?2, summary = 'fixed it', ended_at = '2099-01-01T00:00:00Z'",
        );
        assert!(!f.ledger.finish_recorded("r1").unwrap());
        f.ledger.finish("r1", "fixed it").unwrap();
        assert!(f.ledger.finish_recorded("r1").unwrap());
    }

    #[test]
    fn trf_44_a_worker_row_without_a_record_is_a_session() {
        let f = fixture();
        let id = add_worker(
            &f,
            NewWorker {
                harness: Some("codex".into()),
                model: Some("gpt".into()),
                ..worker("codex-1", None)
            },
            "status = 'working', task_id = ?2",
        );
        let records = f.ledger.read().unwrap();
        assert_eq!(records.len(), 1, "{records:?}");
        let r = &records[0];
        assert_eq!(r.record_id, id);
        assert_eq!((r.tier.as_str(), r.role.as_str()), ("opus", "codex-1"));
        assert_eq!((r.agent.as_str(), r.model.as_str()), ("codex", "gpt"));
        assert_eq!(r.task, "T-1: Fix the parser");
        assert!(r.execution_status().is_live());
        assert_eq!(
            f.ledger
                .live_for_role("codex-1", Some("w1"))
                .unwrap()
                .unwrap()
                .record_id,
            id
        );
    }

    #[test]
    fn trf_44_an_orchestrator_row_is_its_record_and_shows_its_harness() {
        let f = fixture();
        f.ledger
            .start(LedgerRecordV1 {
                record_id: "o1".into(),
                agent: "claude".into(),
                tier: "orchestrator".into(),
                model: "opus".into(),
                role: "orchestrator".into(),
                task: crate::execution::records::ORCHESTRATING_TASK.into(),
                kind: KIND_ORCHESTRATOR.into(),
                workspace_id: Some("w1".into()),
                ..LedgerRecordV1::default()
            })
            .unwrap();
        add_worker(
            &f,
            NewWorker {
                kind: Some(crate::taskledger::model::WorkerKind::Orchestrator),
                persona: "orchestrator".into(),
                ..worker("orchestrator", None)
            },
            "status = 'working'",
        );
        let records = f.ledger.read().unwrap();
        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(records[0].record_id, "o1");
        assert_eq!(records[0].agent, "claude");
    }

    #[test]
    fn trf_44_an_orchestrator_row_without_a_record_takes_a_harness() {
        let f = fixture();
        f.ledger
            .start(LedgerRecordV1 {
                record_id: "o-old".into(),
                agent: "codex".into(),
                role: "orchestrator".into(),
                kind: KIND_ORCHESTRATOR.into(),
                workspace_id: Some("w1".into()),
                ..LedgerRecordV1::default()
            })
            .unwrap();
        f.ledger.finish("o-old", "superseded").unwrap();
        let orchestrator = || NewWorker {
            kind: Some(crate::taskledger::model::WorkerKind::Orchestrator),
            persona: "orchestrator".into(),
            ..worker("orchestrator", None)
        };
        add_worker(
            &f,
            orchestrator(),
            "status = 'stopped', spawned_at = '2000-01-01T00:00:00Z'",
        );
        let newer = add_worker(
            &f,
            orchestrator(),
            "status = 'working', spawned_at = '2099-01-01T00:00:00Z'",
        );
        let records = f.ledger.read().unwrap();
        assert_eq!(records.len(), 2, "{records:?}");
        let synth = records.iter().find(|r| r.record_id == newer).unwrap();
        assert!(synth.is_orchestrator());
        assert_eq!(synth.agent, "codex");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start_orchestrator_record(ledger: &ExecutionStore) {
        ledger
            .start(LedgerRecordV1 {
                record_id: "rec-1".into(),
                session_id: Some("old-sid".into()),
                kind: KIND_ORCHESTRATOR.into(),
                role: "orchestrator".into(),
                ..Default::default()
            })
            .unwrap();
    }

    fn stored_orchestrator_json(db: &Path) -> String {
        Store::open(db)
            .unwrap()
            .conn()
            .query_row(
                "SELECT record_json FROM session_records WHERE record_id = 'rec-1'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn zero_run_orchestrator_worker_overlays_live_session_id() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("repo");
        let db = dir.path().join("ledger.sqlite3");
        let root = root_key(&project);
        let ledger = ExecutionStore::in_db(dir.path(), &db, &root).with_task_ledger(&db, &project);
        start_orchestrator_record(&ledger);
        let before = stored_orchestrator_json(&db);

        Store::open(&db).unwrap().conn().execute(
            "INSERT INTO workers
                (worker_id, kind, persona, role, host, status, project_root, legacy_record_id, session_id)
             VALUES ('o1', 'orchestrator', 'dev', 'orchestrator', 'h', 'working', ?1, 'rec-1', 'new-sid')",
            [&root],
        ).unwrap();

        let records = ledger.read().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].session_id.as_deref(), Some("new-sid"));
        assert_eq!(stored_orchestrator_json(&db), before);
        let stored: LedgerRecordV1 = serde_json::from_str(&before).unwrap();
        assert_eq!(stored.session_id.as_deref(), Some("old-sid"));
    }
}

#[cfg(test)]
mod trf_45_tests {
    use super::*;
    use crate::execution::legacy::Record;

    fn json_files(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.ends_with(".json"))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn add(ledger: &ExecutionStore, id: &str) {
        ledger
            .start(Record {
                record_id: id.into(),
                agent: "claude".into(),
                tier: "opus".into(),
                model: "opus".into(),
                role: "opus-1".into(),
                task: "t".into(),
                ..Default::default()
            })
            .unwrap();
    }

    #[test]
    fn trf_45_every_session_write_goes_to_the_table_and_no_json_file() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let ledger = ExecutionStore::in_db(&state, &state.join(STATE_DB), "/repo");
        let store = ledger.clone();
        add(&ledger, "r-1");
        store.set_skills("r-1", Vec::new()).unwrap();
        store.mark_starting("r-1", "w1:p2").unwrap();
        store.mark_running("r-1").unwrap();
        ledger.append("r-1", "note", "progress").unwrap();
        ledger.finish("r-1", "finished").unwrap();
        store.record_exit("r-1", Some(0)).unwrap();
        add(&ledger, "r-2");
        store
            .end_live(
                "r-2",
                ExecutionStatus::Failed {
                    failure: FailureKind::PaneVanished,
                },
            )
            .unwrap();
        store.recover_abandoned(crate::clock::now()).unwrap();

        assert_eq!(json_files(&state), Vec::<String>::new());
        let records = store.read().unwrap();
        assert_eq!(records.len(), 2);
        assert!(records[0].history.iter().any(|h| h.text == "finished"));
        assert_eq!(records[0].pane_id.as_deref(), Some("w1:p2"));
        let conn = crate::taskledger::Store::open(store.db()).unwrap();
        let rows: i64 = conn
            .conn()
            .query_row(
                "SELECT count(*) FROM session_records WHERE slug = '-repo' AND project_root = '/repo'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2);
    }

    fn store_with(ids: &[&str]) -> (tempfile::TempDir, ExecutionStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/repo");
        for id in ids {
            store
                .update(|records| {
                    records.push(LedgerRecordV1 {
                        record_id: (*id).into(),
                        ..LedgerRecordV1::default()
                    });
                    Ok(())
                })
                .unwrap();
        }
        crate::taskledger::Store::open(store.db())
            .unwrap()
            .conn()
            .execute_batch(
                "CREATE TABLE test_writes (op TEXT NOT NULL, record_id TEXT NOT NULL);
                 CREATE TRIGGER test_insert AFTER INSERT ON session_records
                   BEGIN INSERT INTO test_writes VALUES ('insert', NEW.record_id); END;
                 CREATE TRIGGER test_update AFTER UPDATE ON session_records
                   BEGIN INSERT INTO test_writes VALUES ('update', NEW.record_id); END;
                 CREATE TRIGGER test_delete AFTER DELETE ON session_records
                   BEGIN INSERT INTO test_writes VALUES ('delete', OLD.record_id); END;",
            )
            .unwrap();
        (tmp, store)
    }

    fn take_writes(store: &ExecutionStore) -> Vec<(String, String)> {
        let db = crate::taskledger::Store::open(store.db()).unwrap();
        let writes = db
            .conn()
            .prepare("SELECT op, record_id FROM test_writes ORDER BY rowid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        db.conn().execute("DELETE FROM test_writes", []).unwrap();
        writes
    }

    fn write(op: &str, id: &str) -> (String, String) {
        (op.to_string(), id.to_string())
    }

    fn stored_ids(store: &ExecutionStore) -> Vec<String> {
        store
            .read()
            .unwrap()
            .into_iter()
            .map(|r| r.record_id)
            .collect()
    }

    #[test]
    fn an_update_writes_only_the_records_it_changed() {
        let (_tmp, store) = store_with(&["r-1", "r-2", "r-3"]);

        store
            .update_key("r-2", |r| r.task = "changed".into())
            .unwrap();
        assert_eq!(take_writes(&store), vec![write("update", "r-2")]);

        store.update(|_| Ok(())).unwrap();
        assert_eq!(take_writes(&store), Vec::new());

        store
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "r-4".into(),
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();
        assert_eq!(take_writes(&store), vec![write("insert", "r-4")]);

        store
            .update(|rs| {
                rs.retain(|r| r.record_id != "r-1");
                Ok(())
            })
            .unwrap();
        assert_eq!(take_writes(&store), vec![write("delete", "r-1")]);
        assert_eq!(stored_ids(&store), ["r-2", "r-3", "r-4"]);
        assert_eq!(store.get("r-2").unwrap().task, "changed");
    }

    thread_local! {
        static LOCKED_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    pub(super) fn count_locked(conn: &rusqlite::Connection, rows: usize) {
        if !conn.is_autocommit() {
            LOCKED_ROWS.with(|count| count.set(count.get() + rows));
        }
    }

    fn locked_rows(work: impl FnOnce()) -> usize {
        LOCKED_ROWS.with(|count| count.set(0));
        work();
        LOCKED_ROWS.with(std::cell::Cell::get)
    }

    fn record(id: &str) -> LedgerRecordV1 {
        LedgerRecordV1 {
            record_id: id.into(),
            ..LedgerRecordV1::default()
        }
    }

    #[test]
    fn a_change_of_1_record_reads_no_other_record_under_the_write_lock() {
        let ids: Vec<String> = (0..30).map(|i| format!("r-{i}")).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (_tmp, store) = store_with(&ids);
        assert_eq!(locked_rows(|| store.append("r-7", "note", "x").unwrap()), 1);
        assert_eq!(locked_rows(|| store.start(record("new")).unwrap()), 0);
        assert_eq!(locked_rows(|| store.update(|_| Ok(())).unwrap()), 0);
        store.set_session("r-7", "s-7").unwrap();
        assert_eq!(locked_rows(|| store.append("s-7", "note", "y").unwrap()), 0);
        let texts: Vec<String> = store
            .get("r-7")
            .unwrap()
            .history
            .into_iter()
            .map(|h| h.text)
            .collect();
        assert_eq!(texts, ["x", "y"]);
        assert_eq!(store.read().unwrap().len(), 31);
    }

    #[test]
    fn a_commit_between_the_snapshot_and_the_write_lock_is_not_lost() {
        let (_tmp, store) = store_with(&["r-1", "r-2", "r-3"]);
        let mut db = store.open_db().unwrap();
        let snapshot = Snapshot::read(db.conn(), &store.slug).unwrap();

        store.append("r-2", "note", "in between").unwrap();
        store.start(record("r-4")).unwrap();
        store
            .update(|rs| {
                rs.retain(|r| r.record_id != "r-1");
                Ok(())
            })
            .unwrap();

        let fresh = db
            .immediate(|tx| snapshot.refresh(tx, &store.slug))
            .unwrap();
        let ids: Vec<&str> = fresh.stored.iter().map(StoredRow::record_id).collect();
        assert_eq!(ids, ["r-2", "r-3", "r-4"]);
        assert_eq!(fresh.records[0].history[0].text, "in between");
    }

    #[test]
    fn writers_of_different_records_at_the_same_time_lose_no_change() {
        const NOTES: usize = 25;
        let (_tmp, store) = store_with(&["r-1", "r-2", "r-3"]);
        let start = std::sync::Barrier::new(3);
        std::thread::scope(|s| {
            for id in ["r-1", "r-2"] {
                let (store, start) = (&store, &start);
                s.spawn(move || {
                    start.wait();
                    for i in 0..NOTES {
                        store.append(id, "note", &format!("{id} {i}")).unwrap();
                    }
                });
            }
            start.wait();
            for i in 0..NOTES {
                store
                    .update(|rs| {
                        let r = rs.iter_mut().find(|r| r.record_id == "r-3").unwrap();
                        push_event(r, "", "note", &format!("r-3 {i}"));
                        Ok(())
                    })
                    .unwrap();
            }
        });
        for r in store.read().unwrap() {
            let texts: Vec<String> = r.history.into_iter().map(|h| h.text).collect();
            let expected: Vec<String> =
                (0..NOTES).map(|i| format!("{} {i}", r.record_id)).collect();
            assert_eq!(texts, expected);
        }
    }

    #[test]
    fn an_update_that_reorders_the_records_keeps_the_new_order() {
        let (_tmp, store) = store_with(&["r-1", "r-2", "r-3"]);
        store
            .update(|rs| {
                rs.reverse();
                Ok(())
            })
            .unwrap();
        assert_eq!(stored_ids(&store), ["r-3", "r-2", "r-1"]);
    }

    #[test]
    fn trf_45_an_old_json_ledger_is_read_and_never_written() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/repo");
        let old = LedgerRecordV1 {
            record_id: "old-1".into(),
            role: "opus-1".into(),
            status: STATUS_WORKING.into(),
            ..LedgerRecordV1::default()
        };
        let text = ExecutionStore::render_json(&[old]).unwrap();
        std::fs::write(store.path(), &text).unwrap();
        assert!(!store.db().exists());
        assert_eq!(store.read().unwrap()[0].record_id, "old-1");
        assert!(!store.db().exists(), "a read creates no file");

        assert!(store.mark_running("old-1").is_err());
        add(&store, "r-1");
        let stored = store.read_stored().unwrap();
        assert_eq!(stored.len(), 1, "no write takes an old record");
        assert_eq!(std::fs::read_to_string(store.path()).unwrap(), text);
        assert_eq!(store.read().unwrap().len(), 2);

        let refused = store.old_file_refusal("old-1").unwrap().unwrap();
        assert!(
            refused.to_string().contains("horch ledger import"),
            "{refused}"
        );
        assert!(store.old_file_refusal("r-1").unwrap().is_none());
        assert!(store.old_file_refusal("nope").unwrap().is_none());
    }

    #[test]
    fn a_ledger_that_horch_cannot_read_is_an_error_and_not_an_empty_list() {
        let (_tmp, store) = store_with(&["r-1"]);
        std::fs::write(store.db(), "not a database, and long enough to be read").unwrap();
        let refused = format!("{:#}", store.read().unwrap_err());
        assert!(
            refused.contains("reading the session records in"),
            "{refused}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn session_records_in_a_closed_folder_are_read() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, store) = store_with(&["r-1"]);
        let folder = store.db().parent().unwrap();
        let mode = |mode| std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode));
        mode(0o500).unwrap();
        let read = store.read();
        mode(0o700).unwrap();
        assert_eq!(read.unwrap().len(), 1);
    }

    #[test]
    fn trf_45_a_session_record_names_its_worker_row() {
        use crate::taskledger::runs::{self, NewRun};
        use crate::taskledger::workers::{self, NewWorker};
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        let mut ledger = crate::taskledger::Store::open(&db).unwrap();
        let wid = ledger
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )?;
                workers::insert(
                    tx,
                    &workers::NewWorker {
                        run_id: run.run_id,
                        persona: "opus".into(),
                        legacy_record_id: Some("r-1".into()),
                        ..NewWorker::default()
                    },
                )
            })
            .unwrap();
        let store = ExecutionStore::in_db(tmp.path(), &db, "/repo");
        store
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "r-1".into(),
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();
        let linked: Option<String> = ledger
            .conn()
            .query_row(
                "SELECT worker_id FROM session_records WHERE record_id = 'r-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(linked, Some(wid));
    }

    #[test]
    fn trf_45_session_db_is_the_task_ledger_unless_the_state_dir_moved() {
        use crate::runtime::MapEnv;
        let home = Path::new("/home/u");
        let at = |env: MapEnv| Paths::from_env(&env.with("HOME", "/home/u"));
        let default = at(MapEnv::new("/"));
        assert_eq!(session_db(&default), home.join(".horch/ledger.sqlite3"));
        let named = at(MapEnv::new("/").with("HORCH_STATE_DIR", "/home/u/.local/state/horch"));
        assert_eq!(session_db(&named), home.join(".horch/ledger.sqlite3"));
        let scratch = at(MapEnv::new("/").with("HORCH_LEDGER_DB", "/tmp/l.sqlite3"));
        assert_eq!(session_db(&scratch), Path::new("/tmp/l.sqlite3"));
        let moved = at(MapEnv::new("/")
            .with("HORCH_STATE_DIR", "/tmp/s")
            .with("HORCH_LEDGER_DB", "/tmp/l.sqlite3"));
        assert_eq!(session_db(&moved), Path::new("/tmp/s/ledger.sqlite3"));
    }

    #[test]
    fn hcb_03_a_record_without_backend_reads_as_herdr() {
        let raw = r#"{
  "record_id": "r-herdr",
  "session_id": "s-1",
  "agent": "claude",
  "tier": "sonnet",
  "model": "sonnet",
  "role": "sonnet-1",
  "status": "working",
  "task": "t",
  "history": [],
  "created_at": "2026-11-19T00:00:00Z",
  "updated_at": "2026-11-19T00:00:00Z",
  "workspace_id": "w1",
  "pane_id": "w1:p1"
}"#;
        let record: LedgerRecordV1 = serde_json::from_str(raw).unwrap();
        assert_eq!(record.backend, crate::runtime::Backend::Herdr);
        let exec = to_execution(&record).unwrap();
        assert_eq!(exec.backend, crate::runtime::Backend::Herdr);
    }

    #[test]
    fn hcb_03_a_herdr_record_keeps_its_bytes() {
        let raw = r#"[
  {
    "record_id": "r-herdr",
    "session_id": "s-1",
    "agent": "claude",
    "tier": "sonnet",
    "model": "sonnet",
    "role": "sonnet-1",
    "status": "working",
    "task": "t",
    "history": [],
    "created_at": "2026-11-19T00:00:00Z",
    "updated_at": "2026-11-19T00:00:00Z",
    "workspace_id": "w1",
    "pane_id": "w1:p1"
  }
]"#;
        let records: Vec<LedgerRecordV1> = serde_json::from_str(raw).unwrap();
        let exec = to_execution(&records[0]).unwrap();
        let round_tripped = from_execution(&exec);
        let rendered = ExecutionStore::render_json(&[round_tripped]).unwrap();
        assert_eq!(rendered, raw);
        assert!(!rendered.contains("backend"));

        let mut hc_exec = exec;
        hc_exec.backend = crate::runtime::Backend::Hc;
        let hc_record = from_execution(&hc_exec);
        let hc_json = serde_json::to_value(&hc_record).unwrap();
        assert_eq!(hc_json["backend"], "hc");
        let back: LedgerRecordV1 = serde_json::from_value(hc_json).unwrap();
        assert_eq!(
            to_execution(&back).unwrap().backend,
            crate::runtime::Backend::Hc
        );
    }

    #[test]
    fn hcb_03_backend_of_workspace_finds_the_owner() {
        use crate::taskledger::runs::{self, NewRun};
        use crate::taskledger::workers::{self, NewWorker};
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("ledger.sqlite3");
        let mut ledger = crate::taskledger::Store::open(&db).unwrap();
        ledger
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("sp-row".into()),
                        ..Default::default()
                    },
                )?;
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "opus".into(),
                        workspace_id: Some("sp-row".into()),
                        pane_id: Some("t3".into()),
                        backend: crate::runtime::Backend::Hc,
                        ..NewWorker::default()
                    },
                )
            })
            .unwrap();

        let store = ExecutionStore::in_db(tmp.path(), &db, "/repo")
            .with_task_ledger(&db, Path::new("/repo"));
        store
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "r-herdr".into(),
                    role: "sonnet-1".into(),
                    status: STATUS_WORKING.into(),
                    workspace_id: Some("ws-herdr".into()),
                    backend: crate::runtime::Backend::Herdr,
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();
        store
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "r-hc".into(),
                    role: "sonnet-2".into(),
                    status: STATUS_WORKING.into(),
                    workspace_id: Some("sp-rec".into()),
                    backend: crate::runtime::Backend::Hc,
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();

        assert_eq!(
            store.backend_of_workspace("ws-herdr").unwrap(),
            Some(crate::runtime::Backend::Herdr)
        );
        assert_eq!(
            store.backend_of_workspace("sp-rec").unwrap(),
            Some(crate::runtime::Backend::Hc)
        );
        assert_eq!(
            store.backend_of_workspace("sp-row").unwrap(),
            Some(crate::runtime::Backend::Hc)
        );
        assert_eq!(store.backend_of_workspace("unknown").unwrap(), None);
    }

    fn planned(id: &str, spawner: Option<(u32, u64)>, updated: DateTime<Utc>) -> LedgerRecordV1 {
        let mut r = LedgerRecordV1 {
            record_id: id.into(),
            role: id.into(),
            updated_at: crate::clock::stamp(updated),
            spawner_pid: spawner.map(|s| s.0),
            spawner_started: spawner.map(|s| s.1),
            ..LedgerRecordV1::default()
        };
        r.set_state(ExecutionStatus::Planned);
        r
    }

    fn live_spawner() -> (u32, u64) {
        let pid = std::process::id();
        (pid, crate::procid::start_time(pid).unwrap())
    }

    fn dead_spawner() -> (u32, u64) {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        (pid, 1)
    }

    fn recover(records: Vec<LedgerRecordV1>) -> (Vec<String>, Vec<ExecutionStatus>) {
        let tmp = tempfile::tempdir().unwrap();
        let store = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/repo");
        for r in records {
            store
                .update(|records| {
                    records.push(r);
                    Ok(())
                })
                .unwrap();
        }
        let closed = store.recover_abandoned(crate::clock::now()).unwrap();
        let ids = closed.iter().map(|r| r.record_id.clone()).collect();
        let states = store
            .read()
            .unwrap()
            .iter()
            .map(|r| r.execution_status())
            .collect();
        (ids, states)
    }

    #[test]
    fn recovery_takes_no_write_lock_for_a_record_that_only_an_old_file_has() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ExecutionStore::in_db(tmp.path(), &tmp.path().join(STATE_DB), "/repo");
        store.update(|_| Ok(())).unwrap();
        let old = planned("p-old", None, crate::clock::now() - ABANDONED_AFTER * 12);
        let json = ExecutionStore::render_json(&[old]).unwrap();
        std::fs::write(store.path(), json).unwrap();
        let writer = rusqlite::Connection::open(store.db()).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let store = ExecutionStore {
            ledger_wait: Some(std::time::Duration::from_millis(50)),
            ..store
        };

        let closed = store.recover_abandoned(crate::clock::now()).unwrap();

        assert!(closed.is_empty(), "{closed:?}");
    }

    #[test]
    fn a_planned_record_of_a_live_spawner_is_kept_after_the_fixed_limit() {
        let old = crate::clock::now() - ABANDONED_AFTER * 12;
        let (closed, states) = recover(vec![planned("p-live", Some(live_spawner()), old)]);
        assert!(closed.is_empty(), "{closed:?}");
        assert_eq!(states, vec![ExecutionStatus::Planned]);
    }

    #[test]
    fn a_planned_record_of_a_dead_spawner_closes_at_once() {
        let (closed, states) = recover(vec![planned(
            "p-dead",
            Some(dead_spawner()),
            crate::clock::now(),
        )]);
        assert_eq!(closed, vec!["p-dead".to_string()]);
        assert!(matches!(states[0], ExecutionStatus::LaunchFailed { .. }));
    }

    #[test]
    fn a_planned_record_without_a_spawner_keeps_the_fixed_limit() {
        let now = crate::clock::now();
        let (closed, _) = recover(vec![
            planned("p-old", None, now - ABANDONED_AFTER * 2),
            planned("p-new", None, now),
        ]);
        assert_eq!(closed, vec!["p-old".to_string()]);
    }
}
