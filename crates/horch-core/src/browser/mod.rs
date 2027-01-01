pub mod cdp;
pub mod endpoint;
pub mod exclusive;
pub mod guard;
pub mod holder;
pub mod http;
pub mod install;
pub mod mcp;
mod queue;
pub mod supervisor;
mod tether;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::clock::civil::{DateTime, Utc};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::WorkspaceId;
use crate::procid::{self, Stop};
use crate::runtime::{process, RuntimeContext};

const HTTP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserPaths {
    root: PathBuf,
}

const LOCAL: &str = "local";
const PROFILE: &str = "profile";
const FLEETS: &str = "fleets";

pub fn browser_dir(state_root: &Path) -> PathBuf {
    state_root.join("browser")
}

pub fn instances(state_root: &Path) -> Vec<Option<WorkspaceId>> {
    let browser = browser_dir(state_root);
    let local = browser.join(LOCAL).is_dir().then_some(None);
    let entries = std::fs::read_dir(browser.join(FLEETS))
        .into_iter()
        .flatten();
    let mut fleets: Vec<WorkspaceId> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| WorkspaceId::new(e.file_name().to_str()?).ok())
        .collect();
    fleets.sort();
    local
        .into_iter()
        .chain(fleets.into_iter().map(Some))
        .collect()
}

fn fleet_dir_name(fleet: &WorkspaceId) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    fleet
        .as_str()
        .chars()
        .map(|c| if plain(c) { c } else { '_' })
        .collect()
}

impl BrowserPaths {
    pub fn new(state_root: &Path, fleet: Option<&WorkspaceId>) -> BrowserPaths {
        let browser = browser_dir(state_root);
        let root = match fleet {
            Some(fleet) => browser.join(FLEETS).join(fleet_dir_name(fleet)),
            None => browser.join(LOCAL),
        };
        BrowserPaths { root }
    }

    pub fn of(ctx: &RuntimeContext) -> BrowserPaths {
        BrowserPaths::new(&ctx.paths.state_root, ctx.herdr.workspace.as_ref())
    }

