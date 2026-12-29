use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::{DateTime, Utc};
use serde::Serialize;

use super::facts;
use super::git;
use super::headline::duration_text;
use super::replay::seconds;
use super::types::{
    BoardParams, BoardScope, Fact, PlanVerdict, ProjectHistory, RunSnapshot, TaskRow, TaskState,
    WorkerRow,
};
use super::Index;
use crate::taskledger::contention::causes::{
    self, classify_resource, find_serial_chains, find_unblocked_overlaps, ContentionNode,
    ResourceCause, ResourceEvidence, RuntimeDiffs,
};
use crate::taskledger::contention::git_history::GodFileHistory;
use crate::taskledger::contention::god_files::{
    detect_god_files, GitSignal, GitSourceStatus, GodFileInput, GodFileMode, LedgerSignal,
    MapSignal,
};
use crate::taskledger::util::paths_overlap;

const EXCLUSIVE_KEY: &str = "(exclusive task, parallel=0)";
const SHARED_CHECKOUT_KEY: &str = "(shared checkout)";
const ABSOLUTE_GROUP: &str = "(absolute paths)";
const ROOT_GROUP: &str = "(root)";
const SHARED_MODE: &str = "shared";
const BOX_CAP: usize = 16;
const SHAPE_MIN: usize = 3;
const QUIET_SHARE: f64 = 0.05;
const RESOURCES_ON_BOARD: usize = 20;
const FAILED_STEP: &str = "failed";
const FRICTION_EVENTS: [&str; 5] = ["step_failed", "blocked", "unlanded", "land_red", "requeued"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cause {
    pub tag: ResourceCause,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerdictLine {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContendedResource {
    pub path: String,
    pub synthetic: bool,
    pub folder: bool,
    pub wait_s: u64,
    pub tasks: Vec<String>,
    pub flow_items: usize,
    pub overlap_pairs: u64,
    pub runs: Vec<String>,
    pub causes: Vec<Cause>,
    pub remedy: &'static str,
    pub break_down_first: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub god_file: Option<GodFileNumbers>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GodFileNumbers {
    pub current_owners: usize,
    pub chain_len: usize,
    pub sole_chain_len: usize,
    pub ledger: LedgerSignal,
    pub git: GitSignal,
    pub git_source: GitSourceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SerialChain {
    pub id: String,
    pub items: Vec<String>,
    pub links: Vec<ChainLink>,
    pub shared_paths: Vec<String>,
    pub cost_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainLink {
    pub from: String,
    pub to: String,
    pub shared_paths: Vec<String>,
    pub wait_s: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxKind {
    Resource,
    Shape,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TreemapBox {
    pub path: String,
    pub label: String,
    pub kind: BoxKind,
    pub weight: u64,
    pub area: f64,
    pub wait_s: u64,
    pub members: usize,
    pub break_down_first: bool,
    pub mix: BTreeMap<TaskState, usize>,
    pub friction_share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoldBox {
    pub weight: f64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoldedGroup {
    pub weight: f64,
    pub hot: Vec<String>,
    pub fold: Option<FoldBox>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TreemapGroup {
    pub key: String,
    pub weight: u64,
    pub area: f64,
    pub boxes: Vec<TreemapBox>,
    pub folded: FoldedGroup,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResourceMap {
    pub treemap: Vec<TreemapGroup>,
}

pub fn plan_verdict(
    snapshot: &RunSnapshot,
    history: &ProjectHistory,
    params: &BoardParams,
) -> PlanVerdict {
    let index = Index::new(snapshot, params);
    Survey::new(&index, history, params).verdict(&index, params)
}

pub fn full_map(
    snapshot: &RunSnapshot,
    history: &ProjectHistory,
    params: &BoardParams,
) -> ResourceMap {
    let index = Index::new(snapshot, params);
    let survey = Survey::new(&index, history, params);
    ResourceMap {
        treemap: treemap(&survey.all, &TaskLooks::new(&index), usize::MAX),
    }
}

pub(super) fn past_runs<'h>(
    history: &'h ProjectHistory,
    params: &BoardParams,
) -> &'h [RunSnapshot] {
    let limit = params.project_runs.clamp(1, BoardParams::MAX_PROJECT_RUNS);
    &history.runs[..history.runs.len().min(limit - 1)]
}

pub(super) struct Survey {
    current: RunPlan,
    all: Vec<ContendedResource>,
    project_runs: usize,
    false_wait_s: u64,
}

impl Survey {
    pub(super) fn new(index: &Index<'_>, history: &ProjectHistory, params: &BoardParams) -> Survey {
        let past = past_runs(history, params);
        let project_runs = 1 + past.len();
        let current = RunPlan::new(index);
        let mut tallies = current.tallies.clone();
        let mut false_wait_s = current.false_waits.values().sum();
        if params.scope == BoardScope::Project {
            for snapshot in past {
                let other_run = RunPlan::new(&Index::new(snapshot, params));
                false_wait_s += other_run.false_waits.values().sum::<u64>();
                tallies.extend(other_run.tallies.into_iter().map(Tally::without_chain));
            }
        }
        let tallies = merge(tallies);
        let god_files = god_files(&tallies, &current.map_signals, history, params.scope);
        let tallies = with_undeclared(tallies, god_files.keys());
        Survey {
            all: tallies
                .into_iter()
                .map(|tally| classify(tally, &god_files))
                .collect(),
            current,
            project_runs,
            false_wait_s,
        }
    }

    pub(super) fn false_waits(&self) -> &BTreeMap<String, u64> {
        &self.current.false_waits
    }

    pub(super) fn verdict(self, index: &Index<'_>, params: &BoardParams) -> PlanVerdict {
        let mut resources: Vec<ContendedResource> = self
            .all
            .iter()
            .filter(|r| r.is_contended())
            .cloned()
            .collect();
        resources.sort_by(|a, b| {
            (b.break_down_first, b.wait_s, b.overlap_pairs, &a.path).cmp(&(
                a.break_down_first,
                a.wait_s,
                a.overlap_pairs,
                &b.path,
            ))
        });
        let runs_counted = match params.scope {
            BoardScope::Run => 1,
            BoardScope::Project => self.project_runs,
        };
        PlanVerdict {
            verdict: sentence(&resources, runs_counted, self.false_wait_s),
            project_runs: self.project_runs,
            false_wait_s: self.false_wait_s,
            treemap: treemap(&self.all, &TaskLooks::new(index), BOX_CAP),
            resources_total: resources.len(),
            resources,
            chains: self.current.chains,
            plain_chains: self.current.plain_chains,
            longest_chain: self.current.longest_chain,
        }
    }
}

pub fn on_the_board(mut verdict: PlanVerdict) -> PlanVerdict {
    verdict.resources.truncate(RESOURCES_ON_BOARD);
    verdict
}

impl ContendedResource {
    fn is_contended(&self) -> bool {
        self.wait_s > 0
            || self.overlap_pairs > 0
            || self.break_down_first
            || self
                .causes
                .iter()
                .any(|c| c.tag == ResourceCause::SerialChain)
    }
}

fn sentence(resources: &[ContendedResource], runs: usize, false_wait_s: u64) -> VerdictLine {
    let place = if runs == 1 {
        "in this run".to_string()
    } else {
        format!("across the last {runs} runs of this project")
    };
    let waiting: Vec<&ContendedResource> = resources.iter().filter(|r| r.wait_s > 0).collect();
    if waiting.is_empty() {
        return VerdictLine {
            text: format!("No task waited on a resource that another task held {place}."),
        };
    }
    let paths = waiting.iter().filter(|r| !r.synthetic).count();
    let tasks: usize = waiting
        .iter()
        .filter(|r| r.synthetic)
        .map(|r| r.tasks.len())
        .sum();
    VerdictLine {
        text: format!(
            "{paths} {} and {tasks} exclusive or shared-checkout {} caused {} of false waiting {place}.",
            plural(paths, "resource", "resources"),
            plural(tasks, "task", "tasks"),
            duration_text(false_wait_s),
        ),
    }
}

fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 {
        one
    } else {
        many
    }
}

#[derive(Debug, Clone, Default)]
struct Tally {
    evidence: ResourceEvidence,
    wait_s: u64,
    tasks: Vec<String>,
    flow_items: usize,
    overlap_pairs: u64,
    runs: BTreeSet<String>,
}

impl Tally {
    fn without_chain(mut self) -> Tally {
        self.evidence.in_serial_chain = false;
        self
    }

    fn add(&mut self, other: Tally) {
        let (into, from) = (&mut self.evidence, other.evidence);
        into.is_folder |= from.is_folder;
        into.distinct_owners += from.distinct_owners;
        into.overlaps_narrower_child |= from.overlaps_narrower_child;
        into.in_serial_chain |= from.in_serial_chain;
        into.own_path_counts.extend(from.own_path_counts);
        if let Some(diffs) = from.runtime_diffs {
            add_diffs(into.runtime_diffs.get_or_insert_default(), diffs);
        }
        self.wait_s += other.wait_s;
        self.tasks.extend(other.tasks);
        self.flow_items += other.flow_items;
        self.overlap_pairs += other.overlap_pairs;
        self.runs.extend(other.runs);
    }
}

fn add_diffs(into: &mut RuntimeDiffs, from: RuntimeDiffs) {
    into.total_changed_per_task
        .extend(from.total_changed_per_task);
    into.changed_in_folder_per_task
        .extend(from.changed_in_folder_per_task);
    into.lines_changed_in_file_per_task
        .extend(from.lines_changed_in_file_per_task);
    into.lines_deleted_in_file_per_task
        .extend(from.lines_deleted_in_file_per_task);
}

fn merge(tallies: Vec<Tally>) -> Vec<Tally> {
    let mut merged: BTreeMap<String, Tally> = BTreeMap::new();
    for tally in tallies {
        match merged.get_mut(&tally.evidence.path) {
            None => {
                merged.insert(tally.evidence.path.clone(), tally);
            }
            Some(into) => into.add(tally),
        }
    }
    merged.into_values().collect()
}

fn with_undeclared<'a>(
    mut tallies: Vec<Tally>,
    god_files: impl Iterator<Item = &'a String>,
) -> Vec<Tally> {
    let declared: BTreeSet<String> = tallies.iter().map(|t| t.evidence.path.clone()).collect();
    tallies.extend(
        god_files
            .filter(|path| !declared.contains(*path))
            .map(|path| Tally {
                evidence: ResourceEvidence {
                    path: path.clone(),
                    ..ResourceEvidence::default()
                },
                ..Tally::default()
            }),
    );
    tallies
}

fn god_files(
    tallies: &[Tally],
    map: &BTreeMap<String, MapSignal>,
    history: &ProjectHistory,
    scope: BoardScope,
) -> BTreeMap<String, GodFileNumbers> {
    let GodFileHistory { ledger, git } = &history.god_files;
    let (mode, map) = match scope {
        BoardScope::Run => (GodFileMode::RunPlan, map.clone()),
        BoardScope::Project => (GodFileMode::ProjectPlan, BTreeMap::new()),
    };
    let input = GodFileInput {
        mode,
        known_folders: tallies
            .iter()
            .filter(|t| t.evidence.is_folder)
            .map(|t| t.evidence.path.clone())
            .collect(),
        map,
        ledger: ledger.signals(),
        git: git.files.clone(),
        git_status: git.status.clone(),
    };
    detect_god_files(&input)
        .evidence
        .into_iter()
        .map(|file| {
            let numbers = GodFileNumbers {
                current_owners: file.map.owners.len(),
                chain_len: file.map.chain_len,
                sole_chain_len: file.map.sole_chain_len,
                ledger: file.ledger,
                git: file.git,
                git_source: git.status.clone(),
            };
            (file.path, numbers)
        })
        .collect()
}

fn classify(tally: Tally, god_files: &BTreeMap<String, GodFileNumbers>) -> ContendedResource {
    let found = classify_resource(&tally.evidence);
    let god_file = god_files.get(&tally.evidence.path).cloned();
    ContendedResource {
        remedy: found.remedy,
        causes: found
            .causes
            .into_iter()
            .map(|c| Cause {
                tag: c.cause,
                evidence: c.evidence,
            })
            .collect(),
        break_down_first: god_file.is_some(),
        god_file,
        synthetic: tally.evidence.synthetic.is_some(),
        folder: tally.evidence.is_folder,
        wait_s: tally.wait_s,
        flow_items: tally.flow_items,
        overlap_pairs: tally.overlap_pairs,
        runs: tally.runs.into_iter().collect(),
        tasks: tally.tasks,
        path: tally.evidence.path,
    }
}

struct RunPlan {
    tallies: Vec<Tally>,
    chains: Vec<SerialChain>,
    plain_chains: usize,
    longest_chain: Vec<String>,
    false_waits: BTreeMap<String, u64>,
    map_signals: BTreeMap<String, MapSignal>,
}

impl RunPlan {
    fn new(index: &Index<'_>) -> RunPlan {
        let facts = RunFacts::new(index);
        let (chains, plain_chains) = facts.serial_chains();
        let owners = facts.owners();
        let overlapping = RunFacts::overlapping_owners(&owners);
        let mut tallies = facts.path_tallies(&owners, &overlapping, &chains);
        tallies.extend(facts.synthetic_tallies());
        RunPlan {
            tallies,
            chains,
            plain_chains,
            longest_chain: facts.longest_chain(),
            false_waits: facts.false_waits(&overlapping),
            map_signals: facts.map_signals(&owners),
        }
    }
}

type Interval = (DateTime<Utc>, DateTime<Utc>);

struct Timing {
    created: DateTime<Utc>,
    finished: Option<DateTime<Utc>>,
    ready: Option<DateTime<Utc>>,
    wait_end: DateTime<Utc>,
    claims: Vec<Interval>,
    dep_wait: u64,
}

impl Timing {
    fn can_wait(&self) -> bool {
        self.ready.is_some_and(|ready| ready < self.wait_end)
    }

    fn false_wait(&self, holders: &[&Timing]) -> u64 {
        let Some(ready) = self.ready.filter(|r| *r < self.wait_end) else {
            return 0;
        };
        let clipped: Vec<Interval> = holders
            .iter()
            .flat_map(|h| h.claims.iter())
            .map(|(start, end)| ((*start).max(ready), (*end).min(self.wait_end)))
            .filter(|(start, end)| start < end)
            .collect();
        union_seconds(clipped)
    }
}

fn union_seconds(mut intervals: Vec<Interval>) -> u64 {
    intervals.sort();
    let mut total = 0;
    let mut current: Option<Interval> = None;
    for (start, end) in intervals {
        current = match current {
            Some((open, close)) if start <= close => Some((open, close.max(end))),
            Some((open, close)) => {
                total += seconds(open, close);
                Some((start, end))
            }
            None => Some((start, end)),
        };
    }
    total + current.map_or(0, |(open, close)| seconds(open, close))
}

struct RunFacts<'a> {
    index: &'a Index<'a>,
    work: Vec<&'a TaskRow>,
    flow: BTreeMap<&'a str, String>,
    timing: BTreeMap<&'a str, Timing>,
    changed: BTreeMap<&'a str, Vec<String>>,
}

impl<'a> RunFacts<'a> {
    fn new(index: &'a Index<'a>) -> RunFacts<'a> {
        let work: Vec<&TaskRow> = index
            .visible
            .iter()
            .copied()
            .filter(|t| t.is_counted_work())
            .collect();
        let flow = work
            .iter()
            .map(|t| {
                let item = index
                    .group_of
                    .get(&t.task_id)
                    .cloned()
                    .unwrap_or_else(|| format!("T-{}", t.seq));
                (t.task_id.as_str(), item)
            })
            .collect();
        let timing = work
            .iter()
            .map(|t| (t.task_id.as_str(), timing(index, t)))
            .collect();
        let changed = work
            .iter()
            .filter_map(|t| changed_files(index, t).map(|files| (t.task_id.as_str(), files)))
            .collect();
        RunFacts {
            index,
            work,
            flow,
            timing,
            changed,
        }
    }

    fn own(&self, task: &str) -> &[&'a str] {
        self.index.own.get(task).map_or(&[], Vec::as_slice)
    }

    fn timings(&self, tasks: &[&str], except: &str) -> Vec<&Timing> {
        tasks
            .iter()
            .filter(|t| **t != except)
            .filter_map(|t| self.timing.get(*t))
            .collect()
    }

    fn slug(&self) -> BTreeSet<String> {
        BTreeSet::from([self.index.snapshot.run.slug.clone()])
    }

    fn flow_count(&self, tasks: &[&str]) -> usize {
        tasks
            .iter()
            .filter_map(|t| self.flow.get(t))
            .collect::<BTreeSet<_>>()
            .len()
    }
}

fn timing(index: &Index<'_>, task: &TaskRow) -> Timing {
    let workers: Vec<&WorkerRow> = index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(task.task_id.as_str()))
        .collect();
    let claims: Vec<Interval> = workers
        .iter()
        .filter_map(|w| {
            let start = w.claimed_at?;
            let released = w.ended_at.or(task.finished_at).unwrap_or(index.end);
            let end = released.min(index.end);
            (start < end).then_some((start, end))
        })
        .collect();
    let first_claim = workers.iter().filter_map(|w| w.claimed_at).min();
    let wait_end = first_claim
        .or(task.finished_at)
        .map_or(index.end, |at| at.min(index.end));
    let ready = ready_at(index, task);
    let dep_end = ready.unwrap_or(wait_end).min(wait_end);
    Timing {
        created: task.created_at,
        finished: task.finished_at,
        ready,
        wait_end,
        claims,
        dep_wait: seconds(task.created_at, dep_end),
    }
}

fn ready_at(index: &Index<'_>, task: &TaskRow) -> Option<DateTime<Utc>> {
    index
        .blockers_of(&task.task_id)
        .into_iter()
        .map(|b| index.tasks.get(b).and_then(|t| t.finished_at))
        .try_fold(task.created_at, |ready, done| done.map(|d| ready.max(d)))
}

fn changed_files(index: &Index<'_>, task: &TaskRow) -> Option<Vec<String>> {
    match facts::fact_task_changed_files(index, task) {
        Fact::Recorded { value } => Some(value),
        Fact::NotRecorded { .. } => None,
    }
}

impl<'a> RunFacts<'a> {
    fn owners(&self) -> BTreeMap<&'a str, Vec<&'a str>> {
        let mut owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for task in &self.work {
            for path in self.own(&task.task_id) {
                owners.entry(path).or_default().push(task.task_id.as_str());
            }
        }
        owners
    }

    fn overlapping_owners(
        owners: &BTreeMap<&'a str, Vec<&'a str>>,
    ) -> BTreeMap<&'a str, Vec<&'a str>> {
        owners
            .keys()
            .map(|path| {
                let overlapping: BTreeSet<&str> = owners
                    .iter()
                    .filter(|(other, _)| paths_overlap(path, other))
                    .flat_map(|(_, tasks)| tasks.iter().copied())
                    .collect();
                (*path, overlapping.into_iter().collect())
            })
            .collect()
    }

    fn path_tallies(
        &self,
        owners: &BTreeMap<&'a str, Vec<&'a str>>,
        overlapping: &BTreeMap<&'a str, Vec<&'a str>>,
        chains: &[SerialChain],
    ) -> Vec<Tally> {
        let open = self.open_pairs(overlapping);
        let chained: BTreeSet<&str> = chains
            .iter()
            .flat_map(|c| &c.shared_paths)
            .map(String::as_str)
            .collect();
        owners
            .iter()
            .map(|(path, direct)| {
                let overlapping = &overlapping[path];
                Tally {
                    evidence: ResourceEvidence {
                        in_serial_chain: chained.contains(path),
                        ..self.path_evidence(path, direct, owners)
                    },
                    wait_s: direct
                        .iter()
                        .map(|t| self.timing[t].false_wait(&self.timings(overlapping, t)))
                        .sum(),
                    tasks: direct.iter().map(|t| t.to_string()).collect(),
                    flow_items: self.flow_count(direct),
                    overlap_pairs: pairs_on_path(&open, direct, overlapping),
                    runs: self.slug(),
                }
            })
            .collect()
    }

    fn path_evidence(
        &self,
        path: &str,
        direct: &[&str],
        owners: &BTreeMap<&'a str, Vec<&'a str>>,
    ) -> ResourceEvidence {
        let inside = format!("{}/", path.trim_end_matches('/'));
        let is_folder = path.ends_with('/')
            || self
                .changed
                .values()
                .flatten()
                .any(|f| f.starts_with(&inside));
        ResourceEvidence {
            path: path.to_string(),
            is_folder,
            distinct_owners: self.flow_count(direct),
            overlaps_narrower_child: owners
                .keys()
                .any(|other| *other != path && other.starts_with(&inside)),
            own_path_counts: direct.iter().map(|t| self.own(t).len() as u64).collect(),
            runtime_diffs: if is_folder {
                self.folder_diffs(&inside, direct)
            } else {
                self.file_diffs(path, direct)
            },
            ..ResourceEvidence::default()
        }
    }

    fn folder_diffs(&self, inside: &str, direct: &[&str]) -> Option<RuntimeDiffs> {
        let mut diffs = RuntimeDiffs::default();
        for files in direct.iter().filter_map(|t| self.changed.get(t)) {
            diffs.total_changed_per_task.push(files.len() as u64);
            diffs
                .changed_in_folder_per_task
                .push(files.iter().filter(|f| f.starts_with(inside)).count() as u64);
        }
        (!diffs.total_changed_per_task.is_empty()).then_some(diffs)
    }

    fn file_diffs(&self, path: &str, direct: &[&str]) -> Option<RuntimeDiffs> {
        let mut diffs = RuntimeDiffs::default();
        for churn in direct
            .iter()
            .filter_map(|t| git::churn(self.index.snapshot, t))
        {
            let Some(file) = churn.get(path) else {
                continue;
            };
            diffs.total_changed_per_task.push(churn.len() as u64);
            diffs
                .lines_changed_in_file_per_task
                .push(file.lines_added + file.lines_deleted);
            diffs
                .lines_deleted_in_file_per_task
                .push(file.lines_deleted);
        }
        (!diffs.total_changed_per_task.is_empty()).then_some(diffs)
    }

    fn open_pairs(
        &self,
        overlapping: &BTreeMap<&'a str, Vec<&'a str>>,
    ) -> BTreeSet<(String, String)> {
        let ids: Vec<&str> = self.index.tasks.keys().copied().collect();
        let position: BTreeMap<&str, usize> = ids.iter().copied().zip(0..).collect();
        let nodes: Vec<ContentionNode> = ids
            .iter()
            .map(|id| ContentionNode {
                id: id.to_string(),
                own: self
                    .counted_own(id)
                    .iter()
                    .filter(|path| overlapping[*path].len() > 1)
                    .map(|path| path.to_string())
                    .collect(),
            })
            .collect();
        let edges: Vec<(usize, usize)> = self
            .index
            .snapshot
            .deps
            .iter()
            .filter_map(|dep| {
                Some((
                    *position.get(dep.blocked_by.as_str())?,
                    *position.get(dep.task_id.as_str())?,
                ))
            })
            .collect();
        find_unblocked_overlaps(&nodes, &edges)
            .into_iter()
            .map(|pair| in_order(pair.first, pair.second))
            .collect()
    }

    fn counted_own(&self, task: &str) -> &[&'a str] {
        if self.timing.contains_key(task) {
            self.own(task)
        } else {
            &[]
        }
    }

    fn synthetic_tallies(&self) -> Vec<Tally> {
        let exclusive: Vec<&str> = self
            .work
            .iter()
            .filter(|t| !t.parallel)
            .map(|t| t.task_id.as_str())
            .collect();
        let all: Vec<&str> = self.work.iter().map(|t| t.task_id.as_str()).collect();
        let exclusive_wait = self.work.iter().map(|t| {
            let holders = if t.parallel { &exclusive } else { &all };
            self.timing[t.task_id.as_str()].false_wait(&self.timings(holders, &t.task_id))
        });
        let exclusive_wait: u64 = exclusive_wait.sum();
        let shared: Vec<&str> = self
            .work
            .iter()
            .filter(|t| t.worktree_mode == SHARED_MODE)
            .map(|t| t.task_id.as_str())
            .collect();
        let shared_wait: u64 = shared
            .iter()
            .map(|t| self.timing[t].false_wait(&self.timings(&shared, t)))
            .sum();
        [
            self.synthetic(
                EXCLUSIVE_KEY,
                ResourceCause::ExclusiveTask,
                &exclusive,
                exclusive_wait,
            ),
            self.synthetic(
                SHARED_CHECKOUT_KEY,
                ResourceCause::SharedCheckout,
                &shared,
                shared_wait,
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn false_waits(&self, overlapping: &BTreeMap<&str, Vec<&'a str>>) -> BTreeMap<String, u64> {
        let all: Vec<&str> = self.work.iter().map(|t| t.task_id.as_str()).collect();
        let exclusive = self.tasks_where(|t| !t.parallel);
        let shared = self.tasks_where(|t| t.worktree_mode == SHARED_MODE);
        let mut waits = BTreeMap::new();
        for task in &self.work {
            let timing = &self.timing[task.task_id.as_str()];
            if !timing.can_wait() {
                continue;
            }
            let mut holders: BTreeSet<&str> = self
                .own(&task.task_id)
                .iter()
                .filter_map(|path| overlapping.get(path))
                .flatten()
                .copied()
                .collect();
            holders.extend(if task.parallel { &exclusive } else { &all });
            if task.worktree_mode == SHARED_MODE {
                holders.extend(&shared);
            }
            let holders: Vec<&str> = holders.into_iter().collect();
            let waited = timing.false_wait(&self.timings(&holders, &task.task_id));
            waits.insert(task.task_id.clone(), waited);
        }
        waits
    }

    fn tasks_where(&self, keep: impl Fn(&TaskRow) -> bool) -> Vec<&'a str> {
        self.work
            .iter()
            .filter(|t| keep(t))
            .map(|t| t.task_id.as_str())
            .collect()
    }

    fn synthetic(
        &self,
        key: &str,
        cause: ResourceCause,
        tasks: &[&str],
        wait_s: u64,
    ) -> Option<Tally> {
        (wait_s > 0).then(|| Tally {
            evidence: ResourceEvidence {
                path: key.to_string(),
                synthetic: Some(cause),
                distinct_owners: tasks.len(),
                ..ResourceEvidence::default()
            },
            wait_s,
            tasks: tasks.iter().map(|t| t.to_string()).collect(),
            flow_items: self.flow_count(tasks),
            overlap_pairs: 0,
            runs: self.slug(),
        })
    }

    fn longest_chain(&self) -> Vec<String> {
        let mut blockers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for task in &self.work {
            let id = task.task_id.as_str();
            let counted = self.index.blockers_of(id).into_iter();
            blockers.insert(
                id,
                counted.filter(|b| self.timing.contains_key(b)).collect(),
            );
        }
        let in_queue_order = self.work.iter().map(|t| t.task_id.as_str());
        longest_path(&blockers, in_queue_order)
            .into_iter()
            .map(String::from)
            .collect()
    }

    fn map_signals(&self, owners: &BTreeMap<&'a str, Vec<&'a str>>) -> BTreeMap<String, MapSignal> {
        let mut sharing: BTreeMap<&str, Blockers<'_>> = BTreeMap::new();
        let mut solely_sharing: BTreeMap<&str, Blockers<'_>> = BTreeMap::new();
        for dep in &self.index.snapshot.deps {
            let (blocker, task) = (dep.blocked_by.as_str(), dep.task_id.as_str());
            let shared = self.shared_paths(blocker, task);
            for path in &shared {
                let links = sharing.entry(path).or_default();
                links.entry(task).or_default().push(blocker);
            }
            if let [path] = shared.iter().copied().collect::<Vec<_>>()[..] {
                let links = solely_sharing.entry(path).or_default();
                links.entry(task).or_default().push(blocker);
            }
        }
        let chain_len = |links: Option<&Blockers<'_>>| {
            links.map_or(0, |links| longest_path(links, links.keys().copied()).len())
        };
        owners
            .iter()
            .map(|(path, direct)| {
                let signal = MapSignal {
                    owners: direct.iter().map(|t| t.to_string()).collect(),
                    chain_len: chain_len(sharing.get(path)),
                    sole_chain_len: chain_len(solely_sharing.get(path)),
                    ..MapSignal::default()
                };
                (path.to_string(), signal)
            })
            .collect()
    }

    fn shared_paths(&self, blocker: &str, task: &str) -> BTreeSet<&'a str> {
        let mut shared = BTreeSet::new();
        for p in self.counted_own(blocker) {
            for q in self
                .counted_own(task)
                .iter()
                .filter(|q| paths_overlap(p, q))
            {
                shared.insert(if p.len() >= q.len() { *p } else { *q });
            }
        }
        shared
    }

    fn serial_chains(&self) -> (Vec<SerialChain>, usize) {
        let mut own: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for (task, item) in &self.flow {
            own.entry(item).or_default().extend(self.own(task));
        }
        let position: BTreeMap<&str, usize> = own.keys().copied().zip(0..).collect();
        let nodes: Vec<ContentionNode> = own
            .iter()
            .map(|(item, own)| ContentionNode {
                id: item.to_string(),
                own: own.iter().map(|path| path.to_string()).collect(),
            })
            .collect();
        let edges: Vec<(usize, usize, u64)> = self
            .index
            .snapshot
            .deps
            .iter()
            .filter_map(|dep| {
                let from = position[self.flow.get(dep.blocked_by.as_str())?.as_str()];
                let to = position[self.flow.get(dep.task_id.as_str())?.as_str()];
                (from != to).then(|| (from, to, self.link_wait(&dep.blocked_by, &dep.task_id)))
            })
            .collect();
        let found = find_serial_chains(&nodes, &edges);
        let chains = found.chains.into_iter().enumerate().map(SerialChain::from);
        (chains.collect(), found.plain_chains)
    }

    fn link_wait(&self, blocker: &str, task: &str) -> u64 {
        let task = &self.timing[task];
        self.timing[blocker]
            .finished
            .map_or(0, |done| seconds(task.created, done).min(task.dep_wait))
    }
}

type Blockers<'a> = BTreeMap<&'a str, Vec<&'a str>>;

fn in_order(a: String, b: String) -> (String, String) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

fn pairs_on_path(open: &BTreeSet<(String, String)>, direct: &[&str], overlapping: &[&str]) -> u64 {
    let pairs: BTreeSet<(String, String)> = direct
        .iter()
        .flat_map(|a| overlapping.iter().map(move |b| (a, b)))
        .map(|(a, b)| in_order(a.to_string(), b.to_string()))
        .filter(|pair| open.contains(pair))
        .collect();
    pairs.len() as u64
}

fn longest_path<'a>(blockers: &Blockers<'a>, ends: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut memo = BTreeMap::new();
    let mut best = Vec::new();
    for end in ends {
        let path = path_to(blockers, end, &mut memo, &mut BTreeSet::new());
        if path.len() > best.len() {
            best = path;
        }
    }
    best
}

fn path_to<'a>(
    blockers: &Blockers<'a>,
    id: &'a str,
    memo: &mut Blockers<'a>,
    visiting: &mut BTreeSet<&'a str>,
) -> Vec<&'a str> {
    if let Some(path) = memo.get(id) {
        return path.clone();
    }
    if !visiting.insert(id) {
        return Vec::new();
    }
    let mut longest = Vec::new();
    for blocker in blockers.get(id).into_iter().flatten() {
        let path = path_to(blockers, blocker, memo, visiting);
        if path.len() > longest.len() {
            longest = path;
        }
    }
    visiting.remove(id);
    longest.push(id);
    memo.insert(id, longest.clone());
    longest
}

impl From<(usize, causes::SerialChain)> for SerialChain {
    fn from((at, found): (usize, causes::SerialChain)) -> SerialChain {
        let shared: BTreeSet<&String> = found.links.iter().flat_map(|l| &l.shared_paths).collect();
        SerialChain {
            id: format!("chain:{at}"),
            shared_paths: shared.into_iter().cloned().collect(),
            items: found.node_ids,
            cost_s: found.total_wait_s,
            links: found
                .links
                .into_iter()
                .map(|link| ChainLink {
                    from: link.blocker,
                    to: link.blocked,
                    shared_paths: link.shared_paths,
                    wait_s: link.wait_s,
                })
                .collect(),
        }
    }
}

struct TaskLooks<'a> {
    states: BTreeMap<&'a str, TaskState>,
    friction: BTreeSet<&'a str>,
}

impl<'a> TaskLooks<'a> {
    fn new(index: &Index<'a>) -> TaskLooks<'a> {
        let failed_steps: BTreeSet<&str> = index
            .snapshot
            .steps
            .iter()
            .filter(|s| s.status == FAILED_STEP)
            .map(|s| s.task_id.as_str())
            .collect();
        let friction = index
            .snapshot
            .tasks
            .iter()
            .filter(|t| t.attempts > 1 || failed_steps.contains(t.task_id.as_str()))
            .map(|t| t.task_id.as_str())
            .chain(friction_event_tasks(index))
            .collect();
        TaskLooks {
            states: index.states.iter().map(|(id, s)| (*id, s.state)).collect(),
            friction,
        }
    }

    fn mix(&self, tasks: &BTreeSet<&str>) -> BTreeMap<TaskState, usize> {
        let mut mix = BTreeMap::new();
        for state in tasks.iter().filter_map(|t| self.states.get(t)) {
            *mix.entry(*state).or_default() += 1;
        }
        mix
    }

    fn friction_share(&self, tasks: &BTreeSet<&str>) -> f64 {
        let known: Vec<&&str> = tasks
            .iter()
            .filter(|t| self.states.contains_key(**t))
            .collect();
        if known.is_empty() {
            return 0.0;
        }
        let rough = known
            .iter()
            .filter(|t| self.friction.contains(***t))
            .count();
        rough as f64 / known.len() as f64
    }
}

fn friction_event_tasks<'i, 'a>(index: &'i Index<'a>) -> impl Iterator<Item = &'a str> + 'i {
    index.events.iter().filter_map(|(task, events)| {
        events
            .iter()
            .any(|e| e.at <= index.at && FRICTION_EVENTS.contains(&e.kind.as_str()))
            .then_some(*task)
    })
}

fn treemap(
    resources: &[ContendedResource],
    looks: &TaskLooks<'_>,
    box_cap: usize,
) -> Vec<TreemapGroup> {
    let mut groups: BTreeMap<String, Vec<&ContendedResource>> = BTreeMap::new();
    for resource in resources.iter().filter(|r| !r.tasks.is_empty()) {
        groups.entry(top_of(resource)).or_default().push(resource);
    }
    let mut groups: Vec<TreemapGroup> = groups
        .into_iter()
        .map(|(key, children)| treemap_group(key, children, looks, box_cap))
        .collect();
    groups.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.key.cmp(&b.key)));
    label_by_shortest_unique_suffix(&mut groups);
    groups
}

