use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use super::{branch_tip, delete_branch, dir_lock, remove_stale_entry, taken, verified_head};
use crate::fsx::DirLockGuard;
use crate::taskledger::{
    finish::{WorktreeRow, WORKTREE_COLUMNS},
    git::Git,
    model::WorktreeStatus,
    sql_words::{self, word},
    store::{optional, Store},
    util,
};

const HAS_INTENT: &str = "reason LIKE '{\"horch_intent\":%'";

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "horch_intent", rename_all = "snake_case")]
pub(crate) enum Intent {
    Create {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leftover_branch_at: Option<String>,
    },
    Move {
        to: String,
        earlier_reason: Option<String>,
    },
    Drop {
        why: String,
        keep_branch: bool,
        earlier_reason: Option<String>,
    },
}

impl Intent {
    pub(super) fn text(&self) -> Result<String> {
        Ok(serde_json::to_string(self)?)
    }

    fn of(row: &WorktreeRow) -> Option<Intent> {
        let reason = row.reason.as_deref()?;
        if is_gone(row) {
            return None;
        }
        serde_json::from_str(reason).ok()
    }
}

pub(crate) fn is_pending(row: &WorktreeRow) -> bool {
    Intent::of(row).is_some()
}

pub(crate) fn settle(
    store: &mut Store,
    git: &Git,
    row: WorktreeRow,
) -> Result<Option<WorktreeRow>> {
    if !is_pending(&row) {
        return Ok(Some(row));
    }
    let _lock = lock(store.conn(), &row.worktree_id, super::LOCK_WAIT)?;
    let settled = repaired(store, git, &row.worktree_id)?;
    Ok(settled.filter(|row| !is_gone(row)))
}

fn is_gone(row: &WorktreeRow) -> bool {
    sql_words::WORKTREES_GONE
        .iter()
        .any(|gone| gone.as_str() == row.status)
}

pub(super) fn repair_run(store: &mut Store, git: &Git, run_id: &str) -> Result<()> {
    for row in interrupted(store.conn(), run_id)? {
        let Ok(_lock) = lock(store.conn(), &row.worktree_id, Duration::ZERO) else {
            continue;
        };
        if let Err(why) = repaired(store, git, &row.worktree_id) {
            eprintln!(
                "NOTE: an interrupted command on {} is not repaired: {why:#}",
                row.path
            );
        }
    }
    Ok(())
}

pub(super) fn hold(
    store: &mut Store,
    git: &Git,
    worktree_id: &str,
) -> Result<(DirLockGuard, WorktreeRow)> {
    let lock = lock(store.conn(), worktree_id, super::LOCK_WAIT)?;
    let Some(row) = repaired(store, git, worktree_id)? else {
        bail!("the command that made this worktree died, and its remains are removed; run the command again");
    };
    Ok((lock, row))
}

pub(crate) fn lock(conn: &Connection, worktree_id: &str, wait: Duration) -> Result<DirLockGuard> {
    dir_lock(conn, &format!("wt-{worktree_id}"), wait)
}

pub(crate) fn record(conn: &Connection, row: &WorktreeRow, intent: &Intent) -> Result<()> {
    let recorded = conn.execute(
        "UPDATE worktrees SET reason = ?2
         WHERE worktree_id = ?1 AND status = ?3 AND path = ?4 AND reason IS ?5",
        params![
            row.worktree_id,
            intent.text()?,
            row.status,
            row.path,
            row.reason
        ],
    )?;
    if recorded != 1 {
        bail!(
            "the ledger row of {} changed during the checks; nothing changed",
            row.path
        );
    }
    Ok(())
}

pub(super) fn forget(conn: &Connection, id: &str, earlier_reason: Option<&str>) -> Result<()> {
    conn.execute(
        &format!("UPDATE worktrees SET reason = ?2 WHERE worktree_id = ?1 AND {HAS_INTENT}"),
        params![id, earlier_reason],
    )?;
    Ok(())
}

pub(super) fn undo_drop(
    conn: &Connection,
    git: &Git,
    row: &WorktreeRow,
    earlier_reason: Option<&str>,
) -> Result<()> {
    make_whole(git, row)?;
    forget(conn, &row.worktree_id, earlier_reason)
}

pub(super) fn record_move(
    conn: &Connection,
    id: &str,
    to: &str,
    earlier_reason: Option<&str>,
) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE worktrees SET path = ?2, reason = CASE WHEN {HAS_INTENT} THEN ?3 ELSE reason END
             WHERE worktree_id = ?1"
        ),
        params![id, to, earlier_reason],
    )?;
    Ok(())
}

pub(super) fn record_drop(conn: &Connection, id: &str, why: &str) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE worktrees SET status = {abandoned}, reason = ?2, cleaned_at = ?3
             WHERE worktree_id = ?1",
            abandoned = word(WorktreeStatus::Abandoned)
        ),
        params![id, why, util::now()],
    )?;
    Ok(())
}

pub(super) fn delete_row(store: &mut Store, id: &str) -> Result<()> {
    store.immediate(|tx| {
        tx.execute("DELETE FROM worktree_modes WHERE worktree_id = ?1", [id])?;
        tx.execute("DELETE FROM worktrees WHERE worktree_id = ?1", [id])?;
        Ok(())
    })
}

