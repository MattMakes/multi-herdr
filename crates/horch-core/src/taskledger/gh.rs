use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::Context;
use serde::Deserialize;

use super::git::Git;
use super::store::assert_no_open_write;
use crate::runtime::process::scrub_child_env;
use crate::vcs::network::{self, Timeout};

pub fn create_pr(
    git: &Git,
    bin: &Path,
    dir: &Path,
    head: &str,
    base: Option<&str>,
    text: &[&str],
) -> Result<String> {
    let mut args = vec!["pr", "create"];
    args.extend(base.iter().flat_map(|base| ["--base", base]));
    args.extend(["--head", head]);
    args.extend(text);
    let failed = match run(git, bin, dir, &args) {
        Err(e @ (Fault::Failed { .. } | Fault::TimedOut { .. })) => e,
        ended => return ended,
    };
    match open_pr(git, bin, dir, head, base) {
        Ok(Some(url)) => Ok(url),
        Ok(None) | Err(_) => Err(failed),
    }
}

fn open_pr(
    git: &Git,
    bin: &Path,
    dir: &Path,
    head: &str,
    base: Option<&str>,
) -> Result<Option<String>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct OpenPr {
        url: String,
        is_cross_repository: bool,
    }
    let mut args = vec!["pr", "list", "--head", head, "--state", "open"];
    args.extend(base.iter().flat_map(|base| ["--base", base]));
    args.extend(["--json", "url,isCrossRepository"]);
    let listed: Vec<OpenPr> = serde_json::from_str(&run(git, bin, dir, &args)?)
        .context("reading the open pull requests of gh pr list")
        .map_err(Fault::NotRun)?;
    let own = listed.into_iter().find(|pr| !pr.is_cross_repository);
    Ok(own.map(|pr| pr.url))
}

pub fn run(git: &Git, bin: &Path, dir: &Path, args: &[&str]) -> Result<String> {
    assert_no_open_write("gh");
    let mut cmd = Command::new(bin);
    cmd.current_dir(dir);
    scrub_child_env(&mut cmd);
    let out = network::bounded(git.runner(), cmd, args).map_err(|e| fault_of(bin, args, e))?;
    if out.status != 0 {
        return Err(Fault::Failed {
            command: command_of(args),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        });
    }
    Ok(out.stdout_text().trim().to_string())
}

fn fault_of(bin: &Path, args: &[&str], e: anyhow::Error) -> Fault {
    match e.downcast::<Timeout>() {
        Ok(timeout) => Fault::TimedOut {
            command: command_of(args),
            limit: timeout.bound,
        },
        Err(_) if is_missing(bin) => Fault::Missing(bin.to_path_buf()),
        Err(e) => Fault::NotRun(e),
    }
}

fn command_of(args: &[&str]) -> String {
    let words = args.iter().take_while(|arg| !arg.starts_with('-'));
    words.fold("gh".to_string(), |command, word| {
        format!("{command} {word}")
    })
}

fn is_missing(bin: &Path) -> bool {
    let mut cmd = Command::new(bin);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    scrub_child_env(&mut cmd);
    match cmd.spawn() {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(mut child) => {
            let _ = child.kill();
            let _ = child.wait();
            false
        }
    }
}

#[derive(Debug)]
pub enum Fault {
    Missing(PathBuf),
    Failed { command: String, stderr: String },
    TimedOut { command: String, limit: Duration },
    NotRun(anyhow::Error),
}

pub type Result<T> = std::result::Result<T, Fault>;

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Missing(bin) => write!(f, "gh is not installed ({})", bin.display()),
            Fault::Failed { command, stderr } => write!(f, "{command} failed: {stderr}"),
            Fault::TimedOut { command, limit } => write!(
                f,
                "{command} ran past its limit of {} s, and horch stopped it",
                limit.as_secs()
            ),
            Fault::NotRun(e) => write!(f, "gh did not run: {e:#}"),
        }
    }
}

impl std::error::Error for Fault {}

#[cfg(test)]
mod tests {
    use super::*;

