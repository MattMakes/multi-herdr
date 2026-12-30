use super::{
    evidence,
    finish::{self, WorktreeRow},
    git::Git,
    group,
    model::{Actor, EventKind, TaskStatus, WorktreeMode, WorktreeStatus},
    runs::{self, Run},
    sql_words::{self, word},
    store::Store,
    tasks::{self, Task},
    util::{self, About},
    workers,
};
use crate::fsx::{DirLock, DirLockGuard};
use crate::langrules::deliver;
use crate::langrules::mirror::SyncReport;
use crate::vcs::outside_root::PaneRoots;
use anyhow::{bail, Context, Result};
use intent::Intent;
use rusqlite::{params, Connection, Transaction};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) mod intent;

const LOCK_STALE_AFTER: Duration = Duration::MAX;

pub(crate) const LOCK_WAIT: Duration = Duration::from_secs(5 * 60);

pub(crate) fn valid_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 60
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("worktree name must contain 1 to 60 letters, digits, '-' or '_'");
    }
    Ok(())
}

fn add_worktree(git: &Git, root: &Path, branch: &str, path: &str, commit: &str) -> Result<()> {
    git.run(root, &["worktree", "add", "-b", branch, path, commit])
        .map(drop)
}

fn with_undo_errors(
    failed: anyhow::Error,
    undo: impl IntoIterator<Item = Option<anyhow::Error>>,
) -> anyhow::Error {
    undo.into_iter().flatten().fold(failed, |failed, e| {
        failed.context(format!("the undo failed: {e:#}"))
    })
}

pub(crate) struct BranchTip {
    pub(crate) commit: String,
    checkout: Option<String>,
}

pub(crate) fn branch_tip(git: &Git, root: &Path, branch: &str) -> Result<Option<BranchTip>> {
    let reference = format!("refs/heads/{branch}");
    let format = "--format=%(refname) %(objectname) %(worktreepath)";
    let listed = git.run(root, &["for-each-ref", format, &reference])?;
    Ok(listed.lines().find_map(|line| {
        let mut fields = line.splitn(3, ' ');
        (fields.next() == Some(reference.as_str())).then_some(())?;
        Some(BranchTip {
            commit: fields.next()?.to_string(),
            checkout: fields
                .next()
                .filter(|path| !path.is_empty())
                .map(str::to_string),
        })
    }))
}

pub(crate) fn delete_branch(
    git: &Git,
    root: &Path,
    branch: &str,
    proven_tip: &str,
) -> Result<Option<String>> {
    if let Some(tip) = branch_tip(git, root, branch)? {
        if let Some(checkout) = tip.checkout {
            bail!("the branch {branch} is checked out in {checkout}; it stays");
        }
        let reference = format!("refs/heads/{branch}");
        let out = git.try_run(root, &["update-ref", "-d", &reference, proven_tip])?;
        if !out.ok && branch_tip(git, root, branch)?.is_some() {
            bail!("git update-ref -d {reference}: {}", out.stderr);
        }
    }
    Ok(remove_branch_config(git, root, branch)
        .err()
        .map(|e| format!("the config section of the branch {branch} stays: {e:#}")))
}

fn remove_branch_config(git: &Git, root: &Path, branch: &str) -> Result<()> {
    let section = format!("branch.{branch}");
    let keys = git.run(root, &["config", "--local", "--name-only", "--list"])?;
    let has_section = keys.lines().any(|key| {
        key.rsplit_once('.')
            .is_some_and(|(owner, _)| owner == section)
    });
    if !has_section {
        return Ok(());
    }
    let out = git.try_run(root, &["config", "--local", "--remove-section", &section])?;
    if !out.ok {
        bail!("git config --remove-section: {}", out.stderr);
    }
    Ok(())
}

pub(crate) fn remove_stale_entry(git: &Git, root: &Path, path: &str) -> Result<Option<String>> {
    let entry = format!("worktree {path}");
    let listed = git.run(root, &["worktree", "list", "--porcelain"])?;
    if !listed.lines().any(|line| line == entry) {
        return Ok(None);
    }
    let out = git.try_run(root, &["worktree", "remove", path])?;
    Ok((!out.ok).then(|| format!("git worktree remove: {}", out.stderr)))
}

pub(crate) fn folder(project: &Path, outside: Option<&Path>) -> PathBuf {
    outside.map_or_else(|| project.join(".worktrees"), Path::to_path_buf)
}

pub(crate) fn taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

pub(crate) struct Place {
    pub(crate) path: PathBuf,
    pub(crate) branch: String,
    pub(crate) suffix: String,
}

