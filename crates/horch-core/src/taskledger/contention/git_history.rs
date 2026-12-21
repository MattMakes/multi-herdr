use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use super::god_files::{GitSignal, GitSourceStatus};
use super::ledger_history::{LandedWorktree, LedgerWindowStats};
use crate::digest::sha256_bytes;
use crate::fsx;
use crate::runtime::process::{scrub_child_env, wait_until};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileGitChurn {
    pub lines_added: u64,
    pub lines_deleted: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunGitStats {
    pub changed_by_task: BTreeMap<String, BTreeMap<String, FileGitChurn>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GitWindowResult {
    pub status: GitSourceStatus,
    pub runs: BTreeMap<String, RunGitStats>,
    pub files: BTreeMap<String, GitSignal>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GodFileHistory {
    pub ledger: LedgerWindowStats,
    pub git: GitWindowResult,
}

pub fn scan_project_window(
    repo_root: &Path,
    state_root: Option<&Path>,
    landed: &[LandedWorktree],
) -> Result<GitWindowResult> {
    if !is_git_repo(repo_root) {
        return Ok(GitWindowResult::default());
    }
    let runs = runs_in_landing_order(landed);
    let cache_file = state_root.map(|state| cache_file(state, repo_root));
    let stored = cache_file.as_deref().map(load_cache).unwrap_or_default();

    let mut scanned = Vec::new();
    let mut unscanned = Vec::new();
    for run in &runs {
        match recall(repo_root, run).or_else(|| stored.iter().find(|s| s.covers(run)).cloned()) {
            Some(hit) => scanned.push(hit),
            None => unscanned.push(run),
        }
    }
    let gaps = scan_runs(repo_root, &unscanned, &mut scanned)?;

    if let Some(file) = cache_file {
        store_new_runs(&file, &scanned, stored);
    }
    Ok(window_result(repo_root, scanned, gaps))
}

const LOG_LIMIT: Duration = Duration::from_secs(2);
const LOOKUP_LIMIT: Duration = Duration::from_secs(10);
const GIT_POLL: Duration = Duration::from_millis(10);
const MEMORY_RUNS: usize = 64;
const STORED_RUNS: usize = 50;
const CACHE_VERSION: u32 = 1;
const COMMIT_PREFIX: &str = "COMMIT ";

struct RunLandings<'a> {
    run_id: &'a str,
    landings: Vec<&'a LandedWorktree>,
    latest: &'a LandedWorktree,
}

fn runs_in_landing_order(landed: &[LandedWorktree]) -> Vec<RunLandings<'_>> {
    let mut ordered: Vec<&LandedWorktree> = landed.iter().collect();
    ordered.sort_by_key(|l| (l.landed_at.as_str(), l.seq));
    let mut by_run: BTreeMap<&str, RunLandings> = BTreeMap::new();
    for landing in ordered {
        let run = by_run.entry(&landing.run_id).or_insert(RunLandings {
            run_id: &landing.run_id,
            landings: Vec::new(),
            latest: landing,
        });
        run.landings.push(landing);
        run.latest = landing;
    }
    by_run.into_values().collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ScannedRun {
    run_id: String,
    latest_landed_commit: String,
    latest_landed_at: String,
    landings: usize,
    missing_commits: usize,
    stats: RunGitStats,
}

impl ScannedRun {
    fn covers(&self, run: &RunLandings) -> bool {
        self.run_id == run.run_id
            && self.latest_landed_commit == run.latest.landed_commit
            && self.landings == run.landings.len()
    }
}

#[derive(Default)]
struct Gaps {
    missing_runs: usize,
    missing_commits: usize,
    timed_out_runs: usize,
}

fn scan_runs(
    repo_root: &Path,
    runs: &[&RunLandings],
    scanned: &mut Vec<ScannedRun>,
) -> Result<Gaps> {
    let mut gaps = Gaps::default();
    if runs.is_empty() {
        return Ok(gaps);
    }
    let commits = ReachableCommits::look_up(repo_root, runs)?;
    for run in runs {
        let missing_commits = commits.missing_landings(run);
        match scan_run(repo_root, run, &commits) {
            RunScan::Read(stats) => {
                let run = ScannedRun {
                    run_id: run.run_id.to_string(),
                    latest_landed_commit: run.latest.landed_commit.clone(),
                    latest_landed_at: run.latest.landed_at.clone(),
                    landings: run.landings.len(),
                    missing_commits,
                    stats,
                };
                remember(repo_root, &run);
                scanned.push(run);
            }
            RunScan::Missing => {
                gaps.missing_runs += 1;
                gaps.missing_commits += missing_commits;
            }
            RunScan::TimedOut => {
                gaps.timed_out_runs += 1;
                gaps.missing_commits += missing_commits;
            }
        }
    }
    Ok(gaps)
}

struct ReachableCommits(BTreeMap<String, String>);

impl ReachableCommits {
    fn look_up(repo_root: &Path, runs: &[&RunLandings]) -> Result<Self> {
        let names: BTreeSet<String> = runs
            .iter()
            .flat_map(|run| &run.landings)
            .flat_map(|l| {
                let landed = [l.landed_commit.clone(), parent_of(&l.landed_commit)];
                landed.into_iter().chain(l.base_commit.clone())
            })
            .collect();
        let input: String = names.iter().map(|name| format!("{name}\n")).collect();
        let args = ["cat-file", "--batch-check=%(objectname) %(objecttype)"];
        let GitRun::Output(output) = run_git(repo_root, &args, &input, LOOKUP_LIMIT) else {
            bail!(
                "git cat-file cannot look up the landed commits in {}",
                repo_root.display()
            );
        };
        let found = names
            .into_iter()
            .zip(String::from_utf8_lossy(&output).lines())
            .filter_map(|(name, line)| {
                let commit = line.strip_suffix(" commit")?;
                Some((name, commit.to_string()))
            })
            .collect();
        Ok(Self(found))
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    fn missing_landings(&self, run: &RunLandings) -> usize {
        run.landings
            .iter()
            .map(|l| l.landed_commit.as_str())
            .filter(|commit| self.get(commit).is_none())
            .collect::<BTreeSet<_>>()
            .len()
    }
}

fn parent_of(commit: &str) -> String {
    format!("{commit}~1")
}

enum RunScan {
    Read(RunGitStats),
    Missing,
    TimedOut,
}

fn scan_run(repo_root: &Path, run: &RunLandings, commits: &ReachableCommits) -> RunScan {
    let Some(range) = commit_range(run, commits) else {
        return RunScan::Missing;
    };
    let args = [
        "log",
        "--first-parent",
        "--no-merges",
        "--numstat",
        "-M",
        "-z",
        &format!("--format={COMMIT_PREFIX}%H"),
        &range,
        "--",
    ];
    match run_git(repo_root, &args, "", LOG_LIMIT) {
        GitRun::Output(log) => RunScan::Read(attribute(
            &parse_log(&String::from_utf8_lossy(&log)),
            run,
            commits,
        )),
        GitRun::Failed => RunScan::Missing,
        GitRun::TimedOut => RunScan::TimedOut,
    }
}

fn commit_range(run: &RunLandings, commits: &ReachableCommits) -> Option<String> {
    let is_reachable = |l: &&&LandedWorktree| commits.get(&l.landed_commit).is_some();
    let oldest = run.landings.iter().find(is_reachable)?;
    let newest = run.landings.iter().rev().find(is_reachable)?;
    let tip = commits.get(&newest.landed_commit)?;
    let base = oldest
        .base_commit
        .as_deref()
        .and_then(|base| commits.get(base))
        .or_else(|| commits.get(&parent_of(&oldest.landed_commit)));
    Some(base.map_or_else(|| tip.to_string(), |base| format!("{base}..{tip}")))
}

struct LoggedCommit {
    name: String,
    files: Vec<(String, FileGitChurn)>,
}

fn parse_log(log: &str) -> Vec<LoggedCommit> {
    let mut commits: Vec<LoggedCommit> = Vec::new();
    let mut fields = log.split('\0').map(|f| f.trim_start_matches('\n'));
    while let Some(field) = fields.next() {
        if let Some(name) = field.strip_prefix(COMMIT_PREFIX) {
            commits.push(LoggedCommit {
                name: name.to_string(),
                files: Vec::new(),
            });
            continue;
        }
        let mut columns = field.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) =
            (columns.next(), columns.next(), columns.next())
        else {
            continue;
        };
        let path = match path {
            "" => fields.nth(1).unwrap_or_default(),
            unrenamed => unrenamed,
        };
        if let Some(commit) = commits.last_mut() {
            commit.files.push((
                path.to_string(),
                FileGitChurn {
                    lines_added: text_lines(added),
                    lines_deleted: text_lines(deleted),
                },
            ));
        }
    }
    commits
}

fn text_lines(column: &str) -> u64 {
    match column {
        "-" => 0,
        count => count.parse().unwrap_or_default(),
    }
}

fn attribute(
    newest_first: &[LoggedCommit],
    run: &RunLandings,
    commits: &ReachableCommits,
) -> RunGitStats {
    let log: Vec<&LoggedCommit> = newest_first.iter().rev().collect();
    let positions: BTreeMap<&str, usize> = log
        .iter()
        .enumerate()
        .map(|(at, commit)| (commit.name.as_str(), at))
        .collect();
    let position = |name: &str| positions.get(commits.get(name)?).copied();
    let mut landings: Vec<(usize, &LandedWorktree)> = run
        .landings
        .iter()
        .filter_map(|l| Some((position(&l.landed_commit)?, *l)))
        .collect();
    landings.sort_by_key(|(end, _)| *end);

    let mut stats = RunGitStats::default();
    let mut unclaimed = 0;
    for (end, landing) in landings {
        let after_base = landing
            .base_commit
            .as_deref()
            .and_then(position)
            .map_or(0, |base| base + 1);
        let changed = stats
            .changed_by_task
            .entry(landing.task_id.clone())
            .or_default();
        let own = log.get(unclaimed.max(after_base)..=end).unwrap_or_default();
        for (path, churn) in own.iter().flat_map(|commit| &commit.files) {
            let total = changed.entry(path.clone()).or_default();
            total.lines_added += churn.lines_added;
            total.lines_deleted += churn.lines_deleted;
        }
        unclaimed = end + 1;
    }
    stats
}

fn window_result(repo_root: &Path, scanned: Vec<ScannedRun>, gaps: Gaps) -> GitWindowResult {
    let status = source_status(&scanned, &gaps);
    let runs: BTreeMap<String, RunGitStats> =
        scanned.into_iter().map(|s| (s.run_id, s.stats)).collect();
    let files = file_signals(repo_root, &runs);
    GitWindowResult {
        status,
        runs,
        files,
    }
}

fn source_status(scanned: &[ScannedRun], gaps: &Gaps) -> GitSourceStatus {
    let missing_commits =
        gaps.missing_commits + scanned.iter().map(|s| s.missing_commits).sum::<usize>();
    if scanned.is_empty() && gaps.timed_out_runs == 0 && gaps.missing_runs > 0 {
        GitSourceStatus::AllCommitsMissing
    } else if gaps.missing_runs + missing_commits + gaps.timed_out_runs > 0 {
        GitSourceStatus::Partial {
            missing_runs: gaps.missing_runs,
            missing_commits,
            timed_out_runs: gaps.timed_out_runs,
        }
    } else {
        GitSourceStatus::Available
    }
}

fn file_signals(
    repo_root: &Path,
    runs: &BTreeMap<String, RunGitStats>,
) -> BTreeMap<String, GitSignal> {
    let mut files: BTreeMap<String, GitSignal> = BTreeMap::new();
    for run in runs.values() {
        let mut touched = BTreeSet::new();
        for (path, churn) in run.changed_by_task.values().flatten() {
            let signal = files.entry(path.clone()).or_default();
            signal.git_task_branches += 1;
            signal.git_runs += usize::from(touched.insert(path));
            signal.lines_added += churn.lines_added;
            signal.lines_deleted += churn.lines_deleted;
        }
    }
    for (path, signal) in &mut files {
        signal.git_net_growth_lines = signal.lines_added as i64 - signal.lines_deleted as i64;
        let file = repo_root.join(path);
        if let Ok(found) = file.symlink_metadata() {
            signal.exists_at_head = !found.is_dir();
            signal.current_lines = found.is_file().then(|| count_lines(&file)).flatten();
        }
    }
    files
}

fn count_lines(file: &Path) -> Option<u64> {
    let bytes = std::fs::read(file).ok()?;
    Some(bytes.split_inclusive(|b| *b == b'\n').count() as u64)
}

type MemoryKey = (PathBuf, String, String);

static MEMORY: Mutex<BTreeMap<MemoryKey, ScannedRun>> = Mutex::new(BTreeMap::new());

fn memory() -> MutexGuard<'static, BTreeMap<MemoryKey, ScannedRun>> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn memory_key(repo_root: &Path, run_id: &str, latest_landed_commit: &str) -> MemoryKey {
    (
        repo_root.to_path_buf(),
        run_id.to_string(),
        latest_landed_commit.to_string(),
    )
}

fn recall(repo_root: &Path, run: &RunLandings) -> Option<ScannedRun> {
    let key = memory_key(repo_root, run.run_id, &run.latest.landed_commit);
    memory().get(&key).filter(|s| s.covers(run)).cloned()
}

fn remember(repo_root: &Path, run: &ScannedRun) {
    let key = memory_key(repo_root, &run.run_id, &run.latest_landed_commit);
    let mut memory = memory();
    if memory.len() >= MEMORY_RUNS {
        memory.pop_first();
    }
    memory.insert(key, run.clone());
}

#[derive(Serialize, Deserialize)]
struct DiskCache {
    version: u32,
    runs: Vec<ScannedRun>,
}

fn cache_file(state_root: &Path, repo_root: &Path) -> PathBuf {
    let repo_hash = sha256_bytes(repo_root.as_os_str().as_encoded_bytes()).hex();
    state_root
        .join("cache/god-file-git")
        .join(format!("{repo_hash}.json"))
}

fn load_cache(file: &Path) -> Vec<ScannedRun> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<DiskCache>(&bytes).ok())
        .filter(|cache| cache.version == CACHE_VERSION)
        .map(|cache| cache.runs)
        .unwrap_or_default()
}

