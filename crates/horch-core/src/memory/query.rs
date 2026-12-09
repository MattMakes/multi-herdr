use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

use super::lifecycle::{decode_recall, never_recalled_due, raw_recall, RECALL_COLUMNS};
use super::model::{
    AppliesWhen, Citation, LinkKind, MemoryContent, MemoryFilter, MemoryKind, MemoryRecord,
    MemoryStatus, RecallVerdict, RecheckReason,
};
use super::open_writer;
use super::store::MemoryStore;
use crate::clock;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct MemoryStats {
    pub memory_on_runs: u32,
    pub memory_off_runs: u32,
    pub total_shown: u32,
    pub total_recalled: u32,
    pub helpful_count: u32,
    pub harmless_count: u32,
    pub harmful_count: u32,
    pub active_count: u32,
    pub proposed_count: u32,
    pub seed_pending_count: u32,
    pub needs_recheck_count: u32,
    pub never_recalled_count: u32,
    pub retired_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemoryOverviewQuery {
    pub project_key: Option<String>,
    pub kind: Option<MemoryKind>,
    pub status: Option<MemoryStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CitationView {
    pub kind: &'static str,
    pub reference: String,
    pub cited_at: String,
    pub file_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct VerdictTotals {
    pub recall_count: u32,
    pub helpful: u32,
    pub harmless: u32,
    pub harmful: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoryItem {
    pub memory_id: i64,
    pub kind: MemoryKind,
    pub status: MemoryStatus,
    pub summary: String,
    pub applies_when: AppliesWhen,
    pub citations: Vec<CitationView>,
    pub age_days: i64,
    pub marker: String,
    pub confirmed_runs: u32,
    pub verdicts: VerdictTotals,
    pub recheck_reason: Option<RecheckReason>,
    pub recheck_at: Option<String>,
    pub ended_at: Option<String>,
    pub end_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NeverRecalledView {
    pub memory: MemoryItem,
    pub runs_since_match: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoryOverview {
    pub stats: MemoryStats,
    pub projects: Vec<String>,
    pub active: Vec<MemoryItem>,
    pub needs_recheck: Vec<MemoryItem>,
    pub never_recalled: Vec<NeverRecalledView>,
    pub pending_proposals: Vec<MemoryItem>,
    pub seed_pending: Vec<MemoryItem>,
    pub retired: Vec<MemoryItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkView {
    pub memory_id: i64,
    pub kind: LinkKind,
    pub outgoing: bool,
    pub memory_kind: MemoryKind,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecallView {
    pub recall_id: i64,
    pub run_id: String,
    pub task_id: String,
    pub worker_id: String,
    pub recalled_at: String,
    pub verdict: Option<RecallVerdict>,
    pub verdict_note: Option<String>,
    pub marked_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RevisionView {
    pub revision_no: i64,
    pub prior_summary: String,
    pub prior_body: String,
    pub prior_content: Option<MemoryContent>,
    pub changed_at: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemoryDetail {
    pub memory: MemoryItem,
    pub body: String,
    pub content: MemoryContent,
    pub provenance_label: Option<String>,
    pub proposed_run_id: Option<String>,
    pub proposed_task_id: Option<String>,
    pub proposed_by: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub links: Vec<LinkView>,
    pub recalls: Vec<RecallView>,
    pub revisions: Vec<RevisionView>,
}

pub fn stats(store: &MemoryStore) -> Result<MemoryStats> {
    let conn = open_writer(store)?;
    let count = |sql: &str| -> Result<u32> { Ok(conn.query_row(sql, [], |r| r.get(0))?) };
    let by_status = status_counts(&conn)?;
    let status = |s: MemoryStatus| by_status.get(s.as_str()).copied().unwrap_or(0);
    let verdict = |v: RecallVerdict| {
        count(&format!(
            "SELECT count(*) FROM memory_recalls WHERE verdict = '{}'",
            v.as_str()
        ))
    };
    Ok(MemoryStats {
        memory_on_runs: count("SELECT count(*) FROM memory_runs WHERE memory_enabled = 1")?,
        memory_off_runs: count("SELECT count(*) FROM memory_runs WHERE memory_enabled = 0")?,
        total_shown: count("SELECT count(*) FROM memory_impressions")?,
        total_recalled: count("SELECT count(*) FROM memory_recalls")?,
        helpful_count: verdict(RecallVerdict::Helpful)?,
        harmless_count: verdict(RecallVerdict::Harmless)?,
        harmful_count: verdict(RecallVerdict::Harmful)?,
        active_count: status(MemoryStatus::Active),
        proposed_count: status(MemoryStatus::Proposed),
        seed_pending_count: status(MemoryStatus::SeedPending),
        needs_recheck_count: status(MemoryStatus::NeedsRecheck),
        never_recalled_count: u32::try_from(never_recalled_due(store, None)?.len())?,
        retired_count: status(MemoryStatus::Retired),
    })
}

fn status_counts(conn: &Connection) -> Result<HashMap<String, u32>> {
    let mut stmt = conn.prepare("SELECT status, count(*) FROM memories GROUP BY status")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn overview(store: &MemoryStore, query: &MemoryOverviewQuery) -> Result<MemoryOverview> {
    let conn = open_writer(store)?;
    let records = store.list(&MemoryFilter {
        status: query.status,
        project_key: None,
        kind: query.kind,
    })?;
    let records: Vec<MemoryRecord> = records
        .into_iter()
        .filter(|m| in_project(m, query.project_key.as_deref()))
        .collect();
    let mut items = Vec::new();
    for record in &records {
        items.push(item(&conn, record)?);
    }
    let pick = |status: MemoryStatus| -> Vec<MemoryItem> {
        items
            .iter()
            .filter(|i| i.status == status)
            .cloned()
            .collect()
    };
    Ok(MemoryOverview {
        stats: stats(store)?,
        projects: projects(&conn)?,
        active: pick(MemoryStatus::Active),
        needs_recheck: pick(MemoryStatus::NeedsRecheck),
        never_recalled: never_recalled(store, &items, query)?,
        pending_proposals: pick(MemoryStatus::Proposed),
        seed_pending: pick(MemoryStatus::SeedPending),
        retired: pick(MemoryStatus::Retired),
    })
}

fn in_project(memory: &MemoryRecord, project_key: Option<&str>) -> bool {
    match project_key {
        None => true,
        Some(key) => {
            memory.content.kind() == MemoryKind::Principle
                || memory.applies_when.project_key.as_deref() == Some(key)
        }
    }
}

fn never_recalled(
    store: &MemoryStore,
    items: &[MemoryItem],
    query: &MemoryOverviewQuery,
) -> Result<Vec<NeverRecalledView>> {
    let by_id: HashMap<i64, &MemoryItem> = items.iter().map(|i| (i.memory_id, i)).collect();
    Ok(never_recalled_due(store, query.project_key.as_deref())?
        .into_iter()
        .filter_map(|due| {
            by_id.get(&due.memory_id).map(|item| NeverRecalledView {
                memory: (*item).clone(),
                runs_since_match: due.unmatched_runs,
            })
        })
        .collect())
}

fn projects(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT project_key FROM memory_runs
         UNION SELECT project_key FROM memories WHERE project_key IS NOT NULL",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows
        .collect::<rusqlite::Result<BTreeSet<_>>>()?
        .into_iter()
        .collect())
}

fn item(conn: &Connection, record: &MemoryRecord) -> Result<MemoryItem> {
    Ok(MemoryItem {
        memory_id: record.memory_id,
        kind: record.content.kind(),
        status: record.status,
        summary: record.summary.clone(),
        applies_when: record.applies_when.clone(),
        citations: record.citations.iter().map(citation_view).collect(),
        age_days: age_days(&record.created_at),
        marker: marker(record),
        confirmed_runs: record.confirmed_runs,
        verdicts: verdicts(conn, record.memory_id)?,
        recheck_reason: record.recheck_reason,
        recheck_at: record.recheck_at.clone(),
        ended_at: record.ended_at.clone(),
        end_reason: record.end_reason.clone(),
    })
}

fn citation_view(citation: &Citation) -> CitationView {
    CitationView {
        kind: citation.kind.as_str(),
        reference: citation.reference.clone(),
        cited_at: citation.cited_at.clone(),
        file_digest: citation.file_digest.clone(),
    }
}

fn age_days(created_at: &str) -> i64 {
    clock::parse(created_at)
        .map(|t| (clock::now() - t).num_days().max(0))
        .unwrap_or(0)
}

fn marker(record: &MemoryRecord) -> String {
    if let Some(label) = &record.provenance_label {
        return label.clone();
    }
    let runs = record.confirmed_runs;
    format!(
        "confirmed in {runs} run{}",
        if runs == 1 { "" } else { "s" }
    )
}

fn verdicts(conn: &Connection, memory_id: i64) -> Result<VerdictTotals> {
    Ok(conn.query_row(
        "SELECT count(*),
                count(*) FILTER (WHERE verdict = ?2),
                count(*) FILTER (WHERE verdict = ?3),
                count(*) FILTER (WHERE verdict = ?4)
         FROM memory_recalls WHERE memory_id = ?1",
        params![
            memory_id,
            RecallVerdict::Helpful.as_str(),
            RecallVerdict::Harmless.as_str(),
            RecallVerdict::Harmful.as_str()
        ],
        |r| {
            Ok(VerdictTotals {
                recall_count: r.get(0)?,
                helpful: r.get(1)?,
                harmless: r.get(2)?,
                harmful: r.get(3)?,
            })
        },
    )?)
}

pub fn detail(store: &MemoryStore, memory_id: i64) -> Result<MemoryDetail> {
    let conn = open_writer(store)?;
    let record = store.get(memory_id)?;
    Ok(MemoryDetail {
        memory: item(&conn, &record)?,
        links: links(store, &record)?,
        recalls: recalls(&conn, memory_id)?,
        revisions: record.revisions.iter().map(revision_view).collect(),
        body: record.body,
        content: record.content,
        provenance_label: record.provenance_label,
        proposed_run_id: record.proposed_run_id,
        proposed_task_id: record.proposed_task_id,
        proposed_by: record.proposed_by,
        created_at: record.created_at,
        updated_at: record.updated_at,
    })
}

fn links(store: &MemoryStore, record: &MemoryRecord) -> Result<Vec<LinkView>> {
    let mut out = Vec::new();
    for link in &record.links {
        let outgoing = link.from_memory_id == record.memory_id;
        let other = match outgoing {
            true => link.to_memory_id,
            false => link.from_memory_id,
        };
        let target = store.get(other)?;
        out.push(LinkView {
            memory_id: other,
            kind: link.kind,
            outgoing,
            memory_kind: target.content.kind(),
            summary: target.summary,
        });
    }
    Ok(out)
}

fn recalls(conn: &Connection, memory_id: i64) -> Result<Vec<RecallView>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {RECALL_COLUMNS} FROM memory_recalls WHERE memory_id = ?1 ORDER BY recall_id"
    ))?;
    let rows = stmt.query_map([memory_id], raw_recall)?;
    let mut out = Vec::new();
    for row in rows {
        let r = decode_recall(row?)?;
        out.push(RecallView {
            recall_id: r.recall_id,
            run_id: r.run_id,
            task_id: r.task_id,
            worker_id: r.worker_id,
            recalled_at: r.recalled_at,
            verdict: r.verdict,
            verdict_note: r.verdict_note,
            marked_at: r.marked_at,
        });
    }
    Ok(out)
}

fn revision_view(revision: &super::model::MemoryRevision) -> RevisionView {
    RevisionView {
        revision_no: revision.revision_no,
        prior_summary: revision.prior_summary.clone(),
        prior_body: revision.prior_body.clone(),
        prior_content: revision.prior_content.clone(),
        changed_at: revision.changed_at.clone(),
        note: revision.note.clone(),
    }
}