pub(crate) fn past_old_rows(
    conn: &Connection,
    git: &Git,
    root: &Path,
    path: PathBuf,
    branch: String,
) -> Result<Place> {
    let in_use = sql_words::WORKTREES_OPEN;
    let is_in_use = |status: &String| in_use.iter().any(|s| s.as_str() == status);
    if row_statuses(conn, root, &path, &branch)?
        .iter()
        .all(is_in_use)
    {
        let suffix = String::new();
        return Ok(Place {
            path,
            branch,
            suffix,
        });
    }
    let mut number = 1;
    loop {
        number += 1;
        let suffix = format!("-{number}");
        let mut next_path = path.clone().into_os_string();
        next_path.push(&suffix);
        let next = Place {
            path: next_path.into(),
            branch: format!("{branch}{suffix}"),
            suffix,
        };
        if !taken(&next.path)
            && !git.branch_exists(root, &next.branch)
            && row_statuses(conn, root, &next.path, &next.branch)?.is_empty()
        {
            eprintln!(
                "NOTE: an earlier worktree holds {}; this one is {}",
                path.display(),
                next.path.display()
            );
            return Ok(next);
        }
    }
}

fn row_statuses(conn: &Connection, root: &Path, path: &Path, branch: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT status FROM worktrees WHERE path = ?1 OR (repo_root = ?2 AND branch = ?3)",
    )?;
    let of = params![path.to_string_lossy(), root.to_string_lossy(), branch];
    let statuses = stmt.query_map(of, |r| r.get(0))?;
    Ok(statuses.collect::<rusqlite::Result<_>>()?)
}

fn moved_to(existing: &WorktreeRow, outside: Option<&Path>) -> Result<Option<String>> {
    let path = Path::new(&existing.path);
    let Some(root) = outside.filter(|_| path.exists()) else {
        return Ok(None);
    };
    let here = path.parent().and_then(|p| p.canonicalize().ok());
    if here.is_some() && here == root.canonicalize().ok() {
        return Ok(None);
    }
    let to = root.join(path.file_name().context("the worktree path has no name")?);
    if taken(&to) {
        bail!("{} exists already; nothing moved", to.display());
    }
    Ok(Some(to.to_string_lossy().into_owned()))
}

pub(crate) fn take_over(
    store: &mut Store,
    git: &Git,
    existing: &WorktreeRow,
    worker_id: &str,
    outside: Option<&Path>,
) -> Result<WorktreeRow> {
    let (_lock, existing) = intent::hold(store, git, &existing.worktree_id)?;
    if intent::is_gone(&existing) {
        bail!(
            "the worktree {} was dropped while this command waited; run the command again",
            existing.path
        );
    }
    let to = moved_to(&existing, outside)?;
    store.conn().execute(
        "UPDATE worktrees SET worker_id = ?2 WHERE worktree_id = ?1",
        params![existing.worktree_id, worker_id],
    )?;
    if let Some(to) = to {
        move_worktree(store.conn(), git, &existing, to)?;
    }
    finish::worktree(store.conn(), &existing.worktree_id)
}

fn move_worktree(conn: &Connection, git: &Git, wt: &WorktreeRow, to: String) -> Result<()> {
    let intent = Intent::Move {
        to: to.clone(),
        earlier_reason: wt.reason.clone(),
    };
    intent::record(conn, wt, &intent)?;
    let root = Path::new(&wt.repo_root);
    if let Err(failed) = git.run(root, &["worktree", "move", &wt.path, &to]) {
        let forgotten = intent::forget(conn, &wt.worktree_id, wt.reason.as_deref());
        return Err(with_undo_errors(failed, [forgotten.err()]));
    }
    intent::record_move(conn, &wt.worktree_id, &to, wt.reason.as_deref())
}

