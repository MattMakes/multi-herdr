use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;

use crate::taskledger::util::paths_overlap;

const APPEND_MIN_OWNERS: usize = 3;
const FEW_FILES: f64 = 3.0;
const APPEND_MAX_LINES_CHANGED: f64 = 25.0;
const APPEND_MAX_LINES_DELETED: f64 = 2.0;
const WIDE_FOLDER_MIN_OWNERS: usize = 2;
const MIN_CHAIN_NODES: usize = 3;
const MAX_CHAINS: usize = 100;
const MAX_PATH_EXPANSIONS: usize = 10_000;
const RELEASE_HISTORY_NAMES: [&str; 5] =
    ["changelog", "changes", "history", "news", "release-notes"];
const PROSE_EXTENSIONS: [&str; 4] = ["", "md", "rst", "txt"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceCause {
    ExclusiveTask,
    SharedCheckout,
    AppendCollision,
    OwnTooWide,
    SerialChain,
    SharedEdit,
}

pub fn remedy(cause: ResourceCause) -> &'static str {
    match cause {
        ResourceCause::ExclusiveTask => {
            "Drop Parallel: no (parallel=0), or give the task a narrow Own list."
        }
        ResourceCause::SharedCheckout => {
            "Use isolated or grouped task worktrees unless large assets require shared checkout."
        }
        ResourceCause::AppendCollision => "Use fragments: 1 new file per task, merged at release.",
        ResourceCause::OwnTooWide => "Narrow Own to the exact files each task changes.",
        ResourceCause::SerialChain => {
            "Break it down first, or put a contract in front of it, before the tasks that need it."
        }
        ResourceCause::SharedEdit => "Split the file, or run 1 task first.",
    }
}

pub fn remedy_for(cause: ResourceCause, path: &str, is_folder: bool) -> &'static str {
    match cause {
        ResourceCause::SerialChain if is_folder => {
            "Narrow Own to the exact files in the folder, or put a contract in front of them, \
             before the tasks that need them."
        }
        ResourceCause::SharedEdit if is_folder => {
            "Narrow Own to the exact files in the folder, or run 1 task first."
        }
        ResourceCause::AppendCollision if !is_release_history(path) => {
            "Split the file, so that each task adds to a part of its own, or run 1 task first."
        }
        _ => remedy(cause),
    }
}

fn is_release_history(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let (stem, extension) = name.split_once('.').unwrap_or((&name, ""));
    RELEASE_HISTORY_NAMES.contains(&stem) && PROSE_EXTENSIONS.contains(&extension)
}

