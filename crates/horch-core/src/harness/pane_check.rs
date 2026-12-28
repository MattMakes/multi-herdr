use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use anyhow::{bail, Context, Result};

use super::codex::pane_check_args;
use super::pane_sandbox::{self, PaneSandbox};
use crate::fsx;
use crate::messaging::broker;
use crate::runtime::process::scrub_child_env;

const RUN_AT: &str = "cd \"$1\" && shift && exec \"$@\"";

fn env_pair(key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> OsString {
    let mut pair = key.as_ref().to_os_string();
    pair.push("=");
    pair.push(value);
    pair
}

pub fn wrap(mut sandbox: Command, env: &[(&str, &Path)], inner: &Command) -> Command {
    sandbox.arg("/usr/bin/env");
    sandbox.args(env.iter().map(|(key, value)| env_pair(key, value)));
    for (key, value) in inner.get_envs() {
        match value {
            Some(value) => sandbox.arg(env_pair(key, value)),
            None => sandbox.env_remove(key),
        };
    }
    if let Some(at) = inner.get_current_dir() {
        sandbox.args(["/bin/sh", "-c", RUN_AT, "sh"]).arg(at);
    }
    sandbox
        .arg(inner.get_program())
        .args(inner.get_args())
        .env_remove("TMPDIR");
    sandbox
}

#[derive(Debug)]
struct Scratch(PathBuf);

impl Scratch {
    fn folder(&self, name: &str) -> Result<PathBuf> {
        let folder = self.0.join(name);
        fsx::ensure_private_dir(&folder)?;
        Ok(folder.canonicalize()?)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone)]
pub struct PaneCheck {
    codex: PathBuf,
    socket: PathBuf,
    scratch: Arc<Scratch>,
}

impl PaneCheck {
    pub fn of(codex: &Path, socket: &Path) -> PaneCheck {
        let scratch = socket.with_extension(format!("check-{}", std::process::id()));
        PaneCheck {
            codex: codex.to_path_buf(),
            socket: socket.to_path_buf(),
            scratch: Arc::new(Scratch(scratch)),
        }
    }

    pub fn sandboxed(&self, dir: &Path, inner: &Command) -> Result<Command> {
        let sandbox = pane_sandbox::recorded(&self.socket)
            .context("the check has no sandbox like the one of its pane, so it does not run")?;
        self.require_codex()?;
        let dir = dir
            .canonicalize()
            .with_context(|| format!("resolving {}", dir.display()))?;
        self.wrapped(&sandbox, &dir, inner)
    }

    fn wrapped(&self, sandbox: &PaneSandbox, dir: &Path, inner: &Command) -> Result<Command> {
        let tmpdir = self.scratch.folder("tmp")?;
        let mut cmd = Command::new(&self.codex);
        cmd.args(pane_check_args(sandbox, dir, &tmpdir))
            .current_dir(dir)
            .env("CODEX_HOME", self.scratch.folder("codex")?);
        scrub_child_env(&mut cmd);
        let removed = sandbox.removed_env.iter().map(String::as_str);
        for key in broker::PANE_ENV.into_iter().chain(removed) {
            cmd.env_remove(key);
        }
        let env = [
            ("TMPDIR", tmpdir.as_path()),
            ("GIT_CONFIG_GLOBAL", Path::new("/dev/null")),
        ];
        Ok(wrap(cmd, &env, inner))
    }

    fn require_codex(&self) -> Result<()> {
        let mut version = Command::new(&self.codex);
        version
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .env("CODEX_HOME", self.scratch.folder("codex")?);
        scrub_child_env(&mut version);
        if !version.status().is_ok_and(|status| status.success()) {
            bail!(
                "the check of this pane runs only in the sandbox of codex, and {} does not start. \
                 Tell the orchestrator that this host needs codex",
                self.codex.display()
            );
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests;