pub fn create(
    store: &mut Store,
    git: &Git,
    worker_id: &str,
    name: &str,
    from: Option<&str>,
    scratch: bool,
    roots: Option<&PaneRoots>,
) -> Result<WorktreeRow> {
    let outside = roots.map(|r| r.own.as_path());
    if let Some(run_id) = workers::get(store.conn(), worker_id)?.run_id {
        intent::repair_run(store, git, &run_id)?;
    }
    if !scratch {
        refuse_declared_none(store.conn(), worker_id)?;
        if let Some(task) = grouped_task(store.conn(), worker_id)? {
            let shared = create_or_join_group(store, git, worker_id, &task, from, roots)?;
            if let Some(shared) = shared {
                return Ok(shared);
            }
        }
        if from.is_none() {
            return finish::worktree_new_in(store, git, worker_id, name, outside);
        }
    }
    valid_name(name)?;
    let worker = workers::get(store.conn(), worker_id)?;
    let run = runs::get(
        store.conn(),
        worker.run_id.as_deref().context("worker has no run")?,
    )?;
    let task = worker
        .task_id
        .as_deref()
        .map(|id| tasks::get(store.conn(), id))
        .transpose()?;
    if !scratch {
        let t = task.as_ref().context("run horch ledger claim first")?;
        if t.current_worker_id.as_deref() != Some(worker_id) {
            bail!("this worker no longer owns the task");
        }
        if !t.uses_worktree() {
            bail!("this task works in the shared checkout");
        }
        if let Some(wt) = finish::worktree_of(store.conn(), &t.task_id)? {
            if from.is_some_and(|f| f != wt.base) {
                bail!(
                    "existing worktree base is {}; drop it before changing base",
                    wt.base
                );
            }
            return take_over(store, git, &wt, worker_id, outside);
        }
    }
    runs::refuse_opaque_id(name)?;
    let root = Path::new(&run.project_root);
    let base = from
        .or(run.run_branch.as_deref())
        .or(run.base_branch.as_deref())
        .context("run has no git base")?;
    if base.starts_with('-') || base.contains(['\n', '\r']) {
        bail!("invalid base ref");
    }
    let commit = git.rev(root, base)?;
    let slug = if scratch {
        format!("_scratch/{name}")
    } else {
        format!("T{}-{name}", task.as_ref().unwrap().seq)
    };
    let path = folder(root, outside.filter(|_| !scratch)).join(slug);
    let branch = if scratch {
        format!("fleet-scratch-{}-{name}", run.slug)
    } else {
        format!(
            "{}-T{}-{name}",
            run.run_branch.as_deref().unwrap_or("fleet"),
            task.as_ref().unwrap().seq
        )
    };
    let Place {
        path,
        branch,
        suffix,
    } = past_old_rows(store.conn(), git, root, path, branch)?;
    if taken(&path) || git.branch_exists(root, &branch) {
        bail!("worktree path or branch already exists; pick another name");
    }
    let row = WorktreeRow {
        task_id: task.filter(|_| !scratch).map(|t| t.task_id),
        worker_id: Some(worker_id.to_string()),
        ..open_row(&run, &path, branch, base.to_string(), commit)
    };
    let name = format!("{name}{suffix}");
    let insert = |tx: &Transaction, row: &WorktreeRow| {
        if !row_statuses(tx, root, &path, &row.branch)?.is_empty() {
            bail!("worktree path or branch already exists; pick another name");
        }
        insert_named_row(tx, row, &run.run_id, &name, scratch)
    };
    add_recorded(store, git, row, None, insert, |_| Ok(()))
}

fn open_row(run: &Run, path: &Path, branch: String, base: String, commit: String) -> WorktreeRow {
    WorktreeRow {
        worktree_id: util::new_id(),
        task_id: None,
        worker_id: None,
        repo_root: run.project_root.clone(),
        path: path.to_string_lossy().into_owned(),
        branch,
        base,
        base_commit: Some(commit),
        status: WorktreeStatus::Open.as_str().to_string(),
        landed_commit: None,
        bytes_on_disk: None,
        reason: None,
        group_name: None,
    }
}

pub(crate) fn add_recorded(
    store: &mut Store,
    git: &Git,
    made: WorktreeRow,
    leftover_branch_at: Option<&str>,
    insert: impl FnOnce(&Transaction, &WorktreeRow) -> Result<()>,
    finish: impl FnOnce(&Transaction) -> Result<()>,
) -> Result<WorktreeRow> {
    let intent = Intent::Create {
        leftover_branch_at: leftover_branch_at.map(str::to_string),
    };
    let row = WorktreeRow {
        reason: Some(intent.text()?),
        ..made
    };
    if leftover_branch_at.is_none() && git.branch_exists(Path::new(&row.repo_root), &row.branch) {
        bail!("a branch named {} already exists; it stays", row.branch);
    }
    let _lock = intent::lock(store.conn(), &row.worktree_id, LOCK_WAIT)?;
    store.immediate(|tx| insert(tx, &row))?;
    let recorded = add_to_git(git, &row, leftover_branch_at).and_then(|()| {
        store.immediate(|tx| {
            intent::forget(tx, &row.worktree_id, None)?;
            finish(tx)
        })
    });
    if let Err(failed) = recorded {
        let undone = intent::undo_create(store, git, &row, leftover_branch_at);
        return Err(with_undo_errors(failed, [undone.unwrap_or_else(Some)]));
    }
    finish::worktree(store.conn(), &row.worktree_id)
}

fn add_to_git(git: &Git, row: &WorktreeRow, leftover_branch_at: Option<&str>) -> Result<()> {
    let root = Path::new(&row.repo_root);
    let start = row.base_commit.as_deref().context("no base commit")?;
    let Some(tip) = leftover_branch_at else {
        return add_worktree(git, root, &row.branch, &row.path, start);
    };
    let reference = format!("refs/heads/{}", row.branch);
    git.run(root, &["update-ref", &reference, start, tip])?;
    git.run(root, &["worktree", "add", &row.path, &row.branch])
        .map(drop)
}

pub(crate) fn leftover_branch(
    git: &Git,
    root: &Path,
    branch: &str,
    start: &str,
) -> Result<Option<String>> {
    let Some(BranchTip { commit, checkout }) = branch_tip(git, root, branch)? else {
        return Ok(None);
    };
    if let Some(checkout) = checkout {
        bail!("branch {branch} is checked out in {checkout}; it stays");
    }
    if !git.is_ancestor(root, &commit, start) {
        bail!("branch {branch} has commits that are not in {start}; land or remove them first");
    }
    Ok(Some(commit))
}

