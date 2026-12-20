use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};

use super::types::{Fact, RunSnapshot, WorktreeRow};
use crate::clock;
use crate::runtime::process::{scrub_child_env, wait_until};

const GIT_LIMIT: Duration = Duration::from_secs(2);
const GIT_POLL: Duration = Duration::from_millis(10);
const CACHE_ENTRIES: usize = 64;
const COMMIT_MARK: char = '\u{1e}';

type FilesByTask = BTreeMap<String, Vec<String>>;
type CacheKey = (String, String);

static CACHE: Mutex<BTreeMap<CacheKey, Arc<FilesByTask>>> = Mutex::new(BTreeMap::new());

pub(super) fn changed_files(snapshot: &RunSnapshot, task_id: &str) -> Fact<Vec<String>> {
    let landed = latest_landings(snapshot);
    let Some(landing) = landed.get(task_id) else {
        return Fact::not_recorded("the task has not landed");
    };
    match files_by_task(snapshot, &landed) {
        Ok(by_task) => match by_task.get(task_id) {
            Some(files) => Fact::recorded(files.clone()),
            None => Fact::not_recorded(
                GitMiss::NotOnBranch {
                    commit: landing.landed_commit.clone().unwrap_or_default(),
                    branch: snapshot.run.run_branch.clone().unwrap_or_default(),
                }
                .to_string(),
            ),
        },
        Err(miss) => Fact::not_recorded(miss.to_string()),
    }
}

#[derive(Debug)]
enum GitMiss {
    NoRunBranch,
    Spawn(std::io::Error),
    TimedOut { branch: String },
    Failed { branch: String },
    NotOnBranch { commit: String, branch: String },
}

impl fmt::Display for GitMiss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitMiss::NoRunBranch => write!(f, "the run has no run branch"),
            GitMiss::Spawn(err) => write!(f, "git cannot run in the project root: {err}"),
            GitMiss::TimedOut { branch } => write!(
                f,
                "git log of run branch `{branch}` took more than {} s",
                GIT_LIMIT.as_secs()
            ),
            GitMiss::Failed { branch } => write!(
                f,
                "git cannot read run branch `{branch}` in the project repository"
            ),
            GitMiss::NotOnBranch { commit, branch } => write!(
                f,
                "landed commit `{commit}` is not on run branch `{branch}`"
            ),
        }
    }
}

fn latest_landings(snapshot: &RunSnapshot) -> BTreeMap<&str, &WorktreeRow> {
    let mut latest: BTreeMap<&str, &WorktreeRow> = BTreeMap::new();
    for worktree in snapshot
        .worktrees
        .iter()
        .filter(|w| w.landed_commit.is_some())
    {
        let Some(task) = worktree.task_id.as_deref() else {
            continue;
        };
        let newer = latest
            .get(task)
            .is_none_or(|kept| landing_order(worktree) > landing_order(kept));
        if newer {
            latest.insert(task, worktree);
        }
    }
    latest
}

fn landing_order(worktree: &WorktreeRow) -> (Option<DateTime<Utc>>, &str) {
    (worktree.landed_at, worktree.worktree_id.as_str())
}

fn files_by_task(
    snapshot: &RunSnapshot,
    landed: &BTreeMap<&str, &WorktreeRow>,
) -> Result<Arc<FilesByTask>, GitMiss> {
    let run = &snapshot.run;
    let branch = run.run_branch.as_deref().ok_or(GitMiss::NoRunBranch)?;
    let mut by_order: Vec<(&str, &WorktreeRow)> =
        landed.iter().map(|(task, w)| (*task, *w)).collect();
    by_order.sort_by_key(|(task, w)| (landing_order(w), *task));
    let tip = by_order
        .last()
        .and_then(|(_, w)| w.landed_commit.clone())
        .unwrap_or_default();
    let key = (run.run_id.clone(), tip);
    if let Some(hit) = cache().get(&key) {
        return Ok(Arc::clone(hit));
    }
    let log = git_log(Path::new(&run.project_root), branch, run.started_at)?;
    let mut owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (task, worktree) in &by_order {
        if let Some(commit) = worktree.landed_commit.as_deref() {
            owners.entry(commit).or_default().push(task);
        }
    }
    let found = Arc::new(attribute(&log, &owners));
    let mut cache = cache();
    if cache.len() >= CACHE_ENTRIES {
        cache.pop_first();
    }
    cache.insert(key, Arc::clone(&found));
    Ok(found)
}

fn cache() -> std::sync::MutexGuard<'static, BTreeMap<CacheKey, Arc<FilesByTask>>> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn git_log(root: &Path, branch: &str, since: DateTime<Utc>) -> Result<String, GitMiss> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["--no-optional-locks", "-c", "core.quotePath=false", "log"])
        .args(["--no-merges", "--name-only", "--format=%x1e%H"])
        .arg(format!("--since={}", clock::stamp(since)))
        .arg(format!("refs/heads/{branch}"))
        .arg("--")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    scrub_child_env(&mut cmd);
    let mut child = cmd.spawn().map_err(GitMiss::Spawn)?;
    let mut stdout = child.stdout.take().ok_or(GitMiss::Failed {
        branch: branch.to_string(),
    })?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        stdout.read_to_string(&mut out).map(|_| out)
    });
    let finished = wait_until(&mut child, Instant::now() + GIT_LIMIT, GIT_POLL);
    if !matches!(finished, Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    let failed = || GitMiss::Failed {
        branch: branch.to_string(),
    };
    match finished {
        Ok(Some(status)) if status.success() => {
            reader.join().map_err(|_| failed())?.map_err(|_| failed())
        }
        Ok(None) => Err(GitMiss::TimedOut {
            branch: branch.to_string(),
        }),
        Ok(Some(_)) | Err(_) => Err(failed()),
    }
}

fn attribute(log: &str, owners: &BTreeMap<&str, Vec<&str>>) -> FilesByTask {
    let mut by_task: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut owner: Option<&str> = None;
    for entry in log.split(COMMIT_MARK) {
        let mut lines = entry.lines().map(str::trim).filter(|l| !l.is_empty());
        let Some(commit) = lines.next() else {
            continue;
        };
        if let Some(tasks) = owners.get(commit) {
            for task in tasks {
                by_task.entry(task.to_string()).or_default();
            }
            owner = tasks.first().copied();
        }
        if let Some(task) = owner {
            by_task
                .entry(task.to_string())
                .or_default()
                .extend(lines.map(String::from));
        }
    }
    by_task
        .into_iter()
        .map(|(task, files)| (task, files.into_iter().collect()))
        .collect()
}
