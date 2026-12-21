use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{params, Connection};

use super::evidence::{self, NewRunFile};
use super::model::{RunFileKind, WorkerKind};
use super::workers::Worker;

pub fn archive_final(conn: &Connection, worker: &Worker, source: &Path) -> Result<PathBuf> {
    archive(conn, worker, "handoff.md", source)
}

pub fn archive_compaction(
    conn: &Connection,
    worker: &Worker,
    number: i64,
    source: &Path,
) -> Result<PathBuf> {
    if worker.kind != WorkerKind::Orchestrator.as_str() {
        return archive(
            conn,
            worker,
            &format!("compact-{number}-handoff.md"),
            source,
        );
    }
    let copy = archive_final(conn, worker, source)?;
    conn.execute(
        "UPDATE workers SET handoff_path = ?2 WHERE worker_id = ?1",
        params![worker.worker_id, copy.to_string_lossy()],
    )?;
    Ok(copy)
}

fn archive(conn: &Connection, worker: &Worker, suffix: &str, source: &Path) -> Result<PathBuf> {
    let run_id = worker
        .run_id
        .as_deref()
        .with_context(|| format!("worker {} has no run", worker.label()))?;
    let folder = worker
        .task_id
        .clone()
        .unwrap_or_else(|| format!("run-{run_id}"));
    let relative = Path::new(&folder).join(format!("{}-{suffix}", worker.worker_id));
    let copy = evidence::archive_file(&evidence::root_of(conn)?, &relative, source)
        .with_context(|| format!("archiving the handoff {}", source.display()))?;
    conn.execute(
        "DELETE FROM run_files WHERE evidence_path = ?1",
        [copy.path.to_string_lossy()],
    )?;
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id,
            task_id: worker.task_id.as_deref(),
            worker_id: Some(&worker.worker_id),
            kind: RunFileKind::Handoff,
            original_path: source,
            evidence_path: Some(&copy.path),
            sha256: &copy.sha256,
        },
    )?;
    Ok(copy.path)
}
