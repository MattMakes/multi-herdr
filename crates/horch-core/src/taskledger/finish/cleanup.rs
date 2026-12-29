use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::clock::civil::{DateTime, Utc};
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

use super::land::{about, has_nothing_to_land, is_landed, remote_has};
use super::{archive_beside, cleaned_worktree, Ctx, Outcome, WorktreeRow};
use crate::clock;
use crate::messaging::broker::{Broker, Request};
use crate::taskledger::evidence::{self, Evidence, EvidenceError, NewRunFile};
use crate::taskledger::git::{dir_bytes, Git};
use crate::taskledger::model::{Actor, EventKind, RunFileKind, WorktreeStatus};
use crate::taskledger::sql_words::word;
use crate::taskledger::store::{optional, Store};
use crate::taskledger::util::{self, About};
use crate::taskledger::worktree_ops;

const OUTPUT_FOLDER: &str = "ai_docs";

const BUILD_CACHES: [&str; 2] = ["target", "node_modules"];

const RETRY_INTERVAL_S: i64 = 3600;

static LAST_RETRIES: Mutex<BTreeMap<String, DateTime<Utc>>> = Mutex::new(BTreeMap::new());

struct Removal<'a> {
    git: &'a Git,
    root: &'a Path,
    dir: &'a Path,
    wt: &'a WorktreeRow,
    run_branch: &'a str,
    remote: Option<&'a str>,
}

impl Removal<'_> {
    fn dirty(&self) -> Result<Option<String>> {
        let dirty = self.git.dirty(self.dir)?;
        Ok((!dirty.is_empty()).then(|| {
            format!(
                "{} uncommitted or untracked files, e.g. {}",
                dirty.len(),
                dirty[0].trim()
            )
        }))
    }

    fn stashed(&self) -> Result<Option<String>> {
        let stashes = self.git.stashes_on(self.root, &self.wt.branch)?;
        Ok(stashes
            .first()
            .map(|s| format!("a stash names {}: {s}", self.wt.branch)))
    }

    fn unlanded(&self) -> Result<Option<String>> {
        let branch = &self.wt.branch;
        missing_commits(self.git, self.root, branch, branch, self.run_branch)
    }

    fn unpushed(&self) -> Result<Option<String>> {
        let (Some(remote), Some(landed)) = (self.remote, self.wt.landed_commit.as_deref()) else {
            return Ok(None);
        };
        let pushed = remote_has(self.git, self.root, remote, self.run_branch, landed);
        Ok((!pushed).then(|| format!("{remote}/{} does not have {landed} yet", self.run_branch)))
    }
}

pub fn unsafe_to_remove(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
    remote: Option<&str>,
) -> Result<Option<String>> {
    let dir = Path::new(&wt.path);
    let removal = Removal {
        git,
        root,
        dir,
        wt,
        run_branch,
        remote,
    };
    if !dir.exists() {
        return Ok(None);
    }
    let checks = [
        Removal::dirty,
        Removal::stashed,
        Removal::unlanded,
        Removal::unpushed,
    ];
    checks
        .iter()
        .map(|check| check(&removal))
        .find_map(Result::transpose)
        .transpose()
}

pub fn remove(
    store: &Store,
    git: &Git,
    wt: &WorktreeRow,
    run_branch: &str,
    remote: Option<&str>,
) -> Result<Outcome> {
    let root = PathBuf::from(&wt.repo_root);
    match unsafe_to_remove(git, &root, wt, run_branch, remote) {
        Ok(None) => {}
        Ok(Some(why)) => {
            return Ok(Outcome::fail(
                "kept",
                None,
                &format!("the worktree stays: {why}"),
            ));
        }
        Err(e) => return cleanup_failed(store, wt, &format!("{e:#}")),
    }
    let dir = PathBuf::from(&wt.path);
    let bytes = dir_bytes(&dir) as i64;
    match delete_worktree(git, &root, wt, &dir, run_branch) {
        Ok(Deleted::Gone { leftover }) => removed(store, wt, bytes, leftover),
        Ok(Deleted::Failed(why)) => cleanup_failed(store, wt, &why),
        Err(e) => cleanup_failed(store, wt, &format!("{e:#}")),
    }
}

