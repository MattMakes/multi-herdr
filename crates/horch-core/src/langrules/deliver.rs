use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::mirror::{self, SyncReport};
use super::rule::{Rule, State};
use super::select::{render, select, Scope};
use super::store::Config;
use super::{evidence, store};
use crate::harness::capabilities::{Capabilities, RulesChannel};
use crate::taskledger::git::Git;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    pub text: String,
    pub rules: Vec<String>,
    pub dropped: Vec<String>,
}

pub fn prompt_text(
    user_root: &Path,
    project_root: Option<&Path>,
    scope: &Scope,
) -> Result<Option<Delivered>> {
    let config = store::load_config(user_root, project_root)?;
    let loaded = store::load(user_root, project_root);
    let needed = needed(&loaded.rules, user_root, project_root)?;
    let selection = select(&loaded.rules, &needed, scope, Some(config.prompt_max_bytes));
    if selection.chosen.is_empty() {
        return Ok(None);
    }
    Ok(Some(Delivered {
        text: render(&selection),
        rules: selection.chosen.iter().map(|r| r.id.clone()).collect(),
        dropped: selection.dropped,
    }))
}

pub fn matching_ids(user_root: &Path, project_root: Option<&Path>, scope: &Scope) -> Vec<String> {
    let loaded = store::load(user_root, project_root);
    let selection = select(&loaded.rules, &BTreeMap::new(), scope, None);
    selection.chosen.iter().map(|r| r.id.clone()).collect()
}

pub fn needed(
    rules: &[Rule],
    user_root: &Path,
    project_root: Option<&Path>,
) -> Result<BTreeMap<String, usize>> {
    let mut needed = BTreeMap::new();
    for rule in rules.iter().filter(|r| r.state == State::Active) {
        if needed.contains_key(&rule.id) {
            continue;
        }
        let root = store::store_root(rule.level, user_root, project_root);
        let events = evidence::read(root, &rule.id)?.events;
        needed.insert(rule.id.clone(), evidence::summary(&events).found);
    }
    Ok(needed)
}

pub fn native(caps: &Capabilities, setting_sources: Option<&[String]>, config: &Config) -> bool {
    caps.rules_channel == RulesChannel::NativeFiles
        && config.claude_mirror
        && setting_sources.is_none_or(|sources| sources.iter().any(|s| s == "project"))
}

pub fn mirror_config(git: &Git, user_root: &Path, checkout: &Path) -> Result<Config> {
    let project = project_root(git, checkout);
    store::load_config(user_root, Some(&project.join(".fleet").join("rules")))
}

pub fn sync_mirror(git: &Git, user_root: &Path, checkout: &Path) -> Result<Option<SyncReport>> {
    let project = project_root(git, checkout);
    let project_store = project.join(".fleet").join("rules");
    if !store::load_config(user_root, Some(&project_store))?.claude_mirror {
        return Ok(None);
    }
    let loaded = store::load(user_root, Some(&project_store));
    let tracked = super::tracked_files(git, &project)?;
    let scope = Scope::of_workspace(&tracked);
    let selection = select(&loaded.rules, &BTreeMap::new(), &scope, None);
    mirror::sync(git, &mirror_root(git, checkout), &selection.chosen).map(Some)
}

