use super::types::RunSnapshot;

pub(super) fn landed_commit<'a>(snapshot: &'a RunSnapshot, task_id: &str) -> Option<&'a str> {
    snapshot
        .worktrees
        .iter()
        .filter(|w| w.task_id.as_deref() == Some(task_id))
        .filter(|w| w.landed_commit.is_some())
        .max_by_key(|w| (w.landed_at, w.worktree_id.as_str()))
        .and_then(|w| w.landed_commit.as_deref())
}
