use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::contention::git_history::{
    scan_project_window, FileGitChurn, GitWindowResult,
};
use horch_core::taskledger::contention::god_files::{GitSignal, GitSourceStatus};
use horch_core::taskledger::contention::ledger_history::LandedWorktree;
use serde_json::{json, Value};

const GONE: &str = "00000000000000000000000000000000deadbeef";

struct Repo {
    dir: tempfile::TempDir,
    root: PathBuf,
}

pub(super) fn git_available() -> bool {
    let found = Command::new("git").arg("--version").output().is_ok();
    if !found {
        assert!(
            std::env::var_os("HORCH_REQUIRE_GIT").is_none_or(|v| v != "1"),
            "HORCH_REQUIRE_GIT=1 is set but git is not on PATH"
        );
    }
    found
}

pub(super) fn without_git_env(cmd: &mut Command) {
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
}

fn repo() -> Option<Repo> {
    if !git_available() {
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    let repo = Repo {
        root: root.canonicalize().unwrap(),
        dir,
    };
    repo.git(&["init", "-q"]);
    Some(repo)
}

impl Repo {
    fn git(&self, args: &[&str]) -> String {
        let mut cmd = Command::new("git");
        without_git_env(&mut cmd);
        let out = cmd
            .current_dir(&self.root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn write(&self, file: &str, content: impl AsRef<[u8]>) {
        let path = self.root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn commit(&self) -> String {
        self.git(&["add", "--all"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "change"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn commit_file(&self, file: &str, content: impl AsRef<[u8]>) -> String {
        self.write(file, content);
        self.commit()
    }

    fn state_root(&self) -> PathBuf {
        self.dir.path().join("state")
    }

    fn scan(&self, landed: &[LandedWorktree]) -> GitWindowResult {
        scan_project_window(&self.root, None, landed).unwrap()
    }
}

fn numbered(from: usize, to: usize) -> String {
    (from..=to).map(|n| format!("line {n}\n")).collect()
}

fn landing(run: &str, task: &str, base: Option<&str>, commit: &str, seq: i64) -> LandedWorktree {
    LandedWorktree {
        run_id: run.into(),
        task_id: task.into(),
        base_commit: base.map(String::from),
        landed_commit: commit.into(),
        landed_at: format!("2026-12-01T10:{:02}:00Z", seq % 60),
        seq,
    }
}

fn two_landed_runs(repo: &Repo) -> Vec<LandedWorktree> {
    repo.write("src/hot.rs", numbered(1, 10));
    repo.write("src/old.rs", numbered(1, 20));
    let start = repo.commit();

    repo.commit_file("src/hot.rs", numbered(1, 14));
    let split = repo.commit_file("src/split.rs", numbered(1, 4));
    repo.write("logo.bin", [0_u8, 1, 2]);
    let trimmed = repo.commit_file("src/hot.rs", numbered(3, 17));

    let by_operator = repo.commit_file("src/hot.rs", numbered(3, 117));

    repo.git(&["mv", "src/old.rs", "src/new name.rs"]);
    let renamed = repo.commit_file("src/new name.rs", numbered(1, 21));
    std::fs::remove_file(repo.root.join("src/split.rs")).unwrap();
    let removed = repo.commit_file("src/hot.rs", numbered(3, 118));

    vec![
        landing("r1", "t1", Some(&start), &split, 1),
        landing("r1", "t2", Some(&start), &trimmed, 2),
        landing("r2", "t3", Some(&by_operator), &renamed, 3),
        landing("r2", "t4", Some(&by_operator), &removed, 4),
    ]
}

fn changed(result: &GitWindowResult, run: &str, task: &str) -> Vec<(String, u64, u64)> {
    result.runs[run].changed_by_task[task]
        .iter()
        .map(
            |(
                file,
                FileGitChurn {
                    lines_added,
                    lines_deleted,
                },
            )| { (file.clone(), *lines_added, *lines_deleted) },
        )
        .collect()
}

fn row(file: &str, added: u64, deleted: u64) -> (String, u64, u64) {
    (file.to_string(), added, deleted)
}

#[test]
fn each_landed_task_owns_the_changes_of_its_own_commits() {
    let Some(repo) = repo() else { return };
    let landed = two_landed_runs(&repo);

    let result = repo.scan(&landed);

    assert_eq!(result.status, GitSourceStatus::Available);
    assert_eq!(
        changed(&result, "r1", "t1"),
        [row("src/hot.rs", 4, 0), row("src/split.rs", 4, 0)]
    );
    assert_eq!(
        changed(&result, "r1", "t2"),
        [row("logo.bin", 0, 0), row("src/hot.rs", 3, 2)]
    );
    assert_eq!(changed(&result, "r2", "t3"), [row("src/new name.rs", 1, 0)]);
    assert_eq!(
        changed(&result, "r2", "t4"),
        [row("src/hot.rs", 1, 0), row("src/split.rs", 0, 4)]
    );
}

#[test]
fn a_direct_commit_on_the_run_branch_between_2_landings_belongs_to_no_task() {
    let Some(repo) = repo() else { return };
    let start = repo.commit_file("src/hot.rs", numbered(1, 10));
    let first = repo.commit_file("src/hot.rs", numbered(1, 14));
    repo.write("src/direct.rs", numbered(1, 7));
    let direct = repo.commit_file("src/hot.rs", numbered(1, 114));
    let second = repo.commit_file("src/hot.rs", numbered(3, 117));

    let result = repo.scan(&[
        landing("r1", "t1", Some(&start), &first, 1),
        landing("r1", "t2", Some(&direct), &second, 2),
    ]);

    assert_eq!(changed(&result, "r1", "t1"), [row("src/hot.rs", 4, 0)]);
    assert_eq!(changed(&result, "r1", "t2"), [row("src/hot.rs", 3, 2)]);
    let files: Vec<&str> = result.files.keys().map(String::as_str).collect();
    assert_eq!(files, ["src/hot.rs"]);
}

#[test]
fn file_signals_add_up_the_runs_and_read_the_file_as_it_is_now() {
    let Some(repo) = repo() else { return };
    let landed = two_landed_runs(&repo);

    let files = repo.scan(&landed).files;

    let hot = GitSignal {
        git_task_branches: 3,
        git_runs: 2,
        lines_added: 8,
        lines_deleted: 2,
        git_net_growth_lines: 6,
        exists_at_head: true,
        current_lines: Some(116),
    };
    let split = GitSignal {
        git_task_branches: 2,
        git_runs: 2,
        lines_added: 4,
        lines_deleted: 4,
        git_net_growth_lines: 0,
        exists_at_head: false,
        current_lines: None,
    };
    assert_eq!(files["src/hot.rs"], hot);
    assert_eq!(files["src/split.rs"], split);
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["logo.bin", "src/hot.rs", "src/new name.rs", "src/split.rs"]
    );
}

#[test]
fn a_landing_without_a_reachable_base_starts_at_its_own_commit() {
    let Some(repo) = repo() else { return };
    let root_commit = repo.commit_file("a.rs", numbered(1, 3));
    let next = repo.commit_file("b.rs", numbered(1, 2));

    let result = repo.scan(&[
        landing("from-root", "t1", None, &root_commit, 1),
        landing("base-gone", "t2", Some(GONE), &next, 2),
    ]);

    assert_eq!(result.status, GitSourceStatus::Available);
    assert_eq!(changed(&result, "from-root", "t1"), [row("a.rs", 3, 0)]);
    assert_eq!(changed(&result, "base-gone", "t2"), [row("b.rs", 2, 0)]);
}

#[test]
fn a_folder_outside_git_reports_no_repository_and_no_files() {
    let dir = tempfile::tempdir().unwrap();

    let result =
        scan_project_window(dir.path(), None, &[landing("r1", "t1", None, GONE, 1)]).unwrap();

    assert_eq!(result, GitWindowResult::default());
    assert_eq!(result.status, GitSourceStatus::NotAGitRepo);
}

#[test]
fn a_run_whose_commits_are_gone_leaves_the_other_run_intact() {
    let Some(repo) = repo() else { return };
    let mut landed = two_landed_runs(&repo);
    landed.push(landing("r3", "t5", None, GONE, 5));

    let result = repo.scan(&landed);

    assert_eq!(
        result.status,
        GitSourceStatus::Partial {
            missing_runs: 1,
            missing_commits: 1,
            timed_out_runs: 0,
        }
    );
    assert_eq!(result.files["src/hot.rs"].git_task_branches, 3);
    assert!(!result.runs.contains_key("r3"));
}

#[test]
fn a_run_with_1_pruned_commit_stays_partial_when_its_stats_come_from_the_cache() {
    let Some(repo) = repo() else { return };
    let mut landed = two_landed_runs(&repo);
    landed.push(landing("r2", "t5", None, GONE, 5));
    let partial = GitSourceStatus::Partial {
        missing_runs: 0,
        missing_commits: 1,
        timed_out_runs: 0,
    };

    let first = repo.scan(&landed);
    let second = repo.scan(&landed);

    assert_eq!(first.status, partial);
    assert_eq!(changed(&first, "r2", "t3"), [row("src/new name.rs", 1, 0)]);
    assert_eq!(second, first);
}

#[test]
fn a_window_whose_commits_are_all_gone_says_so() {
    let Some(repo) = repo() else { return };
    repo.commit_file("a.rs", "x\n");

    let result = repo.scan(&[
        landing("r1", "t1", Some(GONE), GONE, 1),
        landing("r2", "t2", None, GONE, 2),
    ]);

    assert_eq!(result.status, GitSourceStatus::AllCommitsMissing);
    assert_eq!(result.files, BTreeMap::new());
}

#[test]
fn the_disk_cache_keeps_the_newest_50_runs() {
    let Some(repo) = repo() else { return };
    let tip = repo.commit_file("a.rs", "x\n");
    let landed: Vec<LandedWorktree> = (0..51)
        .map(|n| landing(&format!("r{n:02}"), "t", None, &tip, n))
        .collect();

    scan_project_window(&repo.root, Some(&repo.state_root()), &landed).unwrap();

    let folder = repo.state_root().join("cache/god-file-git");
    let files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(!text.contains("\"r00\""), "the oldest run is dropped");
    for n in 1..51 {
        assert!(text.contains(&format!("\"r{n:02}\"")), "r{n:02} is kept");
    }
}

#[cfg(unix)]
mod counted_git {
    use super::*;
    use crate::warm::write_warmed;

    struct Scans {
        logs: usize,
        results: Vec<Value>,
    }

    fn real_git() -> PathBuf {
        std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join("git"))
            .find(|bin| bin.is_file())
            .unwrap()
    }

    fn git_that(repo: &Repo, on_log: &str) -> PathBuf {
        let bin = repo.dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = format!(
            "#!/bin/sh\ncase \" $* \" in *' log '*) echo log >> '{}'; {on_log} ;; esac\nexec '{}' \"$@\"\n",
            repo.dir.path().join("logs").display(),
            real_git().display()
        );
        let warmed = write_warmed(&bin.join("git"), &script, &["--version"]);
        assert!(warmed.status.success());
        bin
    }

    fn scan_in_a_new_process(
        repo: &Repo,
        bin: &Path,
        state_root: Option<&Path>,
        landed: &[LandedWorktree],
        times: usize,
    ) -> Scans {
        let logs = repo.dir.path().join("logs");
        std::fs::write(&logs, "").unwrap();
        let request = repo.dir.path().join("request.json");
        let body = json!({
            "root": repo.root, "state_root": state_root, "landed": landed, "times": times,
        });
        std::fs::write(&request, body.to_string()).unwrap();
        let mut path = vec![bin.to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));

        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "parallel_map::git_history::counted_git::scan_as_requested",
                "--ignored",
            ])
            .env("HORCH_TEST_SCAN_REQUEST", &request)
            .env("PATH", std::env::join_paths(path).unwrap())
            .output()
            .unwrap();

        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let answer = std::fs::read(request.with_extension("answer")).unwrap();
        Scans {
            logs: std::fs::read_to_string(logs).unwrap().lines().count(),
            results: serde_json::from_slice(&answer).unwrap(),
        }
    }

    fn requested_landing(row: &Value) -> LandedWorktree {
        let text = |key: &str| row[key].as_str().unwrap();
        LandedWorktree {
            landed_at: text("landed_at").into(),
            ..landing(
                text("run_id"),
                text("task_id"),
                row["base_commit"].as_str(),
                text("landed_commit"),
                row["seq"].as_i64().unwrap(),
            )
        }
    }

    #[test]
    #[ignore = "run by the tests of this module, with a counting git first on PATH"]
    fn scan_as_requested() {
        let path = PathBuf::from(std::env::var_os("HORCH_TEST_SCAN_REQUEST").unwrap());
        let request: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let landed: Vec<LandedWorktree> = request["landed"]
            .as_array()
            .unwrap()
            .iter()
            .map(requested_landing)
            .collect();
        let root = Path::new(request["root"].as_str().unwrap());
        let state_root = request["state_root"].as_str().map(Path::new);
        let results: Vec<GitWindowResult> = (0..request["times"].as_u64().unwrap())
            .map(|_| scan_project_window(root, state_root, &landed).unwrap())
            .collect();
        let answer = serde_json::to_vec(&results).unwrap();
        std::fs::write(path.with_extension("answer"), answer).unwrap();
    }

    #[test]
    fn a_new_process_reads_closed_runs_from_disk_without_a_git_log() {
        let Some(repo) = repo() else { return };
        let landed = two_landed_runs(&repo);
        let bin = git_that(&repo, ":");
        let state = repo.state_root();

        let first = scan_in_a_new_process(&repo, &bin, Some(&state), &landed, 1);
        let second = scan_in_a_new_process(&repo, &bin, Some(&state), &landed, 1);

        assert_eq!(first.logs, 2, "1 pass for each run");
        assert_eq!(second.logs, 0);
        assert_eq!(second.results, first.results);
        assert_eq!(first.results[0]["files"]["src/hot.rs"]["lines_added"], 8);
    }

    #[test]
    fn a_new_landing_rescans_only_its_own_run() {
        let Some(repo) = repo() else { return };
        let mut landed = two_landed_runs(&repo);
        let bin = git_that(&repo, ":");
        let state = repo.state_root();
        scan_in_a_new_process(&repo, &bin, Some(&state), &landed, 1);
        let base = landed[3].landed_commit.clone();
        let tip = repo.commit_file("late.rs", numbered(1, 6));
        landed.push(landing("r2", "t5", Some(&base), &tip, 5));

        let after = scan_in_a_new_process(&repo, &bin, Some(&state), &landed, 1);

        assert_eq!(after.logs, 1);
        assert_eq!(after.results[0]["files"]["late.rs"]["lines_added"], 6);
    }

    #[test]
    fn a_process_without_a_state_root_scans_each_run_once() {
        let Some(repo) = repo() else { return };
        let landed = two_landed_runs(&repo);
        let bin = git_that(&repo, ":");

        let scans = scan_in_a_new_process(&repo, &bin, None, &landed, 2);

        assert_eq!(scans.logs, 2);
        assert_eq!(scans.results[1], scans.results[0]);
    }

    #[test]
    fn a_git_log_that_hangs_is_reported_and_not_cached() {
        let Some(repo) = repo() else { return };
        let landed = two_landed_runs(&repo);
        let state = repo.state_root();
        let hung = git_that(&repo, "exec sleep 60");
        let timed_out = scan_in_a_new_process(&repo, &hung, Some(&state), &landed[..2], 1);
        let working = git_that(&repo, ":");

        let retried = scan_in_a_new_process(&repo, &working, Some(&state), &landed[..2], 1);

        assert_eq!(
            timed_out.results[0]["status"],
            json!({"status": "partial", "missing_runs": 0, "missing_commits": 0, "timed_out_runs": 1})
        );
        assert_eq!(retried.logs, 1);
        assert_eq!(retried.results[0]["status"]["status"], "available");
    }
}