fn interrupted(conn: &Connection, run_id: &str) -> Result<Vec<WorktreeRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {WORKTREE_COLUMNS} FROM worktrees
         WHERE {HAS_INTENT} AND status NOT IN ({gone})
           AND (worktree_id IN (SELECT worktree_id FROM worktree_modes WHERE run_id = ?1)
                OR task_id IN (SELECT task_id FROM tasks WHERE run_id = ?1))",
        gone = sql_words::list(sql_words::WORKTREES_GONE)
    ))?;
    let rows = stmt.query_map([run_id], WorktreeRow::from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn find(conn: &Connection, id: &str) -> Result<Option<WorktreeRow>> {
    optional(conn.query_row(
        &format!("SELECT {WORKTREE_COLUMNS} FROM worktrees WHERE worktree_id = ?1"),
        [id],
        WorktreeRow::from_row,
    ))
}

fn repaired(store: &mut Store, git: &Git, id: &str) -> Result<Option<WorktreeRow>> {
    let Some(row) = find(store.conn(), id)? else {
        return Ok(None);
    };
    match Intent::of(&row) {
        None => return Ok(Some(row)),
        Some(Intent::Create { leftover_branch_at }) => {
            undo_create(store, git, &row, leftover_branch_at.as_deref())?;
        }
        Some(Intent::Move { to, earlier_reason }) => {
            repair_move(store, git, &row, &to, earlier_reason.as_deref())?;
        }
        Some(Intent::Drop {
            why,
            keep_branch,
            earlier_reason,
        }) => {
            if finishes_drop(git, &row, keep_branch)? {
                record_drop(store.conn(), id, &why)?;
            } else {
                undo_drop(store.conn(), git, &row, earlier_reason.as_deref())?;
            }
        }
    }
    find(store.conn(), id)
}

pub(crate) fn undo_create(
    store: &mut Store,
    git: &Git,
    row: &WorktreeRow,
    leftover_branch_at: Option<&str>,
) -> Result<Option<anyhow::Error>> {
    let Err(kept) = remove_unused(git, row, leftover_branch_at) else {
        delete_row(store, &row.worktree_id)?;
        return Ok(None);
    };
    if is_complete(git, Path::new(&row.path))? {
        forget(store.conn(), &row.worktree_id, None)?;
        return Ok(Some(kept));
    }
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {abandoned}, task_id = NULL, reason = ?2
             WHERE worktree_id = ?1",
            abandoned = word(WorktreeStatus::Abandoned)
        ),
        params![
            row.worktree_id,
            format!("git did not finish this worktree: {kept:#}")
        ],
    )?;
    Ok(Some(kept))
}

fn remove_unused(git: &Git, row: &WorktreeRow, leftover_branch_at: Option<&str>) -> Result<()> {
    let root = Path::new(&row.repo_root);
    let start = row.base_commit.as_deref().context("no base commit")?;
    if taken(Path::new(&row.path)) {
        if verified_head(git, root, row)? != start {
            bail!("{} has commits", row.branch);
        }
        let out = git.remove_worktree(root, &row.path)?;
        if !out.ok {
            bail!("git worktree remove: {}", out.stderr);
        }
    } else if let Some(why) = remove_stale_entry(git, root, &row.path)? {
        bail!(why);
    }
    match leftover_branch_at {
        Some(tip) => restore_branch(git, root, &row.branch, start, tip),
        None => delete_branch(git, root, &row.branch, start).map(drop),
    }
}

pub(super) fn restore_branch(
    git: &Git,
    root: &Path,
    branch: &str,
    start: &str,
    tip: &str,
) -> Result<()> {
    if branch_tip(git, root, branch)?.is_none_or(|now| now.commit == tip) {
        return Ok(());
    }
    let reference = format!("refs/heads/{branch}");
    git.run(root, &["update-ref", &reference, tip, start])
        .map(drop)
}

fn is_complete(git: &Git, folder: &Path) -> Result<bool> {
    if !folder.join(".git").is_file() {
        return Ok(false);
    }
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "locked",
    ];
    Ok(!PathBuf::from(git.run(folder, &args)?).exists())
}

fn repair_move(
    store: &Store,
    git: &Git,
    row: &WorktreeRow,
    to: &str,
    earlier_reason: Option<&str>,
) -> Result<()> {
    if taken(Path::new(&row.path)) || !taken(Path::new(to)) {
        return forget(store.conn(), &row.worktree_id, earlier_reason);
    }
    git.run(Path::new(&row.repo_root), &["worktree", "repair", to])?;
    record_move(store.conn(), &row.worktree_id, to, earlier_reason)
}

fn finishes_drop(git: &Git, row: &WorktreeRow, keep_branch: bool) -> Result<bool> {
    let root = Path::new(&row.repo_root);
    if taken(Path::new(&row.path)) || remove_stale_entry(git, root, &row.path)?.is_some() {
        return Ok(false);
    }
    Ok(keep_branch || branch_tip(git, root, &row.branch)?.is_none())
}

fn make_whole(git: &Git, row: &WorktreeRow) -> Result<()> {
    let folder = Path::new(&row.path);
    if !taken(folder) {
        return Ok(());
    }
    let pointer = folder.join(".git");
    if !pointer.exists() {
        let out = git.try_run(Path::new(&row.repo_root), &["worktree", "repair"])?;
        if !pointer.exists() {
            bail!("{} has no .git file: {}", row.path, out.stderr);
        }
    }
    let restored = git.try_run(folder, &["checkout-index", "--all", "--quiet"])?;
    if !git.run(folder, &["ls-files", "--deleted"])?.is_empty() {
        bail!("{} still misses files: {}", row.path, restored.stderr);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
