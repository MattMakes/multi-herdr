pub mod causes;
pub mod git_history;
pub mod god_files;
pub mod grouping;
pub mod ledger_history;

use std::path::Path;

use anyhow::Result;
use rusqlite::Connection;

use self::git_history::{scan_project_window, GodFileHistory};
use self::ledger_history::{load_project_window, LedgerWindowStats, DEFAULT_HISTORY_RUNS};
use super::runs;

pub fn load_god_file_history(
    conn: &Connection,
    project_root: &Path,
    state_root: Option<&Path>,
) -> Result<GodFileHistory> {
    let ledger = match runs::of_project(conn, project_root)?.first() {
        Some(run) => load_project_window(conn, &run.project_id, DEFAULT_HISTORY_RUNS)?,
        None => LedgerWindowStats::default(),
    };
    let git = scan_project_window(project_root, state_root, &ledger.landed)?;
    Ok(GodFileHistory { ledger, git })
}
