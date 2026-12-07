use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};

use super::model::{
    AppliesWhen, Citation, CitationKind, LinkKind, MemoryContent, MemoryError, MemoryKind,
    MemoryRecallRecord, MemoryRecord, MemoryStatus, PrincipleOrigin, ProposalInput, RecallVerdict,
    RecheckReason,
};
use super::open_writer;
use super::store::MemoryStore;
use super::validate;
use crate::clock::now_stamp;

pub const HARM_MIN_RECALLS: u32 = 3;
pub const NEVER_RECALLED_RUNS: u32 = 10;
pub const MIN_ABSTRACTED_LESSONS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemoryEdit {
    pub content: Option<MemoryContent>,
    pub applies_when: Option<AppliesWhen>,
    pub summary: Option<String>,
    pub body: Option<String>,
    pub citations: Option<Vec<Citation>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkRecallOutcome {
    pub recall: MemoryRecallRecord,
    pub total_recalls: u32,
    pub helpful: u32,
    pub harmless: u32,
    pub harmful: u32,
    pub moved_to_recheck: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeverRecalledItem {
    pub memory_id: i64,
    pub kind: MemoryKind,
    pub project_key: Option<String>,
    pub summary: String,
    pub since: String,
    pub unmatched_runs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbstractPrincipleInput {
    pub source_ids: Vec<i64>,
    pub context: String,
    pub summary: String,
    pub body: String,
    pub evidence_worked: Vec<i64>,
    pub evidence_failed: Vec<i64>,
    pub evidence_not_tried: Vec<i64>,
    pub proposed_by: Option<String>,
    pub operator_approved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewBatch {
    pub run_id: String,
    pub proposals: Vec<MemoryRecord>,
    pub unmarked_recalls: Vec<MemoryRecallRecord>,
    pub never_recalled: Vec<NeverRecalledItem>,
}

impl ReviewBatch {
    pub fn has_blocking_items(&self) -> bool {
        !self.proposals.is_empty() || !self.unmarked_recalls.is_empty()
    }
}

const REVIEWABLE: &[MemoryStatus] = &[MemoryStatus::Proposed, MemoryStatus::SeedPending];
const IN_SERVICE: &[MemoryStatus] = &[MemoryStatus::Active, MemoryStatus::NeedsRecheck];

fn write<T>(store: &MemoryStore, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
    let mut conn = open_writer(store)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .context("taking the memory store's write lock")?;
    let out = f(&tx)?;
    tx.commit().context("committing to the memory store")?;
    Ok(out)
}

fn state(tx: &Transaction, memory_id: i64) -> Result<(MemoryKind, MemoryStatus)> {
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT kind, status FROM memories WHERE memory_id = ?1",
            [memory_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (kind, status) = row.ok_or(MemoryError::NotFound(memory_id))?;
    Ok((MemoryKind::parse(&kind)?, MemoryStatus::parse(&status)?))
}

fn require_status(
    tx: &Transaction,
    memory_id: i64,
    allowed: &[MemoryStatus],
    to: MemoryStatus,
) -> Result<(MemoryKind, MemoryStatus)> {
    let (kind, from) = state(tx, memory_id)?;
    if !allowed.contains(&from) {
        return Err(MemoryError::InvalidTransition { from, to }.into());
    }
    Ok((kind, from))
}

fn activate(tx: &Transaction, memory_id: i64, confirmed_runs_sql: &str, now: &str) -> Result<()> {
    tx.execute(
        &format!(
            "UPDATE memories SET status = ?2, confirmed_runs = {confirmed_runs_sql},
                 recheck_reason = NULL, recheck_at = NULL, never_recalled_since_run_at = ?3,
                 updated_at = ?3
             WHERE memory_id = ?1"
        ),
        params![memory_id, MemoryStatus::Active.as_str(), now],
    )?;
    Ok(())
}

fn flag_for_recheck(
    tx: &Transaction,
    memory_id: i64,
    reason: RecheckReason,
    now: &str,
) -> Result<()> {
    tx.execute(
        "UPDATE memories SET status = ?2, recheck_reason = ?3, recheck_at = ?4, updated_at = ?4
         WHERE memory_id = ?1",
        params![
            memory_id,
            MemoryStatus::NeedsRecheck.as_str(),
            reason.as_str(),
            now
        ],
    )?;
    Ok(())
}

fn end(tx: &Transaction, memory_id: i64, to: MemoryStatus, reason: &str, now: &str) -> Result<()> {
    tx.execute(
        "UPDATE memories SET status = ?2, ended_at = ?3, end_reason = ?4, updated_at = ?3
         WHERE memory_id = ?1",
        params![memory_id, to.as_str(), now, reason],
    )?;
    Ok(())
}

fn supersede(tx: &Transaction, approved: i64, supersedes: &[i64], now: &str) -> Result<()> {
    for &old in supersedes {
        if old == approved {
            return Err(MemoryError::Validation(format!(
                "memory {approved} cannot supersede itself"
            ))
            .into());
        }
        require_status(tx, old, &[MemoryStatus::Active], MemoryStatus::NeedsRecheck)?;
        flag_for_recheck(tx, old, RecheckReason::Superseded, now)?;
    }
    Ok(())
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

fn rehash_file_citations(tx: &Transaction, memory_id: i64, repo_root: &Path) -> Result<()> {
    let references: Vec<(i64, String)> = {
        let mut stmt = tx.prepare(
            "SELECT citation_id, reference FROM memory_citations
             WHERE memory_id = ?1 AND kind = ?2 ORDER BY citation_id",
        )?;
        let rows = stmt.query_map(params![memory_id, CitationKind::File.as_str()], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (citation_id, reference) in references {
        tx.execute(
            "UPDATE memory_citations SET file_digest = ?2 WHERE citation_id = ?1",
            params![citation_id, file_digest(repo_root, &reference)?],
        )?;
    }
    Ok(())
}

fn replace_citations(
    tx: &Transaction,
    memory_id: i64,
    citations: &[Citation],
    repo_root: &Path,
) -> Result<()> {
    tx.execute(
        "DELETE FROM memory_citations WHERE memory_id = ?1",
        [memory_id],
    )?;
    for citation in citations {
        let digest = match citation.kind {
            CitationKind::File => Some(file_digest(repo_root, &citation.reference)?),
            _ => None,
        };
        insert_citation(tx, memory_id, citation, digest.as_deref())?;
    }
    Ok(())
}

fn insert_citation(
    tx: &Transaction,
    memory_id: i64,
    citation: &Citation,
    digest: Option<&str>,
) -> Result<()> {
    tx.execute(
        "INSERT INTO memory_citations (memory_id, kind, reference, cited_at, file_digest)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            memory_id,
            citation.kind.as_str(),
            citation.reference.trim(),
            citation.cited_at.trim(),
            digest
        ],
    )?;
    Ok(())
}

pub fn approve_proposal(
    store: &MemoryStore,
    memory_id: i64,
    repo_root: &Path,
    supersedes: &[i64],
) -> Result<MemoryRecord> {
    write(store, |tx| approve_in(tx, memory_id, repo_root, supersedes))?;
    store.get(memory_id)
}

fn approve_in(
    tx: &Transaction,
    memory_id: i64,
    repo_root: &Path,
    supersedes: &[i64],
) -> Result<()> {
    let (_, from) = require_status(tx, memory_id, REVIEWABLE, MemoryStatus::Active)?;
    let now = now_stamp();
    rehash_file_citations(tx, memory_id, repo_root)?;
    let confirmed = match from {
        MemoryStatus::Proposed => "max(confirmed_runs, 1)",
        _ => "confirmed_runs",
    };
    activate(tx, memory_id, confirmed, &now)?;
    supersede(tx, memory_id, supersedes, &now)
}

pub fn edit_and_approve_proposal(
    store: &MemoryStore,
    memory_id: i64,
    edit: &MemoryEdit,
    repo_root: &Path,
    supersedes: &[i64],
) -> Result<MemoryRecord> {
    let current = store.get(memory_id)?;
    let merged = merged_input(&current, edit)?;
    write(store, |tx| {
        require_status(tx, memory_id, REVIEWABLE, MemoryStatus::Active)?;
        apply_edit(tx, &current, &merged, edit, repo_root, None)?;
        approve_in(tx, memory_id, repo_root, supersedes)
    })?;
    store.get(memory_id)
}

fn merged_input(current: &MemoryRecord, edit: &MemoryEdit) -> Result<ProposalInput> {
    let merged = ProposalInput {
        content: edit
            .content
            .clone()
            .unwrap_or_else(|| current.content.clone()),
        applies_when: edit
            .applies_when
            .clone()
            .unwrap_or_else(|| current.applies_when.clone()),
        summary: edit
            .summary
            .clone()
            .unwrap_or_else(|| current.summary.clone()),
        body: edit.body.clone().unwrap_or_else(|| current.body.clone()),
        citations: edit
            .citations
            .clone()
            .unwrap_or_else(|| current.citations.clone()),
        run_id: current.proposed_run_id.clone(),
        task_id: current.proposed_task_id.clone(),
        proposed_by: current.proposed_by.clone(),
    };
    if merged.content.kind() != current.content.kind() {
        return Err(MemoryError::Validation(format!(
            "an edit cannot change a {} into a {}",
            current.content.kind().as_str(),
            merged.content.kind().as_str()
        ))
        .into());
    }
    validate::proposal(&merged)?;
    Ok(merged)
}

fn apply_edit(
    tx: &Transaction,
    current: &MemoryRecord,
    merged: &ProposalInput,
    edit: &MemoryEdit,
    repo_root: &Path,
    note: Option<&str>,
) -> Result<()> {
    let now = now_stamp();
    record_revision(tx, current, &now, note)?;
    let scope = &merged.applies_when;
    tx.execute(
        "UPDATE memories SET project_key = ?2, languages_json = ?3, path_globs_json = ?4,
             task_kinds_json = ?5, applies_context = ?6, summary = ?7, body = ?8,
             causal_json = ?9, updated_at = ?10
         WHERE memory_id = ?1",
        params![
            current.memory_id,
            scope.project_key,
            serde_json::to_string(&scope.languages)?,
            serde_json::to_string(&scope.path_globs)?,
            serde_json::to_string(&scope.task_kinds)?,
            scope.context.trim(),
            merged.summary.trim(),
            merged.body,
            serde_json::to_string(&merged.content)?,
            now,
        ],
    )?;
    match &edit.citations {
        Some(citations) => replace_citations(tx, current.memory_id, citations, repo_root),
        None => rehash_file_citations(tx, current.memory_id, repo_root),
    }
}

fn record_revision(
    tx: &Transaction,
    current: &MemoryRecord,
    now: &str,
    note: Option<&str>,
) -> Result<()> {
    tx.execute(
        "INSERT INTO memory_revisions (memory_id, revision_no, prior_summary, prior_body,
             prior_causal_json, changed_at, note)
         VALUES (?1, (SELECT coalesce(max(revision_no), 0) + 1 FROM memory_revisions
                      WHERE memory_id = ?1), ?2, ?3, ?4, ?5, ?6)",
        params![
            current.memory_id,
            current.summary,
            current.body,
            serde_json::to_string(&current.content)?,
            now,
            note
        ],
    )?;
    Ok(())
}

pub fn reject_proposal(store: &MemoryStore, memory_id: i64, reason: &str) -> Result<MemoryRecord> {
    write(store, |tx| {
        require_status(tx, memory_id, REVIEWABLE, MemoryStatus::Rejected)?;
        end(tx, memory_id, MemoryStatus::Rejected, reason, &now_stamp())
    })?;
    store.get(memory_id)
}

pub fn mark_recall(
    store: &MemoryStore,
    recall_id: i64,
    verdict: RecallVerdict,
    note: Option<&str>,
) -> Result<MarkRecallOutcome> {
    write(store, |tx| {
        let now = now_stamp();
        let changed = tx.execute(
            "UPDATE memory_recalls SET verdict = ?2, verdict_note = ?3, marked_at = ?4
             WHERE recall_id = ?1",
            params![recall_id, verdict.as_str(), note, now],
        )?;
        if changed == 0 {
            return Err(
                MemoryError::Validation(format!("recall {recall_id} does not exist")).into(),
            );
        }
        let recall = recall_row(tx, recall_id)?;
        let mut outcome = verdict_totals(tx, recall)?;
        outcome.moved_to_recheck = apply_harm_rule(tx, &outcome, &now)?;
        Ok(outcome)
    })
}

fn recall_row(tx: &Transaction, recall_id: i64) -> Result<MemoryRecallRecord> {
    let record = tx.query_row(
        &format!("SELECT {RECALL_COLUMNS} FROM memory_recalls WHERE recall_id = ?1"),
        [recall_id],
        raw_recall,
    )?;
    decode_recall(record)
}

pub(super) const RECALL_COLUMNS: &str =
    "recall_id, run_id, task_id, worker_id, memory_id, recalled_at, verdict, verdict_note, marked_at";

type RawRecall = (MemoryRecallRecord, Option<String>);

pub(super) fn raw_recall(r: &rusqlite::Row) -> rusqlite::Result<RawRecall> {
    Ok((
        MemoryRecallRecord {
            recall_id: r.get(0)?,
            run_id: r.get(1)?,
            task_id: r.get(2)?,
            worker_id: r.get(3)?,
            memory_id: r.get(4)?,
            recalled_at: r.get(5)?,
            verdict: None,
            verdict_note: r.get(7)?,
            marked_at: r.get(8)?,
        },
        r.get(6)?,
    ))
}

pub(super) fn decode_recall((mut record, verdict): RawRecall) -> Result<MemoryRecallRecord> {
    record.verdict = verdict.as_deref().map(RecallVerdict::parse).transpose()?;
    Ok(record)
}

fn verdict_totals(tx: &Transaction, recall: MemoryRecallRecord) -> Result<MarkRecallOutcome> {
    let (total, helpful, harmless, harmful): (u32, u32, u32, u32) = tx.query_row(
        "SELECT count(*),
                count(*) FILTER (WHERE verdict = ?2),
                count(*) FILTER (WHERE verdict = ?3),
                count(*) FILTER (WHERE verdict = ?4)
         FROM memory_recalls WHERE memory_id = ?1",
        params![
            recall.memory_id,
            RecallVerdict::Helpful.as_str(),
            RecallVerdict::Harmless.as_str(),
            RecallVerdict::Harmful.as_str()
        ],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(MarkRecallOutcome {
        recall,
        total_recalls: total,
        helpful,
        harmless,
        harmful,
        moved_to_recheck: false,
    })
}

fn apply_harm_rule(tx: &Transaction, outcome: &MarkRecallOutcome, now: &str) -> Result<bool> {
    let memory_id = outcome.recall.memory_id;
    let over = outcome.total_recalls >= HARM_MIN_RECALLS && outcome.harmful > outcome.helpful;
    if !over || state(tx, memory_id)?.1 != MemoryStatus::Active {
        return Ok(false);
    }
    flag_for_recheck(tx, memory_id, RecheckReason::HarmThreshold, now)?;
    Ok(true)
}

pub fn never_recalled_due(
    store: &MemoryStore,
    project_key: Option<&str>,
) -> Result<Vec<NeverRecalledItem>> {
    let conn = open_writer(store)?;
    let mut stmt = conn.prepare(NEVER_RECALLED_SQL)?;
    let rows = stmt.query_map(
        params![
            MemoryStatus::Active.as_str(),
            MemoryKind::Principle.as_str(),
            project_key
        ],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, u32>(5)?,
            ))
        },
    )?;
    let mut due = Vec::new();
    for row in rows {
        let (memory_id, kind, project_key, summary, since, unmatched_runs) = row?;
        if unmatched_runs >= NEVER_RECALLED_RUNS {
            due.push(NeverRecalledItem {
                memory_id,
                kind: MemoryKind::parse(&kind)?,
                project_key,
                summary,
                since,
                unmatched_runs,
            });
        }
    }
    Ok(due)
}

const NEVER_RECALLED_SQL: &str = "
    WITH since AS (
        SELECT m.memory_id, m.kind, m.project_key, m.summary,
               max(coalesce(m.never_recalled_since_run_at, m.created_at),
                   coalesce((SELECT max(max(i.shown_at, coalesce(r.closed_at, i.shown_at)))
                             FROM memory_impressions i JOIN memory_runs r USING (run_id)
                             WHERE i.memory_id = m.memory_id), '')) AS since_at
        FROM memories m
        WHERE m.status = ?1 AND (?3 IS NULL OR m.kind = ?2 OR m.project_key = ?3)
    )
    SELECT s.memory_id, s.kind, s.project_key, s.summary, s.since_at,
           (SELECT count(*) FROM memory_runs r
            WHERE r.memory_enabled = 1 AND r.closed_at IS NOT NULL AND r.closed_at > s.since_at
              AND (s.kind = ?2 OR r.project_key = s.project_key)) AS unmatched
    FROM since s ORDER BY s.memory_id";

pub fn keep_never_recalled(store: &MemoryStore, memory_id: i64) -> Result<MemoryRecord> {
    write(store, |tx| {
        require_status(tx, memory_id, &[MemoryStatus::Active], MemoryStatus::Active)?;
        tx.execute(
            "UPDATE memories SET never_recalled_since_run_at = ?2, updated_at = ?2
             WHERE memory_id = ?1",
            params![memory_id, now_stamp()],
        )?;
        Ok(())
    })?;
    store.get(memory_id)
}

pub fn reconfirm_memory(
    store: &MemoryStore,
    memory_id: i64,
    repo_root: &Path,
) -> Result<MemoryRecord> {
    write(store, |tx| {
        require_status(
            tx,
            memory_id,
            &[MemoryStatus::NeedsRecheck],
            MemoryStatus::Active,
        )?;
        rehash_file_citations(tx, memory_id, repo_root)?;
        activate(tx, memory_id, "confirmed_runs + 1", &now_stamp())
    })?;
    store.get(memory_id)
}

pub fn rewrite_memory(
    store: &MemoryStore,
    memory_id: i64,
    edit: &MemoryEdit,
    repo_root: &Path,
    note: Option<&str>,
) -> Result<MemoryRecord> {
    let current = store.get(memory_id)?;
    let merged = merged_input(&current, edit)?;
    write(store, |tx| {
        require_status(tx, memory_id, IN_SERVICE, MemoryStatus::Active)?;
        apply_edit(tx, &current, &merged, edit, repo_root, note)?;
        activate(tx, memory_id, "confirmed_runs", &now_stamp())
    })?;
    store.get(memory_id)
}

pub fn retire_memory(store: &MemoryStore, memory_id: i64, reason: &str) -> Result<MemoryRecord> {
    write(store, |tx| {
        require_status(tx, memory_id, IN_SERVICE, MemoryStatus::Retired)?;
        end(tx, memory_id, MemoryStatus::Retired, reason, &now_stamp())
    })?;
    store.get(memory_id)
}

pub fn abstract_principle(
    store: &MemoryStore,
    input: &AbstractPrincipleInput,
) -> Result<MemoryRecord> {
    let sources = qualifying_lessons(store, &input.source_ids)?;
    let citations = shared_citations(&sources);
    let proposal = ProposalInput {
        content: MemoryContent::Principle {
            origin: PrincipleOrigin::Abstracted,
        },
        applies_when: AppliesWhen {
            context: input.context.clone(),
            ..AppliesWhen::default()
        },
        summary: input.summary.clone(),
        body: input.body.clone(),
        citations,
        run_id: None,
        task_id: None,
        proposed_by: input.proposed_by.clone(),
    };
    validate::proposal(&proposal)?;
    let id = write(store, |tx| {
        let id = insert_principle(tx, &proposal, input, sources.len())?;
        for citation in &proposal.citations {
            insert_citation(tx, id, citation, citation.file_digest.as_deref())?;
        }
        link_evidence(tx, id, input)?;
        Ok(id)
    })?;
    store.get(id)
}

fn qualifying_lessons(store: &MemoryStore, source_ids: &[i64]) -> Result<Vec<MemoryRecord>> {
    let distinct: BTreeSet<i64> = source_ids.iter().copied().collect();
    let mut qualifying = Vec::new();
    let mut refused = Vec::new();
    for id in distinct {
        let record = store.get(id)?;
        let ok = record.content.kind() == MemoryKind::Lesson
            && record.status == MemoryStatus::Active
            && !record.citations.is_empty();
        match ok {
            true => qualifying.push(record),
            false => refused.push(id.to_string()),
        }
    }
    if qualifying.len() < MIN_ABSTRACTED_LESSONS {
        return Err(MemoryError::InsufficientLessons {
            needed: MIN_ABSTRACTED_LESSONS,
            found: qualifying.len(),
        }
        .into());
    }
    if !refused.is_empty() {
        return Err(MemoryError::Validation(format!(
            "a principle abstracts only active cited lessons; memories {} are not",
            refused.join(", ")
        ))
        .into());
    }
    Ok(qualifying)
}

fn shared_citations(sources: &[MemoryRecord]) -> Vec<Citation> {
    let mut seen = BTreeSet::new();
    sources
        .iter()
        .flat_map(|s| s.citations.iter())
        .filter(|c| seen.insert((c.kind.as_str(), c.reference.clone())))
        .cloned()
        .collect()
}

fn insert_principle(
    tx: &Transaction,
    proposal: &ProposalInput,
    input: &AbstractPrincipleInput,
    lessons: usize,
) -> Result<i64> {
    let now = now_stamp();
    let status = match input.operator_approved {
        true => MemoryStatus::Active,
        false => MemoryStatus::Proposed,
    };
    let since = input.operator_approved.then_some(now.as_str());
    tx.execute(
        "INSERT INTO memories (kind, status, project_key, applies_context, summary, body,
             causal_json, origin, provenance_label, proposed_by, never_recalled_since_run_at,
             created_at, updated_at)
         VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            MemoryKind::Principle.as_str(),
            status.as_str(),
            proposal.applies_when.context.trim(),
            proposal.summary.trim(),
            proposal.body,
            serde_json::to_string(&proposal.content)?,
            PrincipleOrigin::Abstracted.as_str(),
            format!("advisory, abstracted from {lessons} lessons"),
            proposal.proposed_by,
            since,
            now,
        ],
    )?;
    Ok(tx.last_insert_rowid())
}

fn link_evidence(tx: &Transaction, principle: i64, input: &AbstractPrincipleInput) -> Result<()> {
    let groups = [
        (
            LinkKind::AbstractedFrom,
            MemoryKind::Lesson,
            &input.source_ids,
        ),
        (
            LinkKind::EvidenceWorked,
            MemoryKind::Lesson,
            &input.evidence_worked,
        ),
        (
            LinkKind::EvidenceFailed,
            MemoryKind::TriedFailed,
            &input.evidence_failed,
        ),
        (
            LinkKind::EvidenceNotTried,
            MemoryKind::NotTried,
            &input.evidence_not_tried,
        ),
    ];
    let now = now_stamp();
    for (link, wanted, ids) in groups {
        for &target in ids.iter().collect::<BTreeSet<_>>() {
            require_kind(tx, target, wanted, link)?;
            tx.execute(
                "INSERT OR IGNORE INTO memory_links (from_memory_id, to_memory_id, kind, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![principle, target, link.as_str(), now],
            )?;
        }
    }
    Ok(())
}

fn require_kind(tx: &Transaction, target: i64, wanted: MemoryKind, link: LinkKind) -> Result<()> {
    let (kind, _) = state(tx, target)?;
    if kind != wanted {
        return Err(MemoryError::Validation(format!(
            "a {} link must point to a {}; memory {target} is a {}",
            link.as_str(),
            wanted.as_str(),
            kind.as_str()
        ))
        .into());
    }
    Ok(())
}

pub fn pending_review_batch(
    store: &MemoryStore,
    run_id: &str,
    project_key: &str,
) -> Result<ReviewBatch> {
    let conn = open_writer(store)?;
    let known: Option<String> = conn
        .query_row(
            "SELECT run_id FROM memory_runs WHERE run_id = ?1",
            [run_id],
            |r| r.get(0),
        )
        .optional()?;
    known.ok_or_else(|| MemoryError::RunNotFound(run_id.to_string()))?;
    let proposals = store
        .list(&super::model::MemoryFilter {
            status: Some(MemoryStatus::Proposed),
            ..Default::default()
        })?
        .into_iter()
        .filter(|m| m.proposed_run_id.as_deref() == Some(run_id))
        .collect();
    let mut stmt = conn.prepare(&format!(
        "SELECT {RECALL_COLUMNS} FROM memory_recalls
         WHERE run_id = ?1 AND verdict IS NULL ORDER BY recall_id"
    ))?;
    let unmarked_recalls = stmt
        .query_map([run_id], raw_recall)?
        .map(|row| decode_recall(row?))
        .collect::<Result<_>>()?;
    Ok(ReviewBatch {
        run_id: run_id.to_string(),
        proposals,
        unmarked_recalls,
        never_recalled: never_recalled_due(store, Some(project_key))?,
    })
}
