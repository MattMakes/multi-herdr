use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};

use super::model::{
    AppliesWhen, Citation, CitationKind, LinkKind, MemoryContent, MemoryError, MemoryFilter,
    MemoryLink, MemoryRecallRecord, MemoryRecord, MemoryRevision, MemoryStatus, PrincipleOrigin,
    ProposalInput, RecheckReason, BOOK_SEED_MARKER,
};
use super::{default_path, schema, seed, validate};
use crate::clock::now_stamp;

const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

const MEMORY_COLUMNS: &str = "memory_id, status, project_key, languages_json, path_globs_json,
    task_kinds_json, applies_context, summary, body, causal_json, provenance_label,
    confirmed_runs, recheck_reason, recheck_at, ended_at, end_reason, proposed_run_id,
    proposed_task_id, proposed_by, created_at, updated_at";

pub struct MemoryStore {
    conn: Connection,
    path: PathBuf,
}

impl MemoryStore {
    pub fn open_in_state(state_root: &Path) -> Result<MemoryStore> {
        MemoryStore::open(&default_path(state_root))
    }

    pub fn open(path: &Path) -> Result<MemoryStore> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let mut conn = Connection::open(path)
            .with_context(|| format!("opening the memory store {}", path.display()))?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        let _: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .context("setting the memory store journal mode to WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        schema::migrate(&mut conn).context("migrating the memory store schema")?;
        let mut store = MemoryStore {
            conn,
            path: path.to_path_buf(),
        };
        store
            .immediate(|tx| seed::sync_seeds(tx, &now_stamp()))
            .context("loading the bundled seed principles")?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn immediate<T>(&mut self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .context("taking the memory store's write lock")?;
        let out = f(&tx)?;
        tx.commit().context("committing to the memory store")?;
        Ok(out)
    }

    pub fn set_session_enabled(
        &mut self,
        workspace_key: &str,
        project_key: &str,
        enabled: bool,
    ) -> Result<()> {
        self.immediate(|tx| {
            tx.execute(
                "INSERT INTO memory_sessions (workspace_key, project_key, memory_enabled, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (workspace_key) DO UPDATE SET project_key = excluded.project_key,
                     memory_enabled = excluded.memory_enabled, updated_at = excluded.updated_at",
                params![workspace_key, project_key, enabled, now_stamp()],
            )?;
            Ok(())
        })
    }

    pub fn session_enabled(&self, workspace_key: &str) -> Result<bool> {
        let enabled = self
            .conn
            .query_row(
                "SELECT memory_enabled FROM memory_sessions WHERE workspace_key = ?1",
                [workspace_key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(enabled.unwrap_or(false))
    }

    pub fn record_run_start(
        &mut self,
        run_id: &str,
        project_key: &str,
        enabled: bool,
    ) -> Result<()> {
        self.immediate(|tx| {
            tx.execute(
                "INSERT INTO memory_runs (run_id, project_key, memory_enabled, started_at)
                 VALUES (?1, ?2, ?3, ?4) ON CONFLICT (run_id) DO NOTHING",
                params![run_id, project_key, enabled, now_stamp()],
            )?;
            Ok(())
        })
    }

    pub fn set_run_memory_enabled(&mut self, run_id: &str, enabled: bool) -> Result<()> {
        self.update_run(
            run_id,
            "UPDATE memory_runs SET memory_enabled = ?2 WHERE run_id = ?1",
            enabled,
        )
    }

    pub fn record_run_close(&mut self, run_id: &str) -> Result<()> {
        self.update_run(
            run_id,
            "UPDATE memory_runs SET closed_at = coalesce(closed_at, ?2) WHERE run_id = ?1",
            now_stamp(),
        )
    }

    fn update_run(&mut self, run_id: &str, sql: &str, value: impl rusqlite::ToSql) -> Result<()> {
        self.immediate(|tx| {
            if tx.execute(sql, params![run_id, value])? == 0 {
                return Err(MemoryError::RunNotFound(run_id.to_string()).into());
            }
            Ok(())
        })
    }

    pub fn propose(&mut self, input: &ProposalInput, repo_root: &Path) -> Result<i64> {
        validate::proposal(input)?;
        let citations = with_digests(&input.citations, repo_root)?;
        self.immediate(|tx| {
            let id = insert_memory(tx, input, MemoryStatus::Proposed)?;
            for citation in &citations {
                insert_citation(tx, id, citation)?;
            }
            Ok(id)
        })
    }

    pub fn get(&self, memory_id: i64) -> Result<MemoryRecord> {
        let sql = format!("SELECT {MEMORY_COLUMNS} FROM memories WHERE memory_id = ?1");
        let record = self
            .conn
            .query_row(&sql, [memory_id], memory_row)
            .optional()?
            .ok_or(MemoryError::NotFound(memory_id))?;
        self.with_children(record.decode()?)
    }

    pub fn list(&self, filter: &MemoryFilter) -> Result<Vec<MemoryRecord>> {
        let sql = format!(
            "SELECT {MEMORY_COLUMNS} FROM memories
             WHERE (?1 IS NULL OR status = ?1) AND (?2 IS NULL OR project_key = ?2)
               AND (?3 IS NULL OR kind = ?3)
             ORDER BY memory_id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![
                filter.status.map(MemoryStatus::as_str),
                filter.project_key,
                filter.kind.map(|k| k.as_str()),
            ],
            memory_row,
        )?;
        let mut out = Vec::new();
        for row in rows {
            out.push(self.with_children(row?.decode()?)?);
        }
        Ok(out)
    }

    pub fn record_recall(
        &mut self,
        run_id: &str,
        task_id: &str,
        worker_id: &str,
        memory_id: i64,
    ) -> Result<MemoryRecallRecord> {
        self.immediate(|tx| {
            require_memory(tx, memory_id)?;
            require_run(tx, run_id)?;
            let recalled_at = now_stamp();
            tx.execute(
                "INSERT INTO memory_recalls (run_id, task_id, worker_id, memory_id, recalled_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![run_id, task_id, worker_id, memory_id, recalled_at],
            )?;
            Ok(MemoryRecallRecord {
                recall_id: tx.last_insert_rowid(),
                run_id: run_id.to_string(),
                task_id: task_id.to_string(),
                worker_id: worker_id.to_string(),
                memory_id,
                recalled_at,
                verdict: None,
                verdict_note: None,
                marked_at: None,
            })
        })
    }

    fn with_children(&self, mut record: MemoryRecord) -> Result<MemoryRecord> {
        record.citations = self.citations(record.memory_id)?;
        record.links = self.links(record.memory_id)?;
        record.revisions = self.revisions(record.memory_id)?;
        Ok(record)
    }

    fn citations(&self, memory_id: i64) -> Result<Vec<Citation>> {
        let mut stmt = self.conn.prepare(
            "SELECT kind, reference, cited_at, file_digest FROM memory_citations
             WHERE memory_id = ?1 ORDER BY citation_id",
        )?;
        let rows = stmt.query_map([memory_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (kind, reference, cited_at, file_digest) = row?;
            out.push(Citation {
                kind: CitationKind::parse(&kind)?,
                reference,
                cited_at,
                file_digest,
            });
        }
        Ok(out)
    }

    fn links(&self, memory_id: i64) -> Result<Vec<MemoryLink>> {
        let mut stmt = self.conn.prepare(
            "SELECT from_memory_id, to_memory_id, kind, created_at FROM memory_links
             WHERE from_memory_id = ?1 OR to_memory_id = ?1 ORDER BY created_at, kind",
        )?;
        let rows = stmt.query_map([memory_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (from_memory_id, to_memory_id, kind, created_at) = row?;
            out.push(MemoryLink {
                from_memory_id,
                to_memory_id,
                kind: LinkKind::parse(&kind)?,
                created_at,
            });
        }
        Ok(out)
    }

    fn revisions(&self, memory_id: i64) -> Result<Vec<MemoryRevision>> {
        let mut stmt = self.conn.prepare(
            "SELECT revision_no, prior_summary, prior_body, prior_causal_json, changed_at, note
             FROM memory_revisions WHERE memory_id = ?1 ORDER BY revision_no",
        )?;
        let rows = stmt.query_map([memory_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (revision_no, prior_summary, prior_body, prior, changed_at, note) = row?;
            out.push(MemoryRevision {
                revision_no,
                prior_summary,
                prior_body,
                prior_content: prior.as_deref().map(serde_json::from_str).transpose()?,
                changed_at,
                note,
            });
        }
        Ok(out)
    }
}

fn require_memory(tx: &Transaction, memory_id: i64) -> Result<()> {
    let found: Option<i64> = tx
        .query_row(
            "SELECT memory_id FROM memories WHERE memory_id = ?1",
            [memory_id],
            |r| r.get(0),
        )
        .optional()?;
    found.ok_or(MemoryError::NotFound(memory_id))?;
    Ok(())
}

fn require_run(tx: &Transaction, run_id: &str) -> Result<()> {
    let found: Option<String> = tx
        .query_row(
            "SELECT run_id FROM memory_runs WHERE run_id = ?1",
            [run_id],
            |r| r.get(0),
        )
        .optional()?;
    found.ok_or_else(|| MemoryError::RunNotFound(run_id.to_string()))?;
    Ok(())
}

fn with_digests(citations: &[Citation], repo_root: &Path) -> Result<Vec<Citation>> {
    citations
        .iter()
        .map(|c| {
            let file_digest = match c.kind {
                CitationKind::File => Some(file_digest(repo_root, &c.reference)?),
                _ => None,
            };
            Ok(Citation {
                file_digest,
                ..c.clone()
            })
        })
        .collect()
}

fn file_digest(repo_root: &Path, reference: &str) -> Result<String> {
    let path = repo_root.join(reference);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(crate::digest::sha256_bytes(&bytes).to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(MemoryError::Validation(format!(
                "the file citation '{reference}' does not exist under {}",
                repo_root.display()
            ))
            .into())
        }
        Err(e) => Err(e).with_context(|| format!("reading the cited file {}", path.display())),
    }
}

fn origin(content: &MemoryContent) -> Option<PrincipleOrigin> {
    match content {
        MemoryContent::Principle { origin } => Some(*origin),
        _ => None,
    }
}

pub(super) fn insert_memory(
    tx: &Transaction,
    input: &ProposalInput,
    status: MemoryStatus,
) -> Result<i64> {
    let scope = &input.applies_when;
    let origin = origin(&input.content);
    let label = (origin == Some(PrincipleOrigin::BookSeed)).then_some(BOOK_SEED_MARKER);
    let now = now_stamp();
    tx.execute(
        "INSERT INTO memories (kind, status, project_key, languages_json, path_globs_json,
             task_kinds_json, applies_context, summary, body, causal_json, origin,
             provenance_label, proposed_run_id, proposed_task_id, proposed_by,
             created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)",
        params![
            input.content.kind().as_str(),
            status.as_str(),
            scope.project_key,
            serde_json::to_string(&scope.languages)?,
            serde_json::to_string(&scope.path_globs)?,
            serde_json::to_string(&scope.task_kinds)?,
            scope.context.trim(),
            input.summary.trim(),
            input.body,
            serde_json::to_string(&input.content)?,
            origin.map(PrincipleOrigin::as_str),
            label,
            input.run_id,
            input.task_id,
            input.proposed_by,
            now,
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

pub(super) fn insert_citation(tx: &Transaction, memory_id: i64, citation: &Citation) -> Result<()> {
    tx.execute(
        "INSERT INTO memory_citations (memory_id, kind, reference, cited_at, file_digest)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            memory_id,
            citation.kind.as_str(),
            citation.reference.trim(),
            citation.cited_at.trim(),
            citation.file_digest,
        ],
    )?;
    Ok(())
}

fn memory_row(r: &Row) -> rusqlite::Result<RawRecord> {
    Ok(RawRecord {
        memory_id: r.get(0)?,
        status: r.get(1)?,
        project_key: r.get(2)?,
        languages: r.get(3)?,
        path_globs: r.get(4)?,
        task_kinds: r.get(5)?,
        context: r.get(6)?,
        summary: r.get(7)?,
        body: r.get(8)?,
        causal: r.get(9)?,
        provenance_label: r.get(10)?,
        confirmed_runs: r.get(11)?,
        recheck_reason: r.get(12)?,
        recheck_at: r.get(13)?,
        ended_at: r.get(14)?,
        end_reason: r.get(15)?,
        proposed_run_id: r.get(16)?,
        proposed_task_id: r.get(17)?,
        proposed_by: r.get(18)?,
        created_at: r.get(19)?,
        updated_at: r.get(20)?,
    })
}

struct RawRecord {
    memory_id: i64,
    status: String,
    project_key: Option<String>,
    languages: String,
    path_globs: String,
    task_kinds: String,
    context: String,
    summary: String,
    body: String,
    causal: String,
    provenance_label: Option<String>,
    confirmed_runs: i64,
    recheck_reason: Option<String>,
    recheck_at: Option<String>,
    ended_at: Option<String>,
    end_reason: Option<String>,
    proposed_run_id: Option<String>,
    proposed_task_id: Option<String>,
    proposed_by: Option<String>,
    created_at: String,
    updated_at: String,
}

impl RawRecord {
    fn decode(self) -> Result<MemoryRecord> {
        let id = self.memory_id;
        let context = || format!("decoding memory {id}");
        Ok(MemoryRecord {
            memory_id: id,
            status: MemoryStatus::parse(&self.status).with_context(context)?,
            content: serde_json::from_str(&self.causal).with_context(context)?,
            applies_when: AppliesWhen {
                project_key: self.project_key,
                languages: serde_json::from_str(&self.languages).with_context(context)?,
                path_globs: serde_json::from_str(&self.path_globs).with_context(context)?,
                task_kinds: serde_json::from_str(&self.task_kinds).with_context(context)?,
                context: self.context,
            },
            summary: self.summary,
            body: self.body,
            provenance_label: self.provenance_label,
            confirmed_runs: u32::try_from(self.confirmed_runs).with_context(context)?,
            recheck_reason: self
                .recheck_reason
                .as_deref()
                .map(RecheckReason::parse)
                .transpose()
                .with_context(context)?,
            recheck_at: self.recheck_at,
            ended_at: self.ended_at,
            end_reason: self.end_reason,
            proposed_run_id: self.proposed_run_id,
            proposed_task_id: self.proposed_task_id,
            proposed_by: self.proposed_by,
            created_at: self.created_at,
            updated_at: self.updated_at,
            citations: Vec::new(),
            links: Vec::new(),
            revisions: Vec::new(),
        })
    }
}
