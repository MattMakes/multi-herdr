use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, Utc};
use serde::Serialize;

use super::plan::{self, ContendedResource, SerialChain};
use super::replay::{paths_overlap, seconds};
use super::types::{
    AllowedFile, BoardParams, BoardScope, ChainDive, DiveStep, DiveWorker, Fact, FanOutGroup,
    ProjectHistory, ResourceDive, RunSnapshot, TaskDive, TaskRow, TaskState, TrailItem, WaitKind,
    WaitSegment, SCHEMA_VERSION,
};
use super::{board_task, facts, header, Index};
use crate::taskledger::contention::causes::{remedy_for, ResourceCause};

const TRAIL_CHARS: usize = 240;
const DONE_CHARS: usize = 4000;
const CHANGED_CAP: usize = 60;
const CHAIN_PREFIX: &str = "chain:";
const ROUTINE_KINDS: [&str; 11] = [
    "added",
    "claimed",
    "step_started",
    "step_passed",
    "land_started",
    "landed",
    "cleaned",
    "session",
    "exited",
    "pr_updated",
    "imported",
];
pub(super) const LONGEST: &str = "longest";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TimingSplit {
    pub wait_s: u64,
    pub work_s: u64,
    pub landing_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiveWorktree {
    pub path: String,
    pub branch: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnUse {
    pub unused_own: Vec<String>,
    pub outside_own: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResourceTask {
    pub id: String,
    pub label: String,
    pub seq: i64,
    pub title: String,
    pub persona: Option<String>,
    pub changed_in_path: Option<usize>,
    pub waited_on: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiveCause {
    pub name: ResourceCause,
    pub evidence: String,
    pub remedy: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaitPair {
    pub waiting: String,
    pub holding: String,
    pub wait_s: u64,
    pub overlaps: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hotspot {
    pub runs: usize,
    pub runs_touching: usize,
    pub tasks: usize,
    pub wait_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainItem {
    pub id: String,
    pub count: Option<usize>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiveLink {
    pub wait_s: u64,
    pub shared: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupMember {
    pub state: TaskState,
    pub wait_s: u64,
    pub work_s: u64,
}

pub(super) fn task_dive(index: &Index<'_>, task: &TaskRow, params: &BoardParams) -> TaskDive {
    let id = task.task_id.as_str();
    let snapshot = index.snapshot;
    let changed = facts::fact_task_changed_files(index, task);
    TaskDive {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        run: header(&snapshot.run),
        task: board_task(index, task),
        trail: trail(index, task),
        workers: workers(snapshot, id),
        steps: steps(snapshot, id),
        check_first_pass: snapshot.check_first_pass(id),
        summary: task.summary.as_deref().map(|s| capped(s, DONE_CHARS)),
        timing: timing_split(index, task),
        worktree: worktree(snapshot, id),
        waits: facts::fact_task_wait_reasons(index, task),
        changed_total: recorded_len(&changed),
        own_use: own_use(own_of(index, id), &changed),
        changed_files: first_changed(changed),
        recorded_waits: facts::fact_task_recorded_waits(index, task),
        holds: facts::fact_task_holds(index, task),
        questions: facts::fact_task_questions(index, task),
        conflicts: facts::fact_conflict_files(index, task),
        compactions: facts::fact_task_compactions(index, task),
        estimate: facts::fact_task_estimate(task),
        files: task_files(snapshot, id),
    }
}

pub(super) fn resource_dive(
    index: &Index<'_>,
    path: &str,
    history: &ProjectHistory,
    params: &BoardParams,
) -> ResourceDive {
    let verdict = plan::plan_verdict(index.snapshot, history, params);
    let contended = verdict.resources.iter().find(|r| r.path == path);
    let waits = ResourceWaits::new(index, path);
    ResourceDive {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        run: header(&index.snapshot.run),
        path: path.to_string(),
        scope: params.scope,
        tasks: resource_tasks(index, path, &waits),
        causes: contended.map(dive_causes).unwrap_or_default(),
        remedy: contended.map(|r| r.remedy),
        god_file: contended.and_then(|r| r.god_file.clone()),
        waited_on: waits.ranked_pairs(index),
        hotspot: Fact::recorded(hotspot(index, path, history, params)),
    }
}

pub(super) fn chain_dive(index: &Index<'_>, id: &str, params: &BoardParams) -> Option<ChainDive> {
    let key = id.strip_prefix(CHAIN_PREFIX).unwrap_or(id);
    let (tasks, items, links) = if key == LONGEST {
        longest_flow(index)
    } else {
        serial_flow(index, &serial_chain(index, key, params)?)
    };
    let shared: BTreeSet<String> = links.iter().flat_map(|l| l.shared.clone()).collect();
    Some(ChainDive {
        schema_version: SCHEMA_VERSION,
        generated_at: params.now,
        run: header(&index.snapshot.run),
        id: key.to_string(),
        tasks,
        items,
        total_wait_s: links.iter().map(|l| l.wait_s).sum(),
        links,
        shared: shared.into_iter().collect(),
    })
}

pub(super) fn fan_out_groups(index: &Index<'_>) -> Vec<FanOutGroup> {
    index
        .groups
        .iter()
        .map(|group| FanOutGroup {
            members: group
                .tasks
                .iter()
                .filter_map(|id| index.tasks.get(id.as_str()))
                .map(|task| group_member(index, task))
                .collect(),
            ..group.clone()
        })
        .collect()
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

fn trail(index: &Index<'_>, task: &TaskRow) -> Vec<TrailItem> {
    let mut items: Vec<TrailItem> = ticket_item(task).into_iter().collect();
    items.extend(
        index
            .events
            .get(task.task_id.as_str())
            .into_iter()
            .flatten()
            .filter(|e| e.kind != "woke" && e.at <= index.at)
            .map(|e| trail_item(e.at, &e.kind, &e.text)),
    );
    items.extend(handoff_items(index, &task.task_id));
    items.sort_by_key(|item| item.at);
    items
}

fn ticket_item(task: &TaskRow) -> Option<TrailItem> {
    let file = task.task_file.as_deref()?;
    Some(trail_item(task.created_at, "ticket", file))
}

fn handoff_items(index: &Index<'_>, task: &str) -> Vec<TrailItem> {
    index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(task))
        .filter_map(|w| Some((w.ended_at.or(w.claimed_at)?, w.handoff_path.as_deref()?)))
        .filter(|(at, _)| *at <= index.at)
        .map(|(at, path)| trail_item(at, "handoff", path))
        .collect()
}

fn trail_item(at: DateTime<Utc>, kind: &str, text: &str) -> TrailItem {
    let text = if ROUTINE_KINDS.contains(&kind) {
        String::new()
    } else {
        capped(text, TRAIL_CHARS)
    };
    TrailItem {
        at,
        kind: kind.to_string(),
        text,
    }
}

fn capped(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

fn workers(snapshot: &RunSnapshot, task: &str) -> Vec<DiveWorker> {
    snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(task))
        .map(|w| DiveWorker {
            worker_id: w.worker_id.clone(),
            role: w.role.clone(),
            attempt: w.attempt,
            status: w.status.clone(),
            record_id: w.legacy_record_id.clone(),
            claimed_at: w.claimed_at,
            ended_at: w.ended_at,
        })
        .collect()
}

fn steps(snapshot: &RunSnapshot, task: &str) -> Vec<DiveStep> {
    snapshot
        .steps
        .iter()
        .filter(|s| s.task_id == task)
        .map(|s| DiveStep {
            name: s.name.clone(),
            status: s.status.clone(),
            started_at: s.started_at,
            ended_at: s.ended_at,
        })
        .collect()
}

fn timing_split(index: &Index<'_>, task: &TaskRow) -> TimingSplit {
    let id = task.task_id.as_str();
    let end = task
        .finished_at
        .filter(|f| *f <= index.at)
        .unwrap_or(index.at);
    let claimed = index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(id))
        .filter_map(|w| w.claimed_at)
        .min()
        .map_or(end, |c| c.min(end));
    let landing = index
        .events
        .get(id)
        .into_iter()
        .flatten()
        .find(|e| e.kind == "land_started" && e.at <= end)
        .map_or(end, |e| e.at.max(claimed));
    TimingSplit {
        wait_s: seconds(task.created_at, claimed),
        work_s: seconds(claimed, landing),
        landing_s: seconds(landing, end),
    }
}

fn worktree(snapshot: &RunSnapshot, task: &str) -> Option<DiveWorktree> {
    snapshot
        .worktrees_of(task)
        .max_by_key(|w| (w.landed_at, w.worktree_id.as_str()))
        .map(|w| DiveWorktree {
            path: w.path.clone(),
            branch: w.branch.clone(),
            status: w.status.clone(),
        })
}

fn own_of<'a>(index: &'a Index<'_>, task: &str) -> &'a [&'a str] {
    index.own.get(task).map_or(&[], Vec::as_slice)
}

fn recorded_len(changed: &Fact<Vec<String>>) -> Option<usize> {
    match changed {
        Fact::Recorded { value } => Some(value.len()),
        Fact::NotRecorded { .. } => None,
    }
}

fn first_changed(changed: Fact<Vec<String>>) -> Fact<Vec<String>> {
    match changed {
        Fact::Recorded { mut value } => {
            value.truncate(CHANGED_CAP);
            Fact::recorded(value)
        }
        missing => missing,
    }
}

fn own_use(own: &[&str], changed: &Fact<Vec<String>>) -> Fact<OwnUse> {
    let files = match changed {
        Fact::Recorded { value } => value,
        Fact::NotRecorded { reason } => return Fact::not_recorded(reason.clone()),
    };
    let covers = |own: &str, file: &str| paths_overlap(own, file);
    Fact::recorded(OwnUse {
        unused_own: own
            .iter()
            .filter(|o| !files.iter().any(|f| covers(o, f)))
            .map(|o| o.to_string())
            .collect(),
        outside_own: files
            .iter()
            .filter(|f| !own.iter().any(|o| covers(o, f)))
            .take(CHANGED_CAP)
            .cloned()
            .collect(),
    })
}

fn task_files(snapshot: &RunSnapshot, task: &str) -> Vec<AllowedFile> {
    match facts::fact_run_allowed_files(snapshot) {
        Fact::Recorded { value } => value
            .into_iter()
            .filter(|f| f.task.as_deref() == Some(task))
            .collect(),
        Fact::NotRecorded { .. } => Vec::new(),
    }
}

fn group_member(index: &Index<'_>, task: &TaskRow) -> GroupMember {
    let split = timing_split(index, task);
    GroupMember {
        state: index
            .states
            .get(task.task_id.as_str())
            .map_or(TaskState::Queued, |s| s.state),
        wait_s: split.wait_s,
        work_s: split.work_s + split.landing_s,
    }
}

fn needs(index: &Index<'_>, task: &str, path: &str) -> bool {
    own_of(index, task).iter().any(|p| paths_overlap(p, path))
}

fn flow_item(index: &Index<'_>, task: &str) -> String {
    index
        .group_of
        .get(task)
        .cloned()
        .unwrap_or_else(|| task.to_string())
}

struct ResourceWaits {
    edges: Vec<(String, String, u64)>,
}

impl ResourceWaits {
    fn new(index: &Index<'_>, path: &str) -> ResourceWaits {
        let mut edges = Vec::new();
        for task in index
            .visible
            .iter()
            .filter(|t| needs(index, &t.task_id, path))
        {
            let Fact::Recorded { value } = facts::fact_task_wait_reasons(index, task) else {
                continue;
            };
            for segment in value
                .segments
                .iter()
                .filter(|s| s.kind == WaitKind::OwnOverlap)
            {
                edges.extend(segment_edges(index, &task.task_id, segment, path));
            }
        }
        ResourceWaits { edges }
    }

    fn holders_of(&self, task: &str) -> Vec<String> {
        let holders: BTreeSet<&String> = self
            .edges
            .iter()
            .filter(|(waiting, _, _)| waiting == task)
            .map(|(_, holder, _)| holder)
            .collect();
        holders.into_iter().cloned().collect()
    }

    fn ranked_pairs(&self, index: &Index<'_>) -> Vec<WaitPair> {
        let mut pairs: BTreeMap<(String, String), (u64, u64)> = BTreeMap::new();
        for (waiting, holder, wait_s) in &self.edges {
            let mut key = (flow_item(index, waiting), flow_item(index, holder));
            if key.0 == key.1 {
                key = (waiting.clone(), holder.clone());
            }
            let entry = pairs.entry(key).or_default();
            entry.0 += wait_s;
            entry.1 += 1;
        }
        let mut ranked: Vec<WaitPair> = pairs
            .into_iter()
            .map(|((waiting, holding), (wait_s, overlaps))| WaitPair {
                waiting,
                holding,
                wait_s,
                overlaps,
            })
            .collect();
        ranked.sort_by_key(|a| std::cmp::Reverse((a.wait_s, a.overlaps)));
        ranked
    }
}

fn segment_edges(
    index: &Index<'_>,
    waiting: &str,
    segment: &WaitSegment,
    path: &str,
) -> Vec<(String, String, u64)> {
    let holders: Vec<&String> = segment
        .holders
        .iter()
        .filter(|h| needs(index, h, path))
        .collect();
    let count = holders.len() as u64;
    holders
        .into_iter()
        .zip(0u64..)
        .map(|(holder, n)| {
            let share = segment.duration_s / count + u64::from(n < segment.duration_s % count);
            (waiting.to_string(), holder.clone(), share)
        })
        .collect()
}

fn resource_tasks(index: &Index<'_>, path: &str, waits: &ResourceWaits) -> Vec<ResourceTask> {
    index
        .visible
        .iter()
        .filter(|t| needs(index, &t.task_id, path))
        .map(|t| ResourceTask {
            id: t.task_id.clone(),
            label: t.label(),
            seq: t.seq,
            title: t.title.clone(),
            persona: t.primary_persona.clone(),
            changed_in_path: changed_in_path(index, t, path),
            waited_on: waits.holders_of(&t.task_id),
        })
        .collect()
}

fn changed_in_path(index: &Index<'_>, task: &TaskRow, path: &str) -> Option<usize> {
    match facts::fact_task_changed_files(index, task) {
        Fact::Recorded { value } => Some(value.iter().filter(|f| paths_overlap(path, f)).count()),
        Fact::NotRecorded { .. } => None,
    }
}

fn dive_causes(resource: &ContendedResource) -> Vec<DiveCause> {
    resource
        .causes
        .iter()
        .map(|c| DiveCause {
            name: c.tag,
            evidence: c.evidence.clone(),
            remedy: remedy_for(c.tag, &resource.path, resource.folder),
        })
        .collect()
}

fn hotspot(
    index: &Index<'_>,
    path: &str,
    history: &ProjectHistory,
    params: &BoardParams,
) -> Hotspot {
    let runs: Vec<&RunSnapshot> = std::iter::once(index.snapshot)
        .chain(plan::past_runs(history, params))
        .collect();
    let owners: Vec<usize> = runs.iter().map(|run| owners_in(run, path)).collect();
    let project = BoardParams {
        scope: BoardScope::Project,
        ..params.clone()
    };
    let verdict = plan::plan_verdict(index.snapshot, history, &project);
    Hotspot {
        runs: runs.len(),
        runs_touching: owners.iter().filter(|n| **n > 0).count(),
        tasks: owners.iter().sum(),
        wait_s: verdict
            .resources
            .iter()
            .find(|r| r.path == path)
            .map_or(0, |r| r.wait_s),
    }
}

fn owners_in(run: &RunSnapshot, path: &str) -> usize {
    let counted: BTreeSet<&str> = run
        .tasks
        .iter()
        .filter(|t| t.is_counted_work())
        .map(|t| t.task_id.as_str())
        .collect();
    run.files
        .iter()
        .filter(|f| counted.contains(f.task_id.as_str()))
        .filter(|f| f.mode == "own" && paths_overlap(&f.path, path))
        .map(|f| f.task_id.as_str())
        .collect::<BTreeSet<_>>()
        .len()
}

type Flow = (Vec<String>, Vec<ChainItem>, Vec<DiveLink>);

fn serial_chain(index: &Index<'_>, key: &str, params: &BoardParams) -> Option<SerialChain> {
    let run_scope = BoardParams {
        scope: BoardScope::Run,
        ..params.clone()
    };
    let verdict = plan::plan_verdict(index.snapshot, &ProjectHistory::default(), &run_scope);
    let wanted = format!("{CHAIN_PREFIX}{key}");
    verdict.chains.into_iter().find(|c| c.id == wanted)
}

fn serial_flow(index: &Index<'_>, chain: &SerialChain) -> Flow {
    let items: Vec<ChainItem> = chain
        .items
        .iter()
        .map(|i| flow_chain_item(index, i))
        .collect();
    let tasks = chain
        .items
        .iter()
        .flat_map(|item| flow_members(index, item))
        .collect();
    let links = chain
        .links
        .iter()
        .map(|l| DiveLink {
            wait_s: l.wait_s,
            shared: l.shared_paths.clone(),
        })
        .collect();
    (tasks, items, links)
}

fn flow_chain_item(index: &Index<'_>, item: &str) -> ChainItem {
    match index.groups.iter().find(|g| g.id == item) {
        Some(group) => ChainItem {
            id: item.to_string(),
            count: Some(group.tasks.len()),
            title: Some(group.title_pattern.clone()),
        },
        None => ChainItem {
            id: item.to_string(),
            count: None,
            title: task_by_label(index, item).map(|t| t.title.clone()),
        },
    }
}

fn flow_members(index: &Index<'_>, item: &str) -> Vec<String> {
    match index.groups.iter().find(|g| g.id == item) {
        Some(group) => group.tasks.clone(),
        None => task_by_label(index, item)
            .map(|t| t.task_id.clone())
            .into_iter()
            .collect(),
    }
}

fn task_by_label<'a>(index: &Index<'a>, label: &str) -> Option<&'a TaskRow> {
    let seq: i64 = label.strip_prefix("T-")?.parse().ok()?;
    index.visible.iter().copied().find(|t| t.seq == seq)
}

fn longest_flow(index: &Index<'_>) -> Flow {
    let tasks = longest_chain(index);
    let rows: Vec<&TaskRow> = tasks
        .iter()
        .filter_map(|id| index.tasks.get(id.as_str()).copied())
        .collect();
    let items = rows
        .iter()
        .map(|t| ChainItem {
            id: format!("T-{}", t.seq),
            count: None,
            title: Some(t.title.clone()),
        })
        .collect();
    let links = rows
        .windows(2)
        .map(|pair| DiveLink {
            wait_s: link_wait(index, pair[0], pair[1]),
            shared: shared_paths(index, &pair[0].task_id, &pair[1].task_id),
        })
        .collect();
    (tasks, items, links)
}

fn link_wait(index: &Index<'_>, blocker: &TaskRow, task: &TaskRow) -> u64 {
    let Some(done) = blocker.finished_at else {
        return 0;
    };
    let id = task.task_id.as_str();
    let wait_end = index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(id))
        .filter_map(|w| w.claimed_at)
        .min()
        .or(task.finished_at)
        .unwrap_or(index.at);
    let ready = index
        .blockers_of(id)
        .into_iter()
        .map(|b| index.tasks.get(b).and_then(|t| t.finished_at))
        .try_fold(task.created_at, |ready, finished| {
            finished.map(|f| ready.max(f))
        });
    let dependency_end = ready.unwrap_or(wait_end).min(wait_end);
    seconds(task.created_at, done.min(dependency_end))
}

fn shared_paths(index: &Index<'_>, blocker: &str, task: &str) -> Vec<String> {
    let mut shared: BTreeSet<String> = BTreeSet::new();
    for p in own_of(index, blocker) {
        for q in own_of(index, task).iter().filter(|q| paths_overlap(p, q)) {
            let specific = if p.len() >= q.len() { p } else { q };
            shared.insert(specific.to_string());
        }
    }
    shared.into_iter().collect()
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
