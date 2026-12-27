use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::fsx::{DirLock, DirLockGuard};
use crate::runtime::{process, RuntimeContext};

const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);
const LOCK_WAIT: Duration = Duration::from_secs(330);
const POLL: Duration = Duration::from_millis(100);
const INSTALLER: &str = "@puppeteer/browsers@3.3.3";
const PACKAGE: &str = "chrome-headless-shell";
const SHELL: &str = if cfg!(windows) {
    "chrome-headless-shell.exe"
} else {
    "chrome-headless-shell"
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinaryError {
    NotAFile { path: PathBuf, dir: PathBuf },
    Install { why: String, dir: PathBuf },
}

impl std::fmt::Display for BinaryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BinaryError::NotAFile { path, dir } => write!(
                f,
                "HORCH_BROWSER_CHROME names {}, which is not a file; set HORCH_BROWSER_CHROME to a chrome-headless-shell binary, or unset it and run `{}`",
                path.display(),
                install_command(dir)
            ),
            BinaryError::Install { why, dir } => write!(
                f,
                "cannot install chrome-headless-shell: {why}; set HORCH_BROWSER_CHROME to a chrome-headless-shell binary, or run `{}`",
                install_command(dir)
            ),
        }
    }
}

impl std::error::Error for BinaryError {}

fn install_command(dir: &Path) -> String {
    format!(
        "npx -y {INSTALLER} install {PACKAGE}@stable --path {}",
        dir.display()
    )
}

pub fn binary(ctx: &RuntimeContext) -> Result<PathBuf> {
    let dir = ctx.paths.state_root.join("browser-bin");
    match &ctx.bins.chrome {
        Some(path) if path.is_file() => Ok(path.clone()),
        Some(path) => Err(BinaryError::NotAFile {
            path: path.clone(),
            dir,
        }
        .into()),
        None => Ok(Installer { ctx, dir }.ensure()?),
    }
}

struct Installer<'a> {
    ctx: &'a RuntimeContext,
    dir: PathBuf,
}

impl Installer<'_> {
    fn ensure(&self) -> Result<PathBuf, BinaryError> {
        let _lock = self.lock()?;
        if let Some(found) = installed(&self.dir) {
            return Ok(found);
        }
        eprintln!(
            "horch: installing chrome-headless-shell into {} (up to {} s)",
            self.dir.display(),
            INSTALL_TIMEOUT.as_secs()
        );
        let found = self.install();
        if found.is_err() {
            let _ = std::fs::remove_dir_all(self.dir.join(PACKAGE));
        }
        found
    }

    fn failed(&self, why: String) -> BinaryError {
        BinaryError::Install {
            why,
            dir: self.dir.clone(),
        }
    }

    fn lock(&self) -> Result<DirLockGuard, BinaryError> {
        DirLock::acquire(&self.dir, "install", LOCK_WAIT, LOCK_WAIT)
            .map_err(|e| self.failed(e.to_string()))
    }

    fn log(&self) -> PathBuf {
        self.dir.join("install.log")
    }

    fn install(&self) -> Result<PathBuf, BinaryError> {
        let npx = self.npx();
        let mut child = self
            .spawn(&npx)
            .map_err(|e| self.failed(format!("cannot start {}: {e}", npx.display())))?;
        let stdout = child.stdout.take();
        let reader = std::thread::spawn(move || read_all(stdout));
        let status = self.wait(&mut child)?;
        let printed = reader.join().unwrap_or_default();
        let see_log = format!("see {}", self.log().display());
        if !status.success() {
            return Err(self.failed(format!("npx ended with {status}; {see_log}")));
        }
        printed_binary(&printed)
            .ok_or_else(|| self.failed(format!("npx printed no binary path; {see_log}")))
    }

    fn npx(&self) -> PathBuf {
        let inherited = &self.ctx.inherited;
        self.ctx
            .settings
            .browser
            .mcp_npx
            .clone()
            .or_else(|| {
                process::which(
                    inherited.path.as_deref(),
                    inherited.pathext.as_deref(),
                    "npx",
                )
            })
            .unwrap_or_else(|| PathBuf::from("npx"))
    }

    fn spawn(&self, npx: &Path) -> std::io::Result<Child> {
        let log = std::fs::File::create(self.log())?;
        let mut command = Command::new(npx);
        command
            .args(["-y", INSTALLER, "install"])
            .arg(format!("{PACKAGE}@stable"))
            .arg("--path")
            .arg(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log);
        process::scrub_child_env(&mut command);
        process::spawn_detached(&mut command)
    }

    fn wait(&self, child: &mut Child) -> Result<ExitStatus, BinaryError> {
        let deadline = Instant::now() + INSTALL_TIMEOUT;
        match process::wait_until(child, deadline, POLL) {
            Ok(Some(status)) => Ok(status),
            Ok(None) => {
                process::kill_group(child);
                let _ = child.wait();
                Err(self.failed(format!(
                    "npx did not finish in {} s; see {}",
                    INSTALL_TIMEOUT.as_secs(),
                    self.log().display()
                )))
            }
            Err(e) => Err(self.failed(format!("waiting for npx: {e}"))),
        }
    }
}

fn read_all(stdout: Option<std::process::ChildStdout>) -> String {
    let mut text = String::new();
    if let Some(mut stdout) = stdout {
        let _ = stdout.read_to_string(&mut text);
    }
    text
}

fn printed_binary(printed: &str) -> Option<PathBuf> {
    printed
        .lines()
        .filter_map(|line| line.strip_prefix(PACKAGE)?.strip_prefix('@'))
        .filter_map(|rest| rest.split_once(' '))
        .map(|(_, path)| PathBuf::from(path.trim()))
        .find(|path| path.is_file())
}

fn installed(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = entries(&dir.join(PACKAGE))
        .into_iter()
        .flat_map(|version| entries(&version))
        .map(|platform| platform.join(SHELL))
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found.pop()
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|list| list.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}
