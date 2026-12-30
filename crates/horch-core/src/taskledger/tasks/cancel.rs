use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use rusqlite::Connection;

use super::Task;
use crate::langrules::{mirror, store as rules};
use crate::procid::{self, Identity};
use crate::runtime::EnvSource;
use crate::taskledger::finish::{WorktreeRow, WORKTREE_COLUMNS};
use crate::taskledger::git::Git;
use crate::taskledger::model::{TaskStatus, WorktreeStatus};
use crate::taskledger::sql_words::word;
use crate::taskledger::store::Store;
use crate::taskledger::util;
use crate::taskledger::workers::{self, Worker};
use crate::taskledger::worktree_ops::{self, intent, taken};

const STATUS_WITH_IGNORED: [&str; 6] = [
    "status",
    "--porcelain",
    "-z",
    "--ignored",
    "--untracked-files=all",
    "--ignore-submodules=none",
];

const POLL: Duration = Duration::from_millis(50);

pub struct EmptyWorktreeRemoval<'a> {
    pub git: &'a Path,
    pub hooks: &'a Path,
    pub env: &'a dyn EnvSource,
    pub user_rules: &'a Path,
    pub wait: Duration,
}

pub struct CancelledWorktree {
    pub path: String,
    pub branch: String,
    pub kept: Option<String>,
}

pub fn remove_empty_worktrees(
    store: &mut Store,
    task: &Task,
    removal: &EmptyWorktreeRemoval<'_>,
) -> Result<Vec<CancelledWorktree>> {
    let parked = parked_worktrees(store.conn(), &task.task_id)?;
    let settled = parked.into_iter().map(|wt| {
        let removed = removal.remove_if_empty(store, task, &wt);
        CancelledWorktree {
            kept: removed.err().map(|why| format!("{why:#}")),
            path: wt.path,
            branch: wt.branch,
        }
    });
    Ok(settled.collect())
}

fn parked_worktrees(conn: &Connection, task_id: &str) -> Result<Vec<WorktreeRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {WORKTREE_COLUMNS} FROM worktrees
         WHERE task_id = ?1 AND status = {abandoned} ORDER BY created_at, rowid",
        abandoned = word(WorktreeStatus::Abandoned)
    ))?;
    let rows = stmt
        .query_map([task_id], WorktreeRow::from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let with_folder = rows.into_iter().filter(|wt| taken(Path::new(&wt.path)));
    Ok(with_folder.collect())
}

impl EmptyWorktreeRemoval<'_> {
    fn remove_if_empty(&self, store: &mut Store, task: &Task, wt: &WorktreeRow) -> Result<()> {
        let git = self.git_of(wt)?;
        wait_until_unused(store.conn(), task, wt, self.wait)?;
        self.require_empty(store.conn(), &git, task, wt)?;
        let _lock = intent::lock(store.conn(), &wt.worktree_id, self.wait)?;
        let start = self.require_empty(store.conn(), &git, task, wt)?;
        worktree_ops::remove_empty(store, &git, task, wt, start)
    }

    fn git_of(&self, wt: &WorktreeRow) -> Result<Git> {
        let root = Path::new(&wt.repo_root);
        let git = Git::hardened(self.git, root, self.hooks, self.env, Arc::default())?;
        if is_inside_the_project(wt) {
            return Ok(git);
        }
        let folder = Path::new(&wt.path).parent();
        git.with_outside(folder.context("the worktree path has no folder")?)
    }

    fn require_empty<'w>(
        &self,
        conn: &Connection,
        git: &Git,
        task: &Task,
        wt: &'w WorktreeRow,
    ) -> Result<&'w str> {
        require_recorded_for_the_cancelled_task(conn, task, wt)?;
        self.require_no_file(git, wt)?;
        let start = require_no_commit(git, wt)?;
        require_unused(conn, task, wt)?;
        Ok(start)
    }

    fn require_no_file(&self, git: &Git, wt: &WorktreeRow) -> Result<()> {
        let folder = Path::new(&wt.path);
        let listed = git.run(folder, &STATUS_WITH_IGNORED)?;
        let mut entries = listed.split('\0').filter(|entry| !entry.is_empty());
        if let Some(entry) = entries.find(|entry| !self.is_rule_from_horch(wt, entry)) {
            bail!("it has a changed, untracked or ignored file: {entry}");
        }
        let index = git.run(folder, &["ls-files", "-v"])?;
        if let Some(hidden) = index.lines().find(|line| !line.starts_with("H ")) {
            bail!("git does not compare 1 of its files: {hidden}");
        }
        Ok(())
    }

    fn is_rule_from_horch(&self, wt: &WorktreeRow, entry: &str) -> bool {
        let Some(path) = entry.strip_prefix("!! ").map(Path::new) else {
            return false;
        };
        let folder = Path::new(&wt.path);
        let project = if is_inside_the_project(wt) {
            Path::new(&wt.repo_root)
        } else {
            folder
        };
        let project_rules = project.join(".fleet").join("rules");
        let loaded = rules::load(self.user_rules, Some(&project_rules));
        loaded.rules.iter().any(|rule| {
            path == Path::new(mirror::DIR).join(format!("{}.md", rule.id))
                && has_same_bytes(&folder.join(path), &rule.source)
        })
    }
}

