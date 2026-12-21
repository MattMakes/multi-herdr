use std::collections::BTreeMap;
use std::path::Path;

use super::ticked_list;
use crate::taskledger::contention::god_files::GodFileJudgement;
use crate::taskledger::contention::grouping::{WorktreeGroupJudgement, WorktreeOverride};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnEntry {
    pub path: String,
    pub reason: Option<String>,
}

pub fn parse_own_line(line: &str) -> Result<Vec<OwnEntry>, String> {
    let entries = ticked_paths(line, "Own")?
        .into_iter()
        .map(|path| OwnEntry { path, reason: None })
        .collect();
    Ok(entries)
}

pub fn parse_breaks_down_line(line: &str) -> Result<Vec<String>, String> {
    ticked_paths(line, "Breaks down")
}

fn ticked_paths(line: &str, field: &str) -> Result<Vec<String>, String> {
    let paths = ticked_list(line);
    if paths.is_empty() {
        return Err(format!("{field} names no backticked path"));
    }
    Ok(paths)
}

pub fn parse_worktree_line(line: &str) -> Result<WorktreeOverride, String> {
    let value = line.split_once(":**").map_or("", |(_, value)| value);
    match value.trim().trim_matches('`') {
        "" => Err("Worktree names no group name, isolated or shared".into()),
        "isolated" => Ok(WorktreeOverride::Isolated),
        "shared" => Ok(WorktreeOverride::Shared),
        name => Ok(WorktreeOverride::Group(name.to_string())),
    }
}

pub fn validate_item_own_breaks_down_and_worktree(
    _text: &str,
    _relative_to: &Path,
) -> Vec<(usize, String)> {
    Vec::new()
}

pub fn parse_god_file_judgements(_map_text: &str) -> BTreeMap<String, GodFileJudgement> {
    BTreeMap::new()
}

pub fn parse_worktree_group_judgements(
    _map_text: &str,
) -> BTreeMap<String, WorktreeGroupJudgement> {
    BTreeMap::new()
}
