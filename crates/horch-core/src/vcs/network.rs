use std::fmt;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use horch_marketplace::git::{GitError, GitOutput, GitRunner, StrictCommand};

use crate::runtime::process;

pub const SSH_COMMAND: &str =
    "ssh -o ConnectTimeout=30 -o ServerAliveInterval=15 -o ServerAliveCountMax=4";

const STALL_CONFIG: [(&str, &str); 3] = [
    ("core.sshCommand", SSH_COMMAND),
    ("http.lowSpeedLimit", "1000"),
    ("http.lowSpeedTime", "60"),
];

pub const PUSH_BOUND: Duration = Duration::from_secs(10 * 60);
pub const OTHER_BOUND: Duration = Duration::from_secs(3 * 60);

#[derive(Debug)]
pub struct Timeout {
    pub command: String,
    pub bound: Duration,
    pub pid: u32,
}

impl fmt::Display for Timeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ran past its bound of {} and horch killed it (pid {}). \
             Check the network, then run the command again",
            self.command,
            show(self.bound),
            self.pid
        )
    }
}

impl std::error::Error for Timeout {}

fn show(d: Duration) -> String {
    let ms = d.as_millis();
    if ms.is_multiple_of(60_000) {
        format!("{} min", ms / 60_000)
    } else if ms.is_multiple_of(1000) {
        format!("{} s", ms / 1000)
    } else {
        format!("{} s", ms as f64 / 1000.0)
    }
}

#[cfg(test)]
thread_local! {
    static TEST_BOUND: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_test_bound(bound: Duration) {
    TEST_BOUND.with(|b| b.set(Some(bound)));
}

pub fn bound(args: &[&str]) -> Duration {
    #[cfg(test)]
    if let Some(limit) = TEST_BOUND.with(std::cell::Cell::get) {
        return limit;
    }
    if args.first() == Some(&"push") {
        PUSH_BOUND
    } else {
        OTHER_BOUND
    }
}

pub(crate) const STALL_KEYS: &str = r"^(core\.sshcommand|http\.lowspeedlimit|http\.lowspeedtime)$";

pub(crate) fn stall_config(configured: &str) -> Vec<String> {
    let set: Vec<String> = configured
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_ascii_lowercase)
        .collect();
    STALL_CONFIG
        .iter()
        .filter(|(k, _)| !set.contains(&k.to_ascii_lowercase()))
        .map(|(k, v)| format!("{k}={v}"))
        .collect()
}

pub fn output(bin: &Path, dir: &Path, args: &[&str]) -> anyhow::Result<GitOutput> {
    let runner = GitRunner::new(bin);
    let configured = runner
        .output(dir, &["config", "--show-scope", "--get-regexp", STALL_KEYS])
        .map(|o| without_the_ssh_command_of_the_repository(&o.stdout_text()))
        .unwrap_or_default();
    let StrictCommand {
        mut command,
        args: strict_args,
        ..
    } = match runner.strict(dir, args) {
        Ok(strict) => strict,
        Err(refused) => return did_not_run(refused),
    };
    for c in stall_config(&configured) {
        command.arg("-c").arg(c);
    }
    let strict_args: Vec<&str> = strict_args.iter().map(String::as_str).collect();
    bounded(&runner, command, &strict_args).map_err(|e| match e.downcast::<Timeout>() {
        Ok(timeout) => Timeout {
            command: format!("git {}", args.join(" ")),
            ..timeout
        }
        .into(),
        Err(other) => other,
    })
}

fn without_the_ssh_command_of_the_repository(scoped: &str) -> String {
    scoped
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(scope, setting)| {
            matches!(*scope, "global" | "system") || !setting.starts_with("core.sshcommand ")
        })
        .map(|(_, setting)| format!("{setting}\n"))
        .collect()
}

fn did_not_run(refused: GitError) -> anyhow::Result<GitOutput> {
    match refused {
        GitError::Spawn { .. } => Err(refused.into()),
        _ => Ok(GitOutput {
            status: -1,
            stdout: Vec::new(),
            stderr: refused.to_string().into_bytes(),
        }),
    }
}

