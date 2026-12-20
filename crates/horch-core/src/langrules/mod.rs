pub mod candidates;
pub mod deliver;
pub mod evaluate;
pub mod evidence;
pub mod glob;
pub mod injections;
pub mod lessons;
pub mod mirror;
pub mod rule;
pub mod select;
pub mod store;

use std::path::Path;

use anyhow::Result;

use crate::taskledger::git::Git;

pub fn tracked_files(git: &Git, dir: &Path) -> Result<Vec<String>> {
    let out = git.try_run(dir, &["ls-files", "-z"])?;
    if !out.ok {
        return Ok(Vec::new());
    }
    Ok(out
        .stdout
        .split('\0')
        .filter(|p| !p.is_empty())
        .take(select::MAX_WORKSPACE_PATHS)
        .map(str::to_string)
        .collect())
}
