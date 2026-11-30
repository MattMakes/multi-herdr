#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::git::Git;
use horch_core::taskledger::Store;

pub fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

pub fn commit(dir: &Path, file: &str, body: &str) -> String {
    write(dir, file, body);
    git(dir, &["add", file]);
    git(dir, &["commit", "--quiet", "-m", file]);
    git(dir, &["rev-parse", "HEAD"])
}

pub fn write(dir: &Path, file: &str, body: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

pub struct World {
    pub tmp: tempfile::TempDir,
    pub top: PathBuf,
    pub root: PathBuf,
    pub store: Store,
    pub git: Git,
}

impl World {
    pub fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = top.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "--quiet", "-b", "main"]);
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&root, &["config", k, v]);
        }
        write(&root, ".gitignore", "target/\n");
        write(&root, "a.txt", "1\n");
        commit(&root, "README.md", "base\n");
        git(&root, &["add", ".gitignore", "a.txt"]);
        git(&root, &["commit", "--quiet", "--amend", "--no-edit"]);
        let store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        World {
            tmp,
            top,
            root,
            store,
            git: Git::new("git"),
        }
    }

    pub fn worktree(&self, name: &str, branch: &str, from: &str) -> PathBuf {
        self.worktree_at(&self.root.join(".worktrees").join(name), branch, from)
    }

    pub fn outside_worktree(&self, name: &str, branch: &str, from: &str) -> PathBuf {
        let path = self.top.join("horch-worktrees/0a1b2c3d").join(name);
        self.worktree_at(&path, branch, from)
    }

    fn worktree_at(&self, path: &Path, branch: &str, from: &str) -> PathBuf {
        git(
            &self.root,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                branch,
                &path.to_string_lossy(),
                from,
            ],
        );
        path.to_path_buf()
    }

    pub fn rev(&self, rev: &str) -> String {
        git(&self.root, &["rev-parse", rev])
    }

    pub fn has_ref(&self, refname: &str) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["show-ref", "--verify", "--quiet", refname])
            .status()
            .unwrap()
            .success()
    }
}