pub(crate) fn bounded(
    git: &GitRunner,
    mut cmd: Command,
    args: &[&str],
) -> anyhow::Result<GitOutput> {
    if let Err(refused) = git.give_options_to(&mut cmd) {
        return did_not_run(refused);
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let bin = Path::new(cmd.get_program()).display().to_string();
    let mut child = cmd
        .spawn()
        .map_err(|e| anyhow::anyhow!("cannot run {bin}: {e}"))?;
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    };
    let stdout = drain(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = drain(child.stderr.take().map(|p| Box::new(p) as _));
    let limit = bound(args);
    let deadline = Instant::now() + limit;
    let status = process::wait_until(&mut child, deadline, Duration::from_millis(50))?;
    let Some(status) = status else {
        let pid = child.id();
        process::kill_group(&mut child);
        let _ = child.wait();
        return Err(Timeout {
            command: format!("git {}", args.join(" ")),
            bound: limit,
            pid,
        }
        .into());
    };
    Ok(GitOutput {
        status: status.code().unwrap_or(-1),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mut_09_a_network_git_command_removes_the_anthropic_key() {
        let tmp = tempfile::tempdir().unwrap();
        let strict = GitRunner::new("git")
            .strict(tmp.path(), &["fetch"])
            .unwrap();
        let envs: Vec<_> = strict.command.get_envs().collect();
        assert!(
            envs.iter()
                .any(|(k, v)| *k == "ANTHROPIC_API_KEY" && v.is_none()),
            "{envs:?}"
        );
        assert!(envs
            .iter()
            .any(|(k, v)| *k == "GIT_TERMINAL_PROMPT" && v.is_some()));
    }

    #[test]
    fn the_operator_config_wins() {
        assert_eq!(
            stall_config(""),
            vec![
                format!("core.sshCommand={SSH_COMMAND}"),
                "http.lowSpeedLimit=1000".to_string(),
                "http.lowSpeedTime=60".to_string(),
            ]
        );
        assert_eq!(
            stall_config("core.sshcommand ssh -i key\nhttp.lowspeedtime 5"),
            vec!["http.lowSpeedLimit=1000".to_string()]
        );
    }

    #[test]
    fn a_push_has_the_long_bound() {
        assert_eq!(bound(&["push", "origin", "x"]), PUSH_BOUND);
        assert_eq!(bound(&["fetch", "origin", "x"]), OTHER_BOUND);
        assert_eq!(bound(&["ls-remote", "origin"]), OTHER_BOUND);
    }

    #[cfg(unix)]
    fn echo_git(dir: &Path) -> std::path::PathBuf {
        let bin = dir.join("echo-git");
        std::fs::write(&bin, "#!/bin/sh\nenv | sort\nprintf 'arg %s\\n' \"$@\"\n").unwrap();
        process::make_executable(&bin).unwrap();
        bin
    }

    #[cfg(unix)]
    fn env_lines(out: &str) -> std::collections::BTreeSet<&str> {
        out.lines().filter(|l| !l.starts_with("arg ")).collect()
    }

    #[cfg(unix)]
    #[test]
    fn network_commands_run_with_the_runner_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = echo_git(tmp.path());
        let plain = GitRunner::new(&bin)
            .output(tmp.path(), &["status"])
            .unwrap()
            .stdout_text();
        let network = output(&bin, tmp.path(), &["status"]).unwrap().stdout_text();
        let differ: Vec<&str> = env_lines(&network)
            .symmetric_difference(&env_lines(&plain))
            .map(|l| l.split('=').next().unwrap_or(l))
            .collect();
        assert!(differ.is_empty(), "the environments differ in {differ:?}");
        for line in plain.lines().filter(|l| l.starts_with("arg ")) {
            assert!(network.lines().any(|n| n == line), "{line}");
        }
    }

    #[cfg(unix)]
    struct Repository {
        tmp: tempfile::TempDir,
        root: std::path::PathBuf,
    }

    #[cfg(unix)]
    impl Repository {
        fn new() -> Repository {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("repo");
            std::fs::create_dir(&root).unwrap();
            let r = Repository { tmp, root };
            r.git(&["init", "--quiet", "-b", "main"]);
            std::fs::write(r.root.join("a.txt"), "1\n").unwrap();
            r.git(&["add", "a.txt"]);
            r
        }

        fn git(&self, args: &[&str]) {
            GitRunner::new("git").run(&self.root, args).unwrap();
        }

        fn program(&self, name: &str, body: &str) -> String {
            let at = self.tmp.path().join(name);
            std::fs::write(&at, format!("#!/bin/sh\n{body}\n")).unwrap();
            process::make_executable(&at).unwrap();
            at.display().to_string()
        }

        fn stand_in(&self) -> (String, std::path::PathBuf) {
            let ran = self.tmp.path().join("ran");
            let body = format!("touch '{}'\nexit 1", ran.display());
            (self.program("stand-in", &body), ran)
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_is_not_git_gives_the_strict_options_to_its_git_calls() {
        let r = Repository::new();
        let (stand_in, ran) = r.stand_in();
        r.git(&["config", "core.fsmonitor", &stand_in]);
        let gh = r.program("gh", "git status --porcelain && git config core.hooksPath");
        Command::new(&gh).current_dir(&r.root).output().unwrap();
        assert!(std::fs::remove_file(&ran).is_ok(), "the stand-in is live");
        let mut cmd = Command::new(&gh);
        cmd.current_dir(&r.root);

        let out = bounded(&GitRunner::new("git"), cmd, &["pr", "create"]).unwrap();

        assert_eq!(out.stdout_text(), "A  a.txt\n/dev/null");
        assert!(!ran.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_is_not_git_gets_the_stop_at_a_filter_of_the_repository() {
        let r = Repository::new();
        let (stand_in, ran) = r.stand_in();
        r.git(&["config", "filter.x.clean", &stand_in]);
        std::fs::write(r.root.join(".gitattributes"), "*.txt filter=x\n").unwrap();
        std::fs::write(r.root.join("a.txt"), "2\n").unwrap();
        let mut cmd = Command::new(r.program("gh", "git status --porcelain"));
        cmd.current_dir(&r.root);

        let out = bounded(&GitRunner::new("git"), cmd, &["pr", "create"]).unwrap();

        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("clean filter 'x' failed"), "{stderr}");
        assert!(!ran.exists());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_ssh_command_of_the_operator_starts() {
        let r = Repository::new();
        r.git(&["remote", "add", "origin", "ssh://127.0.0.1:1/x"]);
        let (stand_in, ran) = r.stand_in();
        r.git(&["config", "core.sshCommand", &stand_in]);
        let home = r.tmp.path().join("gitconfig");
        std::fs::write(&home, "").unwrap();
        let at = home.display();
        let git = r.program(
            "git-of-a-user",
            &format!("GIT_CONFIG_GLOBAL='{at}' exec git \"$@\""),
        );
        let fetch = || output(Path::new(&git), &r.root, &["fetch", "origin"]).unwrap();

        assert_ne!(fetch().status, 0);
        assert!(!ran.exists());

        std::fs::write(&home, format!("[core]\nsshCommand = {stand_in}\n")).unwrap();
        assert_ne!(fetch().status, 0);
        assert!(ran.exists());
    }

    #[test]
    fn a_test_bound_stays_on_the_thread_that_set_it() {
        std::thread::spawn(|| set_test_bound(Duration::from_millis(1500)))
            .join()
            .unwrap();
        assert_eq!(bound(&["push", "origin", "x"]), PUSH_BOUND);
    }

    #[test]
    fn bounds_read_plainly() {
        assert_eq!(show(PUSH_BOUND), "10 min");
        assert_eq!(show(OTHER_BOUND), "3 min");
        assert_eq!(show(Duration::from_millis(1500)), "1.5 s");
    }
}

#[cfg(all(test, unix))]
mod stalled_remote {
    use super::*;

    const BOUND: Duration = Duration::from_secs(5);

    fn plain_git(dir: &Path, args: &[&str]) {
        let st = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?}");
    }

    fn script(at: std::path::PathBuf, body: &str) -> std::path::PathBuf {
        let text = format!("#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n{body}\n");
        crate::test_support::write_warmed(&at, &text, &["warm"]);
        at
    }

    fn git_of_a_user_with_a_stalled_ssh(tmp: &Path, reached: &Path) -> std::path::PathBuf {
        let stall = format!("echo >> '{}'\nexec sleep 600", reached.display());
        let ssh = script(tmp.join("stall-ssh"), &stall);
        let config = tmp.join("gitconfig");
        std::fs::write(&config, format!("[core]\nsshCommand = {}\n", ssh.display())).unwrap();
        script(
            tmp.join("git"),
            &format!("GIT_CONFIG_GLOBAL='{}' exec git \"$@\"", config.display()),
        )
    }

    fn repo_with_a_remote(tmp: &Path) -> std::path::PathBuf {
        let repo = tmp.join("repo");
        std::fs::create_dir(&repo).unwrap();
        plain_git(&repo, &["init", "--quiet", "-b", "main"]);
        plain_git(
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
        plain_git(&repo, &["remote", "add", "origin", "stalled.invalid:x.git"]);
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
            let (tx, rx) = std::sync::mpsc::channel();
            let (bin, r, a) = (
                user_git.clone(),
                repo.clone(),
                args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            );
            std::thread::spawn(move || {
                set_test_bound(BOUND);
                let a: Vec<&str> = a.iter().map(String::as_str).collect();
                let _ = tx.send(crate::taskledger::git::Git::new(bin).try_network(&r, &a));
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
}
