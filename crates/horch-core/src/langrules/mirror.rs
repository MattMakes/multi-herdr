use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use horch_marketplace::yaml;

use super::rule::Rule;
use crate::fsx;
use crate::roster::parser::split_frontmatter;
use crate::taskledger::git::Git;
use crate::yaml::Mapping;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub written: Vec<String>,
    pub removed: Vec<String>,
    pub kept_foreign: Vec<String>,
    pub skipped: Option<String>,
}

pub const DIR: &str = ".claude/rules/horch";
pub const EXCLUDE_LINE: &str = ".claude/rules/horch/";

const TRACKED: &str = "the project tracks .claude/rules/horch/";
const FILE_MODE: u32 = 0o644;

pub fn sync(git: &Git, checkout: &Path, rules: &[&Rule]) -> Result<SyncReport> {
    let dir = checkout.join(DIR);
    let mut report = SyncReport::default();
    if rules.is_empty() && !dir.exists() {
        return Ok(report);
    }
    if let Some(common) = common_git_dir(git, checkout)? {
        if tracks_mirror(git, checkout)? {
            report.skipped = Some(TRACKED.to_string());
            return Ok(report);
        }
        add_exclude_line(&common)?;
    }
    report.written = write_copies(&dir, rules)?;
    let keep: Vec<String> = rules.iter().map(|r| file_name(&r.id)).collect();
    prune(&dir, &keep, &mut report)?;
    Ok(report)
}

pub fn remove(checkout: &Path) -> Result<SyncReport> {
    let mut report = SyncReport::default();
    prune(&checkout.join(DIR), &[], &mut report)?;
    Ok(report)
}

fn file_name(id: &str) -> String {
    format!("{id}.md")
}

fn common_git_dir(git: &Git, checkout: &Path) -> Result<Option<PathBuf>> {
    let out = git.try_run(
        checkout,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Ok(out.ok.then(|| PathBuf::from(out.stdout.trim())))
}

fn tracks_mirror(git: &Git, checkout: &Path) -> Result<bool> {
    let listed = git.run(checkout, &["ls-files", "--", DIR])?;
    Ok(listed.lines().any(|l| !l.trim().is_empty()))
}

fn add_exclude_line(common: &Path) -> Result<()> {
    let path = common.join("info").join("exclude");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    if text.lines().any(|l| l == EXCLUDE_LINE) {
        return Ok(());
    }
    let mut updated = text;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(EXCLUDE_LINE);
    updated.push('\n');
    let info = common.join("info");
    fs::create_dir_all(&info).with_context(|| format!("creating {}", info.display()))?;
    fsx::write_atomic(&path, updated.as_bytes(), FILE_MODE)?;
    Ok(())
}

fn write_copies(dir: &Path, rules: &[&Rule]) -> Result<Vec<String>> {
    let mut written = Vec::new();
    for rule in rules {
        let bytes =
            fs::read(&rule.source).with_context(|| format!("reading {}", rule.source.display()))?;
        let path = dir.join(file_name(&rule.id));
        if fs::read(&path).is_ok_and(|old| old == bytes) {
            continue;
        }
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        fsx::write_atomic(&path, &bytes, FILE_MODE)?;
        written.push(rule.id.clone());
    }
    Ok(written)
}

fn prune(dir: &Path, keep: &[String], report: &mut SyncReport) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && !keep.contains(n))
        .collect();
    names.sort();
    for name in names {
        let path = dir.join(&name);
        if !from_horch(&path) {
            report.kept_foreign.push(name);
            continue;
        }
        fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
        report
            .removed
            .push(name.trim_end_matches(".md").to_string());
    }
    remove_if_empty(dir)
}

fn from_horch(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let Ok((front, _)) = split_frontmatter(&text) else {
        return false;
    };
    yaml::from_str::<Mapping>(front).is_ok_and(|keys| keys.contains_key("horch-rule"))
}