pub fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RuntimeDiffs {
    pub total_changed_per_task: Vec<u64>,
    pub changed_in_folder_per_task: Vec<u64>,
    pub lines_changed_in_file_per_task: Vec<u64>,
    pub lines_deleted_in_file_per_task: Vec<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResourceEvidence {
    pub path: String,
    pub synthetic: Option<ResourceCause>,
    pub is_folder: bool,
    pub distinct_owners: usize,
    pub overlaps_narrower_child: bool,
    pub in_serial_chain: bool,
    pub own_path_counts: Vec<u64>,
    pub runtime_diffs: Option<RuntimeDiffs>,
}

impl ResourceEvidence {
    fn recorded_diffs(&self) -> Option<&RuntimeDiffs> {
        self.runtime_diffs
            .as_ref()
            .filter(|diffs| !diffs.total_changed_per_task.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CauseMatch {
    pub cause: ResourceCause,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Classification {
    pub primary: ResourceCause,
    pub remedy: &'static str,
    pub causes: Vec<CauseMatch>,
}

pub fn classify_resource(evidence: &ResourceEvidence) -> Classification {
    let causes = matching_causes(evidence);
    let primary = causes[0].cause;
    Classification {
        primary,
        remedy: remedy_for(primary, &evidence.path, evidence.is_folder),
        causes,
    }
}

fn matching_causes(evidence: &ResourceEvidence) -> Vec<CauseMatch> {
    if let Some(cause) = evidence.synthetic {
        return vec![CauseMatch {
            cause,
            evidence: counted(evidence.distinct_owners, "task"),
        }];
    }
    let found: Vec<CauseMatch> = [
        append_collision(evidence),
        own_too_wide(evidence),
        serial_chain(evidence),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !found.is_empty() {
        return found;
    }
    vec![CauseMatch {
        cause: ResourceCause::SharedEdit,
        evidence: counted(evidence.distinct_owners, "owner"),
    }]
}

fn append_collision(evidence: &ResourceEvidence) -> Option<CauseMatch> {
    if evidence.is_folder || evidence.distinct_owners < APPEND_MIN_OWNERS {
        return None;
    }
    let numbers = match evidence.recorded_diffs() {
        Some(diffs) => small_append_in_wide_tasks(diffs)?,
        None => wide_own_lists(&evidence.own_path_counts)?,
    };
    Some(CauseMatch {
        cause: ResourceCause::AppendCollision,
        evidence: format!("{}; {numbers}", counted(evidence.distinct_owners, "owner")),
    })
}

fn small_append_in_wide_tasks(diffs: &RuntimeDiffs) -> Option<String> {
    let files = median(&diffs.total_changed_per_task)?;
    let changed = median(&diffs.lines_changed_in_file_per_task)?;
    let deleted = median(&diffs.lines_deleted_in_file_per_task)?;
    let is_small_append =
        changed <= APPEND_MAX_LINES_CHANGED && deleted <= APPEND_MAX_LINES_DELETED;
    (files > FEW_FILES && is_small_append).then(|| {
        format!(
            "median per task: {files} files changed, {changed} lines changed and {deleted} lines deleted in this file"
        )
    })
}

fn wide_own_lists(own_path_counts: &[u64]) -> Option<String> {
    let paths = median(own_path_counts)?;
    (paths > FEW_FILES).then(|| format!("median per task: {paths} Own paths"))
}

fn own_too_wide(evidence: &ResourceEvidence) -> Option<CauseMatch> {
    if !evidence.is_folder {
        return None;
    }
    let numbers = match evidence.recorded_diffs() {
        Some(diffs) => {
            let files = median(&diffs.changed_in_folder_per_task)?;
            (files <= FEW_FILES)
                .then(|| format!("median per task: {files} files changed inside the folder"))
        }
        None => broad_folder_claim(evidence),
    }?;
    Some(CauseMatch {
        cause: ResourceCause::OwnTooWide,
        evidence: numbers,
    })
}

fn broad_folder_claim(evidence: &ResourceEvidence) -> Option<String> {
    let owners = counted(evidence.distinct_owners, "owner");
    if evidence.overlaps_narrower_child {
        return Some(format!(
            "{owners} of the folder; another Own path is inside it"
        ));
    }
    (evidence.distinct_owners >= WIDE_FOLDER_MIN_OWNERS).then(|| format!("{owners} of the folder"))
}

fn serial_chain(evidence: &ResourceEvidence) -> Option<CauseMatch> {
    evidence.in_serial_chain.then(|| CauseMatch {
        cause: ResourceCause::SerialChain,
        evidence: format!(
            "{}; shared on a link of a chain of {MIN_CHAIN_NODES} or more tasks",
            counted(evidence.distinct_owners, "owner")
        ),
    })
}

fn median(values: &[u64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let upper = *sorted.get(sorted.len() / 2)?;
    let lower = sorted[(sorted.len() - 1) / 2];
    Some((lower as f64 + upper as f64) / 2.0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ContentionNode {
    pub id: String,
    pub own: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainLink {
    pub blocker: String,
    pub blocked: String,
    pub shared_paths: Vec<String>,
    pub wait_s: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SerialChain {
    pub node_ids: Vec<String>,
    pub links: Vec<ChainLink>,
    pub total_wait_s: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SerialChainsResult {
    pub chains: Vec<SerialChain>,
    pub plain_chains: usize,
}

pub fn find_serial_chains(
    nodes: &[ContentionNode],
    edges: &[(usize, usize, u64)],
) -> SerialChainsResult {
    let links = chain_links(nodes, edges);
    let mut chains: Vec<SerialChain> = maximal_paths(&links, |link| !link.shared_paths.is_empty())
        .iter()
        .map(|path| serial_chain_along(nodes, &links, path))
        .collect();
    chains.sort_by(|a, b| chain_rank(a).cmp(&chain_rank(b)));
    chains.truncate(MAX_CHAINS);
    let plain_chains = maximal_paths(&links, |_| true)
        .iter()
        .filter(|path| links_along(&links, path).all(|link| link.shared_paths.is_empty()))
        .count();
    SerialChainsResult {
        chains,
        plain_chains,
    }
}

fn chain_rank(chain: &SerialChain) -> (Reverse<u64>, Reverse<usize>, &[String]) {
    (
        Reverse(chain.total_wait_s),
        Reverse(chain.node_ids.len()),
        &chain.node_ids,
    )
}

type Links = BTreeMap<(usize, usize), ChainLink>;

fn chain_links(nodes: &[ContentionNode], edges: &[(usize, usize, u64)]) -> Links {
    let mut links = Links::new();
    for &(blocker, blocked, wait_s) in edges {
        links
            .entry((blocker, blocked))
            .and_modify(|link| link.wait_s = link.wait_s.max(wait_s))
            .or_insert_with(|| ChainLink {
                blocker: nodes[blocker].id.clone(),
                blocked: nodes[blocked].id.clone(),
                shared_paths: shared_paths(&nodes[blocker], &nodes[blocked]),
                wait_s,
            });
    }
    links
}

fn serial_chain_along(nodes: &[ContentionNode], links: &Links, path: &[usize]) -> SerialChain {
    let links: Vec<ChainLink> = links_along(links, path).cloned().collect();
    SerialChain {
        node_ids: path.iter().map(|&node| nodes[node].id.clone()).collect(),
        total_wait_s: links.iter().map(|link| link.wait_s).sum(),
        links,
    }
}

fn links_along<'a>(links: &'a Links, path: &'a [usize]) -> impl Iterator<Item = &'a ChainLink> {
    path.windows(2).map(|pair| &links[&(pair[0], pair[1])])
}

fn maximal_paths(links: &Links, keep: impl Fn(&ChainLink) -> bool) -> Vec<Vec<usize>> {
    let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut blocked_nodes = BTreeSet::new();
    for (&(blocker, blocked), _) in links.iter().filter(|(_, link)| keep(link)) {
        next.entry(blocker).or_default().push(blocked);
        blocked_nodes.insert(blocked);
    }
    let mut walk = PathWalk {
        next: &next,
        expansions_left: MAX_PATH_EXPANSIONS,
        found: Vec::new(),
    };
    for &start in next.keys().filter(|node| !blocked_nodes.contains(node)) {
        walk.extend(&mut vec![start]);
    }
    walk.found
}

struct PathWalk<'a> {
    next: &'a BTreeMap<usize, Vec<usize>>,
    expansions_left: usize,
    found: Vec<Vec<usize>>,
}

impl PathWalk<'_> {
    fn extend(&mut self, path: &mut Vec<usize>) {
        if self.expansions_left == 0 {
            return;
        }
        self.expansions_left -= 1;
        let unvisited: Vec<usize> = path
            .last()
            .and_then(|last| self.next.get(last))
            .into_iter()
            .flatten()
            .copied()
            .filter(|node| !path.contains(node))
            .collect();
        if unvisited.is_empty() && path.len() >= MIN_CHAIN_NODES {
            self.found.push(path.clone());
        }
        for node in unvisited {
            path.push(node);
            self.extend(path);
            path.pop();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverlapPair {
    pub first: String,
    pub second: String,
    pub paths: Vec<String>,
}

pub fn find_unblocked_overlaps(
    nodes: &[ContentionNode],
    edges: &[(usize, usize)],
) -> Vec<OverlapPair> {
    let reachable = reachable_nodes(nodes.len(), edges);
    let mut pairs = Vec::new();
    for (i, first) in nodes.iter().enumerate() {
        for (j, second) in nodes.iter().enumerate().skip(i + 1) {
            if reachable[i].contains(&j) || reachable[j].contains(&i) {
                continue;
            }
            let paths = shared_paths(first, second);
            if !paths.is_empty() {
                pairs.push(OverlapPair {
                    first: first.id.clone(),
                    second: second.id.clone(),
                    paths,
                });
            }
        }
    }
    pairs
}

fn reachable_nodes(node_count: usize, edges: &[(usize, usize)]) -> Vec<BTreeSet<usize>> {
    let mut next = vec![Vec::new(); node_count];
    for &(blocker, blocked) in edges {
        next[blocker].push(blocked);
    }
    (0..node_count)
        .map(|start| {
            let mut seen = BTreeSet::new();
            let mut queue = VecDeque::from([start]);
            while let Some(node) = queue.pop_front() {
                queue.extend(next[node].iter().copied().filter(|&n| seen.insert(n)));
            }
            seen
        })
        .collect()
}

fn shared_paths(a: &ContentionNode, b: &ContentionNode) -> Vec<String> {
    let mut shared = BTreeSet::new();
    for p in &a.own {
        for q in b.own.iter().filter(|q| paths_overlap(p, q)) {
            shared.insert(if p.len() >= q.len() { p } else { q });
        }
    }
    shared.into_iter().cloned().collect()
}
