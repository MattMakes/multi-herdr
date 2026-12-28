#![cfg(all(unix, debug_assertions))]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use horch_core::taskledger::git::Git;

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
    std::fs::write(&at, format!("#!/bin/sh\n{body}\n")).unwrap();
    horch_core::runtime::process::make_executable(&at).unwrap();
    at
}

fn git_of_a_user_with_a_stalled_ssh(tmp: &Path) -> PathBuf {
    let ssh = script(tmp.join("stall-ssh"), "exec sleep 600");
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
    let user_git = git_of_a_user_with_a_stalled_ssh(tmp.path());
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
            horch_core::vcs::network::set_test_bound(Duration::from_millis(1500));
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            let _ = tx.send(Git::new(bin).try_network(&r, &a));
        });
        let out = rx
            .recv_timeout(Duration::from_secs(30))
            .unwrap_or_else(|_| panic!("git {args:?} hung past 30 s"))
            .unwrap();
        assert!(!out.ok, "{args:?}");
        let want = format!("git {} ran past its bound of 1.5 s", args.join(" "));
        assert!(out.stderr.contains(&want), "{args:?}: {}", out.stderr);
    }
}
