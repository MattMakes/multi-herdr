use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::god_files::{GitSignal, GitSourceStatus};
use super::ledger_history::{LandedWorktree, LedgerWindowStats};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileGitChurn {
    pub lines_added: u64,
    pub lines_deleted: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunGitStats {
    pub changed_by_task: BTreeMap<String, BTreeMap<String, FileGitChurn>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GitWindowResult {
    pub status: GitSourceStatus,
    pub runs: BTreeMap<String, RunGitStats>,
    pub files: BTreeMap<String, GitSignal>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GodFileHistory {
    pub ledger: LedgerWindowStats,
    pub git: GitWindowResult,
}

pub fn scan_project_window(
    _repo_root: &Path,
    _state_root: Option<&Path>,
    _landed: &[LandedWorktree],
) -> Result<GitWindowResult> {
    Ok(GitWindowResult::default())
}
