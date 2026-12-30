use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use horch_marketplace::GitRunner;

#[path = "support/child.rs"]
mod child;
#[path = "support/fixture_git.rs"]
mod fixture_git;

use child::{assert_child_passes, assert_decoy_untouched};
use fixture_git::fixture_git;

#[test]
fn mut_09_a_marketplace_git_command_never_sees_the_anthropic_key() {
    assert_child_passes(
        "git_has_no_anthropic_key",
        &[("ANTHROPIC_API_KEY", OsStr::new("fake-key"))],
    );
}

#[test]
#[ignore = "run by mut_09_a_marketplace_git_command_never_sees_the_anthropic_key, with the key set"]
fn git_has_no_anthropic_key() {
    assert!(std::env::var_os("ANTHROPIC_API_KEY").is_some());
    let tmp = tempfile::tempdir().unwrap();
    let out = GitRunner::new(fixture_git(tmp.path()))
        .run(
            tmp.path(),
            &[
                "-c",
                "alias.key=!printf %s \"${ANTHROPIC_API_KEY-unset}\"",
                "key",
            ],
        )
        .unwrap();
    assert_eq!(out.stdout_text(), "unset");
}

#[test]
fn git_env_cannot_reach_another_repository() {
    assert_decoy_untouched(Path::new("git"), "git_commits_in_its_own_repository");
}

#[test]
#[ignore = "run by git_env_cannot_reach_another_repository, with GIT_DIR set"]
fn git_commits_in_its_own_repository() {
    assert!(std::env::var_os("GIT_DIR").is_some());
    let tmp = tempfile::tempdir().unwrap();
    let git = GitRunner::new(fixture_git(tmp.path()));
    let (bare, work) = (tmp.path().join("other.git"), tmp.path().join("other"));
    fs::create_dir(&bare).unwrap();
    fs::create_dir(&work).unwrap();

    git.run(&bare, &["init", "--quiet", "--bare"]).unwrap();
    git.run(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"])
        .unwrap();
    git.run(&work, &["init", "--quiet", "-b", "main"]).unwrap();
    fs::write(work.join("a.txt"), "a\n").unwrap();
    git.run(&work, &["add", "-A"]).unwrap();
    git.run(&work, &["commit", "--quiet", "-m", "demo"])
        .unwrap();

    let config = fs::read_to_string(bare.join("config")).unwrap();
    assert!(config.contains("bare = true"), "{config}");
    assert!(work.join(".git/refs/heads/main").is_file());
}

#[test]
fn git_config_env_does_not_reach_git() {
    let numbered = [
        ("GIT_CONFIG_COUNT", OsStr::new("1")),
        ("GIT_CONFIG_KEY_0", OsStr::new("init.defaultBranch")),
        ("GIT_CONFIG_VALUE_0", OsStr::new("hijacked")),
    ];
    let parameters = (
        "GIT_CONFIG_PARAMETERS",
        OsStr::new("'init.defaultbranch'='hijacked'"),
    );
    assert_child_passes("git_starts_on_its_own_branch", &numbered);
    assert_child_passes("git_starts_on_its_own_branch", &[parameters]);
}

#[test]
#[ignore = "run by git_config_env_does_not_reach_git, with a git configuration set"]
fn git_starts_on_its_own_branch() {
    let set = ["GIT_CONFIG_COUNT", "GIT_CONFIG_PARAMETERS"];
    assert!(set.iter().any(|name| std::env::var_os(name).is_some()));
    let tmp = tempfile::tempdir().unwrap();
    GitRunner::new(fixture_git(tmp.path()))
        .run(tmp.path(), &["init", "--quiet"])
        .unwrap();
    let head = fs::read_to_string(tmp.path().join(".git/HEAD")).unwrap();
    assert!(!head.contains("hijacked"), "{head}");
}
