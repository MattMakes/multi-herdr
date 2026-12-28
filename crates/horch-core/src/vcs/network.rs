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

#[cfg(debug_assertions)]
thread_local! {
    static TEST_BOUND: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

#[cfg(debug_assertions)]
pub fn set_test_bound(bound: Duration) {
    TEST_BOUND.with(|b| b.set(Some(bound)));
}

pub fn bound(args: &[&str]) -> Duration {
    #[cfg(debug_assertions)]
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
    } = match runner.strict(dir, args) {
        Ok(strict) => strict,
        Err(e @ GitError::Spawn { .. }) => return Err(e.into()),
        Err(refused) => return Ok(did_not_run(&refused)),
    };
    for c in stall_config(&configured) {
        command.arg("-c").arg(c);
    }
    let strict_args: Vec<&str> = strict_args.iter().map(String::as_str).collect();
    bounded(command, &strict_args).map_err(|e| match e.downcast::<Timeout>() {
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

fn did_not_run(refused: &GitError) -> GitOutput {
    GitOutput {
        status: -1,
        stdout: Vec::new(),
        stderr: refused.to_string().into_bytes(),
    }
}

pub(crate) fn bounded(mut cmd: Command, args: &[&str]) -> anyhow::Result<GitOutput> {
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

    #[cfg(debug_assertions)]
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
