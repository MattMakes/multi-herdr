use std::path::Path;

use anyhow::{anyhow, bail, Result};
use rusqlite::{params, Connection, Transaction};

use super::finish::{WorktreeRow, WORKTREE_COLUMNS};
use super::git::is_covered;
use super::map::own::{parse_own_line, validate_item_own_breaks_down_and_worktree};
use super::model::{Actor, EventKind, FileMode, GroupMemberStatus, TaskStatus};
use super::runs;
use super::sql_words::{list, word, TASKS_ENDED, TASKS_IN_FLIGHT, WORKTREES_OPEN};
use super::store::{optional, Store};
use super::tasks::{self, Task};
use super::util::{self, paths_overlap, About};

pub(crate) fn open_group_worktree(
    conn: &Connection,
    run_id: &str,
    group: &str,
) -> Result<Option<WorktreeRow>> {
    optional(conn.query_row(
        &format!(
            "SELECT {WORKTREE_COLUMNS} FROM worktrees
             WHERE group_name = ?2 AND status IN ({open})
               AND worktree_id IN (SELECT worktree_id FROM worktree_modes WHERE run_id = ?1)",
            open = list(WORKTREES_OPEN)
        ),
        [run_id, group],
        WorktreeRow::from_row,
    ))
}

pub(crate) fn join_group_member(
    tx: &Transaction,
    worktree_id: &str,
    task_id: &str,
    worker_id: &str,
    start_commit: &str,
) -> Result<()> {
    tx.execute(
        &format!(
            "INSERT INTO worktree_group_tasks
                (worktree_id, task_id, worker_id, start_commit, member_status)
             VALUES (?1, ?2, ?3, ?4, {active})
             ON CONFLICT (worktree_id, task_id) DO UPDATE SET worker_id = excluded.worker_id,
                start_commit = excluded.start_commit, member_status = excluded.member_status,
                ready_at = NULL",
            active = word(GroupMemberStatus::Active)
        ),
        params![worktree_id, task_id, worker_id, start_commit],
    )?;
    Ok(())
}

pub(crate) fn member_worktree_for_worker(
    conn: &Connection,
    task_id: &str,
) -> Result<Option<WorktreeRow>> {
    optional(conn.query_row(
        &format!(
            "SELECT {WORKTREE_COLUMNS} FROM worktrees
             WHERE status IN ({open})
               AND worktree_id IN (SELECT worktree_id FROM worktree_group_tasks WHERE task_id = ?1)",
            open = list(WORKTREES_OPEN)
        ),
        [task_id],
        WorktreeRow::from_row,
    ))
}

pub(crate) fn require_owned(
    conn: &Connection,
    task: &Task,
    own: &[String],
    paths: &[String],
) -> Result<()> {
    let excluded = tasks::files(conn, &task.task_id, FileMode::DoNotTouch)?;
    for path in paths {
        if !is_covered(path, own) {
            bail!(
                "{} does not own '{path}'. Its Own list is: {}.{} Nothing was committed",
                task.short(),
                own.join(", "),
                sibling_that_owns(conn, task, path)?
            );
        }
        if let Some(rule) = excluded.iter().find(|e| paths_overlap(e, path)) {
            bail!(
                "{} must not touch {rule}, and the path {path} reaches it. Nothing was committed",
                task.short()
            );
        }
    }
    Ok(())
}

fn sibling_that_owns(conn: &Connection, task: &Task, path: &str) -> Result<String> {
    let sibling = other_owner(conn, task, path, |other, status| {
        is_same_group(task, other) && status != TaskStatus::Cancelled
    })?;
    Ok(sibling.map_or_else(String::new, |(other, owned)| {
        format!(" {other} in the same group owns {owned}.")
    }))
}

pub(crate) fn record_task_commit(
    store: &mut Store,
    task_id: &str,
    worker_id: &str,
    commit_sha: &str,
) -> Result<()> {
    store.immediate(|tx| {
        tx.execute(
            "INSERT INTO task_commits (task_id, worker_id, commit_sha, committed_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![task_id, worker_id, commit_sha, util::now()],
        )?;
        Ok(())
    })
}

