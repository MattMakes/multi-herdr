use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;

use super::{Map, MapItem, Problem};
use crate::taskledger::contention::causes::{
    classify_resource, find_serial_chains, find_unblocked_overlaps, Classification, ContentionNode,
    ResourceEvidence, SerialChain,
};
use crate::taskledger::contention::git_history::GodFileHistory;
use crate::taskledger::contention::god_files::{
    detect_god_files, GitSourceStatus, GodFileEvidence, GodFileInput, GodFileMode, GodFileWatch,
    MapSignal,
};
use crate::taskledger::contention::grouping::{
    propose_worktree_groups, GroupOverlapError, GroupingTask, IsolatedTaskNote, ProposedGroup,
    WorktreeOverride, WorktreeSummary, MAX_GROUP_SIZE,
};
use crate::taskledger::model::{WorkKind, WorktreeMode};

const HOTSPOT_OWNERS: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParallelismReport {
    pub task_count: usize,
    pub waves: Vec<WaveSummary>,
    pub worktree_summary: WorktreeSummary,
    pub worktree_groups: Vec<ProposedGroup>,
    pub isolated_tasks: Vec<IsolatedTaskNote>,
    pub group_overlap_errors: Vec<GroupOverlapError>,
    pub god_file_evidence: Vec<GodFileEvidence>,
    pub god_file_watch: Vec<GodFileWatch>,
    pub git_source_status: GitSourceStatus,
    pub serial_chains: Vec<SerialChain>,
    pub plain_chains: usize,
    pub hotspots: Vec<HotspotEntry>,
    pub exclusive_tasks: Vec<ExclusiveEntry>,
    pub unblocked_overlaps: Vec<UnblockedOverlapEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaveSummary {
    pub wave: usize,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HotspotEntry {
    pub path: String,
    pub owners: Vec<String>,
    pub classification: Classification,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExclusiveEntry {
    pub key: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnblockedOverlapEntry {
    pub first: String,
    pub second: String,
    pub paths: Vec<String>,
}

pub fn analyze_map(map: &Map, history: &GodFileHistory) -> ParallelismReport {
    let edges = blocker_edges(&map.items);
    let waves = topological_waves(map.items.len(), &edges);
    let nodes = contention_nodes(&map.items);
    let timed_edges: Vec<(usize, usize, u64)> = edges.iter().map(|&(a, b)| (a, b, 0)).collect();
    let chains = find_serial_chains(&nodes, &timed_edges);
    let grouping = propose_worktree_groups(
        &grouping_tasks(&map.items, &waves),
        &map.worktree_group_judgements,
    );
    let owners = owners_by_path(&map.items);
    let god_files = detect_god_files(&god_file_input(map, &owners, history));
    ParallelismReport {
        task_count: map.items.len(),
        waves: wave_summaries(&map.items, &waves),
        worktree_summary: grouping.summary,
        worktree_groups: grouping.groups,
        isolated_tasks: grouping.isolated,
        group_overlap_errors: grouping.errors,
        god_file_evidence: god_files.evidence,
        god_file_watch: god_files.watch,
        git_source_status: history.git.status.clone(),
        hotspots: hotspots(&owners, &chains.chains, &map.items),
        serial_chains: chains.chains,
        plain_chains: chains.plain_chains,
        exclusive_tasks: exclusive_tasks(&map.items),
        unblocked_overlaps: unblocked_overlaps(&nodes, &edges),
    }
}

fn blocker_edges(items: &[MapItem]) -> Vec<(usize, usize)> {
    let index: BTreeMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(i, item)| (item.key.as_str(), i))
        .collect();
    items
        .iter()
        .enumerate()
        .flat_map(|(blocked, item)| {
            item.task
                .blocked_by
                .iter()
                .filter_map(|key| index.get(key.as_str()))
                .map(move |&blocker| (blocker, blocked))
        })
        .collect()
}

fn topological_waves(count: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut waves = vec![1; count];
    for _ in 0..count {
        for &(blocker, blocked) in edges {
            waves[blocked] = waves[blocked].max(waves[blocker] + 1).min(count);
        }
    }
    waves
}

fn contention_nodes(items: &[MapItem]) -> Vec<ContentionNode> {
    items
        .iter()
        .map(|item| ContentionNode {
            id: item.row_key.clone(),
            own: item.task.own.clone(),
        })
        .collect()
}

fn authored_key(items: &[MapItem], key: &str) -> String {
    items
        .iter()
        .find(|item| item.key == key)
        .map_or(key, |item| item.row_key.as_str())
        .to_string()
}

fn grouping_tasks(items: &[MapItem], waves: &[usize]) -> Vec<GroupingTask> {
    items
        .iter()
        .zip(waves)
        .map(|(item, &wave)| {
            let mut blockers: Vec<String> = item
                .task
                .blocked_by
                .iter()
                .map(|key| authored_key(items, key))
                .collect();
            blockers.sort();
            GroupingTask {
                key: item.row_key.clone(),
                wave,
                blockers,
                own: item.task.own.clone(),
                parallel: item.task.parallel,
                is_report: item.task.work_kind == Some(WorkKind::Report),
                check: item.task.land_check.clone(),
                breaks_down: item.task.breaks_down.clone(),
                worktree_override: item.worktree_override.clone(),
            }
        })
        .collect()
}

fn owners_by_path(items: &[MapItem]) -> BTreeMap<String, Vec<String>> {
    let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for item in items {
        let paths: BTreeSet<&String> = item
            .task
            .own
            .iter()
            .filter(|path| !item.task.breaks_down.contains(path))
            .collect();
        for path in paths {
            owners
                .entry(path.clone())
                .or_default()
                .push(item.row_key.clone());
        }
    }
    owners
}

fn god_file_input(
    map: &Map,
    owners: &BTreeMap<String, Vec<String>>,
    history: &GodFileHistory,
) -> GodFileInput {
    let mut signals: BTreeMap<String, MapSignal> = BTreeMap::new();
    for (path, keys) in owners {
        signals.entry(path.clone()).or_default().owners = keys.clone();
    }
    for (path, judgement) in &map.god_file_judgements {
        signals.entry(path.clone()).or_default().written_judgement = Some(judgement.clone());
    }
    GodFileInput {
        mode: GodFileMode::MapCheck,
        known_folders: owners
            .keys()
            .filter(|p| p.ends_with('/'))
            .cloned()
            .collect(),
        map: signals,
        ledger: history.ledger.signals(),
        git: history.git.files.clone(),
        git_status: history.git.status.clone(),
    }
}

fn wave_summaries(items: &[MapItem], waves: &[usize]) -> Vec<WaveSummary> {
    let mut keys_by_wave: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (item, &wave) in items.iter().zip(waves) {
        keys_by_wave
            .entry(wave)
            .or_default()
            .push(item.row_key.clone());
    }
    keys_by_wave
        .into_iter()
        .map(|(wave, keys)| WaveSummary { wave, keys })
        .collect()
}

fn hotspots(
    owners: &BTreeMap<String, Vec<String>>,
    chains: &[SerialChain],
    items: &[MapItem],
) -> Vec<HotspotEntry> {
    owners
        .iter()
        .filter(|(_, keys)| keys.len() >= HOTSPOT_OWNERS)
        .map(|(path, keys)| {
            let evidence = ResourceEvidence {
                path: path.clone(),
                synthetic: None,
                is_folder: path.ends_with('/'),
                distinct_owners: keys.len(),
                overlaps_narrower_child: owners
                    .keys()
                    .any(|child| path.ends_with('/') && child != path && child.starts_with(path)),
                in_serial_chain: chains
                    .iter()
                    .flat_map(|chain| &chain.links)
                    .any(|link| link.shared_paths.contains(path)),
                own_path_counts: items
                    .iter()
                    .filter(|item| keys.contains(&item.row_key))
                    .map(|item| item.task.own.len() as u64)
                    .collect(),
                runtime_diffs: None,
            };
            HotspotEntry {
                path: path.clone(),
                owners: keys.clone(),
                classification: classify_resource(&evidence),
            }
        })
        .collect()
}

fn exclusive_tasks(items: &[MapItem]) -> Vec<ExclusiveEntry> {
    items
        .iter()
        .filter(|item| !item.task.parallel)
        .map(|item| ExclusiveEntry {
            key: item.row_key.clone(),
            title: item.task.title.clone(),
        })
        .collect()
}

fn unblocked_overlaps(
    nodes: &[ContentionNode],
    edges: &[(usize, usize)],
) -> Vec<UnblockedOverlapEntry> {
    find_unblocked_overlaps(nodes, edges)
        .into_iter()
        .map(|pair| UnblockedOverlapEntry {
            first: pair.first,
            second: pair.second,
            paths: pair.paths,
        })
        .collect()
}

pub fn worktree_group_problems(map: &Map, report: &ParallelismReport) -> Vec<Problem> {
    report
        .group_overlap_errors
        .iter()
        .filter_map(|error| {
            let item = map
                .items
                .iter()
                .find(|item| error.keys.contains(&item.row_key))?;
            Some(Problem {
                file: item.task.task_file.clone(),
                line: worktree_line(item),
                problem: error.problem.clone(),
            })
        })
        .collect()
}

fn worktree_line(item: &MapItem) -> usize {
    item.task
        .ticket_snapshot
        .as_deref()
        .and_then(|text| {
            text.lines()
                .position(|l| l.trim().to_lowercase().starts_with("**worktree:**"))
        })
        .map_or(1, |i| i + 1)
}

pub fn apply_worktree_groups(map: &mut Map, report: &ParallelismReport) {
    for item in &mut map.items {
        if item.worktree_override == Some(WorktreeOverride::Shared) {
            item.task.worktree_mode = WorktreeMode::Shared;
        }
        item.task.worktree_group = report
            .worktree_groups
            .iter()
            .find(|group| group.member_keys.contains(&item.row_key))
            .map(|group| group.name.clone());
    }
}

impl fmt::Display for ParallelismReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&render_parallelism_report(self))
    }
}

pub fn render_parallelism_report(report: &ParallelismReport) -> String {
    let mut out = format!(
        "Parallelism report: {} tasks in {} waves\n",
        report.task_count,
        report.waves.len()
    );
    for wave in &report.waves {
        out.push_str(&format!("  Wave {}: {}\n", wave.wave, wave.keys.join(", ")));
    }
    out.push_str(&render_add_map_judgement_summary(report));
    out
}

pub fn render_add_map_judgement_summary(report: &ParallelismReport) -> String {
    format!(
        "  God-file evidence: {} files\n  Worktree groups: {} (at most {MAX_GROUP_SIZE} tasks each)\n",
        report.god_file_evidence.len(),
        report.worktree_groups.len()
    )
}