enum Deleted {
    Gone { leftover: Option<String> },
    Failed(String),
}

fn delete_worktree(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    dir: &Path,
    run_branch: &str,
) -> Result<Deleted> {
    if dir.exists() {
        let out = git.remove_worktree(root, &wt.path)?;
        if !out.ok {
            let why = format!("git worktree remove: {}", out.stderr);
            return Ok(Deleted::Failed(why));
        }
    } else if let Some(why) = worktree_ops::remove_stale_entry(git, root, &wt.path)? {
        return Ok(Deleted::Failed(why));
    }
    if dir.exists() {
        return Ok(Deleted::Failed(format!("{} still exists", dir.display())));
    }
    Ok(match delete_landed_branch(git, root, wt, run_branch) {
        Ok(leftover) => Deleted::Gone { leftover },
        Err(e) => Deleted::Failed(format!("{e:#}")),
    })
}

fn delete_landed_branch(
    git: &Git,
    root: &Path,
    wt: &WorktreeRow,
    run_branch: &str,
) -> Result<Option<String>> {
    let Some(tip) = worktree_ops::branch_tip(git, root, &wt.branch)? else {
        return Ok(None);
    };
    if let Some(why) = missing_commits(git, root, &wt.branch, &tip.commit, run_branch)? {
        bail!("{why}; the branch stays");
    }
    worktree_ops::delete_branch(git, root, &wt.branch, &tip.commit)
}

fn missing_commits(
    git: &Git,
    root: &Path,
    branch: &str,
    tip: &str,
    run_branch: &str,
) -> Result<Option<String>> {
    let missing = git.commits_missing_from(root, tip, run_branch)?;
    Ok((!missing.is_empty()).then(|| {
        format!(
            "{} commits on {branch} are not on {run_branch}",
            missing.len()
        )
    }))
}

fn about_worktree(wt: &WorktreeRow) -> About<'_> {
    About {
        task: wt.task_id.as_deref(),
        worker: wt.worker_id.as_deref(),
        ..Default::default()
    }
}

fn cleanup_failed(store: &Store, wt: &WorktreeRow, why: &str) -> Result<Outcome> {
    if records_a_new_failure(store.conn(), &wt.worktree_id, why)? {
        util::event(
            store.conn(),
            &about_worktree(wt),
            Actor::Horch,
            EventKind::CleanupFailed,
            why,
        )?;
    }
    Ok(Outcome::fail(
        "cleanup failed",
        None,
        &format!("{why}; the watchdog retries it"),
    ))
}

fn records_a_new_failure(conn: &Connection, worktree_id: &str, why: &str) -> Result<bool> {
    let changed = conn.execute(
        &format!(
            "UPDATE worktrees SET status = {failed}, reason = ?2
             WHERE worktree_id = ?1 AND (status <> {failed} OR reason IS NOT ?2)",
            failed = word(WorktreeStatus::CleanupFailed)
        ),
        params![worktree_id, why],
    )?;
    Ok(changed > 0)
}

fn removed(
    store: &Store,
    wt: &WorktreeRow,
    bytes: i64,
    leftover: Option<String>,
) -> Result<Outcome> {
    let leftover = leftover.map(|l| format!("; {l}")).unwrap_or_default();
    store.conn().execute(
        &format!(
            "UPDATE worktrees SET status = {cleaned}, cleaned_at = ?2, bytes_on_disk = ?3, reason = NULL
             WHERE worktree_id = ?1",
            cleaned = word(WorktreeStatus::Cleaned)
        ),
        params![wt.worktree_id, util::now(), bytes],
    )?;
    util::event(
        store.conn(),
        &about_worktree(wt),
        Actor::Horch,
        EventKind::Cleaned,
        &format!("Removed {} ({} bytes freed){leftover}.", wt.path, bytes),
    )?;
    Ok(Outcome::pass(
        &format!("{bytes} bytes freed"),
        None,
        &format!("{} is gone{leftover}", wt.path),
    ))
}

