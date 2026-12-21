use std::collections::BTreeMap;
use std::path::Path;

use super::types::{BoardParams, Fact, ProjectHistory, RunSnapshot, WorktreeRow};
use crate::clock;
use crate::taskledger::contention::git_history::{
    scan_project_window, FileGitChurn, GitWindowResult, RunGitStats,
};
use crate::taskledger::contention::god_files::GitSourceStatus;
use crate::taskledger::contention::ledger_history::LandedWorktree;

pub(super) fn read_into(
    snapshot: &mut RunSnapshot,
    history: &mut ProjectHistory,
    params: &BoardParams,
) {
    let window = &mut history.god_files;
    let is_in_window = window
        .ledger
        .landed
        .iter()
        .any(|l| l.run_id == snapshot.run.run_id);
    if params.project_runs > 0 {
        match scan(snapshot, params, &window.ledger.landed) {
            Ok(found) => window.git = found,
            Err(reason) => {
                snapshot.git = Fact::not_recorded(reason);
                return;
            }
        }
    }
    snapshot.git = if is_in_window {
        run_stats(&window.git, &snapshot.run.run_id)
    } else {
        match scan(snapshot, params, &landings(snapshot)) {
            Ok(found) => run_stats(&found, &snapshot.run.run_id),
            Err(reason) => Fact::not_recorded(reason),
        }
    };
}

pub(super) fn changed_files(snapshot: &RunSnapshot, task_id: &str) -> Fact<Vec<String>> {
    let Some(commit) = landed_commit(snapshot, task_id) else {
        return Fact::not_recorded(if landed_in_group(snapshot, task_id) {
            "the task landed in a shared worktree, and git does not split that landing by task"
        } else {
            "the task has not landed"
        });
    };
    match &snapshot.git {
        Fact::NotRecorded { reason } => Fact::not_recorded(reason.clone()),
        Fact::Recorded { value } => match value.changed_by_task.get(task_id) {
            Some(files) => Fact::recorded(files.keys().cloned().collect()),
            None => Fact::not_recorded(format!(
                "landed commit `{commit}` is not in the commits that git read for this run"
            )),
        },
    }
}

pub(super) fn churn<'a>(
    snapshot: &'a RunSnapshot,
    task_id: &str,
) -> Option<&'a BTreeMap<String, FileGitChurn>> {
    match &snapshot.git {
        Fact::Recorded { value } => value.changed_by_task.get(task_id),
        Fact::NotRecorded { .. } => None,
    }
}

fn scan(
    snapshot: &RunSnapshot,
    params: &BoardParams,
    landed: &[LandedWorktree],
) -> Result<GitWindowResult, String> {
    let root = Path::new(&snapshot.run.project_root);
    scan_project_window(root, params.state_root.as_deref(), landed).map_err(|err| err.to_string())
}

fn run_stats(window: &GitWindowResult, run_id: &str) -> Fact<RunGitStats> {
    if let Some(stats) = window.runs.get(run_id) {
        return Fact::recorded(stats.clone());
    }
    Fact::not_recorded(match window.status {
        GitSourceStatus::NotAGitRepo => "the project root is not a git repository",
        GitSourceStatus::Partial { timed_out_runs, .. } if timed_out_runs > 0 => {
            "git did not read the landed commits of this run in time"
        }
        _ => "the landed commits of this run are not in the project repository",
    })
}

fn landings(snapshot: &RunSnapshot) -> Vec<LandedWorktree> {
    let tasks: BTreeMap<&str, i64> = snapshot
        .tasks
        .iter()
        .filter(|t| t.is_counted_work())
        .map(|t| (t.task_id.as_str(), t.seq))
        .collect();
    snapshot
        .worktrees
        .iter()
        .filter_map(|worktree| {
            let task_id = worktree.task_id.as_deref()?;
            Some(LandedWorktree {
                run_id: snapshot.run.run_id.clone(),
                task_id: task_id.to_string(),
                base_commit: worktree.base_commit.clone(),
                landed_commit: worktree.landed_commit.clone()?,
                landed_at: clock::stamp(worktree.landed_at?),
                seq: *tasks.get(task_id)?,
            })
        })
        .collect()
}

fn landed_commit<'a>(snapshot: &'a RunSnapshot, task_id: &str) -> Option<&'a str> {
    let landed = |w: &&WorktreeRow| w.task_id.as_deref() == Some(task_id);
    snapshot
        .worktrees
        .iter()
        .filter(landed)
        .filter(|w| w.landed_commit.is_some())
        .max_by_key(|w| w.landed_at)
        .and_then(|w| w.landed_commit.as_deref())
}

fn landed_in_group(snapshot: &RunSnapshot, task_id: &str) -> bool {
    snapshot
        .worktrees
        .iter()
        .any(|w| w.landed_commit.is_some() && snapshot.is_member(w, task_id))
}
