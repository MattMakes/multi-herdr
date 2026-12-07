pub mod model;
pub mod schema;
pub mod store;
mod validate;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

pub fn default_path(state_root: &Path) -> PathBuf {
    state_root.join("memory").join("memory.sqlite3")
}

pub fn project_key(project: &Path) -> Result<String> {
    let root = repository_root(project)?;
    Ok(format!(
        "{:x}",
        Sha256::digest(root.to_string_lossy().as_bytes())
    ))
}

fn repository_root(project: &Path) -> Result<PathBuf> {
    let project = project
        .canonicalize()
        .with_context(|| format!("resolving the project {}", project.display()))?;
    for dir in project.ancestors() {
        let dotgit = dir.join(".git");
        if dotgit.is_dir() {
            return Ok(dir.to_owned());
        }
        if dotgit.is_file() {
            return linked_root(dir, &dotgit);
        }
    }
    Ok(project)
}

fn linked_root(dir: &Path, dotgit: &Path) -> Result<PathBuf> {
    let text = std::fs::read_to_string(dotgit)
        .with_context(|| format!("reading {}", dotgit.display()))?;
    let Some(gitdir) = text.trim().strip_prefix("gitdir: ") else {
        return Ok(dir.to_owned());
    };
    let gitdir = dir.join(gitdir);
    let Ok(common) = std::fs::read_to_string(gitdir.join("commondir")) else {
        return Ok(dir.to_owned());
    };
    let common = gitdir
        .join(common.trim())
        .canonicalize()
        .with_context(|| format!("resolving the git common directory of {}", dir.display()))?;
    if common.file_name().is_some_and(|n| n == ".git") {
        return Ok(common
            .parent()
            .context("the git common directory has no parent")?
            .to_owned());
    }
    Ok(common)
}