fn has_same_bytes(copy: &Path, source: &Path) -> bool {
    match (std::fs::read(copy), std::fs::read(source)) {
        (Ok(copy), Ok(source)) => copy == source,
        _ => false,
    }
}

fn is_inside_the_project(wt: &WorktreeRow) -> bool {
    Path::new(&wt.path).starts_with(&wt.repo_root)
}

fn require_recorded_for_the_cancelled_task(
    conn: &Connection,
    task: &Task,
    wt: &WorktreeRow,
) -> Result<()> {
    let is_cancelled = super::get(conn, &task.task_id)?.status == TaskStatus::Cancelled.as_str();
    let parked = parked_worktrees(conn, &task.task_id)?;
    let is_recorded = parked.iter().any(|now| {
        (&now.worktree_id, &now.path, &now.branch) == (&wt.worktree_id, &wt.path, &wt.branch)
    });
    if !is_cancelled || !is_recorded {
        bail!("{} uses it again", task.short());
    }
    Ok(())
}

fn require_no_commit<'w>(git: &Git, wt: &'w WorktreeRow) -> Result<&'w str> {
    let root = Path::new(&wt.repo_root);
    let start = wt
        .base_commit
        .as_deref()
        .context("the ledger has no start commit for it")?;
    if worktree_ops::verified_head(git, root, wt)? != start {
        bail!("its branch {} moved after its start", wt.branch);
    }
    let visited = git.run(Path::new(&wt.path), &["log", "-g", "--format=%H", "HEAD"])?;
    if visited.lines().any(|commit| commit != start) {
        bail!("its HEAD was on another commit after its start");
    }
    if !git.stashes_on(root, &wt.branch)?.is_empty() {
        bail!("its branch {} has a stash", wt.branch);
    }
    Ok(start)
}

fn wait_until_unused(
    conn: &Connection,
    task: &Task,
    wt: &WorktreeRow,
    wait: Duration,
) -> Result<()> {
    let end = Instant::now() + wait;
    while live_user(conn, task, wt)?.is_some() && Instant::now() < end {
        std::thread::sleep(POLL);
    }
    require_unused(conn, task, wt)
}

fn require_unused(conn: &Connection, task: &Task, wt: &WorktreeRow) -> Result<()> {
    match live_user(conn, task, wt)? {
        Some(user) => bail!("{user}"),
        None => Ok(()),
    }
}

fn live_user(conn: &Connection, task: &Task, wt: &WorktreeRow) -> Result<Option<String>> {
    let mut users = workers::attempts_at(conn, &task.task_id)?;
    if let Some(id) = &wt.worker_id {
        users.extend(workers::find(conn, id)?);
    }
    if users.is_empty() {
        bail!("the ledger names no worker of it, so none is proved dead");
    }
    for worker in &users {
        if let Some(pid) = process_not_proved_dead(worker)? {
            let label = worker.label();
            return Ok(Some(format!(
                "the process {pid} of its worker {label} is not proved dead"
            )));
        }
    }
    let pids = procid::working_in(Path::new(&wt.path)).context("reading the live processes")?;
    Ok(pids
        .first()
        .map(|pid| format!("the process {pid} works in it")))
}

fn process_not_proved_dead(worker: &Worker) -> Result<Option<u32>> {
    let label = worker.label();
    if worker.host.as_deref() != Some(util::host_name().as_str()) {
        bail!("its worker {label} did not run on this host");
    }
    let agent = worker
        .agent_pid
        .with_context(|| format!("the ledger has no PID of its worker {label}"))?;
    let supervisor = worker
        .supervisor_pid
        .map(|pid| (pid, worker.supervisor_started));
    for (pid, started) in [(agent, worker.agent_started)]
        .into_iter()
        .chain(supervisor)
    {
        let pid = u32::try_from(pid)?;
        let started = started.and_then(|at| u64::try_from(at).ok());
        if procid::identity(pid, started) != Identity::Gone {
            return Ok(Some(pid));
        }
    }
    Ok(None)
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests;
