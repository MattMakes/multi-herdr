use std::collections::BTreeMap;

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

use super::god_files::LedgerSignal;
use crate::taskledger::model::RunStatus;
use crate::taskledger::sql_words::word;

pub const DEFAULT_HISTORY_RUNS: usize = 20;
pub const MAX_HISTORY_RUNS: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LedgerFileHistory {
    pub past_owners: usize,
    pub past_runs: usize,
    pub past_waits: usize,
    pub past_conflicts: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LandedWorktree {
    pub run_id: String,
    pub task_id: String,
    pub base_commit: Option<String>,
    pub landed_commit: String,
    pub landed_at: String,
    pub seq: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LedgerWindowStats {
    pub window_runs: usize,
    pub files: BTreeMap<String, LedgerFileHistory>,
    pub landed: Vec<LandedWorktree>,
}

impl LedgerWindowStats {
    pub fn signals(&self) -> BTreeMap<String, LedgerSignal> {
        self.files
            .iter()
            .map(|(path, file)| {
                let signal = LedgerSignal {
                    window_runs: self.window_runs,
                    past_owners: file.past_owners,
                    past_runs: file.past_runs,
                    past_waits: file.past_waits,
                    past_conflicts: file.past_conflicts,
                };
                (path.clone(), signal)
            })
            .collect()
    }
}

pub fn load_project_window(
    conn: &Connection,
    project_id: &str,
    max_runs: usize,
) -> Result<LedgerWindowStats> {
    let limit = max_runs.clamp(1, MAX_HISTORY_RUNS);
    let window_runs = conn.query_row(
        &format!(
            "SELECT count(*) FROM (
                SELECT 1 FROM runs WHERE project_id = ?1 AND status != {abandoned} LIMIT ?2)",
            abandoned = word(RunStatus::Abandoned)
        ),
        params![project_id, limit as i64],
        |r| r.get::<_, i64>(0),
    )?;
    Ok(LedgerWindowStats {
        window_runs: window_runs as usize,
        ..LedgerWindowStats::default()
    })
}
