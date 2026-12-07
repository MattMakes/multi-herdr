use anyhow::{bail, Context, Result};
use rusqlite::{Connection, TransactionBehavior};

use super::model::{
    CitationKind, LinkKind, MemoryKind, MemoryStatus, PrincipleOrigin, RecallVerdict,
    RecheckReason,
};

pub const VERSION: i64 = 1;

fn v1() -> String {
    format!("{}\n{}", memory_tables(), usage_tables())
}

fn memory_tables() -> String {
    format!(
        "CREATE TABLE memories (
            memory_id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL {kind},
            status TEXT NOT NULL {status},
            project_key TEXT,
            languages_json TEXT NOT NULL DEFAULT '[]',
            path_globs_json TEXT NOT NULL DEFAULT '[]',
            task_kinds_json TEXT NOT NULL DEFAULT '[]',
            applies_context TEXT NOT NULL CHECK (length(trim(applies_context)) > 0),
            summary TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            causal_json TEXT NOT NULL,
            origin TEXT {origin},
            provenance_label TEXT,
            confirmed_runs INTEGER NOT NULL DEFAULT 0 CHECK (confirmed_runs >= 0),
            recheck_reason TEXT {recheck},
            recheck_at TEXT,
            ended_at TEXT,
            end_reason TEXT,
            proposed_run_id TEXT,
            proposed_task_id TEXT,
            proposed_by TEXT,
            never_recalled_since_run_at TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            CHECK ((kind = '{principle}') = (project_key IS NULL)),
            CHECK ((kind = '{principle}') = (origin IS NOT NULL))
        );
        CREATE INDEX memories_by_project_status ON memories (project_key, status);
        CREATE INDEX memories_by_status ON memories (status, kind);
        CREATE TABLE memory_citations (
            citation_id INTEGER PRIMARY KEY,
            memory_id INTEGER NOT NULL REFERENCES memories (memory_id),
            kind TEXT NOT NULL {citation},
            reference TEXT NOT NULL CHECK (length(trim(reference)) > 0),
            cited_at TEXT NOT NULL,
            file_digest TEXT,
            CHECK ((kind = '{file}') = (file_digest IS NOT NULL))
        );
        CREATE INDEX memory_citations_by_memory ON memory_citations (memory_id);
        CREATE TABLE memory_links (
            from_memory_id INTEGER NOT NULL REFERENCES memories (memory_id),
            to_memory_id INTEGER NOT NULL REFERENCES memories (memory_id),
            kind TEXT NOT NULL {link},
            created_at TEXT NOT NULL,
            PRIMARY KEY (from_memory_id, to_memory_id, kind),
            CHECK (from_memory_id <> to_memory_id)
        );
        CREATE INDEX memory_links_by_target ON memory_links (to_memory_id);
        CREATE TABLE memory_revisions (
            revision_id INTEGER PRIMARY KEY,
            memory_id INTEGER NOT NULL REFERENCES memories (memory_id),
            revision_no INTEGER NOT NULL CHECK (revision_no >= 1),
            prior_summary TEXT NOT NULL,
            prior_body TEXT NOT NULL,
            prior_causal_json TEXT,
            changed_at TEXT NOT NULL,
            note TEXT,
            UNIQUE (memory_id, revision_no)
        );",
        kind = MemoryKind::check("kind"),
        status = MemoryStatus::check("status"),
        origin = PrincipleOrigin::check("origin"),
        recheck = RecheckReason::check("recheck_reason"),
        citation = CitationKind::check("kind"),
        link = LinkKind::check("kind"),
        principle = MemoryKind::Principle.as_str(),
        file = CitationKind::File.as_str(),
    )
}

fn usage_tables() -> String {
    format!(
        "CREATE TABLE memory_runs (
            run_id TEXT PRIMARY KEY,
            project_key TEXT NOT NULL,
            memory_enabled INTEGER NOT NULL CHECK (memory_enabled IN (0, 1)),
            started_at TEXT NOT NULL,
            closed_at TEXT,
            reviewed_at TEXT
        );
        CREATE INDEX memory_runs_by_project ON memory_runs (project_key, closed_at);
        CREATE TABLE memory_impressions (
            impression_id INTEGER PRIMARY KEY,
            run_id TEXT NOT NULL REFERENCES memory_runs (run_id),
            task_id TEXT NOT NULL,
            attempt INTEGER NOT NULL CHECK (attempt >= 1),
            memory_id INTEGER NOT NULL REFERENCES memories (memory_id),
            shown_at TEXT NOT NULL
        );
        CREATE INDEX memory_impressions_by_memory ON memory_impressions (memory_id);
        CREATE TABLE memory_recalls (
            recall_id INTEGER PRIMARY KEY,
            run_id TEXT NOT NULL REFERENCES memory_runs (run_id),
            task_id TEXT NOT NULL,
            worker_id TEXT NOT NULL,
            memory_id INTEGER NOT NULL REFERENCES memories (memory_id),
            recalled_at TEXT NOT NULL,
            verdict TEXT {verdict},
            verdict_note TEXT,
            marked_at TEXT,
            CHECK ((verdict IS NULL) = (marked_at IS NULL))
        );
        CREATE INDEX memory_recalls_by_run ON memory_recalls (run_id, task_id);
        CREATE INDEX memory_recalls_by_memory ON memory_recalls (memory_id);
        CREATE TABLE memory_sessions (
            workspace_key TEXT PRIMARY KEY,
            project_key TEXT NOT NULL,
            memory_enabled INTEGER NOT NULL CHECK (memory_enabled IN (0, 1)),
            updated_at TEXT NOT NULL
        );",
        verdict = RecallVerdict::check("verdict"),
    )
}

pub fn migrate(conn: &mut Connection) -> Result<()> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .context("taking the memory store's write lock")?;
    let current: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > VERSION {
        bail!(
            "the memory store has schema version {current}, newer than version {VERSION} of this horch; update horch"
        );
    }
    if current == VERSION {
        return Ok(());
    }
    if current < 1 {
        tx.execute_batch(&v1())
            .context("creating the memory store tables")?;
    }
    tx.pragma_update(None, "user_version", VERSION)?;
    tx.commit()?;
    Ok(())
}
