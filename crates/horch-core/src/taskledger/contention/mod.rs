pub mod causes;
pub mod git_history;
pub mod god_files;
pub mod grouping;
pub mod ledger_history;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use rusqlite::Connection;

use self::git_history::{scan_project_window, GodFileHistory, RunGitStats};
use self::ledger_history::{load_project_window, LedgerWindowStats, DEFAULT_HISTORY_RUNS};
use super::runs;

pub fn load_god_file_history(
    conn: &Connection,
    project_root: &Path,
    state_root: Option<&Path>,
) -> Result<GodFileHistory> {
    let mut ledger = match runs::of_project(conn, project_root)?.first() {
        Some(run) => load_project_window(conn, &run.project_id, DEFAULT_HISTORY_RUNS)?,
        None => LedgerWindowStats::default(),
    };
    let git = scan_project_window(project_root, state_root, &ledger.landed)?;
    count_conflicts_in_landed_files(&mut ledger, &git.runs);
    Ok(GodFileHistory { ledger, git })
}

fn count_conflicts_in_landed_files(
    ledger: &mut LedgerWindowStats,
    git_runs: &BTreeMap<String, RunGitStats>,
) {
    for conflict in &ledger.conflicts_without_files {
        let landed = git_runs
            .get(&conflict.run_id)
            .and_then(|run| run.changed_by_task.get(&conflict.task_id));
        let paths = landed.into_iter().flat_map(BTreeMap::keys);
        for path in paths.filter(|path| !conflict.own.contains(*path)) {
            ledger.files.entry(path.clone()).or_default().past_conflicts += 1;
        }
    }
}