fn top_of(resource: &ContendedResource) -> String {
    let path = resource.path.as_str();
    if resource.synthetic {
        return path.to_string();
    }
    if path.starts_with('/') {
        return ABSOLUTE_GROUP.to_string();
    }
    match path.split_once('/') {
        Some((first, _)) => format!("{first}/"),
        None if resource.folder => format!("{path}/"),
        None => ROOT_GROUP.to_string(),
    }
}

fn label_by_shortest_unique_suffix(groups: &mut [TreemapGroup]) {
    let resource_boxes = || {
        groups
            .iter()
            .flat_map(|g| g.boxes.iter())
            .filter(|b| b.kind == BoxKind::Resource)
    };
    let mut suffix_count: BTreeMap<String, usize> = BTreeMap::new();
    for resource_box in resource_boxes() {
        for suffix in suffixes(&resource_box.path) {
            *suffix_count.entry(suffix).or_default() += 1;
        }
    }
    for resource_box in groups
        .iter_mut()
        .flat_map(|g| g.boxes.iter_mut())
        .filter(|b| b.kind == BoxKind::Resource)
    {
        resource_box.label = suffixes(&resource_box.path)
            .into_iter()
            .find(|suffix| suffix_count[suffix] == 1)
            .unwrap_or_else(|| resource_box.path.clone());
    }
}