pub(crate) fn insert_row(tx: &Transaction, row: &WorktreeRow) -> Result<()> {
    tx.execute(
        &format!(
            "INSERT INTO worktrees (worktree_id, task_id, worker_id, repo_root, path, branch, base,
                base_commit, status, group_name, reason, origin, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, {open}, ?9, ?10, 'native', ?11)",
            open = word(WorktreeStatus::Open)
        ),
        params![
            row.worktree_id,
            row.task_id,
            row.worker_id,
            row.repo_root,
            row.path,
            row.branch,
            row.base,
            row.base_commit,
            row.group_name,
            row.reason,
            util::now()
        ],
    )?;
    Ok(())
}

fn insert_named_row(
    tx: &Transaction,
    row: &WorktreeRow,
    run_id: &str,
    name: &str,
    scratch: bool,
) -> Result<()> {
    insert_row(tx, row)?;
    tx.execute(
        "INSERT INTO worktree_modes (worktree_id, run_id, name, scratch) VALUES (?1, ?2, ?3, ?4)",
        params![row.worktree_id, run_id, name, scratch],
    )?;
    Ok(())
}

fn refuse_declared_none(conn: &Connection, worker_id: &str) -> Result<()> {
    let Some(task_id) = workers::get(conn, worker_id)?.task_id else {
        return Ok(());
    };
    let task = tasks::get(conn, &task_id)?;
    if task.declares_no_worktree() && finish::worktree_of(conn, &task_id)?.is_none() {
        bail!(
            "{} has Worktree: none, so it commits nothing. Write the report in the main checkout",
            task.short()
        );
    }
    Ok(())
}

fn grouped_task(conn: &Connection, worker_id: &str) -> Result<Option<Task>> {
    let Some(task_id) = workers::get(conn, worker_id)?.task_id else {
        return Ok(None);
    };
    let task = tasks::get(conn, &task_id)?;
    Ok(task.is_grouped_worktree().then_some(task))
}

fn create_or_join_group(
    store: &mut Store,
    git: &Git,
    worker_id: &str,
    task: &Task,
    from: Option<&str>,
    roots: Option<&PaneRoots>,
) -> Result<Option<WorktreeRow>> {
    let group = task
        .worktree_group
        .as_deref()
        .with_context(|| format!("{} names no worktree group", task.short()))?;
    valid_name(group)?;
    let run = runs::get(store.conn(), &task.run_id)?;
    let base = finish::worktree_base(&run)?;
    if from.is_some_and(|f| f != base) {
        bail!("the worktree of group {group} starts from {base}; leave out --from");
    }
    let _lock = group_lock(store.conn(), &run.run_id, group)?;
    require_owner(store.conn(), &task.task_id, worker_id)?;
    let recorded = group::open_group_worktree(store.conn(), &run.run_id, group)?;
    let open = match recorded {
        Some(wt) => intent::settle(store, git, wt)?,
        None => None,
    };
    let place = match &open {
        Some(wt) => Path::new(&wt.path).parent().map(Path::to_path_buf),
        None => roots.map_or(Some(folder(Path::new(&run.project_root), None)), |r| {
            r.group.clone()
        }),
    };
    let place = match reachable(place, roots) {
        Ok(place) => place,
        Err(why) => {
            work_alone(store, task, worker_id, group, &why)?;
            return Ok(None);
        }
    };
    let id = match open {
        Some(wt) => join_group(store, git, worker_id, task, wt)?,
        None => create_group(store, git, worker_id, task, &run, (group, &place), base)?,
    };
    finish::worktree(store.conn(), &id).map(Some)
}

fn reachable(
    place: Option<PathBuf>,
    roots: Option<&PaneRoots>,
) -> std::result::Result<PathBuf, String> {
    let place = place.ok_or("its pane started without the folder of the group")?;
    let is_open = match roots {
        Some(roots) => {
            let group = roots.group.as_ref().and_then(|g| g.canonicalize().ok());
            group.is_some() && place.canonicalize().ok() == group
        }
        None => !is_write_denied(&place),
    };
    if is_open {
        return Ok(place);
    }
    Err(format!("its pane cannot write in {}", place.display()))
}

fn is_write_denied(folder: &Path) -> bool {
    let probe = folder.join(format!(".horch-probe-{}", util::new_id()));
    let made = std::fs::File::create_new(&probe);
    let _ = std::fs::remove_file(&probe);
    let denied = [ErrorKind::PermissionDenied, ErrorKind::ReadOnlyFilesystem];
    made.is_err_and(|e| denied.contains(&e.kind()))
}

