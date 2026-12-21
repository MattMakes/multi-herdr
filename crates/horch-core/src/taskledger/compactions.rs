use std::path::Path;

use anyhow::Result;
use rusqlite::{params, Connection};

use super::handoffs;
use super::model::{Actor, CompactionOutcome, EventKind, ProgressSource};
use super::sql_words;
use super::store::optional;
use super::util::{self, About};
use super::workers::{self, Worker};
use crate::compaction::policy;

const OPEN: &[CompactionOutcome] = &[CompactionOutcome::Requested, CompactionOutcome::Ready];

#[derive(Debug, Clone, Copy)]
pub struct Finished<'a> {
    pub tokens_before: Option<u64>,
    pub tokens_after: Option<u64>,
    pub threshold: u64,
    pub handoff: &'a Path,
}

pub fn worker_of_session(
    conn: &Connection,
    record_id: &str,
    role: &str,
    workspace: &str,
) -> Result<Option<Worker>> {
    let id: Option<String> = optional(conn.query_row(
        &format!(
            "SELECT worker_id FROM workers
              WHERE status IN ({live}) AND run_id IS NOT NULL
                AND (legacy_record_id = ?1 OR (role = ?2 AND workspace_id = ?3))
              ORDER BY legacy_record_id = ?1 DESC, rowid DESC LIMIT 1",
            live = sql_words::list(sql_words::WORKERS_LIVE)
        ),
        params![record_id, role, workspace],
        |r| r.get(0),
    ))?;
    id.map(|id| workers::get(conn, &id)).transpose()
}

pub fn requested(
    conn: &Connection,
    worker: &Worker,
    tokens: Option<u64>,
    threshold: u64,
) -> Result<()> {
    let Some(cycle) = Cycle::open(conn, worker, CompactionOutcome::Requested)? else {
        return Ok(());
    };
    conn.execute(
        "UPDATE compactions SET requested_at = COALESCE(requested_at, ?2), tokens_before = ?3,
            threshold = ?4
          WHERE compaction_id = ?1",
        params![cycle.id, util::now(), tokens, threshold],
    )?;
    let tokens = tokens.map_or_else(|| "unknown".into(), |n| n.to_string());
    cycle.event(
        Actor::Orchestrator,
        &format!("requested: tokens {tokens}, threshold {threshold}."),
    )
}

pub fn ready(conn: &Connection, worker: &Worker, handoff: &Path) -> Result<()> {
    let Some(cycle) = Cycle::open(conn, worker, CompactionOutcome::Ready)? else {
        return Ok(());
    };
    conn.execute(
        "UPDATE compactions SET ready_at = COALESCE(ready_at, ?2), outcome = ?3
          WHERE compaction_id = ?1",
        params![cycle.id, util::now(), CompactionOutcome::Ready.as_str()],
    )?;
    let archived = cycle.archive(handoff)?;
    cycle.event(Actor::Worker, &format!("ready. {archived}"))
}

pub fn completed(conn: &Connection, worker: &Worker, end: &Finished<'_>) -> Result<()> {
    let Some(cycle) = Cycle::open(conn, worker, CompactionOutcome::Completed)? else {
        return Ok(());
    };
    conn.execute(
        "UPDATE compactions SET completed_at = ?2, outcome = ?3,
            tokens_before = COALESCE(?4, tokens_before), tokens_after = ?5, threshold = ?6
          WHERE compaction_id = ?1",
        params![
            cycle.id,
            util::now(),
            CompactionOutcome::Completed.as_str(),
            end.tokens_before,
            end.tokens_after,
            end.threshold
        ],
    )?;
    let archived = cycle.archive(end.handoff)?;
    let text = policy::compacted_text(
        end.tokens_before,
        end.tokens_after,
        &end.handoff.to_string_lossy(),
    );
    workers::progress(
        conn,
        &worker.worker_id,
        ProgressSource::Transcript,
        EventKind::Progress,
        &format!("compaction completed: {text}. {archived}"),
    )
}

pub fn failed(
    conn: &Connection,
    worker: &Worker,
    tokens_before: Option<u64>,
    reason: &str,
) -> Result<()> {
    let Some(cycle) = Cycle::open(conn, worker, CompactionOutcome::Failed)? else {
        return Ok(());
    };
    conn.execute(
        "UPDATE compactions SET outcome = ?2, note = ?3,
            tokens_before = COALESCE(?4, tokens_before)
          WHERE compaction_id = ?1",
        params![
            cycle.id,
            CompactionOutcome::Failed.as_str(),
            reason,
            tokens_before
        ],
    )?;
    cycle.event(Actor::Horch, &format!("failed: {reason}"))
}

