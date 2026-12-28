#![cfg(all(unix, debug_assertions))]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use horch_core::taskledger::git::Git;

use crate::warm::write_warmed;

const BOUND: Duration = Duration::from_secs(5);

fn git(dir: &Path, args: &[&str]) {
    let st = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap();
    assert!(st.success(), "git {args:?}");
}

fn script(at: PathBuf, body: &str) -> PathBuf {
    let text = format!("#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n{body}\n");
    write_warmed(&at, &text, &["warm"]);
    at
}

fn git_of_a_user_with_a_stalled_ssh(tmp: &Path, reached: &Path) -> PathBuf {
    let stall = format!("echo >> '{}'\nexec sleep 600", reached.display());
    let ssh = script(tmp.join("stall-ssh"), &stall);
    let config = tmp.join("gitconfig");
    std::fs::write(&config, format!("[core]\nsshCommand = {}\n", ssh.display())).unwrap();
    script(
        tmp.join("git"),
        &format!("GIT_CONFIG_GLOBAL='{}' exec git \"$@\"", config.display()),
    )
}

fn repo_with_a_remote(tmp: &Path) -> PathBuf {
    let repo = tmp.join("repo");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet", "-b", "main"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "x",
        ],
    );
    git(&repo, &["remote", "add", "origin", "stalled.invalid:x.git"]);
    repo
}

#[test]
fn a_stalled_remote_fails_within_the_bound() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = repo_with_a_remote(tmp.path());
    let reached = tmp.path().join("ssh-reached");
    let user_git = git_of_a_user_with_a_stalled_ssh(tmp.path(), &reached);
    for args in [
        &["fetch", "origin", "main"][..],
        &["ls-remote", "origin", "refs/heads/main"][..],
        &["push", "origin", "main:main"][..],
    ] {
        let (tx, rx) = mpsc::channel();
        let (bin, r, a) = (
            user_git.clone(),
            repo.clone(),
            args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        );
        std::thread::spawn(move || {
            horch_core::vcs::network::set_test_bound(BOUND);
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            let _ = tx.send(Git::new(bin).try_network(&r, &a));
        });
        let out = rx
            .recv_timeout(Duration::from_secs(30))
            .unwrap_or_else(|_| panic!("git {args:?} hung past 30 s"))
            .unwrap();
        assert!(!out.ok, "{args:?}");
        let want = format!("git {} ran past its bound of 5 s", args.join(" "));
        assert!(out.stderr.contains(&want), "{args:?}: {}", out.stderr);
        std::fs::remove_file(&reached).unwrap_or_else(|e| panic!("{args:?} ran no ssh: {e}"));
    }
}