fn store_new_runs(file: &Path, scanned: &[ScannedRun], stored: Vec<ScannedRun>) {
    if scanned.iter().all(|run| stored.contains(run)) {
        return;
    }
    let scanned_ids: BTreeSet<&str> = scanned.iter().map(|s| s.run_id.as_str()).collect();
    let mut runs: Vec<ScannedRun> = stored
        .into_iter()
        .filter(|s| !scanned_ids.contains(s.run_id.as_str()))
        .chain(scanned.iter().cloned())
        .collect();
    runs.sort_by(|a, b| b.latest_landed_at.cmp(&a.latest_landed_at));
    runs.truncate(STORED_RUNS);
    let cache = DiskCache {
        version: CACHE_VERSION,
        runs,
    };
    if let (Some(folder), Ok(bytes)) = (file.parent(), serde_json::to_vec(&cache)) {
        let _ = fsx::ensure_private_dir(folder)
            .and_then(|()| fsx::write_atomic(file, &bytes, fsx::PRIVATE_FILE));
    }
}

fn is_git_repo(repo_root: &Path) -> bool {
    let found = run_git(repo_root, &["rev-parse", "--git-dir"], "", LOOKUP_LIMIT);
    !matches!(found, GitRun::Failed)
}

enum GitRun {
    Output(Vec<u8>),
    Failed,
    TimedOut,
}

fn run_git(repo_root: &Path, args: &[&str], input: &str, limit: Duration) -> GitRun {
    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root)
        .arg("--no-optional-locks")
        .args(args)
        .env("GIT_NO_LAZY_FETCH", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    scrub_child_env(&mut cmd);
    let Ok(mut child) = cmd.spawn() else {
        return GitRun::Failed;
    };
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let mut stdout = child.stdout.take().expect("stdout is piped");
    std::thread::scope(|scope| {
        scope.spawn(move || stdin.write_all(input.as_bytes()));
        let reader = scope.spawn(move || {
            let mut output = Vec::new();
            stdout.read_to_end(&mut output).map(|_| output)
        });
        let finished = wait_until(&mut child, Instant::now() + limit, GIT_POLL);
        if !matches!(finished, Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
        }
        match (finished, reader.join()) {
            (Ok(Some(status)), Ok(Ok(output))) if status.success() => GitRun::Output(output),
            (Ok(None), _) => GitRun::TimedOut,
            _ => GitRun::Failed,
        }
    })
}
