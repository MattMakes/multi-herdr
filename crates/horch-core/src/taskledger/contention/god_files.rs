use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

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

pub fn detect_god_files(_input: &GodFileInput) -> GodFileDetection {
    GodFileDetection::default()
}
