use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::facts;
use super::headline::duration_text;
use super::replay::{paths_overlap, seconds};
use super::types::{
    BoardParams, BoardScope, Fact, PlanVerdict, ProjectHistory, RunSnapshot, TaskRow, TaskState,
};
use super::Index;

const EXCLUSIVE_KEY: &str = "(exclusive task, parallel=0)";
const SHARED_CHECKOUT_KEY: &str = "(shared checkout)";
const ABSOLUTE_GROUP: &str = "(absolute paths)";
const ROOT_GROUP: &str = "(root)";
const SHARED_MODE: &str = "shared";
const MIN_CHAIN_ITEMS: usize = 3;
const DFS_EXPANSION_CAP: usize = 10_000;
const CHAIN_CAP: usize = 100;
const APPEND_MIN_FLOW_ITEMS: usize = 3;
const FEW_FILES: usize = 3;
const GOD_FLOW_ITEMS: usize = 10;
const GOD_WAIT_S: u64 = 1800;
const GOD_OVERLAP_PAIRS: u64 = 30;
const BOX_CAP: usize = 16;
const SHAPE_MIN: usize = 3;
const QUIET_SHARE: f64 = 0.05;
const RESOURCES_ON_BOARD: usize = 20;
const FAILED_STEP: &str = "failed";
const FRICTION_EVENTS: [&str; 5] = ["step_failed", "blocked", "unlanded", "land_red", "requeued"];

pub type ChangedFiles = BTreeMap<String, Vec<String>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseTag {
    ExclusiveTask,
    SharedCheckout,
    AppendCollision,
    OwnTooWide,
    SerialChain,
    SharedEdit,
}

