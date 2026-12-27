use std::collections::HashMap;

use anyhow::{Context, Result};

use super::branch::{Branch, Change};
use super::text::{listed, quoted};
use super::{Call, Ended};

const SHORT_COMMIT: usize = 12;

pub(super) fn run(call: &Call<'_>) -> Ended {
    judge(call).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>) -> Result<Ended> {
    let Some(task) = call.session.task.as_ref().filter(|t| t.worktree.is_some()) else {
        return Ok(Ended::Passed(None));
    };
    let base = task
        .base_commit
        .as_deref()
        .context("the ledger has no base commit for the worktree")?;
    let branch = Branch::of(call);
    let fork = branch.fork_point()?;
    if fork == base {
        return Ok(Ended::Passed(None));
    }
    let undone = undone_changes(&branch, base, &fork)?;
    if undone.is_empty() {
        return Ok(Ended::Passed(None));
    }
    Ok(Ended::Found(finding(&undone, &fork)))
}

fn undone_changes(branch: &Branch, base: &str, fork: &str) -> Result<Vec<Change>> {
    let mine: HashMap<String, Change> = branch
        .changes(fork, "HEAD")?
        .into_iter()
        .map(|change| (change.path.clone(), change))
        .collect();
    let mut landed = branch.changes(base, fork)?;
    landed.retain(|landed| {
        mine.get(&landed.path)
            .is_some_and(|mine| mine.after == landed.before)
    });
    Ok(landed)
}

fn finding(undone: &[Change], fork: &str) -> String {
    let fork = fork.get(..SHORT_COMMIT).unwrap_or(fork);
    let repairs = undone.iter().map(|change| repair(change, fork));
    format!(
        "this branch puts {} files back to their state before other tasks landed them. \
         Run these lines at the top of the worktree, commit, then run horch ledger finish again. \
         Is this change on purpose? Send QUESTION: with the path.\n{}",
        undone.len(),
        listed(repairs)
    )
}

fn repair(landed: &Change, fork: &str) -> String {
    let path = quoted(literal_pathspec(&landed.path).as_ref());
    if landed.after.exists() {
        format!("git checkout {fork} -- {path}")
    } else {
        format!("git rm -- {path}")
    }
}

fn literal_pathspec(path: &str) -> String {
    if path.starts_with(':') || path.contains(['*', '?', '[', '\\']) {
        format!(":(literal){path}")
    } else {
        path.to_string()
    }
}