fn remove_if_empty(dir: &Path) -> Result<()> {
    let empty = fs::read_dir(dir).is_ok_and(|mut e| e.next().is_none());
    if empty {
        fs::remove_dir(dir).with_context(|| format!("removing {}", dir.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    use super::*;
    use crate::langrules::store;

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn project(root: &Path) -> PathBuf {
        let dir = root.join("project");
        fs::create_dir_all(dir.join("src")).unwrap();
        git_in(&dir, &["init", "-q"]);
        fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        git_in(&dir, &["add", "src/a.rs"]);
        git_in(&dir, &["commit", "-q", "-m", "init"]);
        dir
    }

    fn store_with(root: &Path, ids: &[&str]) -> Vec<Rule> {
        let dir = root.join("store");
        fs::create_dir_all(&dir).unwrap();
        for id in ids {
            let text = format!(
                "---\nhorch-rule: 1\nid: {id}\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule {id}.\n"
            );
            fs::write(dir.join(format!("{id}.md")), text).unwrap();
        }
        store::load(&dir, None).rules
    }

    fn mirror_files(checkout: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(checkout.join(DIR)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn exclude_lines(git_dir: &Path) -> usize {
        fs::read_to_string(git_dir.join("info/exclude"))
            .unwrap_or_default()
            .lines()
            .filter(|l| *l == EXCLUDE_LINE)
            .count()
    }

    fn refs(rules: &[Rule]) -> Vec<&Rule> {
        rules.iter().collect()
    }

    #[test]
    fn an_empty_store_writes_no_file_and_no_exclude_line() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path());
        let report = sync(&Git::new("git"), &dir, &[]).unwrap();
        assert_eq!(report, SyncReport::default());
        assert!(!dir.join(".claude").exists());
        assert_eq!(exclude_lines(&dir.join(".git")), 0);
    }

    #[test]
    fn sync_writes_copies_adds_one_exclude_line_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path());
        let rules = store_with(tmp.path(), &["rust-a", "rust-b"]);
        let first = sync(&Git::new("git"), &dir, &refs(&rules)).unwrap();
        assert_eq!(first.written, ["rust-a", "rust-b"]);
        assert_eq!(git_in(&dir, &["status", "--porcelain"]), "");
        let second = sync(&Git::new("git"), &dir, &refs(&rules)).unwrap();
        assert_eq!(second, SyncReport::default());
        assert_eq!(git_in(&dir, &["status", "--porcelain"]), "");
        assert_eq!(mirror_files(&dir), ["rust-a.md", "rust-b.md"]);
        assert_eq!(
            fs::read(dir.join(DIR).join("rust-a.md")).unwrap(),
            fs::read(&rules[0].source).unwrap()
        );
        assert_eq!(exclude_lines(&dir.join(".git")), 1);
    }

    #[test]
    fn sync_refuses_a_tracked_mirror_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path());
        fs::create_dir_all(dir.join(DIR)).unwrap();
        fs::write(dir.join(DIR).join("rust-a.md"), "theirs\n").unwrap();
        git_in(&dir, &["add", DIR]);
        let rules = store_with(tmp.path(), &["rust-a"]);
        let report = sync(&Git::new("git"), &dir, &refs(&rules)).unwrap();
        assert_eq!(
            report.skipped.as_deref(),
            Some("the project tracks .claude/rules/horch/")
        );
        assert_eq!(
            fs::read_to_string(dir.join(DIR).join("rust-a.md")).unwrap(),
            "theirs\n"
        );
        assert_eq!(exclude_lines(&dir.join(".git")), 0);
    }

    #[test]
    fn sync_removes_stale_copies_and_keeps_a_foreign_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path());
        let rules = store_with(tmp.path(), &["rust-a", "rust-b"]);
        sync(&Git::new("git"), &dir, &refs(&rules)).unwrap();
        fs::write(
            dir.join(DIR).join("mine.md"),
            "---\npaths: [\"**/*.rs\"]\n---\nMine.\n",
        )
        .unwrap();
        let report = sync(&Git::new("git"), &dir, &refs(&rules[..1])).unwrap();
        assert_eq!(report.removed, ["rust-b"]);
        assert_eq!(report.kept_foreign, ["mine.md"]);
        assert_eq!(mirror_files(&dir), ["mine.md", "rust-a.md"]);
        let removed = remove(&dir).unwrap();
        assert_eq!(removed.removed, ["rust-a"]);
        assert_eq!(mirror_files(&dir), ["mine.md"]);
        fs::remove_file(dir.join(DIR).join("mine.md")).unwrap();
        remove(&dir).unwrap();
        assert!(!dir.join(DIR).exists());
    }

    #[test]
    fn sync_in_a_worktree_writes_the_exclude_line_to_the_common_git_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path());
        let worktree = tmp.path().join("wt");
        git_in(&dir, &["worktree", "add", "-q", worktree.to_str().unwrap()]);
        let rules = store_with(tmp.path(), &["rust-a"]);
        let report = sync(&Git::new("git"), &worktree, &refs(&rules)).unwrap();
        assert_eq!(report.written, ["rust-a"]);
        assert_eq!(exclude_lines(&dir.join(".git")), 1);
        assert_eq!(git_in(&worktree, &["status", "--porcelain"]), "");
        assert_eq!(mirror_files(&worktree), ["rust-a.md"]);
    }

    #[test]
    fn sync_outside_a_git_repository_writes_the_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("plain");
        fs::create_dir_all(&dir).unwrap();
        let rules = store_with(tmp.path(), &["rust-a"]);
        let report = sync(&Git::new("git"), &dir, &refs(&rules)).unwrap();
        assert_eq!(report.written, ["rust-a"]);
        assert_eq!(mirror_files(&dir), ["rust-a.md"]);
    }
}