pub fn cleanup(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    if let Some(o) = cx.without_worktree() {
        return Ok(o);
    }
    let Some(wt) = cx.worktree.clone() else {
        return Ok(match cleaned_worktree(store.conn(), cx.task)? {
            Some(gone) => Outcome::pass("removed", None, &format!("{} is gone", gone.path)),
            None => Outcome::not_applicable("the task has no worktree"),
        });
    };
    archive_ignored_outputs(store, cx, &wt)?;
    if let Some(broker) = &cx.tools.broker {
        return cleanup_by_broker(cx, &wt, broker);
    }
    let run_branch = cx
        .run
        .run_branch
        .clone()
        .context("the run has no run branch")?;
    remove(
        store,
        &cx.tools.git,
        &wt,
        &run_branch,
        cx.run.remote.as_deref(),
    )
}

fn archive_ignored_outputs(store: &mut Store, cx: &Ctx<'_>, wt: &WorktreeRow) -> Result<()> {
    let dir = Path::new(&wt.path);
    if !dir.exists() {
        return Ok(());
    }
    let mut copies = Vec::new();
    let mut not_kept = Vec::new();
    for file in ignored_outputs(&cx.tools.git, dir)? {
        match archive_output(store.conn(), cx, dir, &file)? {
            Some(copy) => copies.push((dir.join(file), copy)),
            None => not_kept.push(file),
        }
    }
    store.immediate(|tx| {
        for (original, copy) in &copies {
            record_output(tx, cx, original, copy)?;
        }
        tell_not_kept(tx, cx, &not_kept)
    })
}

fn ignored_outputs(git: &Git, dir: &Path) -> Result<Vec<String>> {
    let in_a_build_cache = |file: &String| file.split('/').any(|part| BUILD_CACHES.contains(&part));
    let mut files = git.ignored_files_under(dir, OUTPUT_FOLDER)?;
    files.retain(|file| !in_a_build_cache(file));
    Ok(files)
}

fn archive_output(
    conn: &Connection,
    cx: &Ctx<'_>,
    dir: &Path,
    file: &str,
) -> Result<Option<Evidence>> {
    let source = dir.join(file);
    if std::fs::symlink_metadata(&source).is_ok_and(|m| !m.is_file()) {
        return Ok(None);
    }
    let root = &cx.tools.evidence_root;
    let archived = match copy_of_this_file(conn, cx, &source)? {
        Some(copy) => evidence::archive_file(root, &copy, &source),
        None => archive_beside(root, cx.task, Path::new(file), &source),
    };
    match archived {
        Ok(copy) => Ok(Some(copy)),
        Err(EvidenceError::TooLarge { .. }) => Ok(None),
        Err(e) => Err(e)
            .with_context(|| format!("the worktree stays: archiving {} failed", source.display())),
    }
}

fn copy_of_this_file(conn: &Connection, cx: &Ctx<'_>, source: &Path) -> Result<Option<PathBuf>> {
    let recorded: Option<String> = optional(conn.query_row(
        "SELECT evidence_path FROM run_files
         WHERE task_id = ?1 AND worker_id = ?2 AND original_path = ?3 AND evidence_path IS NOT NULL
         ORDER BY rowid DESC LIMIT 1",
        params![
            cx.task.task_id,
            cx.worker.worker_id,
            source.to_string_lossy()
        ],
        |r| r.get(0),
    ))?;
    let copy = recorded.map(PathBuf::from);
    let inside = copy.and_then(|p| Some(p.strip_prefix(&cx.tools.evidence_root).ok()?.into()));
    Ok(inside)
}

