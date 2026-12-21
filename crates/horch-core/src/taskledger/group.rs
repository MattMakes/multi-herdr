use anyhow::Result;
use rusqlite::{params, Connection, Transaction};

use super::finish::{WorktreeRow, WORKTREE_COLUMNS};
use super::model::GroupMemberStatus;
use super::sql_words::{list, word, WORKTREES_OPEN};
use super::store::optional;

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