    pub fn is_shared_profile(browser_dir: &Path, dir: &Path) -> bool {
        let Ok(rest) = dir.strip_prefix(browser_dir) else {
            return false;
        };
        let parts: Vec<_> = rest.components().map(|c| c.as_os_str()).collect();
        match parts.as_slice() {
            [instance, profile] => *instance == LOCAL && *profile == PROFILE,
            [fleets, _, profile] => *fleets == FLEETS && *profile == PROFILE,
            _ => false,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn profile(&self) -> PathBuf {
        self.root.join(PROFILE)
    }

    pub fn port_file(&self) -> PathBuf {
        self.profile().join("DevToolsActivePort")
    }

    pub fn start_lock(&self) -> PathBuf {
        self.root.join("start.lock")
    }

    pub fn supervisor_lock(&self) -> PathBuf {
        self.root.join("supervisor.lock")
    }

    pub fn idle_since(&self) -> PathBuf {
        self.supervisor_lock().join("idle_since")
    }

    pub fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn activity(&self) -> PathBuf {
        self.root.join("activity")
    }

    pub fn log(&self) -> PathBuf {
        self.root.join("chrome.log")
    }

    pub fn supervisor_log(&self) -> PathBuf {
        self.root.join("supervisor.log")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevTools {
    pub port: u16,
    path: String,
}

impl DevTools {
    pub fn parse(raw: &str) -> Option<DevTools> {
        let mut lines = raw.lines();
        let port = lines.next()?.trim().parse().ok().filter(|p| *p != 0)?;
        let path = lines.next()?.trim();
        let id = path.strip_prefix("/devtools/browser/")?;
        let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        plain.then(|| DevTools {
            port,
            path: path.to_string(),
        })
    }

    pub fn ws_url(&self) -> String {
        format!("ws://127.0.0.1:{}{}", self.port, self.path)
    }

    pub fn http_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    pub started: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserState {
    pub pid: Option<u32>,
    pub started: Option<u64>,
    pub port: u16,
    pub ws_url: String,
    pub profile: PathBuf,
    pub launched_at: String,
    pub idle_timeout_secs: u64,
}

impl BrowserState {
    fn process(&self) -> Option<Process> {
        let (pid, started) = self.pid.zip(self.started)?;
        Some(Process { pid, started })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StateFile {
    #[serde(flatten)]
    chrome: BrowserState,
    #[serde(default)]
    supervisor: Option<Process>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub bin: PathBuf,
    pub args: Vec<OsString>,
    pub log: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChromeExit {
    pub code: Option<i32>,
}

pub trait ChromeProcess {
    fn pid(&self) -> u32;
    fn exited(&mut self) -> std::io::Result<Option<ChromeExit>>;
    fn kill(&mut self);
}

pub trait BrowserRuntime {
    fn http_get(&self, port: u16, path: &str) -> std::io::Result<String>;
    fn spawn(&self, spec: &LaunchSpec) -> std::io::Result<Box<dyn ChromeProcess>>;
    fn start_time(&self, pid: u32) -> Option<u64>;
    fn is_same(&self, pid: u32, started: u64) -> bool;
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);

    fn utc_now(&self) -> DateTime<Utc> {
        crate::clock::now()
    }

    fn cdp(&self, devtools: &DevTools, method: &str) -> std::io::Result<Value> {
        cdp::call(devtools, method, HTTP_TIMEOUT)
    }

    fn spawn_supervisor(&self, _spec: &LaunchSpec) -> std::io::Result<u32> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn signal(&self, _process: Process, _how: Stop) -> bool {
        false
    }

    fn group_alive(&self, process: Process) -> bool {
        self.is_same(process.pid, process.started)
    }

    fn group_commands(&self, _process: Process) -> std::io::Result<Vec<String>> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn kill_group(&self, _process: Process) -> bool {
        false
    }

    fn processes(&self) -> std::io::Result<Vec<String>> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OsRuntime;

impl BrowserRuntime for OsRuntime {
    fn http_get(&self, port: u16, path: &str) -> std::io::Result<String> {
        http::get(port, path, HTTP_TIMEOUT)
    }

    fn spawn(&self, spec: &LaunchSpec) -> std::io::Result<Box<dyn ChromeProcess>> {
        let chrome = process::spawn_detached(&mut logged_command(spec)?)?;
        Ok(Box::new(OsProcess(chrome)))
    }

    fn spawn_supervisor(&self, spec: &LaunchSpec) -> std::io::Result<u32> {
        process::spawn_unattended(&mut logged_command(spec)?)
    }

    fn signal(&self, process: Process, how: Stop) -> bool {
        procid::stop_same(process.pid, process.started, how)
    }

    #[cfg(unix)]
    fn group_alive(&self, process: Process) -> bool {
        procid::is_same_group(process.pid, process.started)
    }

    #[cfg(unix)]
    fn group_commands(&self, process: Process) -> std::io::Result<Vec<String>> {
        let ran = Command::new("ps")
            .args(["axww", "-o", "pid=,pgid=,command="])
            .stdin(Stdio::null())
            .output()?;
        if !ran.status.success() {
            return Err(std::io::Error::other(format!(
                "ps exited with {}",
                ran.status
            )));
        }
        let listed = String::from_utf8_lossy(&ran.stdout);
        let of_the_group = |line: &str| {
            let (pid, rest) = line.trim_start().split_once(' ')?;
            let (group, command) = rest.trim_start().split_once(' ')?;
            let leader = process.pid.to_string();
            (pid == leader || group == leader).then(|| command.trim_start().to_string())
        };
        Ok(listed.lines().filter_map(of_the_group).collect())
    }

    #[cfg(unix)]
    fn kill_group(&self, process: Process) -> bool {
        self.group_alive(process) && process::kill_pgid(process.pid)
    }

    #[cfg(not(unix))]
    fn kill_group(&self, process: Process) -> bool {
        self.signal(process, Stop::Kill)
    }

    fn start_time(&self, pid: u32) -> Option<u64> {
        procid::start_time(pid)
    }

    fn is_same(&self, pid: u32, started: u64) -> bool {
        procid::is_same(pid, started)
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }

    fn processes(&self) -> std::io::Result<Vec<String>> {
        guard::ps_lines("ppid=,command=")
    }
}

fn npx_command(ctx: &RuntimeContext) -> Result<Command> {
    let dir = std::path::absolute(ctx.paths.data_root.join("npx"))?;
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let inherited = &ctx.inherited;
    let (path, pathext) = (inherited.path.as_deref(), inherited.pathext.as_deref());
    let set = ctx.settings.browser.mcp_npx.clone();
    let npx = set.or_else(|| process::which(path, pathext, "npx"));
    let mut prefix = OsString::from("--prefix=");
    prefix.push(&dir);
    let mut command = Command::new(npx.unwrap_or_else(|| PathBuf::from("npx")));
    command.arg("-y").arg(prefix).current_dir(dir);
    process::scrub_child_env(&mut command);
    Ok(command)
}

fn new_log(path: &Path) -> std::io::Result<std::fs::File> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, crate::fsx::PRIVATE_FILE);
    options.open(path)
}

fn logged_command(spec: &LaunchSpec) -> std::io::Result<Command> {
    let log = new_log(&spec.log)?;
    let mut command = Command::new(&spec.bin);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log);
    Ok(command)
}

struct OsProcess(Child);

impl ChromeProcess for OsProcess {
    fn pid(&self) -> u32 {
        self.0.id()
    }

    fn exited(&mut self) -> std::io::Result<Option<ChromeExit>> {
        let status = self.0.try_wait()?;
        Ok(status.map(|s| ChromeExit { code: s.code() }))
    }

    fn kill(&mut self) {
        process::kill_group(&mut self.0);
        let _ = self.0.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_a_new_private_file_and_leaves_the_target_of_a_link_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (other, log) = (dir.path().join("other"), dir.path().join("chrome.log"));
        std::fs::write(&other, "kept").unwrap();
        std::os::unix::fs::symlink(&other, &log).unwrap();
        let spec = LaunchSpec {
            bin: "/bin/sh".into(),
            args: vec!["-c".into(), "echo started >&2".into()],
            log: log.clone(),
        };

        assert!(logged_command(&spec).unwrap().status().unwrap().success());

        assert_eq!(std::fs::read_to_string(&other).unwrap(), "kept");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "started\n");
        let found = std::fs::symlink_metadata(&log).unwrap();
        assert!(found.is_file());
        assert_eq!(found.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn the_commands_of_a_group_are_those_of_its_leader_and_its_children() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 47 & wait", "leader-of-this-test"]);
        let mut leader = process::spawn_detached(&mut command).unwrap();
        let group = Process {
            pid: leader.id(),
            started: procid::start_time(leader.id()).unwrap(),
        };
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut found = Vec::new();
        while found.len() < 2 && Instant::now() < deadline {
            found = OsRuntime.group_commands(group).unwrap();
        }
        process::kill_group(&mut leader);
        let _ = leader.wait();
        found.sort();
        let [shell, child] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert!(shell.ends_with("leader-of-this-test"), "{shell}");
        assert_eq!(child, "sleep 47");
    }

    #[test]
    fn a_supervisor_that_ends_at_once_leaves_no_defunct_child() {
        let dir = tempfile::tempdir().unwrap();
        let spec = LaunchSpec {
            bin: "/bin/sh".into(),
            args: vec!["-c".into(), "exit 0".into()],
            log: dir.path().join("supervisor.log"),
        };
        let pid = OsRuntime.spawn_supervisor(&spec).unwrap();

        let deadline = Instant::now() + Duration::from_secs(120);
        while crate::fsx::pid_alive(pid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!crate::fsx::pid_alive(pid), "supervisor {pid} is defunct");
    }
}