fn record_output(conn: &Connection, cx: &Ctx<'_>, original: &Path, copy: &Evidence) -> Result<()> {
    conn.execute(
        "DELETE FROM run_files WHERE task_id = ?1 AND evidence_path = ?2",
        params![cx.task.task_id, copy.path.to_string_lossy()],
    )?;
    let is_report = original.extension().is_some_and(|e| e == "md");
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &cx.run.run_id,
            task_id: Some(&cx.task.task_id),
            worker_id: Some(&cx.worker.worker_id),
            kind: if is_report {
                RunFileKind::Report
            } else {
                RunFileKind::Other
            },
            original_path: original,
            evidence_path: Some(&copy.path),
            sha256: &copy.sha256,
        },
    )?;
    Ok(())
}

fn tell_not_kept(conn: &Connection, cx: &Ctx<'_>, files: &[String]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let text = format!(
        "Cleanup keeps no copy of {}: it archives only regular files of at most {} MiB.",
        files.join(", "),
        evidence::MAX_EVIDENCE_BYTES / (1024 * 1024)
    );
    util::event(conn, &about(cx), Actor::Horch, EventKind::Progress, &text)
}

fn cleanup_by_broker(cx: &Ctx<'_>, wt: &WorktreeRow, broker: &Broker) -> Result<Outcome> {
    let request = removal_request(&cx.tools.git, wt, cx.run.run_branch.as_deref())?;
    Ok(match broker.send(&request) {
        Ok(_) => Outcome::pass("removed", None, &format!("{} is gone", wt.path)),
        Err(e) => Outcome::fail("kept", None, &format!("the worktree stays: {e:#}")),
    })
}

fn removal_request(git: &Git, wt: &WorktreeRow, run_branch: Option<&str>) -> Result<Request> {
    let dir = Path::new(&wt.path);
    let name = dir.file_name().and_then(|n| n.to_str());
    let is_droppable = !dir.exists() || has_nothing_to_land(git, wt, run_branch)?;
    if wt.group_name.is_some() || is_landed(wt) || !is_droppable {
        return Ok(Request::WorktreeRemove {});
    }
    Ok(Request::WorktreeDrop {
        name: name.context("the worktree has no folder name")?.to_string(),
        reason: "no commits".into(),
        keep_branch: false,
    })
}

fn retry_one(store: &Store, git: &Git, wt: WorktreeRow) -> Result<Option<(String, Outcome)>> {
    let Some(task) = &wt.task_id else {
        return Ok(None);
    };
    let t = crate::taskledger::tasks::get(store.conn(), task)?;
    let run = crate::taskledger::runs::get(store.conn(), &t.run_id)?;
    let Some(rb) = run.run_branch.as_deref() else {
        return Ok(None);
    };
    let o = remove(store, git, &wt, rb, run.remote.as_deref())?;
    Ok(Some((wt.path, o)))
}

pub fn retry_cleanup(store: &mut Store, git: &Git) -> Result<Vec<(String, Outcome)>> {
    retry_cleanup_at(store, git, clock::now())
}

fn retry_cleanup_at(
    store: &Store,
    git: &Git,
    now: DateTime<Utc>,
) -> Result<Vec<(String, Outcome)>> {
    let mut out = Vec::new();
    for wt in super::worktrees_with(store.conn(), WorktreeStatus::CleanupFailed)? {
        if starts_a_retry(&wt.worktree_id, now) {
            out.extend(retry_one(store, git, wt)?);
        }
    }
    Ok(out)
}

fn starts_a_retry(worktree_id: &str, now: DateTime<Utc>) -> bool {
    let mut last_retries = LAST_RETRIES.lock().unwrap_or_else(PoisonError::into_inner);
    let retried_recently = last_retries
        .get(worktree_id)
        .is_some_and(|last| (0..RETRY_INTERVAL_S).contains(&(now - *last).num_seconds()));
    if !retried_recently {
        last_retries.insert(worktree_id.to_string(), now);
    }
    !retried_recently
}

#[cfg(all(test, unix))]
mod tests;
