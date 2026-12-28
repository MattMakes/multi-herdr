#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::git::Git;
use horch_core::vcs::git::{GitCli, GitClient};
use horch_core::vcs::landing::Landing;

use crate::warm;

const FAKE_DIR: &str = "W3_VCS_FSX_FAKE_DIR";

fn fake_git(dir: &Path) -> PathBuf {
    let git = dir.join("git");
    let warm = warm::write_warmed(
        &git,
        "#!/bin/sh\nif [ \"$1\" = warm ]; then\n  exit 0\nfi\n\
         { printf 'ARGS %s\\n' \"$*\"; env; } > \"$(dirname \"$0\")/call-$$\"\n",
        &["warm"],
    );
    assert!(warm.status.success());
    git
}

fn record_calls(child: &str) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    fake_git(tmp.path());
    let decoy = tmp.path().join("decoy.git");
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", child, "--test-threads=1"])
        .env(FAKE_DIR, tmp.path())
        .env("GIT_DIR", &decoy)
        .env("GIT_WORK_TREE", tmp.path())
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.editor")
        .env("GIT_CONFIG_VALUE_0", "w3-decoy-editor")
        .env("GIT_TERMINAL_PROMPT", "1")
        .env("LC_ALL", "fr_FR.UTF-8")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{child}: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("call-")
        })
        .map(|call| std::fs::read_to_string(call).unwrap())
        .collect()
}

fn assert_each_call_has_the_runner_env(layer: &str, calls: &[String], command: &str) {
    let named = |call: &&String| call.lines().next().unwrap().ends_with(command);
    assert_eq!(calls.iter().filter(named).count(), 1, "{layer}: {calls:?}");
    for call in calls {
        assert_runner_env(layer, call);
    }
}

fn assert_runner_env(layer: &str, call: &str) {
    let lines: Vec<&str> = call.lines().collect();
    for set in ["GIT_TERMINAL_PROMPT=0", "LC_ALL=C", "GIT_CONFIG_NOSYSTEM=1"] {
        assert!(lines.contains(&set), "{layer}: no {set} in\n{call}");
    }
    for removed in [
        "GIT_DIR=",
        "GIT_WORK_TREE=",
        "GIT_CONFIG_COUNT=",
        "GIT_CONFIG_KEY_0=",
        "GIT_CONFIG_VALUE_0=",
    ] {
        assert!(
            !lines.iter().any(|l| l.starts_with(removed)),
            "{layer}: {removed} reached git in\n{call}"
        );
    }
    assert!(
        lines[0].contains("-c core.hooksPath=/dev/null"),
        "{layer}: hooks are not off: {}",
        lines[0]
    );
}

fn child_setup() -> (PathBuf, PathBuf) {
    let dir = PathBuf::from(std::env::var_os(FAKE_DIR).expect("run by the parent test"));
    let git = dir.join("git");
    (dir, git)
}

#[test]
fn task_ledger_git_gets_the_runner_env() {
    let calls = record_calls("w3_vcs_fsx_git_env::task_ledger_git_child");
    assert_each_call_has_the_runner_env("taskledger::git::Git", &calls, " status");
}

#[test]
#[ignore = "run by task_ledger_git_gets_the_runner_env"]
fn task_ledger_git_child() {
    let (dir, git) = child_setup();
    let out = Git::new(git).try_run(&dir, &["status"]).unwrap();
    assert!(out.ok);
}

#[test]
fn dataset_git_cli_gets_the_runner_env() {
    let calls = record_calls("w3_vcs_fsx_git_env::dataset_git_cli_child");
    assert_each_call_has_the_runner_env("vcs::git::GitCli", &calls, " HEAD");
}

#[test]
#[ignore = "run by dataset_git_cli_gets_the_runner_env"]
fn dataset_git_cli_child() {
    let (dir, git) = child_setup();
    let _ = GitCli::new(git).current_branch(&dir).unwrap();
}

#[test]
fn landing_git_gets_the_runner_env() {
    let calls = record_calls("w3_vcs_fsx_git_env::landing_git_child");
    let command = " rev-parse --git-common-dir";
    assert_each_call_has_the_runner_env("vcs::landing::Landing", &calls, command);
}

#[test]
#[ignore = "run by landing_git_gets_the_runner_env"]
fn landing_git_child() {
    let (dir, git) = child_setup();
    let error = Landing::new(git, dir.join("state"))
        .claims(&dir)
        .unwrap_err();
    assert!(error.to_string().contains("no main worktree"), "{error}");
}
