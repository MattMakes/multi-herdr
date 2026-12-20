use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use anyhow::{Context, Result};
use rusqlite::{params, TransactionBehavior};

use super::model::{Citation, MemoryFilter, MemoryKind, MemoryRecord, MemoryStatus};
use super::staleness::sweep_project_staleness;
use super::store::MemoryStore;
use super::{glob, open_writer, project_key};
use crate::clock::now_stamp;

pub const MAX_CLAIM_INDEX: usize = 5;

const LINK_BOOST_SHARE: f64 = 0.5;

const STOP_WORDS: &[&str] = &[
    "a", "about", "an", "and", "are", "as", "at", "be", "by", "for", "from", "in", "into", "is",
    "it", "its", "of", "on", "or", "that", "the", "this", "to", "with",
];

const EMPTY_INDEX: &str =
    "Memory: on (0 matching memories for this task). Propose a lesson with: horch memory propose ...";
const OUTRANK: &str = "The ticket and current instructions always outrank a memory. Read a full memory only with: horch memory recall <id>.";
const CONSTRAINTS: &str = "These are constraints, not examples to copy.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecallQuery {
    pub run_id: String,
    pub task_id: String,
    pub attempt: u32,
    pub project_root: PathBuf,
    pub title: String,
    pub ticket_text: String,
    pub own_paths: Vec<String>,
    pub languages: Vec<String>,
    pub work_kind: String,
    pub creative: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimIndexEntry {
    pub memory_id: i64,
    pub kind: MemoryKind,
    pub confidence_label: String,
    pub summary: String,
    pub compact_citation: String,
    pub provenance_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimRecallResult {
    pub entries: Vec<ClaimIndexEntry>,
    pub total_matches: usize,
    pub creative: bool,
    pub swept_stale: Vec<String>,
}

pub fn recall(store: &MemoryStore, query: &RecallQuery) -> Result<ClaimRecallResult> {
    let key = project_key(&query.project_root)?;
    let swept = sweep_project_staleness(store, &key, &query.project_root)
        .context("checking the cited files of active memories")?;
    let active = store.list(&MemoryFilter {
        status: Some(MemoryStatus::Active),
        ..MemoryFilter::default()
    })?;
    let candidates: Vec<MemoryRecord> = active
        .into_iter()
        .filter(|m| passes_hard_filter(m, query, &key))
        .collect();
    let mut ranked = rank(&candidates, query);
    let total_matches = ranked.len();
    ranked.truncate(MAX_CLAIM_INDEX);
    let entries: Vec<ClaimIndexEntry> = ranked.into_iter().map(index_entry).collect();
    record_impressions(store, query, &entries)?;
    Ok(ClaimRecallResult {
        entries,
        total_matches,
        creative: query.creative,
        swept_stale: swept
            .iter()
            .map(|s| format!("{} {}", s.memory_id, s.reason.as_str()))
            .collect(),
    })
}

fn passes_hard_filter(memory: &MemoryRecord, query: &RecallQuery, key: &str) -> bool {
    let kind = memory.content.kind();
    let scope = &memory.applies_when;
    let in_project = kind == MemoryKind::Principle || scope.project_key.as_deref() == Some(key);
    let allowed = !(query.creative && kind == MemoryKind::Lesson);
    in_project
        && allowed
        && languages_match(&scope.languages, &query.languages)
        && paths_match(&scope.path_globs, &query.own_paths)
        && (scope.task_kinds.is_empty() || scope.task_kinds.contains(&query.work_kind))
}

fn languages_match(wanted: &[String], have: &[String]) -> bool {
    wanted.is_empty()
        || wanted
            .iter()
            .any(|w| have.iter().any(|h| h.eq_ignore_ascii_case(w)))
}

fn paths_match(globs: &[String], paths: &[String]) -> bool {
    globs.is_empty()
        || globs
            .iter()
            .any(|g| paths.iter().any(|p| glob::matches(g, p)))
}

struct Terms {
    unigrams: BTreeSet<String>,
    bigrams: BTreeSet<(String, String)>,
}

impl Terms {
    fn new(text: &str) -> Terms {
        let tokens: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(str::to_lowercase)
            .filter(|t| !STOP_WORDS.contains(&t.as_str()))
            .collect();
        Terms {
            bigrams: tokens
                .windows(2)
                .map(|w| (w[0].clone(), w[1].clone()))
                .collect(),
            unigrams: tokens.into_iter().collect(),
        }
    }
}

fn rank<'a>(candidates: &'a [MemoryRecord], query: &RecallQuery) -> Vec<&'a MemoryRecord> {
    let wanted = Terms::new(&format!(
        "{} {} {}",
        query.title,
        query.ticket_text,
        query.own_paths.join(" ")
    ));
    let docs: Vec<Terms> = candidates
        .iter()
        .map(|m| Terms::new(&format!("{} {}", m.applies_when.context, m.summary)))
        .collect();
    let idf = inverse_document_frequency(&docs);
    let direct: Vec<f64> = docs
        .iter()
        .map(|d| direct_score(d, &wanted, &idf))
        .collect();
    let scores = with_link_boost(candidates, &direct);
    let mut scored: Vec<(&MemoryRecord, f64)> = candidates
        .iter()
        .zip(scores)
        .filter(|(_, score)| *score > 0.0)
        .collect();
    scored.sort_by(|(a, sa), (b, sb)| {
        sb.total_cmp(sa)
            .then(b.confirmed_runs.cmp(&a.confirmed_runs))
            .then(b.updated_at.cmp(&a.updated_at))
            .then(a.memory_id.cmp(&b.memory_id))
    });
    scored.into_iter().map(|(m, _)| m).collect()
}

