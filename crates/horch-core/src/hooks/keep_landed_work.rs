use std::collections::HashMap;
use std::time::Instant;

use anyhow::{Context, Result};

use super::branch::{Branch, Change};
use super::landed_lines::{self, Fate};
use super::text::{listed, quoted};
use super::{Call, Ended};

const SHORT_COMMIT: usize = 12;

pub(super) fn run(call: &Call<'_>, deadline: Instant) -> Ended {
    judge(call, deadline).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>, deadline: Instant) -> Result<Ended> {
    let Some(branch) = Branch::of_worktree(call, deadline) else {
        return Ok(Ended::Passed(None));
    };
    let recorded_base = call
        .session
        .task
        .as_ref()
        .and_then(|task| task.base_commit.as_deref())
        .context("the ledger has no base commit for the worktree")?;
    let fork = branch.fork_point()?;
    let base = branch.common_ancestor(recorded_base, &fork)?;
    if fork == base {
        return Ok(Ended::Passed(None));
    }
    let landed = Landed::compare(&branch, &base, recorded_base, &fork)?;
    Ok(landed.verdict(&base, &fork))
}

#[derive(Default)]
struct Landed {
    undone: Vec<Change>,
    partly_lost: Vec<Change>,
    unclear: Vec<Change>,
}

impl Landed {
    fn compare(branch: &Branch, base: &str, recorded_base: &str, fork: &str) -> Result<Landed> {
        let mine = by_path(branch.changes(fork, "HEAD")?);
        let since_the_start = by_path(branch.changes(recorded_base, fork)?);
        let mut found = Landed::default();
        for landed in branch.changes(base, fork)? {
            let Some(mine) = mine.get(&landed.path) else {
                continue;
            };
            let Some(since_the_start) = since_the_start.get(&landed.path) else {
                continue;
            };
            if since_the_start.before != landed.before
                && matches!(fate(branch, since_the_start, mine)?, Fate::Kept)
            {
                continue;
            }
            if mine.after == landed.before {
                found.undone.push(landed);
                continue;
            }
            match fate(branch, &landed, mine)? {
                Fate::Kept => {}
                Fate::Unclear => found.unclear.push(landed),
                Fate::Lost => found.partly_lost.push(landed),
            }
        }
        Ok(found)
    }

    fn verdict(&self, base: &str, fork: &str) -> Ended {
        let (base, fork) = (short(base), short(fork));
        let show = |landed: &Change| format!("git diff {base} {fork} -- {}", pathspec(landed));
        let lost = self.undone.len() + self.partly_lost.len();
        if lost > 0 {
            let repairs = self.undone.iter().map(|landed| repair(landed, fork));
            let lines: Vec<String> = repairs.chain(self.partly_lost.iter().map(show)).collect();
            let by_hand = if self.partly_lost.is_empty() {
                ""
            } else {
                "A git diff line shows the landed change of a file that you edited too: add the \
                 lost lines by hand and keep your edits. "
            };
            return Ended::Found(format!(
                "this branch loses the landed work of other tasks in {lost} files. Commit your \
                 work first. Then run these lines at the top of the worktree. {by_hand}Commit, \
                 then run horch ledger finish again. Is this change on purpose? Send QUESTION: \
                 with the path.\n{}",
                listed(lines.into_iter())
            ));
        }
        if self.unclear.is_empty() {
            return Ended::Passed(None);
        }
        Ended::Passed(Some(format!(
            "horch cannot tell if this branch keeps the landed change of {} files that you \
             edited too. Compare each one with your file:\n{}",
            self.unclear.len(),
            listed(self.unclear.iter().map(show))
        )))
    }
}

fn by_path(changes: Vec<Change>) -> HashMap<String, Change> {
    changes
        .into_iter()
        .map(|change| (change.path.clone(), change))
        .collect()
}

fn fate(branch: &Branch, landed: &Change, mine: &Change) -> Result<Fate> {
    if landed.after.exists() && !landed.after.is_regular() {
        return Ok(Fate::Kept);
    }
    if !landed.after.is_regular() || !mine.after.is_regular() {
        return Ok(Fate::Unclear);
    }
    if !landed.before.is_regular() {
        let (landed, mine) = (branch.content(&landed.after)?, branch.content(&mine.after)?);
        return Ok(landed_lines::fate_of_a_new_file(&landed, &mine));
    }
    if landed.before.has_content_of(&landed.after) || landed.after.has_content_of(&mine.after) {
        return Ok(Fate::Kept);
    }
    landed_lines::fate(
        &branch.line_changes(&landed.before, &landed.after)?,
        &branch.line_changes(&landed.before, &mine.after)?,
    )
}

fn repair(undone: &Change, fork: &str) -> String {
    let path = pathspec(undone);
    if undone.after.exists() {
        format!("git checkout {fork} -- {path}")
    } else {
        format!("git rm -- {path}")
    }
}

fn short(commit: &str) -> &str {
    commit.get(..SHORT_COMMIT).unwrap_or(commit)
}

fn pathspec(change: &Change) -> String {
    let path = &change.path;
    if path.starts_with(':') || path.contains(['*', '?', '[', '\\']) {
        quoted(format!(":(literal){path}").as_ref())
    } else {
        quoted(path.as_ref())
    }
}
