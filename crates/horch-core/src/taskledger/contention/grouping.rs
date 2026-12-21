use std::collections::BTreeMap;

use serde::Serialize;

pub const MAX_GROUP_SIZE: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", content = "group", rename_all = "snake_case")]
pub enum WorktreeOverride {
    Group(String),
    Isolated,
    Shared,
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
    _tasks: &[GroupingTask],
    _judgements: &BTreeMap<String, WorktreeGroupJudgement>,
) -> GroupingResult {
    GroupingResult::default()
}