    struct Github {
        tmp: tempfile::TempDir,
        bin: PathBuf,
    }

    impl Github {
        fn new(create: &str, list: &str) -> Github {
            let tmp = tempfile::tempdir().unwrap();
            let bin = tmp.path().join("gh");
            let script = format!(
                "#!/bin/sh\ncase \"$1 $2\" in\n\"pr create\") {create};;\n\"pr list\") {list};;\nesac\n"
            );
            let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
            assert!(warm.status.success());
            network::set_test_bound(Duration::from_secs(60));
            Github { tmp, bin }
        }

        fn with_a_create_that_hangs(list: &str) -> Github {
            let github = Github::new("exec sleep 600", list);
            network::set_test_bound(HUNG_CREATE_ENDS_AT);
            github
        }

        fn create(&self) -> Result<String> {
            create_pr(
                &Git::new("git"),
                &self.bin,
                self.tmp.path(),
                "run",
                Some("main"),
                &["--title", "t", "--body", "b"],
            )
        }
    }

    const HUNG_CREATE_ENDS_AT: Duration = Duration::from_secs(30);

    const LISTS_1: &str =
        r#"echo '[{"url":"https://github.com/o/r/pull/7","isCrossRepository":false}]'"#;
    const LISTS_THAT_OF_A_FORK: &str = r#"case "$*" in
*--json*isCrossRepository*) echo '[{"url":"https://github.com/o/r/pull/9","isCrossRepository":true}]';;
*) echo '[{"url":"https://github.com/o/r/pull/9"}]';;
esac"#;
    const LISTS_THAT_OF_A_FORK_FIRST: &str = r#"echo '[
{"url":"https://github.com/o/r/pull/9","isCrossRepository":true},
{"url":"https://github.com/o/r/pull/7","isCrossRepository":false}]'"#;
    const LISTS_NONE: &str = "echo '[]'";

    #[test]
    fn a_create_past_the_limit_that_worked_gives_the_pull_request() {
        let github = Github::with_a_create_that_hangs(LISTS_1);
        assert_eq!(github.create().unwrap(), "https://github.com/o/r/pull/7");
    }

    #[test]
    fn the_pull_request_of_a_fork_is_never_taken_for_a_refused_create() {
        let e = Github::new("echo no access >&2; exit 1", LISTS_THAT_OF_A_FORK).create();
        assert_eq!(e.unwrap_err().to_string(), "gh pr create failed: no access");
    }

    #[test]
    fn the_own_pull_request_is_found_behind_that_of_a_fork() {
        let github = Github::new("exit 1", LISTS_THAT_OF_A_FORK_FIRST);
        assert_eq!(github.create().unwrap(), "https://github.com/o/r/pull/7");
    }

    #[test]
    fn a_create_past_the_limit_that_did_not_work_names_the_command() {
        let e = Github::with_a_create_that_hangs(LISTS_NONE).create();
        let e = e.unwrap_err().to_string();
        assert!(e.contains("gh pr create ran past its limit of 30 s"), "{e}");
    }

    #[test]
    fn a_refused_create_gives_the_answer_of_gh() {
        let e = Github::new("echo no access >&2; exit 1", LISTS_NONE).create();
        assert_eq!(e.unwrap_err().to_string(), "gh pr create failed: no access");
    }

    #[test]
    fn the_options_for_the_git_calls_of_gh_come_from_the_git_of_horch() {
        let github = Github::new("echo made", LISTS_NONE);
        let ran = github.tmp.path().join("ran");
        let does = format!("echo x >> '{}'", ran.display());
        let git = crate::test_support::git_wrapper(github.tmp.path(), "*", &does);
        run(&git, &github.bin, github.tmp.path(), &["pr", "create"]).unwrap();
        assert!(ran.exists());
    }

    #[test]
    fn a_gh_that_is_not_there_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let e = run(
            &Git::new("git"),
            &tmp.path().join("gh"),
            tmp.path(),
            &["pr", "list"],
        );
        assert!(matches!(e, Err(Fault::Missing(_))), "{e:?}");
    }
}
