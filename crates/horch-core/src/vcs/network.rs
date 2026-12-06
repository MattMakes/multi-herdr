use std::fmt;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use horch_marketplace::git::{scrub_repo_env, GitOutput, GitRunner};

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

const FIXED_ENV: [(&str, &str); 3] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("LC_ALL", "C"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
];
const FORBIDDEN_ENV: [&str; 1] = ["ANTHROPIC_API_KEY"];
const FIXED_CONFIG: &str = "core.hooksPath=/dev/null";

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
    let configured = GitRunner::new(bin)
        .output(dir, &["config", "--get-regexp", STALL_KEYS])
        .map(|o| o.stdout_text())
        .unwrap_or_default();
    let mut cmd = command(bin, dir);
    cmd.arg("-C")
        .arg(std::path::absolute(dir)?)
        .arg("-c")
        .arg(FIXED_CONFIG);
    for c in stall_config(&configured) {
        cmd.arg("-c").arg(c);
    }
    bounded(cmd, args)
}

fn command(bin: &Path, dir: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.current_dir(dir);
    for (k, v) in FIXED_ENV {
        cmd.env(k, v);
    }
    for k in FORBIDDEN_ENV {
        cmd.env_remove(k);
    }
    scrub_repo_env(&mut cmd);
    cmd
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
        let cmd = command(Path::new("git"), Path::new("/repo"));
        let envs: Vec<_> = cmd.get_envs().collect();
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
