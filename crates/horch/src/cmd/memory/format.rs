use horch_core::memory::lifecycle::{MarkRecallOutcome, NeverRecalledItem, ReviewBatch};
use horch_core::memory::model::{MemoryRecallRecord, MemoryRecord};
use horch_core::memory::query::{MemoryDetail, MemoryStats};
use horch_core::memory::staleness::StaleMemory;
use serde_json::{json, Value};

pub(super) fn record_json(m: &MemoryRecord) -> Value {
    json!({
        "memory_id": m.memory_id,
        "kind": m.content.kind().as_str(),
        "status": m.status.as_str(),
        "summary": m.summary,
        "body": m.body,
        "content": m.content,
        "applies_when": m.applies_when,
        "citations": m.citations.iter().map(|c| json!({
            "kind": c.kind.as_str(),
            "reference": c.reference,
            "cited_at": c.cited_at,
        })).collect::<Vec<_>>(),
        "provenance_label": m.provenance_label,
        "confirmed_runs": m.confirmed_runs,
        "recheck_reason": m.recheck_reason.map(|r| r.as_str()),
        "ended_at": m.ended_at,
        "end_reason": m.end_reason,
        "proposed_run_id": m.proposed_run_id,
        "proposed_task_id": m.proposed_task_id,
    })
}

pub(super) fn records_json(records: &[MemoryRecord]) -> Value {
    Value::Array(records.iter().map(record_json).collect())
}

pub(super) fn record_line(m: &MemoryRecord) -> String {
    let mut line = format!(
        "{:>5}  {:<12} {:<13} {}",
        m.memory_id,
        m.content.kind().as_str(),
        m.status.as_str(),
        m.summary
    );
    if let Some(label) = &m.provenance_label {
        line.push_str(&format!(" ({label})"));
    }
    line
}

pub(super) fn records_text(records: &[MemoryRecord], empty: &str) -> String {
    if records.is_empty() {
        return format!("{empty}\n");
    }
    let mut out = format!("{:>5}  {:<12} {:<13} SUMMARY\n", "ID", "KIND", "STATUS");
    for m in records {
        out.push_str(&record_line(m));
        out.push('\n');
    }
    out
}

pub(super) fn recall_json(recall: &MemoryRecallRecord, detail: &MemoryDetail) -> Value {
    json!({
        "recall": recall_record_json(recall),
        "memory": detail,
    })
}

fn recall_record_json(r: &MemoryRecallRecord) -> Value {
    json!({
        "recall_id": r.recall_id,
        "run_id": r.run_id,
        "task_id": r.task_id,
        "worker_id": r.worker_id,
        "memory_id": r.memory_id,
        "recalled_at": r.recalled_at,
        "verdict": r.verdict.map(|v| v.as_str()),
    })
}

pub(super) fn detail_text(detail: &MemoryDetail) -> String {
    let m = &detail.memory;
    let mut out = format!(
        "Memory {} ({}, {})\n{}\n\n{}\n\n",
        m.memory_id,
        m.kind.as_str(),
        m.status.as_str(),
        m.summary,
        detail.body
    );
    if let Some(label) = &detail.provenance_label {
        out.push_str(&format!("Provenance: {label}\n"));
    }
    out.push_str(&scope_text(&m.applies_when));
    out.push_str("Citations:\n");
    for c in &m.citations {
        out.push_str(&format!("  {}:{} ({})\n", c.kind, c.reference, c.cited_at));
    }
    out.push_str(&links_text(detail));
    out
}

fn scope_text(scope: &horch_core::memory::model::AppliesWhen) -> String {
    let mut out = format!("Applies when: {}\n", scope.context);
    for (label, values) in [
        ("languages", &scope.languages),
        ("paths", &scope.path_globs),
        ("task kinds", &scope.task_kinds),
    ] {
        if !values.is_empty() {
            out.push_str(&format!("  {label}: {}\n", values.join(", ")));
        }
    }
    out
}

fn links_text(detail: &MemoryDetail) -> String {
    if detail.links.is_empty() {
        return String::new();
    }
    let mut out = String::from("Linked evidence:\n");
    for l in &detail.links {
        let arrow = if l.outgoing { "->" } else { "<-" };
        out.push_str(&format!(
            "  {} {arrow} {} ({}): {}\n",
            l.kind.as_str(),
            l.memory_id,
            l.memory_kind.as_str(),
            l.summary
        ));
    }
    out
}

