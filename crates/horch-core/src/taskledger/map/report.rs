use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::team_fields::has_no_teammate as has_no_teammate_in;
use super::{norm, ticket_facts, Map, MapItem, Problem};
use crate::taskledger::contention::causes::{
    classify_resource, counted, find_serial_chains, find_unblocked_overlaps, remedy,
    Classification, ContentionNode, OverlapPair, ResourceCause, ResourceEvidence, SerialChain,
};
use crate::taskledger::contention::git_history::GodFileHistory;
use crate::taskledger::contention::god_files::{
    detect_god_files, GitSignal, GitSourceStatus, GodFileEvidence, GodFileInput,
    GodFileJudgementState, GodFileMode, GodFileWatch, LedgerSignal, MapSignal,
};
use crate::taskledger::contention::grouping::{
    propose_worktree_groups, GroupOverlapError, GroupingResult, GroupingTask, IsolatedTaskNote,
    ProposedGroup, WorktreeGroupJudgement, WorktreeOverride, WorktreeSummary,
};
use crate::taskledger::model::{WorkKind, WorktreeMode};
use crate::taskledger::util::paths_overlap;

const HOTSPOT_OWNERS: usize = 3;
const CHAIN_PATHS_SHOWN: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParallelismReport {
    pub task_count: usize,
    pub dependency_waves: usize,
    pub effective_rounds: usize,
    pub effective_parallel_ratio: f64,
    pub dependency_parallel_ratio: f64,
    pub false_waits: FalseWaits,
    pub conflict_risk: ConflictRisk,
    pub waves: Vec<WaveSummary>,
    pub wave_label_mismatches: Vec<WaveLabelMismatch>,
    pub external_blockers: Vec<ExternalBlockers>,
    pub worktree_summary: WorktreeSummary,
    pub worktree_groups: Vec<ProposedGroup>,
    pub isolated_tasks: Vec<IsolatedTaskNote>,
    pub worktree_notes: Vec<WorktreeNote>,
    pub unread_worktree_notes: Vec<String>,
    pub tasks_without_worktree: Vec<TaskWithoutWorktree>,
    pub group_overlap_errors: Vec<GroupOverlapError>,
    pub god_file_evidence: Vec<GodFileEvidence>,
    pub god_file_watch: Vec<GodFileWatch>,
    pub git_source_status: GitSourceStatus,
    pub serial_chains: Vec<SerialChain>,
    pub plain_chains: usize,
    pub hotspots: Vec<HotspotEntry>,
    pub exclusive_tasks: Vec<ExclusiveEntry>,
    pub unblocked_overlaps: Vec<OverlapPair>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct FalseWaits {
    pub total: usize,
    pub own_overlap: usize,
    pub exclusive: usize,
    pub shared_checkout: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ConflictRisk {
    pub tasks: usize,
    pub overlap_pairs: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WaveSummary {
    pub wave: usize,
    pub keys: Vec<String>,
    pub nominal_width: usize,
    pub concurrent_width: usize,
    pub rounds: usize,
    pub false_waits: FalseWaits,
    pub worktrees: usize,
    pub workers_per_worktree: f64,
    pub groups: Vec<WaveGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaveGroup {
    pub name: String,
    pub tasks: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WaveLabelMismatch {
    pub key: String,
    pub authored_wave: i64,
    pub topological_wave: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExternalBlockers {
    pub key: String,
    pub blockers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorktreeNote {
    pub written: String,
    pub is_group: bool,
    pub keys: Vec<String>,
    pub unknown_keys: Vec<String>,
    pub judgement: String,
    pub shown_by_group: Option<String>,
    pub difference: Option<WorktreeDifference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorktreeDifference {
    pub computed: String,
    pub used_instead: Option<String>,
    pub refusals: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskWithoutWorktree {
    pub key: String,
    pub reason: String,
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

pub fn analyze_map(map: &Map, history: &GodFileHistory) -> ParallelismReport {
    let graph = TaskGraph::of(&map.items);
    let timed_edges: Vec<(usize, usize, u64)> =
        graph.edges.iter().map(|&(a, b)| (a, b, 0)).collect();
    let chains = find_serial_chains(&graph.nodes, &timed_edges);
    let judged = JudgedGrouping::of(&graph, &map.worktree_group_judgements);
    let worktree_notes = judged.notes(&map.worktree_group_judgements);
    let mut grouping = judged.used;
    let tasks_without_worktree = tasks_without_worktree(&map.items);
    grouping
        .isolated
        .retain(|note| !tasks_without_worktree.iter().any(|t| t.key == note.key));
    let god_files = detect_god_files(&god_file_input(map, &graph, history));
    let hotspots = hotspots(&map.items, &chains.chains);
    let unblocked_overlaps = find_unblocked_overlaps(&graph.nodes, &graph.edges);
    let waves = wave_summaries(&graph, &grouping);
    let task_count = map.items.len();
    let effective_rounds = waves.iter().map(|wave| wave.rounds).sum();
    ParallelismReport {
        task_count,
        dependency_waves: waves.len(),
        effective_rounds,
        effective_parallel_ratio: ratio(task_count, effective_rounds),
        dependency_parallel_ratio: ratio(task_count, waves.len()),
        false_waits: total_false_waits(&waves),
        conflict_risk: conflict_risk(&unblocked_overlaps, &hotspots),
        waves,
        wave_label_mismatches: wave_label_mismatches(&graph),
        external_blockers: external_blockers(&map.items),
        worktree_summary: grouping.summary,
        worktree_groups: grouping.groups,
        isolated_tasks: grouping.isolated,
        worktree_notes,
        unread_worktree_notes: map.unread_worktree_group_notes.clone(),
        tasks_without_worktree,
        group_overlap_errors: grouping.errors,
        god_file_evidence: god_files.evidence,
        god_file_watch: god_files.watch,
        git_source_status: history.git.status.clone(),
        serial_chains: chains.chains,
        plain_chains: chains.plain_chains,
        hotspots,
        exclusive_tasks: exclusive_tasks(&map.items),
        unblocked_overlaps,
    }
}

fn ratio(count: usize, per: usize) -> f64 {
    match per {
        0 => 0.0,
        per => count as f64 / per as f64,
    }
}

struct TaskGraph<'a> {
    items: &'a [MapItem],
    nodes: Vec<ContentionNode>,
    edges: Vec<(usize, usize)>,
    waves: Vec<usize>,
    own_overlaps: BTreeMap<(usize, usize), Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum WaitCause {
    Exclusive,
    OwnOverlap,
    SharedCheckout,
}

impl<'a> TaskGraph<'a> {
    fn of(items: &'a [MapItem]) -> Self {
        let nodes: Vec<ContentionNode> = items
            .iter()
            .map(|item| ContentionNode {
                id: item.row_key.clone(),
                own: item.task.own.clone(),
            })
            .collect();
        let edges = blocker_edges(items);
        TaskGraph {
            items,
            waves: longest_paths(items.len(), &edges),
            own_overlaps: own_overlaps(&nodes),
            nodes,
            edges,
        }
    }

    fn row_key(&self, task: usize) -> &str {
        &self.items[task].row_key
    }

    fn row_keys(&self, tasks: impl IntoIterator<Item = usize>) -> Vec<String> {
        let mut keys: Vec<String> = tasks
            .into_iter()
            .map(|task| self.row_key(task).to_string())
            .collect();
        keys.sort();
        keys
    }

    fn shared_paths(&self, a: usize, b: usize) -> &[String] {
        self.own_overlaps
            .get(&(a.min(b), a.max(b)))
            .map_or(&[], Vec::as_slice)
    }

    fn wait_cause(&self, a: usize, b: usize) -> Option<WaitCause> {
        if a == b {
            return None;
        }
        let both = |holds: fn(&MapItem) -> bool| holds(&self.items[a]) && holds(&self.items[b]);
        if !both(|item| item.task.parallel) {
            Some(WaitCause::Exclusive)
        } else if both(uses_shared_checkout) {
            Some(WaitCause::SharedCheckout)
        } else if !self.shared_paths(a, b).is_empty() {
            Some(WaitCause::OwnOverlap)
        } else {
            None
        }
    }

    fn tasks_after(&self, first: usize) -> BTreeSet<usize> {
        let mut after = BTreeSet::new();
        let mut open = vec![first];
        while let Some(task) = open.pop() {
            let blocked = self.edges.iter().filter(|(blocker, _)| *blocker == task);
            open.extend(blocked.map(|&(_, b)| b).filter(|&b| after.insert(b)));
        }
        after
    }

    fn longest_chain(&self, tasks: &[usize], is_link: impl Fn(&[String]) -> bool) -> usize {
        let links: Vec<(usize, usize)> = self
            .edges
            .iter()
            .copied()
            .filter(|(a, b)| tasks.contains(a) && tasks.contains(b))
            .filter(|&(a, b)| is_link(self.shared_paths(a, b)))
            .collect();
        let lengths = longest_paths(self.items.len(), &links);
        let longest = tasks.iter().map(|&task| lengths[task]).max();
        longest.unwrap_or(0).min(tasks.len())
    }
}

fn uses_shared_checkout(item: &MapItem) -> bool {
    item.worktree_override == Some(WorktreeOverride::Shared)
}

fn is_report(item: &MapItem) -> bool {
    item.task.work_kind == Some(WorkKind::Report)
}

fn is_fan_out(item: &MapItem) -> bool {
    let text = item.task.ticket_snapshot.as_deref().unwrap_or_default();
    ticket_facts(text).fan_out.is_some()
}

fn has_no_teammate(item: &MapItem) -> bool {
    has_no_teammate_in(item.task.ticket_snapshot.as_deref().unwrap_or_default())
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

fn longest_paths(count: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut lengths = vec![1; count];
    for _ in 0..count {
        let mut has_changed = false;
        for &(blocker, blocked) in edges {
            let longer = (lengths[blocker] + 1).min(count);
            if longer > lengths[blocked] {
                lengths[blocked] = longer;
                has_changed = true;
            }
        }
        if !has_changed {
            break;
        }
    }
    lengths
}

fn own_overlaps(nodes: &[ContentionNode]) -> BTreeMap<(usize, usize), Vec<String>> {
    let index: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    find_unblocked_overlaps(nodes, &[])
        .into_iter()
        .map(|pair| {
            let (a, b) = (index[pair.first.as_str()], index[pair.second.as_str()]);
            ((a.min(b), a.max(b)), pair.paths)
        })
        .collect()
}

fn grouping_tasks(graph: &TaskGraph) -> Vec<GroupingTask> {
    graph
        .items
        .iter()
        .zip(&graph.waves)
        .map(|(item, &wave)| GroupingTask {
            key: item.row_key.clone(),
            wave,
            blockers: authored_blockers(graph.items, item),
            own: item.task.own.clone(),
            parallel: item.task.parallel,
            is_report: is_report(item),
            is_fan_out: is_fan_out(item) || has_no_teammate(item),
            check: item.task.land_check.clone(),
            breaks_down: item.task.breaks_down.clone(),
            worktree_override: item.worktree_override.clone(),
        })
        .collect()
}

type WrittenGroups = BTreeMap<String, WorktreeGroupJudgement>;

struct JudgedGrouping<'a> {
    items: &'a [MapItem],
    refusals: BTreeMap<String, Vec<String>>,
    computed: GroupingResult,
    used: GroupingResult,
}

impl<'a> JudgedGrouping<'a> {
    fn of(graph: &TaskGraph<'a>, written: &WrittenGroups) -> Self {
        let tasks = grouping_tasks(graph);
        let mut followed = written_for_known_tasks(graph.items, written);
        let refusals = written_group_refusals(&tasks, &followed);
        followed.retain(|name, _| !refusals.contains_key(name));
        JudgedGrouping {
            items: graph.items,
            refusals,
            computed: propose_worktree_groups(&tasks, &WrittenGroups::new()),
            used: propose_worktree_groups(&with_written_overrides(&tasks, &followed), &followed),
        }
    }

    fn notes(&self, written: &WrittenGroups) -> Vec<WorktreeNote> {
        let mut notes: Vec<WorktreeNote> = written
            .iter()
            .map(|(name, judgement)| self.note(name, judgement))
            .collect();
        notes.sort_by_key(|note| !note.is_group);
        notes
    }

    fn note(&self, name: &str, judgement: &WorktreeGroupJudgement) -> WorktreeNote {
        let (is_group, keys, reason) = match judgement {
            WorktreeGroupJudgement::Group { keys, reason } => (true, keys, reason),
            WorktreeGroupJudgement::Isolated { keys, reason } => (false, keys, reason),
        };
        let (known_keys, unknown_keys) = split_known_keys(self.items, keys);
        let as_named = |key: &String| row_key_of(self.items, key).unwrap_or(key.clone());
        let named = keys.iter().map(as_named).collect::<Vec<_>>().join(", ");
        let shown_by_group = self.used.groups.iter().find(|group| {
            is_group
                && group.judgement.as_ref() == Some(reason)
                && (group.name == name || has_members(group, &known_keys))
        });
        WorktreeNote {
            written: match is_group {
                true => format!("group {name} ({named})"),
                false => format!("isolated {named}"),
            },
            is_group,
            unknown_keys,
            judgement: reason.clone(),
            shown_by_group: shown_by_group.map(|group| group.name.clone()),
            difference: self.difference(name, is_group, &known_keys),
            keys: known_keys,
        }
    }

    fn difference(
        &self,
        name: &str,
        is_group: bool,
        keys: &[String],
    ) -> Option<WorktreeDifference> {
        let is_as_written = |result: &GroupingResult| match is_group {
            true => result.groups.iter().any(|group| has_members(group, keys)),
            false => !result.groups.iter().any(|group| holds_any(group, keys)),
        };
        let is_followed = is_as_written(&self.used);
        if keys.is_empty() || (is_followed && is_as_written(&self.computed)) {
            return None;
        }
        Some(WorktreeDifference {
            computed: placement_of(&self.computed, keys),
            used_instead: (!is_followed).then(|| placement_of(&self.used, keys)),
            refusals: self.refusals.get(name).cloned().unwrap_or_default(),
        })
    }
}

fn written_for_known_tasks(items: &[MapItem], written: &WrittenGroups) -> WrittenGroups {
    let mut known = written.clone();
    known.retain(|_, judgement| {
        let (WorktreeGroupJudgement::Group { keys, .. }
        | WorktreeGroupJudgement::Isolated { keys, .. }) = judgement;
        *keys = split_known_keys(items, keys).0;
        !keys.is_empty()
    });
    known
}

fn split_known_keys(items: &[MapItem], keys: &[String]) -> (Vec<String>, Vec<String>) {
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for key in keys {
        match row_key_of(items, key) {
            Some(row_key) => known.push(row_key),
            None => unknown.push(key.clone()),
        }
    }
    (known, unknown)
}

fn row_key_of(items: &[MapItem], key: &str) -> Option<String> {
    let item = items.iter().find(|item| item.key == norm(key))?;
    Some(item.row_key.clone())
}

fn written_group_refusals(
    tasks: &[GroupingTask],
    written: &WrittenGroups,
) -> BTreeMap<String, Vec<String>> {
    let mut refusals: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let tried = propose_worktree_groups(&with_written_overrides(tasks, written), written);
    for error in tried.errors {
        if written.contains_key(&error.group) {
            refusals.entry(error.group).or_default().push(error.problem);
        }
    }
    refusals
}

fn with_written_overrides(tasks: &[GroupingTask], written: &WrittenGroups) -> Vec<GroupingTask> {
    let mut tasks = tasks.to_vec();
    for task in tasks.iter_mut().filter(|t| t.worktree_override.is_none()) {
        task.worktree_override = written_override(&task.key, written);
    }
    tasks
}

fn written_override(key: &String, written: &WrittenGroups) -> Option<WorktreeOverride> {
    let mut group = None;
    for (name, judgement) in written {
        match judgement {
            WorktreeGroupJudgement::Isolated { keys, .. } if keys.contains(key) => {
                return Some(WorktreeOverride::Isolated);
            }
            WorktreeGroupJudgement::Group { keys, .. } if keys.contains(key) => {
                group.get_or_insert_with(|| WorktreeOverride::Group(name.clone()));
            }
            _ => {}
        }
    }
    group
}

fn has_members(group: &ProposedGroup, keys: &[String]) -> bool {
    let keys: BTreeSet<&String> = keys.iter().collect();
    keys.into_iter().eq(&group.member_keys)
}

fn holds_any(group: &ProposedGroup, keys: &[String]) -> bool {
    keys.iter().any(|key| group.member_keys.contains(key))
}

fn placement_of(result: &GroupingResult, keys: &[String]) -> String {
    let groups = result.groups.iter().filter(|group| holds_any(group, keys));
    let isolated: Vec<&str> = result
        .isolated
        .iter()
        .filter(|task| keys.contains(&task.key))
        .map(|task| task.key.as_str())
        .collect();
    let isolated = (!isolated.is_empty()).then(|| format!("isolated {}", isolated.join(", ")));
    let in_shared_checkout: Vec<&str> = keys
        .iter()
        .filter(|key| !result.groups.iter().any(|g| g.member_keys.contains(key)))
        .filter(|key| !result.isolated.iter().any(|task| task.key == **key))
        .map(String::as_str)
        .collect();
    let in_shared_checkout = (!in_shared_checkout.is_empty())
        .then(|| format!("shared checkout {}", in_shared_checkout.join(", ")));
    groups
        .map(|group| format!("group {} ({})", group.name, group.member_keys.join(", ")))
        .chain(isolated)
        .chain(in_shared_checkout)
        .collect::<Vec<_>>()
        .join(", ")
}

fn authored_blockers(items: &[MapItem], item: &MapItem) -> Vec<String> {
    let as_authored = |key: &String| {
        let blocker = items.iter().find(|other| other.key == *key);
        blocker.map_or(key, |other| &other.row_key).clone()
    };
    let mut blockers: Vec<String> = item.task.blocked_by.iter().map(as_authored).collect();
    blockers.sort();
    blockers
}

fn tasks_without_worktree(items: &[MapItem]) -> Vec<TaskWithoutWorktree> {
    items
        .iter()
        .filter_map(|item| {
            let reason = if item.worktree_override == Some(WorktreeOverride::NoWorktree) {
                "Worktree: none"
            } else if is_report(item) {
                "Kind: report"
            } else if is_fan_out(item) {
                "Fan-out"
            } else if has_no_teammate(item) {
                "Orchestrator"
            } else if uses_shared_checkout(item) {
                "Worktree: shared"
            } else {
                return None;
            };
            Some(TaskWithoutWorktree {
                key: item.row_key.clone(),
                reason: reason.into(),
            })
        })
        .collect()
}

fn wave_summaries(graph: &TaskGraph, grouping: &GroupingResult) -> Vec<WaveSummary> {
    let mut tasks_by_wave: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (task, &wave) in graph.waves.iter().enumerate() {
        tasks_by_wave.entry(wave).or_default().push(task);
    }
    tasks_by_wave
        .into_iter()
        .map(|(wave, tasks)| wave_summary(graph, grouping, wave, &tasks))
        .collect()
}

fn wave_summary(
    graph: &TaskGraph,
    grouping: &GroupingResult,
    wave: usize,
    tasks: &[usize],
) -> WaveSummary {
    let rounds = pack_rounds(graph, tasks);
    let widest = widest_round(graph, &rounds);
    let groups: Vec<WaveGroup> = grouping
        .groups
        .iter()
        .filter(|group| group.wave == wave)
        .map(|group| WaveGroup {
            name: group.name.clone(),
            tasks: group.member_keys.len(),
        })
        .collect();
    let is_isolated = |task: &&usize| {
        let key = graph.row_key(**task);
        grouping.isolated.iter().any(|note| note.key == key)
    };
    let isolated = tasks.iter().filter(is_isolated).count();
    let grouped: usize = groups.iter().map(|group| group.tasks).sum();
    let worktrees = groups.len() + isolated;
    WaveSummary {
        wave,
        keys: tasks
            .iter()
            .map(|&t| graph.row_key(t).to_string())
            .collect(),
        nominal_width: tasks.len(),
        concurrent_width: widest.len(),
        rounds: rounds.len(),
        false_waits: false_waits(graph, tasks, widest),
        worktrees,
        workers_per_worktree: ratio(grouped + isolated, worktrees),
        groups,
    }
}

fn pack_rounds(graph: &TaskGraph, tasks: &[usize]) -> Vec<Vec<usize>> {
    let conflicts = |a: usize, b: usize| graph.wait_cause(a, b).is_some();
    let mut ordered = tasks.to_vec();
    ordered.sort_by_cached_key(|&task| {
        let degree = tasks.iter().filter(|&&t| conflicts(task, t)).count();
        let item = &graph.items[task];
        (item.task.parallel, Reverse(degree), &item.row_key)
    });
    let mut rounds: Vec<Vec<usize>> = Vec::new();
    for task in ordered {
        let fullest_free_round = rounds
            .iter_mut()
            .filter(|round| !round.iter().any(|&t| conflicts(task, t)))
            .min_by_key(|round| Reverse(round.len()));
        match fullest_free_round {
            Some(round) => round.push(task),
            None => rounds.push(vec![task]),
        }
    }
    rounds
}

fn widest_round<'a>(graph: &TaskGraph, rounds: &'a [Vec<usize>]) -> &'a [usize] {
    let is_exclusive = |round: &[usize]| round.iter().any(|&t| !graph.items[t].task.parallel);
    rounds
        .iter()
        .min_by_key(|round| (Reverse(round.len()), is_exclusive(round)))
        .map_or(&[], Vec::as_slice)
}

fn false_waits(graph: &TaskGraph, tasks: &[usize], widest: &[usize]) -> FalseWaits {
    let mut waits = FalseWaits::default();
    for &task in tasks.iter().filter(|task| !widest.contains(task)) {
        waits.total += 1;
        match tasks
            .iter()
            .filter_map(|&t| graph.wait_cause(task, t))
            .max()
        {
            Some(WaitCause::SharedCheckout) => waits.shared_checkout += 1,
            Some(WaitCause::OwnOverlap) => waits.own_overlap += 1,
            Some(WaitCause::Exclusive) | None => waits.exclusive += 1,
        }
    }
    waits
}

fn total_false_waits(waves: &[WaveSummary]) -> FalseWaits {
    let sum = |count: fn(&FalseWaits) -> usize| waves.iter().map(|w| count(&w.false_waits)).sum();
    FalseWaits {
        total: sum(|waits| waits.total),
        own_overlap: sum(|waits| waits.own_overlap),
        exclusive: sum(|waits| waits.exclusive),
        shared_checkout: sum(|waits| waits.shared_checkout),
    }
}

fn conflict_risk(overlaps: &[OverlapPair], hotspots: &[HotspotEntry]) -> ConflictRisk {
    let tasks: BTreeSet<&String> = overlaps
        .iter()
        .flat_map(|pair| [&pair.first, &pair.second])
        .chain(hotspots.iter().flat_map(|hotspot| &hotspot.owners))
        .collect();
    ConflictRisk {
        tasks: tasks.len(),
        overlap_pairs: overlaps.len(),
    }
}

fn wave_label_mismatches(graph: &TaskGraph) -> Vec<WaveLabelMismatch> {
    graph
        .items
        .iter()
        .zip(&graph.waves)
        .filter_map(|(item, &topological_wave)| {
            let authored_wave = item.task.wave?;
            (authored_wave != topological_wave as i64).then(|| WaveLabelMismatch {
                key: item.row_key.clone(),
                authored_wave,
                topological_wave,
            })
        })
        .collect()
}

fn external_blockers(items: &[MapItem]) -> Vec<ExternalBlockers> {
    items
        .iter()
        .map(|item| ExternalBlockers {
            key: item.row_key.clone(),
            blockers: item
                .task
                .blocked_by
                .iter()
                .filter(|blocker| blocker.starts_with("T-"))
                .cloned()
                .collect(),
        })
        .filter(|task| !task.blockers.is_empty())
        .collect()
}

fn god_file_input(map: &Map, graph: &TaskGraph, history: &GodFileHistory) -> GodFileInput {
    let own = || map.items.iter().flat_map(|item| &item.task.own);
    let paths: BTreeSet<&String> = own()
        .filter(|path| !path.ends_with('/'))
        .chain(map.items.iter().flat_map(|item| &item.task.breaks_down))
        .chain(map.god_file_judgements.keys())
        .collect();
    let mut ledger = history.ledger.signals();
    for &path in &paths {
        ledger.entry(path.clone()).or_insert(LedgerSignal {
            window_runs: history.ledger.window_runs,
            ..LedgerSignal::default()
        });
    }
    GodFileInput {
        mode: GodFileMode::MapCheck,
        known_folders: own().filter(|path| path.ends_with('/')).cloned().collect(),
        map: paths
            .into_iter()
            .map(|path| (path.clone(), map_signal(map, graph, path)))
            .collect(),
        ledger,
        git: history.git.files.clone(),
        git_status: history.git.status.clone(),
    }
}

fn map_signal(map: &Map, graph: &TaskGraph, path: &String) -> MapSignal {
    let (breakdowns, others): (Vec<usize>, Vec<usize>) =
        (0..map.items.len()).partition(|&task| map.items[task].task.breaks_down.contains(path));
    let owners: Vec<usize> = others
        .into_iter()
        .filter(|&task| {
            let own = &map.items[task].task.own;
            own.iter().any(|entry| paths_overlap(entry, path))
        })
        .collect();
    MapSignal {
        chain_len: graph.longest_chain(&owners, |shared| shared.contains(path)),
        sole_chain_len: graph.longest_chain(&owners, |shared| shared == [path.as_str()]),
        breakdown_tasks: breakdowns
            .into_iter()
            .map(|task| {
                let blocked = graph.row_keys(graph.tasks_after(task));
                (graph.row_key(task).to_string(), blocked)
            })
            .collect(),
        owners: graph.row_keys(owners),
        written_judgement: map.god_file_judgements.get(path).cloned(),
    }
}

fn hotspots(items: &[MapItem], chains: &[SerialChain]) -> Vec<HotspotEntry> {
    let owners = owners_by_path(items);
    let mut hotspots: Vec<HotspotEntry> = owners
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
        .collect();
    hotspots.sort_by_key(|hotspot| Reverse(hotspot.owners.len()));
    hotspots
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
    for keys in owners.values_mut() {
        keys.sort();
    }
    owners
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

pub fn worktree_group_problems(map: &Map, report: &ParallelismReport) -> Vec<Problem> {
    report
        .group_overlap_errors
        .iter()
        .filter_map(|error| {
            let item = map
                .items
                .iter()
                .find(|item| error.keys.contains(&item.row_key))?;
            let is_about_1_ticket = error.keys.len() == 1;
            (!(is_about_1_ticket && ticket_refuses_a_group(item))).then(|| Problem {
                file: item.task.task_file.clone(),
                line: worktree_line(item),
                problem: error.problem.clone(),
            })
        })
        .collect()
}

fn ticket_refuses_a_group(item: &MapItem) -> bool {
    let text = item.task.ticket_snapshot.as_deref().unwrap_or_default();
    !item.task.breaks_down.is_empty() || ticket_facts(text).parallel == Some(false)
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
        let group = report
            .worktree_groups
            .iter()
            .find(|group| group.member_keys.contains(&item.row_key));
        item.task.worktree_mode = match group {
            Some(_) => WorktreeMode::Group,
            None if uses_shared_checkout(item) => WorktreeMode::Shared,
            None => WorktreeMode::Worktree,
        };
        item.task.worktree_group = group.map(|group| group.name.clone());
    }
}

const GOD_FILES_TITLE: &str =
    "God-file evidence (judgement for ticket-writer, orchestrator, operator):";
const GROUPS_TITLE: &str = "Worktree groups (more workers on fewer worktrees):";
const UNJUDGED: &str = "no written judgement yet";

pub fn render_parallelism_report(report: &ParallelismReport) -> String {
    let sections = [
        headline(report),
        section("Waves:", &wave_lines(report), &wave_notes(report)),
        section(GOD_FILES_TITLE, &god_file_lines(report), &[]),
        watch_line(&report.god_file_watch),
        section(
            GROUPS_TITLE,
            &worktree_lines(report),
            &ungrouped_lines(report),
        ),
        section(
            "Serial chains sharing a resource:",
            &serial_chain_lines(&report.serial_chains),
            &serial_chain_notes(report),
        ),
        section(
            "Hotspots (3+ tasks):",
            &hotspot_lines(&report.hotspots),
            &[],
        ),
        section(
            "Exclusive tasks:",
            &exclusive_lines(&report.exclusive_tasks),
            &remedy_note(ResourceCause::ExclusiveTask, &report.exclusive_tasks),
        ),
        section(
            "Unblocked Own overlaps:",
            &overlap_lines(&report.unblocked_overlaps),
            &[],
        ),
    ];
    let body = sections.concat().join("\n  ");
    with_ascii_dashes(&format!("Parallelism report:\n  {body}\n"))
}

pub fn render_add_map_judgement_summary(report: &ParallelismReport) -> String {
    let files: Vec<String> = files_by_judgement(&report.god_file_evidence)
        .iter()
        .flat_map(|files| match files[..] {
            [file] => vec![format!(
                "{} | {}",
                judged_files(files),
                map_source(&file.map)
            )],
            _ => {
                let numbers =
                    |file: &&GodFileEvidence| format!("  {}: {}", file.path, map_source(&file.map));
                let numbers = files.iter().map(numbers);
                std::iter::once(judged_files(files))
                    .chain(numbers)
                    .collect()
            }
        })
        .collect();
    let sections = [
        section(GOD_FILES_TITLE, &files, &[]),
        section(GROUPS_TITLE, &worktree_lines(report), &[]),
    ];
    with_ascii_dashes(&format!("{}\n", sections.concat().join("\n")))
}

fn with_ascii_dashes(text: &str) -> String {
    text.replace(['\u{2013}', '\u{2014}'], "-")
}

fn section(title: &str, findings: &[String], notes: &[String]) -> Vec<String> {
    let none = ["none".to_string()];
    let findings = if findings.is_empty() { &none } else { findings };
    let indented = findings.iter().chain(notes).map(|line| format!("  {line}"));
    std::iter::once(title.to_string()).chain(indented).collect()
}

fn headline(report: &ParallelismReport) -> Vec<String> {
    let waits = &report.false_waits;
    let shared_checkout = match waits.shared_checkout {
        0 => String::new(),
        count => format!(", {count} shared checkout"),
    };
    let trees = &report.worktree_summary;
    vec![
        format!(
            "Parallel ratio: {:.2}x ({:.2}x without false waits) | {} across {} ({})",
            report.effective_parallel_ratio,
            report.dependency_parallel_ratio,
            counted(report.task_count, "task"),
            counted(report.effective_rounds, "round"),
            counted(report.dependency_waves, "wave"),
        ),
        format!(
            "False waits: {} ({} Own overlap, {} exclusive{shared_checkout}) | \
             Conflict risk (parked worktrees): {} ({})",
            counted(waits.total, "task"),
            waits.own_overlap,
            waits.exclusive,
            counted(report.conflict_risk.tasks, "task"),
            counted(report.conflict_risk.overlap_pairs, "unblocked overlap pair"),
        ),
        format!(
            "Worktrees: {} for {} ({:.2} workers/worktree; {} saved vs 1-per-task) | \
             {} ({}), {} isolated",
            counted(trees.worktrees_total, "worktree"),
            counted(trees.worktree_using_tasks, "task"),
            trees.workers_per_worktree,
            trees.worktrees_saved,
            counted(trees.worktree_groups_count, "group"),
            counted(trees.grouped_tasks_count, "task"),
            trees.isolated_tasks_count,
        ),
    ]
}

fn wave_lines(report: &ParallelismReport) -> Vec<String> {
    let line = |wave: &WaveSummary| {
        let groups: Vec<String> = wave
            .groups
            .iter()
            .map(|group| format!("{}: {}", group.name, counted(group.tasks, "task")))
            .collect();
        let groups = match groups.is_empty() {
            true => String::new(),
            false => format!(" [{}]", groups.join(", ")),
        };
        format!(
            "Wave {}: {} ({} concurrent, {}, {}{groups}) - {}",
            wave.wave,
            counted(wave.nominal_width, "task"),
            wave.concurrent_width,
            counted(wave.false_waits.total, "false wait"),
            counted(wave.worktrees, "worktree"),
            wave.keys.join(", "),
        )
    };
    report.waves.iter().map(line).collect()
}

fn wave_notes(report: &ParallelismReport) -> Vec<String> {
    let mismatches = report.wave_label_mismatches.iter().map(|task| {
        format!(
            "note: {} says Wave {}, but its blockers put it in Wave {}",
            task.key, task.authored_wave, task.topological_wave
        )
    });
    let external = report.external_blockers.iter().map(|task| {
        format!(
            "note: {} also waits for {}, outside this map",
            task.key,
            task.blockers.join(", ")
        )
    });
    mismatches.chain(external).collect()
}

fn god_file_lines(report: &ParallelismReport) -> Vec<String> {
    files_by_judgement(&report.god_file_evidence)
        .iter()
        .flat_map(|files| {
            let is_1_file = files.len() == 1;
            let details = files.iter().flat_map(|file| {
                let lead = match is_1_file {
                    true => String::new(),
                    false => format!("{}: ", file.path),
                };
                let details = god_file_details(report, file);
                details
                    .into_iter()
                    .map(move |line| format!("  {lead}{line}"))
            });
            std::iter::once(judged_files(files))
                .chain(details)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn god_file_details(report: &ParallelismReport, file: &GodFileEvidence) -> Vec<String> {
    let sources = [
        map_source(&file.map),
        ledger_source(&file.ledger),
        git_source(
            &report.git_source_status,
            &file.git,
            file.ledger.window_runs,
        ),
    ];
    match &file.judgement {
        GodFileJudgementState::Unjudged => {
            let shape = break_down_shape(&file.path, &file.map.owners);
            sources.into_iter().chain([shape]).collect()
        }
        judgement => {
            let mut details = vec![sources.join(" | ")];
            details.extend(owners_that_do_not_wait(judgement));
            details
        }
    }
}

fn files_by_judgement(evidence: &[GodFileEvidence]) -> Vec<Vec<&GodFileEvidence>> {
    let mut found: Vec<Vec<&GodFileEvidence>> = Vec::new();
    for file in evidence {
        let same_judgement = found.iter_mut().find(|files| {
            file.judgement != GodFileJudgementState::Unjudged
                && judgement_text(files[0]) == judgement_text(file)
        });
        match same_judgement {
            Some(files) => files.push(file),
            None => found.push(vec![file]),
        }
    }
    found
}

fn judged_files(files: &[&GodFileEvidence]) -> String {
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    let judgement = judgement_text(files[0]);
    format!("- {} | judgement: {judgement}", paths.join(", "))
}

fn judgement_text(file: &GodFileEvidence) -> String {
    match &file.judgement {
        GodFileJudgementState::Unjudged => UNJUDGED.to_string(),
        GodFileJudgementState::Leave { reason } => format!("leave - {reason}"),
        GodFileJudgementState::BreakDown {
            by_keys, reason, ..
        } => {
            let reason = match reason.as_str() {
                "" => String::new(),
                reason => format!(" - {reason}"),
            };
            format!("break down{}{reason}", in_parentheses("in ", by_keys))
        }
    }
}

fn in_parentheses(lead: &str, keys: &[String]) -> String {
    match keys {
        [] => String::new(),
        keys => format!(" ({lead}{})", keys.join(", ")),
    }
}

fn map_source(map: &MapSignal) -> String {
    format!(
        "source map: {}{}, longest shared chain {} ({} forced solely by this file)",
        counted(map.owners.len(), "task"),
        in_parentheses("", &map.owners),
        map.chain_len,
        map.sole_chain_len
    )
}

fn ledger_source(ledger: &LedgerSignal) -> String {
    if ledger.window_runs == 0 {
        return "source ledger: no past runs".into();
    }
    format!(
        "source ledger (last {}): {} across {}, {}, {}",
        counted(ledger.window_runs, "run"),
        counted(ledger.past_owners, "task"),
        counted(ledger.past_runs, "run"),
        counted(ledger.past_waits, "wait"),
        counted(ledger.past_conflicts, "landing conflict"),
    )
}

fn git_source(status: &GitSourceStatus, git: &GitSignal, window_runs: usize) -> String {
    let window = format!("last {}", counted(window_runs, "run"));
    let gaps = match status {
        GitSourceStatus::NotAGitRepo => {
            return "source git: unavailable (not a git repository)".into();
        }
        GitSourceStatus::AllCommitsMissing => {
            return format!("source git: unavailable (git has no landed commit of the {window})");
        }
        GitSourceStatus::Available => String::new(),
        GitSourceStatus::Partial {
            missing_runs,
            missing_commits,
            timed_out_runs,
        } => format!(
            ", partial: {} missing, {} missing, {} timed out",
            counted(*missing_runs, "run"),
            counted(*missing_commits, "commit"),
            counted(*timed_out_runs, "run"),
        ),
    };
    let size_now = match git.current_lines {
        Some(lines) => format!(" ({} now)", counted(lines as usize, "line")),
        None if git.git_task_branches > 0 && !git.exists_at_head => " (no such file now)".into(),
        None => String::new(),
    };
    format!(
        "source git ({window}{gaps}): {} across {}, {:+} net lines{size_now}",
        counted_branches(git.git_task_branches),
        counted(git.git_runs, "run"),
        git.git_net_growth_lines,
    )
}

fn counted_branches(count: usize) -> String {
    let plural = if count == 1 { "" } else { "es" };
    format!("{count} task branch{plural}")
}

fn break_down_shape(path: &str, owners: &[String]) -> String {
    format!(
        "suggested break-down shape: Kind: refactor | Breaks down: `{path}` | \
         Own: `{path}` + split files | blocks {}",
        owners.join(", ")
    )
}

fn owners_that_do_not_wait(judgement: &GodFileJudgementState) -> Option<String> {
    match judgement {
        GodFileJudgementState::BreakDown {
            unblocked_owners, ..
        } if !unblocked_owners.is_empty() => Some(format!(
            "owners that do not wait for the break-down: {}",
            unblocked_owners.join(", ")
        )),
        _ => None,
    }
}

fn watch_line(watch: &[GodFileWatch]) -> Vec<String> {
    let files: Vec<String> = watch
        .iter()
        .map(|file| format!("{} ({})", file.path, file.owner))
        .collect();
    match files.is_empty() {
        true => Vec::new(),
        false => vec![format!(
            "God-file watch (1 task in map): {}",
            files.join(", ")
        )],
    }
}

fn worktree_lines(report: &ParallelismReport) -> Vec<String> {
    let groups = report.worktree_groups.iter().flat_map(|group| {
        let differences = report
            .worktree_notes
            .iter()
            .filter(|note| note.shown_by_group.as_ref() == Some(&group.name))
            .filter_map(difference_line);
        std::iter::once(group_line(group)).chain(differences)
    });
    let other_notes = report
        .worktree_notes
        .iter()
        .filter(|note| note.shown_by_group.is_none())
        .flat_map(|note| std::iter::once(note_line(note)).chain(difference_line(note)));
    let unread = report
        .unread_worktree_notes
        .iter()
        .map(|note| format!("- note that is not a judgement: {note}"));
    groups.chain(other_notes).chain(unread).collect()
}

fn group_line(group: &ProposedGroup) -> String {
    let blockers = match group.blockers.is_empty() {
        true => "none".to_string(),
        false => group.blockers.join(", "),
    };
    format!(
        "- group {} (Wave {}, {} -> 1 worktree, saves {}): {} | blockers: {blockers} | \
         Own overlaps: {} | judgement: {}",
        group.name,
        group.wave,
        counted(group.member_keys.len(), "task"),
        group.worktrees_saved,
        group.member_keys.join(", "),
        group.own_overlaps,
        group.judgement.as_deref().unwrap_or(UNJUDGED),
    )
}

fn note_line(note: &WorktreeNote) -> String {
    let unknown = if note.keys.is_empty() {
        " | names no ticket of this map".to_string()
    } else if note.unknown_keys.is_empty() {
        String::new()
    } else {
        format!(" | not in this map: {}", note.unknown_keys.join(", "))
    };
    format!(
        "- {}{unknown} | judgement: {}",
        note.written, note.judgement
    )
}

fn difference_line(note: &WorktreeNote) -> Option<String> {
    let difference = note.difference.as_ref()?;
    let used = difference.used_instead.as_ref().map(|used| {
        let refusals = in_parentheses("", &difference.refusals);
        format!(" | used: {used}{refusals}")
    });
    Some(format!(
        "  written: {} | computed: {}{}",
        note.written,
        difference.computed,
        used.unwrap_or_default()
    ))
}

fn is_isolated_by_a_note(report: &ParallelismReport, key: &String) -> bool {
    let mut isolated_notes = report.worktree_notes.iter().filter(|note| !note.is_group);
    isolated_notes.any(|note| note.keys.contains(key))
}

fn ungrouped_lines(report: &ParallelismReport) -> Vec<String> {
    let isolated = report
        .isolated_tasks
        .iter()
        .filter(|task| !is_isolated_by_a_note(report, &task.key))
        .map(|task| format!("{} ({})", task.key, task.reason))
        .collect();
    let without = report
        .tasks_without_worktree
        .iter()
        .map(|task| format!("{} ({})", task.key, task.reason))
        .collect();
    [("isolated", isolated), ("no new worktree", without)]
        .into_iter()
        .filter(|(_, tasks): &(&str, Vec<String>)| !tasks.is_empty())
        .map(|(label, tasks)| format!("{label} ({}): {}", tasks.len(), tasks.join(", ")))
        .collect()
}

fn serial_chain_lines(chains: &[SerialChain]) -> Vec<String> {
    let line = |chain: &SerialChain| {
        format!(
            "- {} | shared: {}",
            chain.node_ids.join(" -> "),
            most_shared_paths(chain)
        )
    };
    chains.iter().map(line).collect()
}

fn most_shared_paths(chain: &SerialChain) -> String {
    let mut links_by_path: BTreeMap<&str, usize> = BTreeMap::new();
    for path in chain.links.iter().flat_map(|link| &link.shared_paths) {
        *links_by_path.entry(path).or_default() += 1;
    }
    let mut paths: Vec<(&str, usize)> = links_by_path.into_iter().collect();
    paths.sort_by_key(|&(_, links)| Reverse(links));
    let shown = paths.iter().take(CHAIN_PATHS_SHOWN).map(|(path, links)| {
        let total = counted(chain.links.len(), "link");
        format!("{path} ({links} of {total})")
    });
    let hidden = paths.len().saturating_sub(CHAIN_PATHS_SHOWN);
    let more = (hidden > 0).then(|| counted(hidden, "more path"));
    shown.chain(more).collect::<Vec<_>>().join(", ")
}

fn serial_chain_notes(report: &ParallelismReport) -> Vec<String> {
    let mut notes = remedy_note(ResourceCause::SerialChain, &report.serial_chains);
    notes.push(format!(
        "chains with no shared Own path: {}",
        report.plain_chains
    ));
    notes
}

fn remedy_note<T>(cause: ResourceCause, findings: &[T]) -> Vec<String> {
    match findings.is_empty() {
        true => Vec::new(),
        false => vec![format!("remedy: {}", remedy(cause))],
    }
}

fn hotspot_lines(hotspots: &[HotspotEntry]) -> Vec<String> {
    let line = |hotspot: &HotspotEntry| {
        format!(
            "- {}: {}{} | {} | remedy: {}",
            hotspot.path,
            counted(hotspot.owners.len(), "task"),
            in_parentheses("", &hotspot.owners),
            hotspot.classification.causes[0].evidence,
            hotspot.classification.remedy,
        )
    };
    hotspots.iter().map(line).collect()
}

fn exclusive_lines(tasks: &[ExclusiveEntry]) -> Vec<String> {
    let line = |task: &ExclusiveEntry| format!("- {}: {}", task.key, task.title);
    tasks.iter().map(line).collect()
}

fn overlap_lines(overlaps: &[OverlapPair]) -> Vec<String> {
    let line = |pair: &OverlapPair| {
        let paths = pair.paths.join(", ");
        format!("- {} and {}: {paths}", pair.first, pair.second)
    };
    overlaps.iter().map(line).collect()
}
