use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, TransactionBehavior};

use super::model::{Citation, CitationKind, MemoryFilter, MemoryStatus, RecheckReason};
use super::open_writer;
use super::store::MemoryStore;
use crate::clock::now_stamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleMemory {
    pub memory_id: i64,
    pub reason: RecheckReason,
}

pub fn sweep_project_staleness(
    store: &MemoryStore,
    project_key: &str,
    repo_root: &Path,
) -> Result<Vec<StaleMemory>> {
    let filter = MemoryFilter {
        status: Some(MemoryStatus::Active),
        project_key: Some(project_key.to_string()),
        kind: None,
    };
    let mut found = Vec::new();
    for record in store.list(&filter)? {
        if let Some(reason) = stale_reason(&record.citations, repo_root)? {
            found.push(StaleMemory {
                memory_id: record.memory_id,
                reason,
            });
        }
    }
    if found.is_empty() {
        return Ok(found);
    }
    mark_needs_recheck(store, found)
}

fn stale_reason(citations: &[Citation], repo_root: &Path) -> Result<Option<RecheckReason>> {
    for citation in citations.iter().filter(|c| c.kind == CitationKind::File) {
        let path = repo_root.join(&citation.reference);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Some(RecheckReason::CitedFileMissing))
            }
            Err(e) => {
                return Err(e).with_context(|| format!("reading the cited file {}", path.display()))
            }
        };
        let current = crate::digest::sha256_bytes(&bytes).to_string();
        if citation.file_digest.as_deref() != Some(current.as_str()) {
            return Ok(Some(RecheckReason::CitedFileChanged));
        }
    }
    Ok(None)
}

fn mark_needs_recheck(store: &MemoryStore, found: Vec<StaleMemory>) -> Result<Vec<StaleMemory>> {
    let mut conn = open_writer(store)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .context("taking the memory store's write lock")?;
    let now = now_stamp();
    let mut moved = Vec::new();
    for stale in found {
        let changed = tx.execute(
            "UPDATE memories SET status = ?2, recheck_reason = ?3, recheck_at = ?4, updated_at = ?4
             WHERE memory_id = ?1 AND status = ?5",
            params![
                stale.memory_id,
                MemoryStatus::NeedsRecheck.as_str(),
                stale.reason.as_str(),
                now,
                MemoryStatus::Active.as_str(),
            ],
        )?;
        if changed == 1 {
            moved.push(stale);
        }
    }
    tx.commit().context("committing to the memory store")?;
    Ok(moved)
}
