use std::collections::BTreeMap;

use super::replay::paths_overlap;
use super::types::{
    BoardParams, ChainDive, DiveStep, DiveWorker, Fact, ResourceDive, TaskDive, TaskRow, TrailItem,
    SCHEMA_VERSION,
};
use super::{board_task, facts, header, Index};

const TRAIL_CHARS: usize = 240;
const DONE_CHARS: usize = 4000;
pub(super) const LONGEST: &str = "longest";

pub(super) fn task_dive(index: &Index<'_>, task: &TaskRow, params: &BoardParams) -> TaskDive {
    let id = task.task_id.as_str();
    let snapshot = index.snapshot;
    let files = match facts::fact_run_allowed_files(snapshot) {
        Fact::Recorded { value } => value
            .into_iter()
            .filter(|f| f.task.as_deref() == Some(id))
            .collect(),
        Fact::NotRecorded { .. } => Vec::new(),
    };
    TaskDive {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        run: header(&snapshot.run),
        task: board_task(index, task),
        trail: trail(index, id),
        workers: snapshot
            .workers
            .iter()
            .filter(|w| w.task_id.as_deref() == Some(id))
            .map(|w| DiveWorker {
                worker_id: w.worker_id.clone(),
                role: w.role.clone(),
                attempt: w.attempt,
                status: w.status.clone(),
                record_id: w.legacy_record_id.clone(),
                claimed_at: w.claimed_at,
                ended_at: w.ended_at,
            })
            .collect(),
        steps: snapshot
            .steps
            .iter()
            .filter(|s| s.task_id == id)
            .map(|s| DiveStep {
                name: s.name.clone(),
                status: s.status.clone(),
                started_at: s.started_at,
                ended_at: s.ended_at,
            })
            .collect(),
        waits: facts::fact_task_wait_reasons(index, task),
        changed_files: facts::fact_task_changed_files(index, task),
        conflicts: facts::fact_conflict_files(task),
        compactions: facts::fact_task_compactions(task),
        messages: facts::fact_task_messages(task),
        estimate: facts::fact_task_estimate(task),
        files,
    }
}

fn trail(index: &Index<'_>, task: &str) -> Vec<TrailItem> {
    index
        .events
        .get(task)
        .into_iter()
        .flatten()
        .filter(|e| e.kind != "woke" && e.at <= index.at)
        .map(|e| {
            let cap = if e.kind == "done" {
                DONE_CHARS
            } else {
                TRAIL_CHARS
            };
            TrailItem {
                at: e.at,
                kind: e.kind.clone(),
                text: e.text.chars().take(cap).collect(),
            }
        })
        .collect()
}

pub(super) fn resource_dive(index: &Index<'_>, path: &str, params: &BoardParams) -> ResourceDive {
    let tasks = index
        .visible
        .iter()
        .filter(|t| {
            index
                .own
                .get(t.task_id.as_str())
                .is_some_and(|own| own.iter().any(|p| paths_overlap(p, path)))
        })
        .map(|t| t.task_id.clone())
        .collect();
    ResourceDive {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        run: header(&index.snapshot.run),
        path: path.to_string(),
        scope: params.scope,
        tasks,
    }
}

pub(super) fn chain_dive(index: &Index<'_>, id: &str, params: &BoardParams) -> Option<ChainDive> {
    if id != LONGEST {
        return None;
    }
    Some(ChainDive {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        run: header(&index.snapshot.run),
        id: id.to_string(),
        tasks: longest_chain(index),
    })
}

pub(super) fn longest_chain(index: &Index<'_>) -> Vec<String> {
    let mut memo: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut best: Vec<String> = Vec::new();
    for task in index.visible.iter().filter(|t| t.is_work()) {
        let chain = chain_to(index, &task.task_id, &mut memo, &mut Vec::new());
        if chain.len() > best.len() {
            best = chain;
        }
    }
    best
}

fn chain_to<'a>(
    index: &Index<'a>,
    id: &'a str,
    memo: &mut BTreeMap<&'a str, Vec<String>>,
    visiting: &mut Vec<&'a str>,
) -> Vec<String> {
    if let Some(chain) = memo.get(id) {
        return chain.clone();
    }
    if visiting.contains(&id) {
        return Vec::new();
    }
    visiting.push(id);
    let mut longest: Vec<String> = Vec::new();
    for blocker in index.blockers_of(id) {
        let chain = chain_to(index, blocker, memo, visiting);
        if chain.len() > longest.len() {
            longest = chain;
        }
    }
    visiting.pop();
    longest.push(id.to_string());
    memo.insert(id, longest.clone());
    longest
}