pub(super) fn stats_text(s: &MemoryStats) -> String {
    format!(
        "Runs: {} with memory on, {} with memory off\n\
         Shown: {}\n\
         Recalled: {}\n\
         Verdicts: {} helpful, {} harmless, {} harmful\n\
         Memories: {} active, {} proposed, {} seed pending, {} need a re-check, {} never recalled, {} retired\n",
        s.memory_on_runs,
        s.memory_off_runs,
        s.total_shown,
        s.total_recalled,
        s.helpful_count,
        s.harmless_count,
        s.harmful_count,
        s.active_count,
        s.proposed_count,
        s.seed_pending_count,
        s.needs_recheck_count,
        s.never_recalled_count,
        s.retired_count,
    )
}

pub(super) fn mark_line(o: &MarkRecallOutcome) -> String {
    let verdict = o.recall.verdict.map_or("unmarked", |v| v.as_str());
    let mut line = format!(
        "Recall {} marked {verdict}. Memory {}: {} helpful, {} harmless, {} harmful in {} recalls.",
        o.recall.recall_id, o.recall.memory_id, o.helpful, o.harmless, o.harmful, o.total_recalls
    );
    if o.moved_to_recheck {
        line.push_str(" It now needs a re-check.");
    }
    line
}

pub(super) fn stale_json(moved: &[StaleMemory], needs_recheck: &[MemoryRecord]) -> Value {
    json!({
        "moved": moved.iter().map(|s| json!({
            "memory_id": s.memory_id,
            "reason": s.reason.as_str(),
        })).collect::<Vec<_>>(),
        "needs_recheck": records_json(needs_recheck),
    })
}

pub(super) fn stale_text(moved: &[StaleMemory], needs_recheck: &[MemoryRecord]) -> String {
    let mut out = match moved.len() {
        0 => String::from("No active memory has a changed cited file.\n"),
        n => format!("{n} memories moved to needs_recheck:\n"),
    };
    for s in moved {
        out.push_str(&format!("{:>5}  {}\n", s.memory_id, s.reason.as_str()));
    }
    out.push('\n');
    out.push_str(&records_text(needs_recheck, "No memory needs a re-check."));
    if !needs_recheck.is_empty() {
        out.push_str(
            "Act on each with: horch memory recheck --reconfirm <id>, --rewrite <id> or --retire <id> --reason \"<why>\"\n",
        );
    }
    out
}

pub(super) struct BatchView<'a> {
    pub(super) batch: &'a ReviewBatch,
    pub(super) needs_recheck: &'a [MemoryRecord],
    pub(super) seed: Option<&'a [MemoryRecord]>,
}

pub(super) fn batch_json(v: &BatchView) -> Value {
    json!({
        "run_id": v.batch.run_id,
        "proposals": records_json(&v.batch.proposals),
        "unmarked_recalls": v.batch.unmarked_recalls.iter().map(recall_record_json).collect::<Vec<_>>(),
        "never_recalled": v.batch.never_recalled.iter().map(never_json).collect::<Vec<_>>(),
        "needs_recheck": records_json(v.needs_recheck),
        "seed_pending": v.seed.map(records_json),
    })
}

fn never_json(n: &NeverRecalledItem) -> Value {
    json!({
        "memory_id": n.memory_id,
        "kind": n.kind.as_str(),
        "summary": n.summary,
        "since": n.since,
        "unmatched_runs": n.unmatched_runs,
    })
}

pub(super) fn batch_text(v: &BatchView) -> String {
    let b = v.batch;
    let mut out = format!("Memory review for run {}\n\n", b.run_id);
    out.push_str(&section(
        "Recalls to mark (--mark <recall>=helpful|harmless|harmful)",
        b.unmarked_recalls.iter().map(|r| {
            format!(
                "{:>5}  memory {} in task {} by {}",
                r.recall_id, r.memory_id, r.task_id, r.worker_id
            )
        }),
    ));
    out.push_str(&section(
        "Proposals (--approve <id>, --edit <id>, --reject <id>=<reason>)",
        b.proposals.iter().map(record_line),
    ));
    out.push_str(&section(
        "Never recalled in 10 runs (--keep <id>, --retire <id>=<reason>, horch memory abstract)",
        b.never_recalled
            .iter()
            .map(|n| format!("{:>5}  {:<12} {}", n.memory_id, n.kind.as_str(), n.summary)),
    ));
    out.push_str(&section(
        "Need a re-check (--reconfirm <id>, --retire <id>=<reason>)",
        v.needs_recheck.iter().map(record_line),
    ));
    if let Some(seed) = v.seed {
        out.push_str(&section(
            "Book seed principles (--approve <id>, --edit <id>, --reject <id>=<reason>)",
            seed.iter().map(record_line),
        ));
    }
    out
}

fn section(title: &str, lines: impl Iterator<Item = String>) -> String {
    let lines: Vec<String> = lines.collect();
    let body = match lines.is_empty() {
        true => "  none".to_string(),
        false => lines.join("\n"),
    };
    format!("{title}:\n{body}\n\n")
}