fn work_alone(
    store: &mut Store,
    task: &Task,
    worker_id: &str,
    group: &str,
    why: &str,
) -> Result<()> {
    let short = task.short();
    store.immediate(|tx| {
        require_owner(tx, &task.task_id, worker_id)?;
        if group::member_worktree_for_worker(tx, &task.task_id)?.is_some() {
            bail!(
                "{short} has work in the shared worktree of group {group}, and {why}. \
                 Send a QUESTION: to the orchestrator: another persona must continue {short}"
            );
        }
        tx.execute(
            &format!(
                "UPDATE tasks SET worktree_mode = {alone}, worktree_group = NULL, updated_at = ?2
                 WHERE task_id = ?1",
                alone = word(WorktreeMode::Worktree)
            ),
            params![task.task_id, util::now()],
        )?;
        let mut text =
            format!("{short} left group {group} and works in an isolated worktree: {why}.");
        if finish::group::waits_for_no_task(tx, &task.run_id, group)? {
            text.push_str(&format!(
                " No open task is left to land the group: run horch ledger group land {group}."
            ));
        }
        let about = About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: Some(worker_id),
        };
        util::event(tx, &about, Actor::Horch, EventKind::Note, &text)
    })
}

fn group_lock(conn: &Connection, run_id: &str, group: &str) -> Result<DirLockGuard> {
    dir_lock(conn, &format!("wt-group-{run_id}-{group}"), LOCK_WAIT)
        .with_context(|| format!("waiting for the worktree of group {group}"))
}

fn dir_lock(conn: &Connection, name: &str, wait: Duration) -> Result<DirLockGuard> {
    let dir = evidence::root_of(conn)?.join("locks");
    Ok(DirLock::acquire(&dir, name, LOCK_STALE_AFTER, wait)?)
}

fn require_owner(conn: &Connection, task_id: &str, worker_id: &str) -> Result<()> {
    if tasks::get(conn, task_id)?.current_worker_id.as_deref() != Some(worker_id) {
        bail!("this worker no longer owns the task");
    }
    Ok(())
}

fn join_group(
    store: &mut Store,
    git: &Git,
    worker_id: &str,
    task: &Task,
    wt: WorktreeRow,
) -> Result<String> {
    if wt.status != WorktreeStatus::Open.as_str() {
        bail!("the worktree {} is {}", wt.path, wt.status);
    }
    let head = finish::land::require_recorded_branch(git, &wt)?;
    store.immediate(|tx| record_member(tx, &wt, task, worker_id, &head))?;
    Ok(wt.worktree_id)
}

fn create_group(
    store: &mut Store,
    git: &Git,
    worker_id: &str,
    task: &Task,
    run: &Run,
    (group, place): (&str, &Path),
    base: String,
) -> Result<String> {
    let root = Path::new(&run.project_root);
    let path = place.join(format!("G-{group}"));
    let branch = format!("{}-G-{group}", run.run_branch.as_deref().unwrap_or("fleet"));
    let Place { path, branch, .. } = past_old_rows(store.conn(), git, root, path, branch)?;
    if taken(&path) || git.branch_exists(root, &branch) {
        bail!(
            "{} or branch {branch} exists but group {group} has no open worktree; nothing changed",
            path.display()
        );
    }
    let commit = git.rev(root, &base)?;
    let row = WorktreeRow {
        group_name: Some(group.to_string()),
        ..open_row(run, &path, branch, base, commit.clone())
    };
    let made = add_recorded(
        store,
        git,
        row.clone(),
        None,
        |tx, row| insert_named_row(tx, row, &run.run_id, group, false),
        |tx| record_member(tx, &row, task, worker_id, &commit),
    )?;
    Ok(made.worktree_id)
}

fn record_member(
    tx: &Transaction,
    wt: &WorktreeRow,
    task: &Task,
    worker_id: &str,
    start_commit: &str,
) -> Result<()> {
    require_owner(tx, &task.task_id, worker_id)?;
    group::join_group_member(tx, &wt.worktree_id, &task.task_id, worker_id, start_commit)?;
    util::event(
        tx,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: Some(worker_id),
        },
        Actor::Worker,
        EventKind::Progress,
        &format!(
            "{} works in the shared worktree {} on branch {}.",
            task.short(),
            wt.path,
            wt.branch
        ),
    )
}

pub fn sync_rules_mirror(git: &Git, user_rules: &Path, wt: &WorktreeRow) {
    let path = Path::new(&wt.path);
    if path.starts_with(&wt.repo_root) {
        return;
    }
    let reason = match deliver::sync_mirror(git, user_rules, path) {
        Ok(Some(SyncReport {
            skipped: Some(reason),
            ..
        })) => reason,
        Ok(_) => return,
        Err(e) => format!("{e:#}"),
    };
    eprintln!("horch ledger worktree: NOTE: language rules are not delivered: {reason}");
}

