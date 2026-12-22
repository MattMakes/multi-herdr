use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

const OWNERS_SHOWN: usize = 4;
const SOLE_CHAIN_SHOWN: usize = 3;
const SHARED_OWNERS: usize = 2;

const PAST_OWNERS_SHOWN: usize = 5;
const PAST_WAITS_SHOWN: usize = 2;
const PAST_CONFLICTS_SHOWN: usize = 2;

const TASK_BRANCHES_SHOWN: usize = 10;
const NET_GROWTH_SHOWN: i64 = 200;

const BRANCHES_OF_A_LARGE_FILE: usize = 8;
const LARGE_FILE_LINES: u64 = 1500;

const PAST_OWNERS_WITHOUT_GIT: usize = 8;
const PAST_WAITS_WITHOUT_GIT: usize = 4;
const PAST_CONFLICTS_WITHOUT_GIT: usize = 3;

const FOLDERS_WITHOUT_GOD_FILES: [&str; 2] = ["ai_docs/", "changelog.d/"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GodFileMode {
    MapCheck,
    RunPlan,
    ProjectPlan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "judgement", rename_all = "snake_case")]
pub enum GodFileJudgement {
    BreakDown {
        by_keys: Vec<String>,
        reason: String,
    },
    Leave {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GodFileJudgementState {
    Unjudged,
    BreakDown {
        by_keys: Vec<String>,
        reason: String,
        unblocked_owners: Vec<String>,
    },
    Leave {
        reason: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MapSignal {
    pub owners: Vec<String>,
    pub chain_len: usize,
    pub sole_chain_len: usize,
    pub breakdown_tasks: BTreeMap<String, Vec<String>>,
    pub written_judgement: Option<GodFileJudgement>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LedgerSignal {
    pub window_runs: usize,
    pub past_owners: usize,
    pub past_runs: usize,
    pub past_waits: usize,
    pub past_conflicts: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GitSignal {
    pub git_task_branches: usize,
    pub git_runs: usize,
    pub lines_added: u64,
    pub lines_deleted: u64,
    pub git_net_growth_lines: i64,
    pub exists_at_head: bool,
    pub current_lines: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum GitSourceStatus {
    Available,
    Partial {
        missing_runs: usize,
        missing_commits: usize,
        timed_out_runs: usize,
    },
    #[default]
    NotAGitRepo,
    AllCommitsMissing,
}

#[derive(Debug, Clone)]
pub struct GodFileInput {
    pub mode: GodFileMode,
    pub known_folders: BTreeSet<String>,
    pub map: BTreeMap<String, MapSignal>,
    pub ledger: BTreeMap<String, LedgerSignal>,
    pub git: BTreeMap<String, GitSignal>,
    pub git_status: GitSourceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GodFileEvidence {
    pub path: String,
    pub map: MapSignal,
    pub ledger: LedgerSignal,
    pub git: GitSignal,
    pub judgement: GodFileJudgementState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GodFileWatch {
    pub path: String,
    pub owner: String,
    pub ledger: LedgerSignal,
    pub git: GitSignal,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GodFileDetection {
    pub evidence: Vec<GodFileEvidence>,
    pub watch: Vec<GodFileWatch>,
}

pub fn detect_god_files(input: &GodFileInput) -> GodFileDetection {
    let mut found = GodFileDetection::default();
    for path in eligible_paths(input) {
        let file = GodFileEvidence::of(input, path);
        let has_history = history_triggered(&input.git_status, &file.ledger, &file.git);
        if is_shown(input.mode, &file, has_history) {
            found.evidence.push(file);
        } else if input.mode == GodFileMode::MapCheck && has_history {
            found.watch.extend(GodFileWatch::of(file));
        }
    }
    found.evidence.sort_by_cached_key(|file| {
        (
            file.judgement != GodFileJudgementState::Unjudged,
            Reverse(file.map.owners.len()),
            Reverse(file.git.git_task_branches),
            Reverse(file.ledger.past_owners),
            file.path.clone(),
        )
    });
    found.watch.sort_by_cached_key(|file| {
        (
            Reverse(file.git.git_task_branches),
            Reverse(file.ledger.past_owners),
            file.path.clone(),
        )
    });
    found
}

fn eligible_paths(input: &GodFileInput) -> BTreeSet<&String> {
    let folders: BTreeSet<&str> = input
        .known_folders
        .iter()
        .map(|folder| folder.trim_end_matches('/'))
        .collect();
    input
        .map
        .keys()
        .chain(input.ledger.keys())
        .chain(input.git.keys())
        .filter(|path| !path.starts_with('/') && !path.ends_with('/'))
        .filter(|path| !folders.contains(path.as_str()))
        .filter(|path| {
            !FOLDERS_WITHOUT_GOD_FILES
                .iter()
                .any(|folder| path.starts_with(folder))
        })
        .collect()
}

fn is_shown(mode: GodFileMode, file: &GodFileEvidence, has_history: bool) -> bool {
    let is_contended_now =
        map_triggered(&file.map) || (file.map.owners.len() >= SHARED_OWNERS && has_history);
    match mode {
        GodFileMode::MapCheck => {
            is_contended_now || file.judgement != GodFileJudgementState::Unjudged
        }
        GodFileMode::RunPlan => is_contended_now,
        GodFileMode::ProjectPlan => has_history,
    }
}

fn map_triggered(map: &MapSignal) -> bool {
    map.owners.len() >= OWNERS_SHOWN || map.sole_chain_len >= SOLE_CHAIN_SHOWN
}

fn history_triggered(status: &GitSourceStatus, ledger: &LedgerSignal, git: &GitSignal) -> bool {
    match status {
        GitSourceStatus::Available | GitSourceStatus::Partial { .. } => {
            (ledger_triggered(ledger) && git_triggered(git)) || is_large_and_often_changed(git)
        }
        GitSourceStatus::NotAGitRepo | GitSourceStatus::AllCommitsMissing => {
            ledger_triggered_without_git(ledger)
        }
    }
}

fn ledger_triggered(ledger: &LedgerSignal) -> bool {
    ledger.past_owners >= PAST_OWNERS_SHOWN
        && (ledger.past_waits >= PAST_WAITS_SHOWN || ledger.past_conflicts >= PAST_CONFLICTS_SHOWN)
}

fn ledger_triggered_without_git(ledger: &LedgerSignal) -> bool {
    ledger.past_owners >= PAST_OWNERS_WITHOUT_GIT
        && (ledger.past_waits >= PAST_WAITS_WITHOUT_GIT
            || ledger.past_conflicts >= PAST_CONFLICTS_WITHOUT_GIT)
}

fn git_triggered(git: &GitSignal) -> bool {
    git.exists_at_head
        && git.git_task_branches >= TASK_BRANCHES_SHOWN
        && git.git_net_growth_lines >= NET_GROWTH_SHOWN
}

fn is_large_and_often_changed(git: &GitSignal) -> bool {
    git.exists_at_head
        && git.git_task_branches >= BRANCHES_OF_A_LARGE_FILE
        && git
            .current_lines
            .is_some_and(|lines| lines >= LARGE_FILE_LINES)
}

impl GodFileEvidence {
    fn of(input: &GodFileInput, path: &str) -> GodFileEvidence {
        let map = input.map.get(path).cloned().unwrap_or_default();
        GodFileEvidence {
            path: path.to_string(),
            judgement: GodFileJudgementState::of(&map),
            map,
            ledger: input.ledger.get(path).cloned().unwrap_or_default(),
            git: input.git.get(path).cloned().unwrap_or_default(),
        }
    }
}

impl GodFileWatch {
    fn of(file: GodFileEvidence) -> Option<GodFileWatch> {
        let owner = file.map.owners.into_iter().next()?;
        Some(GodFileWatch {
            path: file.path,
            owner,
            ledger: file.ledger,
            git: file.git,
        })
    }
}

impl GodFileJudgementState {
    fn of(map: &MapSignal) -> GodFileJudgementState {
        match &map.written_judgement {
            Some(GodFileJudgement::BreakDown { by_keys, reason }) => {
                break_down(map, by_keys, reason)
            }
            _ if !map.breakdown_tasks.is_empty() => break_down(map, &[], ""),
            Some(GodFileJudgement::Leave { reason }) => GodFileJudgementState::Leave {
                reason: reason.clone(),
            },
            None => GodFileJudgementState::Unjudged,
        }
    }
}

fn break_down(map: &MapSignal, judged_keys: &[String], reason: &str) -> GodFileJudgementState {
    let by_keys: BTreeSet<&String> = judged_keys
        .iter()
        .chain(map.breakdown_tasks.keys())
        .collect();
    let blocked: BTreeSet<&String> = by_keys
        .iter()
        .filter_map(|key| map.breakdown_tasks.get(*key))
        .flatten()
        .collect();
    GodFileJudgementState::BreakDown {
        unblocked_owners: map
            .owners
            .iter()
            .filter(|owner| !by_keys.contains(owner) && !blocked.contains(owner))
            .cloned()
            .collect(),
        by_keys: by_keys.into_iter().cloned().collect(),
        reason: reason.to_string(),
    }
}