fn inverse_document_frequency(docs: &[Terms]) -> BTreeMap<&str, f64> {
    let mut df: BTreeMap<&str, usize> = BTreeMap::new();
    for term in docs.iter().flat_map(|d| d.unigrams.iter()) {
        *df.entry(term.as_str()).or_default() += 1;
    }
    let n = docs.len() as f64;
    df.into_iter()
        .map(|(term, count)| (term, (1.0 + n / count as f64).ln()))
        .collect()
}

fn direct_score(doc: &Terms, wanted: &Terms, idf: &BTreeMap<&str, f64>) -> f64 {
    let weight = |t: &String| idf.get(t.as_str()).copied().unwrap_or(0.0);
    let unigrams: f64 = doc
        .unigrams
        .intersection(&wanted.unigrams)
        .map(weight)
        .sum();
    let bigrams: f64 = doc
        .bigrams
        .intersection(&wanted.bigrams)
        .map(|(a, b)| weight(a) + weight(b))
        .sum();
    unigrams + bigrams
}

fn with_link_boost(candidates: &[MemoryRecord], direct: &[f64]) -> Vec<f64> {
    let matched: HashMap<i64, f64> = candidates
        .iter()
        .zip(direct)
        .filter(|(_, score)| **score > 0.0)
        .map(|(m, score)| (m.memory_id, *score))
        .collect();
    candidates
        .iter()
        .zip(direct)
        .map(|(m, score)| match *score > 0.0 {
            true => *score,
            false => LINK_BOOST_SHARE * best_neighbour(m, &matched),
        })
        .collect()
}

fn best_neighbour(memory: &MemoryRecord, matched: &HashMap<i64, f64>) -> f64 {
    memory
        .links
        .iter()
        .map(|l| match l.from_memory_id == memory.memory_id {
            true => l.to_memory_id,
            false => l.from_memory_id,
        })
        .filter_map(|id| matched.get(&id).copied())
        .fold(0.0, f64::max)
}

fn index_entry(memory: &MemoryRecord) -> ClaimIndexEntry {
    let runs = memory.confirmed_runs;
    ClaimIndexEntry {
        memory_id: memory.memory_id,
        kind: memory.content.kind(),
        confidence_label: format!(
            "confirmed in {runs} run{}",
            if runs == 1 { "" } else { "s" }
        ),
        summary: memory
            .summary
            .lines()
            .next()
            .unwrap_or_default()
            .to_string(),
        compact_citation: compact_citation(&memory.citations),
        provenance_label: memory.provenance_label.clone(),
    }
}

fn compact_citation(citations: &[Citation]) -> String {
    let Some(first) = citations.first() else {
        return "no citation".to_string();
    };
    let text = format!("{} {}", first.kind.as_str(), first.reference);
    match citations.len() - 1 {
        0 => text,
        more => format!("{text} +{more} more"),
    }
}

fn record_impressions(
    store: &MemoryStore,
    query: &RecallQuery,
    entries: &[ClaimIndexEntry],
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut conn = open_writer(store)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .context("taking the memory store's write lock")?;
    let shown_at = now_stamp();
    for entry in entries {
        tx.execute(
            "INSERT INTO memory_impressions (run_id, task_id, attempt, memory_id, shown_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                query.run_id,
                query.task_id,
                query.attempt,
                entry.memory_id,
                shown_at
            ],
        )
        .with_context(|| format!("recording that memory {} was shown", entry.memory_id))?;
    }
    tx.commit().context("committing to the memory store")?;
    Ok(())
}

pub fn render_claim_index(result: &ClaimRecallResult) -> String {
    if result.entries.is_empty() {
        return EMPTY_INDEX.to_string();
    }
    let shown = result.entries.len();
    let mut lines = vec![
        format!(
            "Memory: on ({shown} of {} matching memories for this task).",
            result.total_matches
        ),
        OUTRANK.to_string(),
    ];
    if result.creative {
        lines.push(CONSTRAINTS.to_string());
    }
    lines.extend(result.entries.iter().map(render_entry));
    let omitted = result.total_matches.saturating_sub(shown);
    if omitted > 0 {
        lines.push(format!(
            "{omitted} more matching memories are not shown. List them with: horch memory list --status active"
        ));
    }
    lines.join("\n")
}

fn render_entry(entry: &ClaimIndexEntry) -> String {
    let marker = entry
        .provenance_label
        .as_deref()
        .unwrap_or(&entry.confidence_label);
    format!(
        "- #{} {} [{marker}] {} ({})",
        entry.memory_id,
        entry.kind.as_str(),
        entry.summary,
        entry.compact_citation
    )
}