fn suffixes(path: &str) -> Vec<String> {
    let folder_mark = if path.ends_with('/') { "/" } else { "" };
    let segments: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    (1..=segments.len())
        .map(|count| {
            let suffix = segments[segments.len() - count..].join("/");
            format!("{suffix}{folder_mark}")
        })
        .collect()
}

fn treemap_group(
    key: String,
    mut children: Vec<&ContendedResource>,
    looks: &TaskLooks<'_>,
    box_cap: usize,
) -> TreemapGroup {
    children.sort_by(|a, b| {
        (b.wait_s, b.tasks.len(), &a.path).cmp(&(a.wait_s, a.tasks.len(), &b.path))
    });
    let rest = children.split_off(children.len().min(box_cap));
    let mut boxes: Vec<TreemapBox> = children
        .into_iter()
        .map(|r| resource_box(r, looks))
        .collect();
    let largest = boxes.iter().map(|b| b.weight).max().unwrap_or(0);
    boxes.extend(rest_boxes(rest, largest, looks));
    let weight: u64 = boxes.iter().map(|b| b.weight).sum();
    TreemapGroup {
        folded: fold(&boxes, weight),
        area: (weight as f64).sqrt(),
        weight,
        boxes,
        key,
    }
}

fn resource_box(resource: &ContendedResource, looks: &TaskLooks<'_>) -> TreemapBox {
    let mut resource_box = combined_box(
        resource.path.clone(),
        resource.path.clone(),
        BoxKind::Resource,
        &[resource],
        looks,
    );
    resource_box.break_down_first = resource.break_down_first;
    resource_box
}