pub fn mirror_root(git: &Git, checkout: &Path) -> PathBuf {
    git.try_run(checkout, &["rev-parse", "--show-toplevel"])
        .ok()
        .filter(|out| out.ok)
        .map_or_else(
            || canonical(checkout),
            |out| canonical(Path::new(out.stdout.trim())),
        )
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn project_root(git: &Git, checkout: &Path) -> PathBuf {
    let checkout = canonical(checkout);
    project_of(git.main_root(&checkout).as_deref(), &checkout)
}

fn project_of(main_root: Option<&Path>, checkout: &Path) -> PathBuf {
    match main_root {
        Some(root) if checkout.starts_with(root) => root.to_path_buf(),
        _ => checkout.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::harness::HarnessKind;

    fn write_rule(root: &Path, id: &str, body: &str) {
        fs::create_dir_all(root).unwrap();
        let text = format!(
            "---\nhorch-rule: 1\nid: {id}\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule {id}.\n\n{body}\n"
        );
        fs::write(root.join(format!("{id}.md")), text).unwrap();
    }

    fn found_twice(root: &Path, id: &str) {
        let line = "{\"v\":1,\"at\":\"2026-12-01T00:00:00Z\",\"event\":\"found\",\"run\":null,\"injected\":false,\"by\":\"script\"}\n";
        fs::create_dir_all(root.join("evidence")).unwrap();
        fs::write(
            root.join("evidence").join(format!("{id}.jsonl")),
            line.repeat(2),
        )
        .unwrap();
    }

    fn rust_scope() -> Scope {
        Scope::of_files(&["src/a.rs".to_string()])
    }

    #[test]
    fn prompt_text_is_none_for_an_empty_store() {
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("user");
        assert_eq!(prompt_text(&user, None, &rust_scope()).unwrap(), None);
    }

    #[test]
    fn prompt_text_names_the_chosen_and_the_dropped_rules() {
        let home = tempfile::tempdir().unwrap();
        let (user, project) = (home.path().join("user"), home.path().join("project"));
        let long = "x".repeat(400);
        write_rule(&user, "rust-a", &long);
        write_rule(&user, "rust-b", &long);
        found_twice(&user, "rust-b");
        write_rule(&project, "rust-c", &long);
        fs::write(project.join("config.yaml"), "prompt_max_bytes: 1100\n").unwrap();
        let delivered = prompt_text(&user, Some(&project), &rust_scope())
            .unwrap()
            .unwrap();
        assert_eq!(delivered.rules, ["rust-c", "rust-b"]);
        assert_eq!(delivered.dropped, ["rust-a"]);
        assert!(delivered.text.contains("[rust-b]"));
        assert!(delivered.text.contains("Not shown (size limit): rust-a."));
    }

    #[test]
    fn native_needs_the_capability_the_setting_and_the_project_source() {
        let claude = HarnessKind::Claude.capabilities();
        let on = Config::default();
        let off = Config {
            claude_mirror: false,
            ..Config::default()
        };
        let project = ["user".to_string(), "project".to_string()];
        let user_only = ["user".to_string()];
        assert!(native(claude, None, &on));
        assert!(native(claude, Some(&project), &on));
        assert!(!native(claude, Some(&user_only), &on));
        assert!(!native(claude, None, &off));
        assert!(!native(HarnessKind::Codex.capabilities(), None, &on));
    }

    #[test]
    fn a_worktree_below_the_main_checkout_uses_the_rule_store_of_the_main_checkout() {
        let main = Path::new("/p/main");
        let inside = Path::new("/p/main/.worktrees/t1");
        let outside = Path::new("/p/other/t2");
        assert_eq!(project_of(Some(main), inside), main);
        assert_eq!(project_of(Some(main), main), main);
        assert_eq!(project_of(Some(main), outside), outside);
        assert_eq!(project_of(None, inside), inside);
    }

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn rust_only_project(root: &Path) -> PathBuf {
        let dir = root.join("project");
        fs::create_dir_all(dir.join("src")).unwrap();
        git_in(&dir, &["init", "-q"]);
        fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
        git_in(&dir, &["add", "src/a.rs"]);
        dir
    }

    fn nested_worktree(project: &Path) -> PathBuf {
        git_in(project, &["commit", "-q", "-m", "init"]);
        git_in(project, &["worktree", "add", "-q", ".worktrees/t1"]);
        project.join(".worktrees/t1")
    }

    #[test]
    fn sync_mirror_in_a_nested_worktree_writes_where_claude_reads() {
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("user");
        write_rule(&user, "rust-a", "Rust.");
        let project = rust_only_project(home.path());
        write_rule(&project.join(".fleet/rules"), "rust-b", "Project.");
        let worktree = nested_worktree(&project);
        for start in [worktree.clone(), worktree.join("src")] {
            sync_mirror(&Git::new("git"), &user, &start).unwrap();
        }
        for id in ["rust-a.md", "rust-b.md"] {
            assert!(worktree.join(mirror::DIR).join(id).exists(), "{id}");
        }
        assert!(!worktree.join("src/.claude").exists());
        assert_eq!(git_in(&worktree, &["status", "--porcelain"]), "");
    }

    #[test]
    fn sync_mirror_copies_a_general_rule_with_no_paths_key() {
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("user");
        fs::create_dir_all(&user).unwrap();
        let text =
            "---\nhorch-rule: 1\nid: all-a\nlanguage: all\nstate: active\n---\n\n# Rule all-a.\n";
        fs::write(user.join("all-a.md"), text).unwrap();
        let dir = rust_only_project(home.path());
        let report = sync_mirror(&Git::new("git"), &user, &dir).unwrap().unwrap();
        assert_eq!(report.written, ["all-a"]);
        let copy = fs::read_to_string(dir.join(mirror::DIR).join("all-a.md")).unwrap();
        assert_eq!(copy, text);
        assert!(!copy.contains("paths"));
    }

    #[test]
    fn sync_mirror_copies_only_the_rules_that_match_a_tracked_file() {
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("user");
        write_rule(&user, "rust-a", "Rust.");
        let python = fs::read_to_string(user.join("rust-a.md"))
            .unwrap()
            .replace("rust-a", "python-a")
            .replace("language: rust", "language: python")
            .replace("**/*.rs", "**/*.py");
        fs::write(user.join("python-a.md"), python).unwrap();
        let dir = rust_only_project(home.path());
        let report = sync_mirror(&Git::new("git"), &user, &dir).unwrap().unwrap();
        assert_eq!(report.written, ["rust-a"]);
        assert!(dir.join(mirror::DIR).join("rust-a.md").exists());
        assert!(!dir.join(mirror::DIR).join("python-a.md").exists());
    }
}
