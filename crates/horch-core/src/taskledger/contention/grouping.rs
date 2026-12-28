use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::taskledger::util::paths_overlap;

pub const MAX_GROUP_SIZE: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", content = "group", rename_all = "snake_case")]
pub enum WorktreeOverride {
    Group(String),
    Isolated,
    Shared,
    #[serde(rename = "none")]
    NoWorktree,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "judgement", rename_all = "snake_case")]
pub enum WorktreeGroupJudgement {
    Group { keys: Vec<String>, reason: String },
    Isolated { keys: Vec<String>, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupingTask {
    pub key: String,
    pub wave: usize,
    pub blockers: Vec<String>,
    pub own: Vec<String>,
    pub parallel: bool,
    pub is_report: bool,
    pub is_fan_out: bool,
    pub check: Option<String>,
    pub breaks_down: Vec<String>,
    pub worktree_override: Option<WorktreeOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposedGroup {
    pub name: String,
    pub is_explicit: bool,
    pub wave: usize,
    pub blockers: Vec<String>,
    pub member_keys: Vec<String>,
    pub worktrees_saved: usize,
    pub own_overlaps: usize,
    pub judgement: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IsolatedTaskNote {
    pub key: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupOverlapError {
    pub group: String,
    pub keys: Vec<String>,
    pub paths: Vec<String>,
    pub problem: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WorktreeSummary {
    pub worktrees_total: usize,
    pub worktree_using_tasks: usize,
    pub worktree_groups_count: usize,
    pub grouped_tasks_count: usize,
    pub isolated_tasks_count: usize,
    pub workers_per_worktree: f64,
    pub worktrees_saved: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct GroupingResult {
    pub groups: Vec<ProposedGroup>,
    pub isolated: Vec<IsolatedTaskNote>,
    pub errors: Vec<GroupOverlapError>,
    pub summary: WorktreeSummary,
}

pub fn propose_worktree_groups(
    tasks: &[GroupingTask],
    judgements: &BTreeMap<String, WorktreeGroupJudgement>,
) -> GroupingResult {
    let explicit = explicit_groups(tasks);
    let errors: Vec<GroupOverlapError> = explicit
        .iter()
        .flat_map(|(name, members)| explicit_group_errors(name, members))
        .collect();
    let mut taken = KEYWORDS
        .into_iter()
        .chain(explicit.keys().copied())
        .map(String::from)
        .collect();
    let mut placement = Placement::default();
    place_explicit_groups(&explicit, &errors, &mut placement);
    place_opted_out_tasks(tasks, judgements, &mut placement);
    place_computed_groups(tasks, &mut taken, &mut placement);
    for group in &mut placement.groups {
        group.judgement = written_group_reason(group, judgements);
    }
    placement
        .groups
        .sort_by_cached_key(|g| (g.judgement.is_some(), g.wave, g.name.clone()));
    GroupingResult {
        summary: summarize(tasks, &placement),
        groups: placement.groups,
        isolated: placement
            .isolated
            .into_iter()
            .map(|(key, reason)| IsolatedTaskNote { key, reason })
            .collect(),
        errors,
    }
}

const KEYWORDS: [&str; 2] = ["isolated", "shared"];

const MAX_NAME_LEN: usize = 40;

#[derive(Default)]
struct Placement {
    groups: Vec<ProposedGroup>,
    isolated: BTreeMap<String, String>,
}

impl Placement {
    fn isolate(&mut self, task: &GroupingTask, reason: impl Into<String>) {
        self.isolated.insert(task.key.clone(), reason.into());
    }

    fn group(&mut self, name: String, is_explicit: bool, members: &[&GroupingTask]) {
        let mut member_keys: Vec<String> = members.iter().map(|task| task.key.clone()).collect();
        member_keys.sort();
        self.groups.push(ProposedGroup {
            name,
            is_explicit,
            wave: members[0].wave,
            blockers: blocker_set(members[0]),
            worktrees_saved: member_keys.len() - 1,
            member_keys,
            own_overlaps: 0,
            judgement: None,
        });
    }
}

fn blocker_set(task: &GroupingTask) -> Vec<String> {
    let blockers: BTreeSet<&String> = task.blockers.iter().collect();
    blockers.into_iter().cloned().collect()
}

fn explicit_groups(tasks: &[GroupingTask]) -> BTreeMap<&str, Vec<&GroupingTask>> {
    let mut groups: BTreeMap<&str, Vec<&GroupingTask>> = BTreeMap::new();
    for task in tasks {
        if let Some(WorktreeOverride::Group(name)) = &task.worktree_override {
            groups.entry(name).or_default().push(task);
        }
    }
    groups
}

fn explicit_group_errors(name: &str, members: &[&GroupingTask]) -> Vec<GroupOverlapError> {
    let refuse = |keys: Vec<String>, paths: Vec<String>, detail: String| GroupOverlapError {
        group: name.into(),
        keys,
        paths,
        problem: format!("Worktree group `{name}`: {detail}"),
    };
    let unsafe_members = members.iter().filter_map(|task| {
        let reason = never_shares(task)?;
        let detail = format!("{} cannot share a worktree: {reason}", task.key);
        Some(refuse(
            vec![task.key.clone()],
            task.breaks_down.clone(),
            detail,
        ))
    });
    let overlaps = members.iter().enumerate().flat_map(|(index, first)| {
        members[index + 1..].iter().filter_map(move |second| {
            let paths = overlapping_paths(first, second);
            let detail = format!(
                "{} and {} overlap in Own: {}",
                first.key,
                second.key,
                ticked(&paths)
            );
            (!paths.is_empty())
                .then(|| refuse(vec![first.key.clone(), second.key.clone()], paths, detail))
        })
    });
    let split_start = different_starts(members).map(|detail| {
        let keys = members.iter().map(|task| task.key.clone()).collect();
        refuse(keys, Vec::new(), detail)
    });
    unsafe_members.chain(overlaps).chain(split_start).collect()
}

fn never_shares(task: &GroupingTask) -> Option<String> {
    if !task.breaks_down.is_empty() {
        let paths = ticked(&task.breaks_down);
        Some(format!("Breaks down {paths} — runs alone first"))
    } else if task.is_fan_out {
        Some("Fan-out: other tickets replace it".into())
    } else if task.is_report || task.own.is_empty() {
        Some("report / no tracked Own files".into())
    } else if !task.parallel {
        Some("Parallel: no".into())
    } else {
        None
    }
}

fn overlapping_paths(first: &GroupingTask, second: &GroupingTask) -> Vec<String> {
    let mut paths = BTreeSet::new();
    for a in &first.own {
        for b in second.own.iter().filter(|b| paths_overlap(a, b)) {
            paths.extend([a.clone(), b.clone()]);
        }
    }
    paths.into_iter().collect()
}

fn ticked(paths: &[String]) -> String {
    let ticked: Vec<String> = paths.iter().map(|path| format!("`{path}`")).collect();
    ticked.join(", ")
}

fn different_starts(members: &[&GroupingTask]) -> Option<String> {
    let starts: BTreeSet<(usize, Vec<String>)> = members
        .iter()
        .map(|task| (task.wave, blocker_set(task)))
        .collect();
    if starts.len() < 2 {
        return None;
    }
    let members: Vec<String> = members
        .iter()
        .map(|task| {
            let blockers = match blocker_set(task) {
                none if none.is_empty() => "none".to_string(),
                blockers => blockers.join(", "),
            };
            format!("{} (wave {}, blocked by {blockers})", task.key, task.wave)
        })
        .collect();
    Some(format!(
        "members need the same wave and blockers: {}",
        members.join(", ")
    ))
}

fn place_explicit_groups(
    explicit: &BTreeMap<&str, Vec<&GroupingTask>>,
    errors: &[GroupOverlapError],
    placement: &mut Placement,
) {
    for (&name, members) in explicit {
        if errors.iter().any(|error| error.group == name) {
            for task in members {
                placement.isolate(task, format!("explicit group `{name}` is refused"));
            }
        } else if let [only] = members[..] {
            placement.isolate(only, format!("only member of explicit group `{name}`"));
        } else {
            placement.group(name.into(), true, members);
        }
    }
}

fn place_opted_out_tasks(
    tasks: &[GroupingTask],
    judgements: &BTreeMap<String, WorktreeGroupJudgement>,
    placement: &mut Placement,
) {
    for task in tasks {
        if task.worktree_override == Some(WorktreeOverride::Isolated) {
            let written = judgements.values().find_map(|judgement| match judgement {
                WorktreeGroupJudgement::Isolated { keys, reason } if keys.contains(&task.key) => {
                    Some(reason.as_str())
                }
                _ => None,
            });
            placement.isolate(task, written.unwrap_or("explicit Worktree: isolated"));
        }
    }
}

fn place_computed_groups(
    tasks: &[GroupingTask],
    taken: &mut BTreeSet<String>,
    placement: &mut Placement,
) {
    let mut buckets: BTreeMap<(usize, Vec<String>), Vec<&GroupingTask>> = BTreeMap::new();
    for task in tasks.iter().filter(|task| task.worktree_override.is_none()) {
        if let Some(reason) = never_shares(task) {
            placement.isolate(task, reason);
        } else if is_broad_or_clean_tree_check(&task.check) {
            placement.isolate(task, "check requires full workspace or clean tree");
        } else {
            let start = (task.wave, blocker_set(task));
            buckets.entry(start).or_default().push(task);
        }
    }
    for ((wave, blockers), bucket) in buckets {
        let split_name = break_down_name(tasks, &blockers);
        for pack in disjoint_packs(bucket) {
            if let [only] = pack[..] {
                placement.isolate(only, "no disjoint sibling in same wave/blocker bucket");
                continue;
            }
            for members in split_at_cap(pack) {
                let base = split_name.clone().or_else(|| common_path_name(&members));
                let name = unused_name(base, wave, taken);
                taken.insert(name.clone());
                placement.group(name, false, &members);
            }
        }
    }
}

fn is_broad_or_clean_tree_check(check: &Option<String>) -> bool {
    let commands = check.as_deref().unwrap_or_default().split(['&', ';', '|']);
    commands.into_iter().any(|command| {
        let words: Vec<&str> = command
            .split(|c: char| c.is_whitespace() || "'\"`()".contains(c))
            .collect();
        let tests_workspace = words.windows(2).any(|pair| pair == ["cargo", "test"])
            && words.iter().any(|w| ["--workspace", "--all"].contains(w));
        tests_workspace
            || words.windows(2).any(|pair| pair == ["just", "gate"])
            || words
                .iter()
                .any(|w| *w == "HORCH_BLESS=1" || w.ends_with("scripts/phase-gate.sh"))
    })
}

fn disjoint_packs(mut bucket: Vec<&GroupingTask>) -> Vec<Vec<&GroupingTask>> {
    bucket.sort_by_key(|task| &task.key);
    let mut packs: Vec<Vec<&GroupingTask>> = Vec::new();
    for task in bucket {
        let fits = packs.iter_mut().find(|pack| {
            pack.iter()
                .all(|member| overlapping_paths(member, task).is_empty())
        });
        match fits {
            Some(pack) => pack.push(task),
            None => packs.push(vec![task]),
        }
    }
    packs
}

fn split_at_cap(mut pack: Vec<&GroupingTask>) -> Vec<Vec<&GroupingTask>> {
    pack.sort_by_cached_key(|task| (common_folder(&[task]), task.key.clone()));
    let mut chunks = Vec::new();
    for chunks_left in (1..=pack.len().div_ceil(MAX_GROUP_SIZE)).rev() {
        let rest = pack.split_off(pack.len().div_ceil(chunks_left));
        chunks.push(pack);
        pack = rest;
    }
    chunks
}

fn common_folder<'a>(tasks: &[&'a GroupingTask]) -> Vec<&'a str> {
    tasks
        .iter()
        .flat_map(|task| &task.own)
        .map(|path| {
            let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
            folder.split('/').filter(|part| !part.is_empty()).collect()
        })
        .reduce(|common: Vec<&str>, folder| {
            let pairs = common.into_iter().zip(folder);
            pairs.take_while(|(a, b)| a == b).map(|(a, _)| a).collect()
        })
        .unwrap_or_default()
}

fn break_down_name(tasks: &[GroupingTask], blockers: &[String]) -> Option<String> {
    let path = tasks
        .iter()
        .filter(|task| blockers.contains(&task.key))
        .filter_map(|task| Some((&task.key, task.breaks_down.first()?)))
        .min()?
        .1;
    let stem = kebab(Path::new(path).file_stem()?.to_str()?)?;
    Some(with_suffix(&stem, "-split"))
}

fn common_path_name(members: &[&GroupingTask]) -> Option<String> {
    kebab(&common_folder(members).join("/"))
}

fn kebab(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut name = words.join("-");
    while name.len() > MAX_NAME_LEN {
        match name.split_once('-') {
            Some((_, rest)) => name = rest.to_string(),
            None => name.truncate(MAX_NAME_LEN),
        }
    }
    (!name.is_empty()).then_some(name)
}

fn with_suffix(name: &str, suffix: &str) -> String {
    let kept = name.len().min(MAX_NAME_LEN - suffix.len());
    format!("{}{suffix}", name[..kept].trim_end_matches('-'))
}

fn unused_name(base: Option<String>, wave: usize, taken: &BTreeSet<String>) -> String {
    let (base, first_number) = match base {
        Some(base) if !taken.contains(&base) => return base,
        Some(base) => (base, 2),
        None => (format!("wave-{wave}-group"), 1),
    };
    let mut number = first_number;
    loop {
        let name = with_suffix(&base, &format!("-{number}"));
        if !taken.contains(&name) {
            return name;
        }
        number += 1;
    }
}

fn written_group_reason(
    group: &ProposedGroup,
    judgements: &BTreeMap<String, WorktreeGroupJudgement>,
) -> Option<String> {
    let has_same_members = |keys: &[String]| {
        let keys: BTreeSet<&String> = keys.iter().collect();
        keys.into_iter().eq(&group.member_keys)
    };
    let by_name = judgements.get_key_value(&group.name);
    by_name
        .into_iter()
        .chain(judgements)
        .find_map(|(name, judgement)| match judgement {
            WorktreeGroupJudgement::Group { keys, reason }
                if *name == group.name || has_same_members(keys) =>
            {
                Some(reason.clone())
            }
            _ => None,
        })
}

fn summarize(tasks: &[GroupingTask], placement: &Placement) -> WorktreeSummary {
    let isolated_tasks_count = tasks
        .iter()
        .filter(|task| {
            !task.is_report && !task.is_fan_out && placement.isolated.contains_key(&task.key)
        })
        .count();
    let grouped_tasks_count = placement.groups.iter().map(|g| g.member_keys.len()).sum();
    let worktree_groups_count = placement.groups.len();
    let worktrees_total = worktree_groups_count + isolated_tasks_count;
    let worktree_using_tasks: usize = grouped_tasks_count + isolated_tasks_count;
    WorktreeSummary {
        worktrees_total,
        worktree_using_tasks,
        worktree_groups_count,
        grouped_tasks_count,
        isolated_tasks_count,
        workers_per_worktree: match worktrees_total {
            0 => 0.0,
            total => worktree_using_tasks as f64 / total as f64,
        },
        worktrees_saved: worktree_using_tasks - worktrees_total,
    }
}