fn rest_boxes(
    rest: Vec<&ContendedResource>,
    largest: u64,
    looks: &TaskLooks<'_>,
) -> Vec<TreemapBox> {
    let mut shapes: BTreeMap<String, Vec<&ContendedResource>> = BTreeMap::new();
    let mut others: Vec<&ContendedResource> = Vec::new();
    for resource in rest {
        match shape_of(&resource.path) {
            Some(shape) => shapes.entry(shape).or_default().push(resource),
            None => others.push(resource),
        }
    }
    let mut boxes: Vec<TreemapBox> = Vec::new();
    for (shape, members) in shapes {
        if members.len() >= SHAPE_MIN {
            let shape_box = combined_box(shape.clone(), shape, BoxKind::Shape, &members, looks);
            boxes.push(no_heavier_than(shape_box, largest));
        } else {
            others.extend(members);
        }
    }
    boxes.sort_by(|a, b| (b.wait_s, b.weight, &a.path).cmp(&(a.wait_s, a.weight, &b.path)));
    if !others.is_empty() {
        let label = format!("+{} other paths", others.len());
        let other = combined_box(label.clone(), label, BoxKind::Other, &others, looks);
        boxes.push(no_heavier_than(other, largest));
    }
    boxes
}

fn no_heavier_than(mut folded: TreemapBox, largest: u64) -> TreemapBox {
    folded.weight = folded.weight.min(largest);
    folded.area = (folded.weight as f64).sqrt();
    folded
}