pub fn task_own_add(
    store: &mut Store,
    run_id: &str,
    task_id: &str,
    path: &str,
    reason: &str,
) -> Result<String> {
    let reason = reason.trim();
    if reason.is_empty() {
        bail!("an added path needs a reason");
    }
    store.immediate(|tx| {
        let task = tasks::get(tx, task_id)?;
        if task.run_id != run_id {
            bail!("{} belongs to another run", task.short());
        }
        if TASKS_ENDED.contains(&task.status()?) {
            bail!(
                "{} is {}; its Own list is closed",
                task.short(),
                task.status
            );
        }
        let root = runs::get(tx, run_id)?.project_root;
        let path = ownable_path(Path::new(&root), path)?;
        require_free(tx, &task, &path)?;
        insert_own(tx, &task, &path, reason)?;
        Ok(path)
    })
}

pub(crate) fn ownable_path(root: &Path, path: &str) -> Result<String> {
    if path.contains(char::is_control) {
        bail!("the path {path:?} has a control character");
    }
    let line = format!("**Own:** `{path}`");
    let entries = parse_own_line(&line).map_err(|why| anyhow!(why))?;
    let [entry] = entries.as_slice() else {
        bail!("name exactly 1 path, not {path:?}");
    };
    let canonical = entry.path.clone();
    if canonical.starts_with('/') || canonical.split('/').any(|part| part == "..") {
        bail!("the path {path:?} must be relative to the repository root and stay in it");
    }
    let with_reason = format!("**Own:** `{canonical}` (added)");
    match validate_item_own_breaks_down_and_worktree(&with_reason, root).pop() {
        Some((_, problem)) => bail!(problem),
        None => Ok(canonical),
    }
}

fn require_free(conn: &Connection, task: &Task, path: &str) -> Result<()> {
    let excluded = tasks::files(conn, &task.task_id, FileMode::DoNotTouch)?;
    if let Some(rule) = excluded.iter().find(|e| paths_overlap(e, path)) {
        bail!(
            "{path} overlaps {rule}, which {} must not touch; nothing changed",
            task.short()
        );
    }
    let holder = other_owner(conn, task, path, |other, status| {
        TASKS_IN_FLIGHT.contains(&status)
            || (is_same_group(task, other) && !TASKS_ENDED.contains(&status))
    })?;
    if let Some((other, owned)) = holder {
        bail!("{path} overlaps {owned}, which {other} owns; nothing changed");
    }
    Ok(())
}

fn insert_own(conn: &Connection, task: &Task, path: &str, reason: &str) -> Result<()> {
    let added = conn.execute(
        "INSERT OR IGNORE INTO task_files (task_id, path, mode) VALUES (?1, ?2, ?3)",
        params![task.task_id, path, FileMode::Own.as_str()],
    )?;
    if added == 0 {
        return Ok(());
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        Actor::Orchestrator,
        EventKind::Note,
        &format!("{} own expanded: {path} - {reason}", task.short()),
    )
}

fn is_same_group(task: &Task, other: &Task) -> bool {
    task.worktree_group.is_some() && task.worktree_group == other.worktree_group
}

fn other_owner(
    conn: &Connection,
    task: &Task,
    path: &str,
    counts: impl Fn(&Task, TaskStatus) -> bool,
) -> Result<Option<(String, String)>> {
    for other in tasks::of_run(conn, &task.run_id)? {
        if other.task_id == task.task_id || !counts(&other, other.status()?) {
            continue;
        }
        let own = tasks::files(conn, &other.task_id, FileMode::Own)?;
        if let Some(owned) = own.into_iter().find(|o| paths_overlap(o, path)) {
            return Ok(Some((other.short(), owned)));
        }
    }
    Ok(None)
}