impl CauseTag {
    pub fn remedy(self) -> &'static str {
        match self {
            CauseTag::ExclusiveTask => "Drop parallel=0, or give the task a narrow Own list.",
            CauseTag::SharedCheckout => {
                "Use isolated task worktrees unless large assets require shared checkout."
            }
            CauseTag::AppendCollision => "Use fragments: 1 new file per task, merged at release.",
            CauseTag::OwnTooWide => "Narrow Own to the exact files each task changes.",
            CauseTag::SerialChain => {
                "Break it down first, or put a contract in front of it, before the tasks that need it."
            }
            CauseTag::SharedEdit => "Split the file, or run 1 task first.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cause {
    pub tag: CauseTag,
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
    changed: &ChangedFiles,
    params: &BoardParams,
) -> PlanVerdict {
    let index = Index::new(snapshot, params);
    let survey = Survey::new(&index, history, changed, params);
    let mut resources: Vec<ContendedResource> = survey
        .all
        .iter()
        .filter(|r| r.is_contended())
        .cloned()
        .collect();
    resources.sort_by(|a, b| {
        (b.wait_s, b.overlap_pairs, &a.path).cmp(&(a.wait_s, a.overlap_pairs, &b.path))
    });
    let runs_counted = match params.scope {
        BoardScope::Run => 1,
        BoardScope::Project => survey.project_runs,
    };
    PlanVerdict {
        verdict: sentence(&resources, runs_counted, survey.false_wait_s),
        project_runs: survey.project_runs,
        false_wait_s: survey.false_wait_s,
        treemap: treemap(&survey.all, &TaskLooks::new(&index), BOX_CAP),
        resources_total: resources.len(),
        resources,
        chains: survey.current.chains,
        plain_chains: survey.current.plain_chains,
        longest_chain: survey.current.longest_chain,
    }
}

pub fn full_map(
    snapshot: &RunSnapshot,
    history: &ProjectHistory,
    changed: &ChangedFiles,
    params: &BoardParams,
) -> ResourceMap {
    let index = Index::new(snapshot, params);
    let survey = Survey::new(&index, history, changed, params);
    ResourceMap {
        treemap: treemap(&survey.all, &TaskLooks::new(&index), usize::MAX),
    }
}

struct Survey {
    current: RunPlan,
    all: Vec<ContendedResource>,
    project_runs: usize,
    false_wait_s: u64,
}

impl Survey {
    fn new(
        index: &Index<'_>,
        history: &ProjectHistory,
        changed: &ChangedFiles,
        params: &BoardParams,
    ) -> Survey {
        let limit = params.project_runs.clamp(1, BoardParams::MAX_PROJECT_RUNS);
        let project_runs = (1 + history.runs.len()).min(limit);
        let current = RunPlan::new(index, changed);
        let mut tallies = current.tallies.clone();
        let mut false_wait_s = current.false_wait_s;
        if params.scope == BoardScope::Project {
            for snapshot in history.runs.iter().take(project_runs - 1) {
                let other_run = RunPlan::new(&Index::new(snapshot, params), changed);
                false_wait_s += other_run.false_wait_s;
                let tallies_of_run = other_run.tallies.into_iter();
                tallies.extend(tallies_of_run.map(|t| Tally { chain: None, ..t }));
            }
        }
        Survey {
            all: classify_all(merge(tallies)),
            current,
            project_runs,
            false_wait_s,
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
            || self.causes.iter().any(|c| c.tag == CauseTag::SerialChain)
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

fn counted(count: usize, one: &'static str, many: &'static str) -> String {
    format!("{count} {}", plural(count, one, many))
}

#[derive(Debug, Clone)]
struct Tally {
    path: String,
    synthetic: Option<CauseTag>,
    folder: bool,
    wait_s: u64,
    tasks: Vec<String>,
    flow_items: usize,
    overlap_pairs: u64,
    runs: BTreeSet<String>,
    total_changed: Vec<usize>,
    inside_changed: Vec<usize>,
    chain: Option<String>,
}

fn merge(tallies: Vec<Tally>) -> Vec<Tally> {
    let mut merged: BTreeMap<String, Tally> = BTreeMap::new();
    for tally in tallies {
        match merged.get_mut(&tally.path) {
            None => {
                merged.insert(tally.path.clone(), tally);
            }
            Some(into) => {
                into.folder |= tally.folder;
                into.wait_s += tally.wait_s;
                into.tasks.extend(tally.tasks);
                into.flow_items += tally.flow_items;
                into.overlap_pairs += tally.overlap_pairs;
                into.runs.extend(tally.runs);
                into.total_changed.extend(tally.total_changed);
                into.inside_changed.extend(tally.inside_changed);
                into.chain = into.chain.take().or(tally.chain);
            }
        }
    }
    merged.into_values().collect()
}

fn classify_all(tallies: Vec<Tally>) -> Vec<ContendedResource> {
    tallies.into_iter().map(classify).collect()
}

fn classify(tally: Tally) -> ContendedResource {
    let causes = causes(&tally);
    let break_down_first = tally.synthetic.is_none()
        && tally.flow_items >= GOD_FLOW_ITEMS
        && (tally.wait_s >= GOD_WAIT_S || tally.overlap_pairs >= GOD_OVERLAP_PAIRS);
    ContendedResource {
        remedy: causes[0].tag.remedy(),
        causes,
        break_down_first,
        synthetic: tally.synthetic.is_some(),
        folder: tally.folder,
        wait_s: tally.wait_s,
        flow_items: tally.flow_items,
        overlap_pairs: tally.overlap_pairs,
        runs: tally.runs.into_iter().collect(),
        tasks: tally.tasks,
        path: tally.path,
    }
}

fn causes(tally: &Tally) -> Vec<Cause> {
    if let Some(tag) = tally.synthetic {
        let (one, many) = match tag {
            CauseTag::SharedCheckout => ("shared-checkout task", "shared-checkout tasks"),
            _ => ("exclusive task", "exclusive tasks"),
        };
        return vec![Cause {
            tag,
            evidence: format!(
                "{}; {}",
                counted(tally.tasks.len(), one, many),
                false_wait_text(tally.wait_s)
            ),
        }];
    }
    let found: Vec<Cause> = [
        append_collision(tally),
        own_too_wide(tally),
        serial_chain(tally),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !found.is_empty() {
        return found;
    }
    vec![Cause {
        tag: CauseTag::SharedEdit,
        evidence: format!(
            "{} {}; {}, counting tasks that own a path inside it or a folder above it; {}",
            tally.tasks.len(),
            plural(tally.tasks.len(), "task owns it", "tasks own it"),
            counted(
                usize::try_from(tally.overlap_pairs).unwrap_or(usize::MAX),
                "open overlap pair",
                "open overlap pairs"
            ),
            false_wait_text(tally.wait_s)
        ),
    }]
}

fn false_wait_text(wait_s: u64) -> String {
    match wait_s {
        0 => "no false wait".to_string(),
        wait_s => format!("{} false wait", duration_text(wait_s)),
    }
}

fn append_collision(tally: &Tally) -> Option<Cause> {
    let median = DoubledMedian::of(&tally.total_changed)?;
    let collides =
        !tally.folder && tally.flow_items >= APPEND_MIN_FLOW_ITEMS && median.above(FEW_FILES);
    collides.then(|| Cause {
        tag: CauseTag::AppendCollision,
        evidence: format!(
            "{} {}; median {} files changed per task",
            tally.flow_items,
            plural(tally.flow_items, "flow item owns it", "flow items own it"),
            median.text()
        ),
    })
}

fn own_too_wide(tally: &Tally) -> Option<Cause> {
    let median = DoubledMedian::of(&tally.inside_changed)?;
    (tally.folder && !median.above(FEW_FILES)).then(|| Cause {
        tag: CauseTag::OwnTooWide,
        evidence: format!(
            "median {} changed files inside the folder per task",
            median.text()
        ),
    })
}

fn serial_chain(tally: &Tally) -> Option<Cause> {
    tally.chain.as_ref().map(|chain| Cause {
        tag: CauseTag::SerialChain,
        evidence: format!("shared on a link of {chain}"),
    })
}

struct DoubledMedian(usize);

impl DoubledMedian {
    fn of(values: &[usize]) -> Option<DoubledMedian> {
        if values.is_empty() {
            return None;
        }
        let mut sorted = values.to_vec();
        sorted.sort_unstable();
        let mid = sorted.len() / 2;
        Some(DoubledMedian(if sorted.len() % 2 == 1 {
            sorted[mid] * 2
        } else {
            sorted[mid - 1] + sorted[mid]
        }))
    }

    fn above(&self, limit: usize) -> bool {
        self.0 > limit * 2
    }

    fn text(&self) -> String {
        if self.0.is_multiple_of(2) {
            (self.0 / 2).to_string()
        } else {
            format!("{}.5", self.0 / 2)
        }
    }
}

struct RunPlan {
    tallies: Vec<Tally>,
    chains: Vec<SerialChain>,
    plain_chains: usize,
    longest_chain: Vec<String>,
    false_wait_s: u64,
}

impl RunPlan {
    fn new(index: &Index<'_>, changed: &ChangedFiles) -> RunPlan {
        let facts = RunFacts::new(index, changed);
        let links = facts.flow_links();
        let chains = serial_chains(&links);
        let plain_chains = plain_chain_count(&links);
        let owners = facts.owners();
        let overlapping = RunFacts::overlapping_owners(&owners);
        let mut tallies = facts.path_tallies(&owners, &overlapping, &chains);
        tallies.extend(facts.synthetic_tallies());
        RunPlan {
            tallies,
            chains,
            plain_chains,
            longest_chain: facts.longest_chain(),
            false_wait_s: facts.false_wait_total(&overlapping),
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
    ancestors: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

impl<'a> RunFacts<'a> {
    fn new(index: &'a Index<'a>, given: &ChangedFiles) -> RunFacts<'a> {
        let work: Vec<&TaskRow> = index
            .visible
            .iter()
            .copied()
            .filter(|t| t.is_work())
            .collect();
        let run_end = run_end(index);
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
            .map(|t| (t.task_id.as_str(), timing(index, t, run_end)))
            .collect();
        let changed = work
            .iter()
            .filter_map(|t| changed_files(index, given, t).map(|files| (t.task_id.as_str(), files)))
            .collect();
        let ancestors = ancestors(index, &work);
        RunFacts {
            index,
            work,
            flow,
            timing,
            changed,
            ancestors,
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

    fn ordered(&self, a: &str, b: &str) -> bool {
        let reaches =
            |from: &str, to: &str| self.ancestors.get(from).is_some_and(|s| s.contains(to));
        reaches(a, b) || reaches(b, a)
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

fn run_end(index: &Index<'_>) -> DateTime<Utc> {
    let run = &index.snapshot.run;
    run.ended_at.unwrap_or_else(|| {
        index
            .snapshot
            .events
            .iter()
            .map(|e| e.at)
            .max()
            .map_or(run.started_at, |last| last.max(run.started_at))
    })
}

fn timing(index: &Index<'_>, task: &TaskRow, run_end: DateTime<Utc>) -> Timing {
    let claims: Vec<Interval> = index
        .snapshot
        .workers
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(task.task_id.as_str()))
        .filter_map(|w| {
            let start = w.claimed_at?;
            let end = w.ended_at.or(task.finished_at).unwrap_or(run_end);
            (start < end).then_some((start, end))
        })
        .collect();
    let first_claim = claims.iter().map(|(start, _)| *start).min();
    let wait_end = first_claim.or(task.finished_at).unwrap_or(run_end);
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

fn changed_files(index: &Index<'_>, given: &ChangedFiles, task: &TaskRow) -> Option<Vec<String>> {
    if let Some(files) = given.get(&task.task_id) {
        return Some(files.clone());
    }
    match facts::fact_task_changed_files(index, task) {
        Fact::Recorded { value } => Some(value),
        Fact::NotRecorded { .. } => None,
    }
}

fn ancestors<'a>(index: &Index<'a>, work: &[&'a TaskRow]) -> BTreeMap<&'a str, BTreeSet<&'a str>> {
    let mut memo: BTreeMap<&'a str, BTreeSet<&'a str>> = BTreeMap::new();
    for task in work {
        ancestors_of(
            index,
            task.task_id.as_str(),
            &mut memo,
            &mut BTreeSet::new(),
        );
    }
    memo
}

fn ancestors_of<'a>(
    index: &Index<'a>,
    id: &'a str,
    memo: &mut BTreeMap<&'a str, BTreeSet<&'a str>>,
    visiting: &mut BTreeSet<&'a str>,
) -> BTreeSet<&'a str> {
    if let Some(found) = memo.get(id) {
        return found.clone();
    }
    if !visiting.insert(id) {
        return BTreeSet::new();
    }
    let mut found = BTreeSet::new();
    for blocker in index.blockers_of(id) {
        found.insert(blocker);
        found.extend(ancestors_of(index, blocker, memo, visiting));
    }
    visiting.remove(id);
    memo.insert(id, found.clone());
    found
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
        owners
            .iter()
            .map(|(path, direct)| self.path_tally(path, direct, &overlapping[path], chains))
            .collect()
    }

    fn path_tally(
        &self,
        path: &str,
        direct: &[&str],
        overlapping: &[&str],
        chains: &[SerialChain],
    ) -> Tally {
        let inside = format!("{}/", path.trim_end_matches('/'));
        let folder = path.ends_with('/')
            || self
                .changed
                .values()
                .flatten()
                .any(|f| f.starts_with(&inside));
        let with_diffs: Vec<&Vec<String>> =
            direct.iter().filter_map(|t| self.changed.get(t)).collect();
        Tally {
            path: path.to_string(),
            synthetic: None,
            folder,
            wait_s: direct
                .iter()
                .map(|t| self.timing[t].false_wait(&self.timings(overlapping, t)))
                .sum(),
            tasks: direct.iter().map(|t| t.to_string()).collect(),
            flow_items: self.flow_count(direct),
            overlap_pairs: self.open_pairs(direct, overlapping),
            runs: self.slug(),
            total_changed: with_diffs.iter().map(|files| files.len()).collect(),
            inside_changed: with_diffs
                .iter()
                .map(|files| files.iter().filter(|f| f.starts_with(&inside)).count())
                .collect(),
            chain: chains
                .iter()
                .find(|c| {
                    c.links
                        .iter()
                        .any(|l| l.shared_paths.iter().any(|p| p == path))
                })
                .map(|c| c.id.clone()),
        }
    }

    fn open_pairs(&self, direct: &[&str], overlapping: &[&str]) -> u64 {
        let mut pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
        for a in direct {
            for b in overlapping
                .iter()
                .filter(|b| *b != a && !self.ordered(a, b))
            {
                pairs.insert(if a < b { (a, b) } else { (b, a) });
            }
        }
        pairs.len() as u64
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
                CauseTag::ExclusiveTask,
                &exclusive,
                exclusive_wait,
            ),
            self.synthetic(
                SHARED_CHECKOUT_KEY,
                CauseTag::SharedCheckout,
                &shared,
                shared_wait,
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn false_wait_total(&self, overlapping: &BTreeMap<&str, Vec<&'a str>>) -> u64 {
        let all: Vec<&str> = self.work.iter().map(|t| t.task_id.as_str()).collect();
        let exclusive = self.tasks_where(|t| !t.parallel);
        let shared = self.tasks_where(|t| t.worktree_mode == SHARED_MODE);
        let mut total = 0;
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
            total += timing.false_wait(&self.timings(&holders, &task.task_id));
        }
        total
    }

    fn tasks_where(&self, keep: impl Fn(&TaskRow) -> bool) -> Vec<&'a str> {
        self.work
            .iter()
            .filter(|t| keep(t))
            .map(|t| t.task_id.as_str())
            .collect()
    }

    fn synthetic(&self, key: &str, tag: CauseTag, tasks: &[&str], wait_s: u64) -> Option<Tally> {
        (wait_s > 0).then(|| Tally {
            path: key.to_string(),
            synthetic: Some(tag),
            folder: false,
            wait_s,
            tasks: tasks.iter().map(|t| t.to_string()).collect(),
            flow_items: self.flow_count(tasks),
            overlap_pairs: 0,
            runs: self.slug(),
            total_changed: Vec::new(),
            inside_changed: Vec::new(),
            chain: None,
        })
    }

    fn longest_chain(&self) -> Vec<String> {
        let mut memo: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut best: Vec<String> = Vec::new();
        for task in &self.work {
            let chain = self.chain_to(&task.task_id, &mut memo, &mut BTreeSet::new());
            if chain.len() > best.len() {
                best = chain;
            }
        }
        best
    }

    fn chain_to<'b>(
        &'b self,
        id: &'b str,
        memo: &mut BTreeMap<&'b str, Vec<String>>,
        visiting: &mut BTreeSet<&'b str>,
    ) -> Vec<String> {
        if let Some(chain) = memo.get(id) {
            return chain.clone();
        }
        if !visiting.insert(id) {
            return Vec::new();
        }
        let mut longest: Vec<String> = Vec::new();
        for blocker in self
            .index
            .blockers_of(id)
            .into_iter()
            .filter(|b| self.timing.contains_key(b))
        {
            let chain = self.chain_to(blocker, memo, visiting);
            if chain.len() > longest.len() {
                longest = chain;
            }
        }
        visiting.remove(id);
        longest.push(id.to_string());
        memo.insert(id, longest.clone());
        longest
    }
}

#[derive(Debug, Clone, Default)]
struct FlowLink {
    shared: BTreeSet<String>,
    wait_s: u64,
}

type FlowLinks = BTreeMap<(String, String), FlowLink>;

impl RunFacts<'_> {
    fn flow_links(&self) -> FlowLinks {
        let mut links = FlowLinks::new();
        for dep in &self.index.snapshot.deps {
            let (Some(from), Some(to)) = (
                self.flow.get(dep.blocked_by.as_str()),
                self.flow.get(dep.task_id.as_str()),
            ) else {
                continue;
            };
            if from == to {
                continue;
            }
            let link = links.entry((from.clone(), to.clone())).or_default();
            link.shared
                .extend(self.shared_paths(&dep.blocked_by, &dep.task_id));
            link.wait_s = link
                .wait_s
                .max(self.link_wait(&dep.blocked_by, &dep.task_id));
        }
        links
    }

    fn shared_paths(&self, blocker: &str, task: &str) -> Vec<String> {
        let mut shared = Vec::new();
        for p in self.own(blocker) {
            for q in self.own(task).iter().filter(|q| paths_overlap(p, q)) {
                shared.push(if p.len() >= q.len() { p } else { q }.to_string());
            }
        }
        shared
    }

    fn link_wait(&self, blocker: &str, task: &str) -> u64 {
        let task = &self.timing[task];
        self.timing[blocker]
            .finished
            .map_or(0, |done| seconds(task.created, done).min(task.dep_wait))
    }
}

fn serial_chains(links: &FlowLinks) -> Vec<SerialChain> {
    let mut chains: Vec<SerialChain> = maximal_paths(links, |l| !l.shared.is_empty())
        .into_iter()
        .map(|items| serial_chain_of(links, items))
        .collect();
    chains.sort_by(|a, b| {
        (b.cost_s, b.items.len(), &a.items[0]).cmp(&(a.cost_s, a.items.len(), &b.items[0]))
    });
    chains.truncate(CHAIN_CAP);
    for (i, chain) in chains.iter_mut().enumerate() {
        chain.id = format!("chain:{i}");
    }
    chains
}

fn serial_chain_of(links: &FlowLinks, items: Vec<String>) -> SerialChain {
    let links: Vec<ChainLink> = items
        .windows(2)
        .map(|pair| {
            let link = &links[&(pair[0].clone(), pair[1].clone())];
            ChainLink {
                from: pair[0].clone(),
                to: pair[1].clone(),
                shared_paths: link.shared.iter().cloned().collect(),
                wait_s: link.wait_s,
            }
        })
        .collect();
    let shared: BTreeSet<String> = links
        .iter()
        .flat_map(|l| l.shared_paths.iter().cloned())
        .collect();
    SerialChain {
        id: String::new(),
        cost_s: links.iter().map(|l| l.wait_s).sum(),
        shared_paths: shared.into_iter().collect(),
        links,
        items,
    }
}

fn plain_chain_count(links: &FlowLinks) -> usize {
    maximal_paths(links, |_| true)
        .iter()
        .filter(|items| {
            items
                .windows(2)
                .all(|pair| links[&(pair[0].clone(), pair[1].clone())].shared.is_empty())
        })
        .count()
}

fn maximal_paths(links: &FlowLinks, keep: impl Fn(&FlowLink) -> bool) -> Vec<Vec<String>> {
    let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut has_parent: BTreeSet<&str> = BTreeSet::new();
    for ((from, to), _) in links.iter().filter(|(_, link)| keep(link)) {
        next.entry(from).or_default().push(to);
        has_parent.insert(to);
    }
    let mut walk = PathWalk {
        next: &next,
        budget: DFS_EXPANSION_CAP,
        found: Vec::new(),
    };
    for start in next.keys().filter(|n| !has_parent.contains(*n)) {
        walk.extend(&mut vec![start]);
    }
    walk.found
}

struct PathWalk<'a> {
    next: &'a BTreeMap<&'a str, Vec<&'a str>>,
    budget: usize,
    found: Vec<Vec<String>>,
}

impl<'a> PathWalk<'a> {
    fn extend(&mut self, path: &mut Vec<&'a str>) {
        if self.budget == 0 {
            return;
        }
        self.budget -= 1;
        let last = path[path.len() - 1];
        let open: Vec<&str> = self
            .next
            .get(last)
            .map(|n| n.iter().copied().filter(|n| !path.contains(n)).collect())
            .unwrap_or_default();
        if open.is_empty() {
            if path.len() >= MIN_CHAIN_ITEMS {
                self.found
                    .push(path.iter().map(|n| n.to_string()).collect());
            }
            return;
        }
        for node in open {
            path.push(node);
            self.extend(path);
            path.pop();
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