fn shape_of(path: &str) -> Option<String> {
    let mut segments: Vec<&str> = path.split('/').collect();
    let second = segments.get(1).copied().filter(|s| !s.is_empty())?;
    let extension = second
        .char_indices()
        .rev()
        .find(|(i, c)| *c == '.' && *i > 0)
        .map_or("", |(i, _)| &second[i..]);
    let star = format!("*{extension}");
    segments[1] = &star;
    Some(segments.join("/"))
}

fn combined_box(
    path: String,
    label: String,
    kind: BoxKind,
    members: &[&ContendedResource],
    looks: &TaskLooks<'_>,
) -> TreemapBox {
    let weight: u64 = members.iter().map(|m| m.tasks.len() as u64).sum();
    let tasks: BTreeSet<&str> = members
        .iter()
        .flat_map(|m| m.tasks.iter().map(String::as_str))
        .collect();
    TreemapBox {
        mix: looks.mix(&tasks),
        friction_share: looks.friction_share(&tasks),
        path,
        label,
        kind,
        weight,
        area: (weight as f64).sqrt(),
        wait_s: members.iter().map(|m| m.wait_s).sum(),
        members: members.len(),
        break_down_first: false,
    }
}

fn fold(boxes: &[TreemapBox], weight: u64) -> FoldedGroup {
    let (hot, quiet): (Vec<&TreemapBox>, Vec<&TreemapBox>) =
        boxes.iter().partition(|b| b.wait_s > 0);
    let quiet_weight: u64 = quiet.iter().map(|b| b.weight).sum();
    let hot_weight: u64 = hot.iter().map(|b| b.weight).sum();
    let hot_paths = hot.iter().map(|b| b.path.clone()).collect();
    if quiet.is_empty() {
        return FoldedGroup {
            weight: weight as f64,
            hot: hot_paths,
            fold: None,
        };
    }
    let fold_weight = if hot.is_empty() {
        QUIET_SHARE * weight as f64
    } else {
        quiet_weight.min(hot_weight) as f64
    };
    FoldedGroup {
        weight: hot_weight as f64 + fold_weight,
        hot: hot_paths,
        fold: Some(FoldBox {
            weight: fold_weight,
            count: quiet.len(),
        }),
    }
}
