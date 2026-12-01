pub mod endpoint;
pub mod http;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::runtime::process;

const HTTP_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserPaths {
    root: PathBuf,
}

impl BrowserPaths {
    pub fn new(state_root: &Path) -> BrowserPaths {
        BrowserPaths {
            root: state_root.join("browser"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn profile(&self) -> PathBuf {
        self.root.join("profile")
    }

    pub fn port_file(&self) -> PathBuf {
        self.profile().join("DevToolsActivePort")
    }

    pub fn start_lock(&self) -> PathBuf {
        self.root.join("start.lock")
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
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OsRuntime;

impl BrowserRuntime for OsRuntime {
    fn http_get(&self, port: u16, path: &str) -> std::io::Result<String> {
        http::get(port, path, HTTP_TIMEOUT)
    }

    fn spawn(&self, spec: &LaunchSpec) -> std::io::Result<Box<dyn ChromeProcess>> {
        let log = std::fs::File::create(&spec.log)?;
        let mut command = Command::new(&spec.bin);
        command
            .args(&spec.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log);
        let child = process::spawn_detached(&mut command)?;
        Ok(Box::new(OsProcess(child)))
    }

    fn start_time(&self, pid: u32) -> Option<u64> {
        crate::procid::start_time(pid)
    }

    fn is_same(&self, pid: u32, started: u64) -> bool {
        crate::procid::is_same(pid, started)
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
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