pub fn find(store: &Store, run_id: &str, name: &str) -> Result<WorktreeRow> {
    let mut stmt=store.conn().prepare(&format!("SELECT w.worktree_id,w.path,m.name FROM worktrees w LEFT JOIN tasks t ON t.task_id=w.task_id LEFT JOIN worktree_modes m ON m.worktree_id=w.worktree_id WHERE (t.run_id=?1 OR m.run_id=?1) AND w.status NOT IN ({gone})",gone=sql_words::list(sql_words::WORKTREES_GONE)))?;
    let rows = stmt
        .query_map([run_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let ids: Vec<_> = rows
        .into_iter()
        .filter(|(id, path, mode)| {
            id == name
                || mode.as_deref() == Some(name)
                || Path::new(path).file_name().is_some_and(|p| p == name)
        })
        .map(|r| r.0)
        .collect();
    if ids.is_empty() {
        refuse_parked(store.conn(), run_id, name)?;
    }
    if ids.len() != 1 {
        bail!(
            "expected one registered worktree named {name}, found {}",
            ids.len()
        );
    }
    finish::worktree(store.conn(), &ids[0])
}

fn refuse_parked(conn: &Connection, run_id: &str, name: &str) -> Result<()> {
    let mut stmt = conn.prepare(&format!(
        "SELECT w.path, t.seq FROM worktrees w JOIN tasks t ON t.task_id = w.task_id
         WHERE t.run_id = ?1 AND t.status = {cancelled} AND w.status = {abandoned}",
        cancelled = word(TaskStatus::Cancelled),
        abandoned = word(WorktreeStatus::Abandoned)
    ))?;
    let parked = stmt
        .query_map([run_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let is_named = |path: &Path| path.file_name().is_some_and(|folder| folder == name);
    let named = parked
        .iter()
        .find(|(path, _)| is_named(Path::new(path)) && taken(Path::new(path)));
    if let Some((path, seq)) = named {
        bail!(
            "{path} is abandoned since T-{seq} was cancelled, and a drop takes only an open worktree; nothing removed. \
             The operator decides about it: run horch worktree triage, then horch worktree triage apply <reply file>"
        );
    }
    Ok(())
}

pub(crate) fn verified_head(git: &Git, root: &Path, wt: &WorktreeRow) -> Result<String> {
    let path = Path::new(&wt.path);
    let recorded = git.rev(root, &wt.branch)?;
    if !path.exists() {
        return Ok(recorded);
    }
    let branch = git.current_branch(path).with_context(|| {
        format!("worktree HEAD is detached or unreadable; reattach the recorded branch {} before dropping it; nothing removed", wt.branch)
    })?;
    if branch != wt.branch {
        bail!("worktree is on {branch}, not its recorded branch {}; nothing removed (including with --keep-branch)", wt.branch);
    }
    let actual = git.rev(path, "HEAD")?;
    if actual != recorded {
        bail!(
            "worktree HEAD differs from its recorded branch {}; nothing removed",
            wt.branch
        );
    }
    Ok(actual)
}

pub fn drop_worktree(
    store: &mut Store,
    git: &Git,
    run_id: &str,
    name: &str,
    reason: &str,
    keep_branch: bool,
) -> Result<WorktreeRow> {
    if reason.trim().is_empty() {
        bail!("give a nonempty --reason");
    }
    let found = find(store, run_id, name)?;
    let (_lock, wt) = intent::hold(store, git, &found.worktree_id)?;
    if wt.status == WorktreeStatus::Abandoned.as_str() {
        if taken(Path::new(&wt.path)) {
            bail!("{} stays: {}", wt.path, wt.reason.unwrap_or_default());
        }
        return Ok(wt);
    }
    let head = droppable_head(git, &wt, keep_branch)?;
    let intent = Intent::Drop {
        why: reason.to_string(),
        keep_branch,
        earlier_reason: wt.reason.clone(),
    };
    intent::record(store.conn(), &wt, &intent)?;
    let why = match remove_from_git(git, &wt, &head, keep_branch) {
        Ok(None) => reason.to_string(),
        Ok(Some(leftover)) => format!("{reason}; {leftover}"),
        Err(failed) => {
            let undone = intent::undo_drop(store.conn(), git, &wt, wt.reason.as_deref());
            return Err(with_undo_errors(failed, [undone.err()]));
        }
    };
    intent::record_drop(store.conn(), &wt.worktree_id, &why)?;
    finish::worktree(store.conn(), &wt.worktree_id)
}

pub(crate) fn remove_empty(
    store: &mut Store,
    git: &Git,
    task: &Task,
    wt: &WorktreeRow,
    start: &str,
) -> Result<()> {
    let leftover = match remove_from_git(git, wt, start, false) {
        Ok(leftover) => leftover.map_or_else(String::new, |why| format!(" {why}.")),
        Err(failed) => {
            let undone = intent::undo_drop(store.conn(), git, wt, wt.reason.as_deref());
            return Err(with_undo_errors(failed, [undone.err()]));
        }
    };
    let short = task.short();
    let text = format!(
        "Removed the empty worktree {} and its branch {} at {start}, because {short} was cancelled. \
         It was safe: the ledger recorded the worktree for {short}, its branch had no commit after its start, \
         it had no changed, untracked or ignored file, its worker was dead and no process worked in it.{leftover}",
        wt.path, wt.branch
    );
    store.immediate(|tx| {
        intent::record_drop(tx, &wt.worktree_id, "empty when its task was cancelled")?;
        let about = About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: wt.worker_id.as_deref(),
        };
        util::event(tx, &about, Actor::Horch, EventKind::Cleaned, &text)
    })
}

pub fn remove_gate_folder(store: &mut Store, git: &Git, run: &Run) -> Result<()> {
    let Some(id) = runs::open_gate_folder(store.conn(), run)? else {
        return Ok(());
    };
    let (_lock, gate) = intent::hold(store, git, &id)?;
    if intent::is_gone(&gate) {
        return Ok(());
    }
    if Path::new(&gate.path).exists() {
        let intent = Intent::Drop {
            why: "the run was closed".into(),
            keep_branch: true,
            earlier_reason: gate.reason.clone(),
        };
        intent::record(store.conn(), &gate, &intent)?;
        if let Err(failed) = remove_folder(git, &gate) {
            let undone = intent::undo_drop(store.conn(), git, &gate, gate.reason.as_deref());
            return Err(with_undo_errors(failed, [undone.err()]));
        }
    }
    runs::record_gate_folder_removed(store.conn(), &gate.worktree_id)
}

fn droppable_head(git: &Git, wt: &WorktreeRow, keep_branch: bool) -> Result<String> {
    let root = Path::new(&wt.repo_root);
    let path = Path::new(&wt.path);
    if path.exists() && !git.dirty(path)?.is_empty() {
        bail!("worktree has uncommitted or untracked changes; nothing removed");
    }
    if !git.stashes_on(root, &wt.branch)?.is_empty() {
        bail!("worktree branch has a stash; nothing removed");
    }
    let refs = git.run(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?;
    let own = format!("refs/heads/{}", wt.branch);
    let head = verified_head(git, root, wt)?;
    let mut args = vec!["rev-list", head.as_str(), "--not"];
    args.extend(refs.lines().filter(|r| *r != own));
    let unique = git.run(root, &args)?;
    if !keep_branch && !unique.is_empty() {
        bail!("worktree has unpublished commits that exist nowhere else; use --keep-branch; nothing removed");
    }
    Ok(head)
}

fn remove_from_git(
    git: &Git,
    wt: &WorktreeRow,
    head: &str,
    keep_branch: bool,
) -> Result<Option<String>> {
    let root = Path::new(&wt.repo_root);
    if verified_head(git, root, wt)? != head {
        bail!("worktree HEAD changed during the drop checks; nothing removed");
    }
    if Path::new(&wt.path).exists() {
        remove_folder(git, wt)?;
    } else if let Some(why) = remove_stale_entry(git, root, &wt.path)? {
        bail!(why);
    }
    if keep_branch {
        return Ok(None);
    }
    delete_branch(git, root, &wt.branch, head)
}

fn remove_folder(git: &Git, wt: &WorktreeRow) -> Result<()> {
    let out = git.remove_worktree(Path::new(&wt.repo_root), &wt.path)?;
    if !out.ok {
        bail!("git worktree remove: {}", out.stderr);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn repo() -> (tempfile::TempDir, PathBuf, Git, String) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("repo");
        let git = Git::new("git");
        std::fs::create_dir(&root).unwrap();
        git.run(&root, &["init", "-q"]).unwrap();
        git.run(
            &root,
            &[
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        )
        .unwrap();
        let commit = git.rev(&root, "HEAD").unwrap();
        (tmp, root, git, commit)
    }

    fn add_recorded_at(git: &Git, root: &Path, path: &Path, commit: String) -> Result<WorktreeRow> {
        let made = WorktreeRow {
            branch: "fleet-T1-x".into(),
            base_commit: Some(commit),
            ..row(root, path)
        };
        let mut store = Store::open(&root.with_file_name("ledger.sqlite3")).unwrap();
        add_recorded(&mut store, git, made, None, insert_row, |_| Ok(()))
    }

    #[test]
    fn a_failed_worktree_add_removes_the_branch_it_made() {
        let (_tmp, root, git, commit) = repo();
        let admin = root.join(".git").join("worktrees");
        std::fs::create_dir(&admin).unwrap();
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::create_dir(admin.join("probe")).is_ok() {
            return;
        }
        let path = root.join(".worktrees").join("T1-x");

        let added = add_recorded_at(&git, &root, &path, commit);
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert!(added.is_err());
        assert!(!git.branch_exists(&root, "fleet-T1-x"));
        assert!(!path.exists());
    }

    #[test]
    fn a_failed_record_keeps_a_branch_that_has_a_commit() {
        let (_tmp, root, git, commit) = repo();
        let path = root.join(".worktrees").join("T1-x");
        let made = WorktreeRow {
            branch: "fleet-T1-x".into(),
            base_commit: Some(commit.clone()),
            ..row(&root, &path)
        };

        let mut store = Store::open(&root.with_file_name("ledger.sqlite3")).unwrap();
        let added = add_recorded(&mut store, &git, made, None, insert_row, |_| {
            let made = std::process::Command::new("git")
                .arg("-C")
                .arg(&path)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["commit", "-q", "--allow-empty", "-m", "work"])
                .status()?;
            assert!(made.success());
            bail!("no row today")
        });

        let why = format!("{:#}", added.unwrap_err());
        assert!(why.contains("no row today"), "{why}");
        assert!(git.branch_exists(&root, "fleet-T1-x"));
        assert_ne!(git.rev(&root, "fleet-T1-x").unwrap(), commit);
    }

    #[test]
    fn a_failed_worktree_add_keeps_a_branch_that_was_there_before() {
        let (_tmp, root, git, commit) = repo();
        git.run(&root, &["branch", "fleet-T1-x", &commit]).unwrap();
        let path = root.join(".worktrees").join("T1-x");

        let added = add_recorded_at(&git, &root, &path, commit);

        assert!(added.is_err());
        assert!(git.branch_exists(&root, "fleet-T1-x"));
    }

    fn gone_worktree(git: &Git, root: &Path, commit: &str, name: &str) -> String {
        let path = root.join(".worktrees").join(name);
        let path = path.to_string_lossy().into_owned();
        add_worktree(git, root, name, &path, commit).unwrap();
        std::fs::remove_dir_all(&path).unwrap();
        path
    }

    fn registered(git: &Git, root: &Path, path: &str) -> bool {
        let entry = format!("worktree {path}");
        let listed = git.run(root, &["worktree", "list", "--porcelain"]).unwrap();
        listed.lines().any(|line| line == entry)
    }

    #[test]
    fn fu_a25_remove_stale_entry_removes_only_the_named_entry() {
        let (_tmp, root, git, commit) = repo();
        let mine = gone_worktree(&git, &root, &commit, "T1-x");
        let other = gone_worktree(&git, &root, &commit, "T2-y");

        assert_eq!(remove_stale_entry(&git, &root, &mine).unwrap(), None);

        assert!(!registered(&git, &root, &mine));
        assert!(registered(&git, &root, &other));
        git.run(&root, &["branch", "-d", "T1-x"]).unwrap();
    }

    #[test]
    fn fu_a25_remove_stale_entry_keeps_a_locked_entry_and_reports_it() {
        let (_tmp, root, git, commit) = repo();
        let mine = gone_worktree(&git, &root, &commit, "T1-x");
        git.run(&root, &["worktree", "lock", &mine]).unwrap();

        let why = remove_stale_entry(&git, &root, &mine).unwrap();

        assert!(why.is_some_and(|w| w.starts_with("git worktree remove: ")));
        assert!(registered(&git, &root, &mine));
    }

    #[test]
    fn fu_a25_remove_stale_entry_ignores_a_path_git_does_not_list() {
        let (_tmp, root, git, _) = repo();
        let path = root
            .join(".worktrees")
            .join("never")
            .to_string_lossy()
            .into_owned();

        assert_eq!(remove_stale_entry(&git, &root, &path).unwrap(), None);
    }

    #[test]
    fn a_worktree_add_makes_the_branch_and_the_folder() {
        let (_tmp, root, git, commit) = repo();
        let path = root.join(".worktrees").join("T1-x");

        add_worktree(&git, &root, "fleet-T1-x", &path.to_string_lossy(), &commit).unwrap();

        assert!(git.branch_exists(&root, "fleet-T1-x"));
        assert!(path.join(".git").exists());
    }

    fn rust_repo_with_rule() -> (tempfile::TempDir, PathBuf, Git, String, PathBuf) {
        let (tmp, root, git, _) = repo();
        std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
        git.run(&root, &["add", "a.rs"]).unwrap();
        git.run(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "-m",
                "rs",
            ],
        )
        .unwrap();
        let commit = git.rev(&root, "HEAD").unwrap();
        let user = tmp.path().join("user-rules");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("rust-a.md"),
            "---\nhorch-rule: 1\nid: rust-a\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule.\n",
        )
        .unwrap();
        (tmp, root, git, commit, user)
    }

    fn row(root: &Path, path: &Path) -> WorktreeRow {
        WorktreeRow {
            worktree_id: "w1".into(),
            task_id: None,
            worker_id: None,
            repo_root: root.to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            branch: "b".into(),
            base: "main".into(),
            base_commit: None,
            status: "open".into(),
            landed_commit: None,
            bytes_on_disk: None,
            reason: None,
            group_name: None,
        }
    }

    #[test]
    fn a_worktree_outside_the_main_checkout_gets_its_own_rule_mirror() {
        let (tmp, root, git, commit, user) = rust_repo_with_rule();
        let outside = tmp.path().canonicalize().unwrap().join("outside");
        add_worktree(
            &git,
            &root,
            "fleet-T1-o",
            &outside.to_string_lossy(),
            &commit,
        )
        .unwrap();
        let inside = root.join(".worktrees").join("T2-i");
        add_worktree(
            &git,
            &root,
            "fleet-T2-i",
            &inside.to_string_lossy(),
            &commit,
        )
        .unwrap();

        sync_rules_mirror(&git, &user, &row(&root, &outside));
        sync_rules_mirror(&git, &user, &row(&root, &inside));

        assert!(outside.join(".claude/rules/horch/rust-a.md").exists());
        assert!(!inside.join(".claude").exists());
        assert!(!root.join(".claude").exists());
    }
}