pub fn refused(conn: &Connection, worker: &Worker, reason: &str) -> Result<()> {
    let Some(cycle) = Cycle::insert(conn, worker, CompactionOutcome::Refused)? else {
        return Ok(());
    };
    conn.execute(
        "UPDATE compactions SET note = ?2 WHERE compaction_id = ?1",
        params![cycle.id, reason],
    )?;
    cycle.event(Actor::Horch, &format!("refused: {reason}"))
}

struct Cycle<'a> {
    conn: &'a Connection,
    worker: &'a Worker,
    id: i64,
    number: i64,
}

impl<'a> Cycle<'a> {
    fn open(
        conn: &'a Connection,
        worker: &'a Worker,
        first_outcome: CompactionOutcome,
    ) -> Result<Option<Cycle<'a>>> {
        let id: Option<i64> = optional(conn.query_row(
            &format!(
                "SELECT compaction_id FROM compactions WHERE worker_id = ?1 AND outcome IN ({open})
                  ORDER BY compaction_id DESC LIMIT 1",
                open = sql_words::list(OPEN)
            ),
            [&worker.worker_id],
            |r| r.get(0),
        ))?;
        match id {
            Some(id) => Cycle::numbered(conn, worker, id).map(Some),
            None => Cycle::insert(conn, worker, first_outcome),
        }
    }

    fn insert(
        conn: &'a Connection,
        worker: &'a Worker,
        outcome: CompactionOutcome,
    ) -> Result<Option<Cycle<'a>>> {
        let Some(run_id) = &worker.run_id else {
            return Ok(None);
        };
        conn.execute(
            "INSERT INTO compactions (run_id, task_id, worker_id, role, outcome)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                run_id,
                worker.task_id,
                worker.worker_id,
                worker.role,
                outcome.as_str()
            ],
        )?;
        Cycle::numbered(conn, worker, conn.last_insert_rowid()).map(Some)
    }

    fn numbered(conn: &'a Connection, worker: &'a Worker, id: i64) -> Result<Cycle<'a>> {
        let number = conn.query_row(
            "SELECT COUNT(*) FROM compactions WHERE worker_id = ?1 AND compaction_id <= ?2",
            params![worker.worker_id, id],
            |r| r.get(0),
        )?;
        Ok(Cycle {
            conn,
            worker,
            id,
            number,
        })
    }

    fn archive(&self, handoff: &Path) -> Result<String> {
        match handoffs::archive_compaction(self.conn, self.worker, self.number, handoff) {
            Ok(copy) => {
                let copy = copy.to_string_lossy();
                self.conn.execute(
                    "UPDATE compactions SET handoff_evidence_path = ?2 WHERE compaction_id = ?1",
                    params![self.id, copy],
                )?;
                Ok(format!("Handoff: {copy}"))
            }
            Err(e) => {
                let note = format!("The handoff is not archived: {e:#}");
                self.conn.execute(
                    "UPDATE compactions SET note = ?2 WHERE compaction_id = ?1",
                    params![self.id, note],
                )?;
                Ok(note)
            }
        }
    }

    fn event(&self, actor: Actor, what: &str) -> Result<()> {
        util::event(
            self.conn,
            &About {
                run: self.worker.run_id.as_deref(),
                task: self.worker.task_id.as_deref(),
                worker: Some(&self.worker.worker_id),
            },
            actor,
            EventKind::Note,
            &format!(
                "Compaction {} of {} {what}",
                self.number,
                self.worker.label()
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::WorkerKind;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::workers::NewWorker;
    use crate::taskledger::Store;

    struct World {
        dir: tempfile::TempDir,
        store: Store,
        run_id: String,
    }

    #[derive(Debug)]
    struct CompactionRow {
        outcome: String,
        was_requested: bool,
        was_ready: bool,
        tokens_after: Option<u64>,
        handoff_copy: Option<String>,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let new = NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let run_id = runs::create(store.conn(), dir.path(), &new).unwrap().run_id;
            World { dir, store, run_id }
        }

        fn worker(&self, kind: WorkerKind, role: &str) -> Worker {
            let new = NewWorker {
                run_id: self.run_id.clone(),
                kind: Some(kind),
                persona: "dev".into(),
                role: Some(role.into()),
                workspace_id: Some("w1".into()),
                legacy_record_id: Some(format!("record-{role}")),
                ..Default::default()
            };
            let id = workers::insert(self.store.conn(), &new).unwrap();
            workers::get(self.store.conn(), &id).unwrap()
        }

        fn handoff(&self, text: &str) -> std::path::PathBuf {
            let path = self.dir.path().join("whats-next.md");
            std::fs::write(&path, text).unwrap();
            path
        }

        fn complete(&self, worker: &Worker, handoff: &Path) {
            let end = Finished {
                tokens_before: Some(300),
                tokens_after: Some(20),
                threshold: 250,
                handoff,
            };
            completed(self.store.conn(), worker, &end).unwrap();
        }

        fn rows(&self) -> Vec<CompactionRow> {
            let mut rows = self
                .store
                .conn()
                .prepare(
                    "SELECT outcome, requested_at IS NOT NULL, ready_at IS NOT NULL, tokens_after,
                        handoff_evidence_path FROM compactions ORDER BY compaction_id",
                )
                .unwrap();
            let read = rows
                .query_map([], |r| {
                    Ok(CompactionRow {
                        outcome: r.get(0)?,
                        was_requested: r.get(1)?,
                        was_ready: r.get(2)?,
                        tokens_after: r.get(3)?,
                        handoff_copy: r.get(4)?,
                    })
                })
                .unwrap();
            read.collect::<rusqlite::Result<_>>().unwrap()
        }

        fn count(&self, sql: &str) -> i64 {
            self.store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
        }
    }

    #[test]
    fn a_request_a_handoff_and_a_completion_are_1_row_and_the_next_cycle_keeps_both_handoffs() {
        let w = World::new();
        let worker = w.worker(WorkerKind::Worker, "dev-1");
        for text in ["first", "second"] {
            let handoff = w.handoff(text);
            requested(w.store.conn(), &worker, Some(300), 250).unwrap();
            requested(w.store.conn(), &worker, Some(310), 250).unwrap();
            ready(w.store.conn(), &worker, &handoff).unwrap();
            w.complete(&worker, &handoff);
        }
        let rows = w.rows();
        assert_eq!(rows.len(), 2, "{rows:?}");
        for (row, text) in rows.iter().zip(["first", "second"]) {
            assert_eq!(
                (
                    row.outcome.as_str(),
                    row.was_requested,
                    row.was_ready,
                    row.tokens_after
                ),
                ("completed", true, true, Some(20))
            );
            let copy = row.handoff_copy.as_deref().unwrap();
            assert_eq!(std::fs::read_to_string(copy).unwrap(), text);
        }
        let files = "SELECT count(*) FROM run_files WHERE kind = 'handoff'";
        assert_eq!(w.count(files), 2, "1 run file for each compaction");
        let events = "SELECT count(*) FROM events WHERE text LIKE '%ompaction%'";
        assert_eq!(w.count(events), 8, "1 event for each call");
    }

    #[test]
    fn a_failure_ends_the_cycle_and_a_refusal_leaves_it_open() {
        let w = World::new();
        let worker = w.worker(WorkerKind::Worker, "dev-1");
        let conn = w.store.conn();
        requested(conn, &worker, None, 250).unwrap();
        refused(conn, &worker, "the handoff is missing").unwrap();
        failed(conn, &worker, Some(300), "step send: no pane").unwrap();
        requested(conn, &worker, None, 250).unwrap();
        let outcomes: Vec<String> = w.rows().into_iter().map(|r| r.outcome).collect();
        assert_eq!(outcomes, ["failed", "refused", "requested"]);
    }

    #[test]
    fn a_missing_handoff_does_not_lose_the_completion() {
        let w = World::new();
        let worker = w.worker(WorkerKind::Worker, "dev-1");
        w.complete(&worker, &w.dir.path().join("gone.md"));
        let rows = w.rows();
        assert_eq!(
            (rows[0].outcome.as_str(), &rows[0].handoff_copy),
            ("completed", &None)
        );
        let noted = "SELECT count(*) FROM compactions WHERE note LIKE '%not archived%gone.md%'";
        assert_eq!(w.count(noted), 1);
    }

    #[test]
    fn an_orchestrator_compaction_archives_into_the_run_folder_and_names_it_on_the_worker() {
        let w = World::new();
        let orchestrator = w.worker(WorkerKind::Orchestrator, "orchestrator");
        w.complete(&orchestrator, &w.handoff("plan"));
        let named = workers::get(w.store.conn(), &orchestrator.worker_id)
            .unwrap()
            .handoff_path
            .unwrap();
        let tail = format!("run-{}/{}-handoff.md", w.run_id, orchestrator.worker_id);
        assert!(Path::new(&named).ends_with(tail), "{named}");
        assert_eq!(std::fs::read_to_string(named).unwrap(), "plan");
    }

    #[test]
    fn a_session_finds_its_worker_by_record_before_role() {
        let w = World::new();
        let by_record = w.worker(WorkerKind::Worker, "dev-1");
        let by_role = w.worker(WorkerKind::Worker, "dev-2");
        let find = |record: &str, role: &str| {
            worker_of_session(w.store.conn(), record, role, "w1")
                .unwrap()
                .map(|found| found.worker_id)
        };
        assert_eq!(find("record-dev-1", "dev-2"), Some(by_record.worker_id));
        assert_eq!(find("unknown", "dev-2"), Some(by_role.worker_id));
        assert_eq!(find("unknown", "dev-3"), None);
    }
}
