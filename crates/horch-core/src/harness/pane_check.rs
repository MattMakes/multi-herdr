use std::ffi::{OsStr, OsString};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use super::codex::{pane_check_args, sandbox_args};
use super::pane_sandbox::{self, CheckRules, PaneSandbox};
use crate::fsx;
use crate::messaging::broker;
use crate::runtime::process::{self, scrub_child_env};

const VERSION_LIMIT: Duration = Duration::from_secs(60);

const VERSION_POLL: Duration = Duration::from_millis(10);

const RUN_AT: &str = "cd \"$1\" && shift && exec \"$@\"";

#[derive(Debug)]
pub struct CheckCommand {
    command: Command,
    _codex_home: Option<Scratch>,
}

impl CheckCommand {
    pub fn in_codex(codex: &Path, state_root: &Path, dir: &Path) -> Result<CheckCommand> {
        let closed = broker::closed_folder(state_root)
            .with_context(|| format!("{} has no name", state_root.display()))?;
        let codex_home = Scratch(closed.join(format!("check-{}", crate::mint_uuid())));
        fsx::ensure_private_dir(&codex_home.0)?;
        let mut command = Command::new(codex);
        command
            .args(sandbox_args(state_root, dir))
            .env("CODEX_HOME", &codex_home.0);
        Ok(CheckCommand {
            command,
            _codex_home: Some(codex_home),
        })
    }
}

impl From<Command> for CheckCommand {
    fn from(command: Command) -> CheckCommand {
        CheckCommand {
            command,
            _codex_home: None,
        }
    }
}

impl Deref for CheckCommand {
    type Target = Command;

    fn deref(&self) -> &Command {
        &self.command
    }
}

impl DerefMut for CheckCommand {
    fn deref_mut(&mut self) -> &mut Command {
        &mut self.command
    }
}

fn env_pair(key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> OsString {
    let mut pair = key.as_ref().to_os_string();
    pair.push("=");
    pair.push(value);
    pair
}

pub fn wrap(sandbox: &mut Command, env: &[(&str, &Path)], inner: &Command) {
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
}

#[derive(Debug)]
struct Scratch(PathBuf);

impl Scratch {
    fn folder(&self, name: &str) -> Result<PathBuf> {
        let folder = self.0.join(name);
        fsx::ensure_private_dir(&folder)?;
        let real = folder.canonicalize()?;
        ensure!(
            real == self.0.canonicalize()?.join(name),
            "{} is a link",
            folder.display()
        );
        Ok(real)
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
    gives_a_version: Arc<OnceLock<bool>>,
}

impl PaneCheck {
    pub fn of(codex: &Path, socket: &Path) -> PaneCheck {
        let scratch = socket.with_extension(format!("check-{}", std::process::id()));
        PaneCheck {
            codex: codex.to_path_buf(),
            socket: socket.to_path_buf(),
            scratch: Arc::new(Scratch(scratch)),
            gives_a_version: Arc::default(),
        }
    }

    pub fn scratch_name(&self) -> String {
        let name = self.scratch.0.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    pub fn sandboxed(&self, dir: &Path, inner: &Command) -> Result<Command> {
        let sandbox = pane_sandbox::recorded(&self.socket)
            .context("the check has no sandbox like the one of its pane, so it does not run")?;
        self.require_codex()?;
        ensure!(dir.is_dir(), "{} is not a folder", dir.display());
        self.wrapped(&sandbox, &sandbox.check_rules(dir)?, inner)
    }

    fn wrapped(
        &self,
        sandbox: &PaneSandbox,
        rules: &CheckRules,
        inner: &Command,
    ) -> Result<Command> {
        let tmpdir = self.scratch.folder("tmp")?;
        let mut cmd = Command::new(&self.codex);
        cmd.args(pane_check_args(sandbox, rules, &tmpdir))
            .current_dir(&rules.dir)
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
        wrap(&mut cmd, &env, inner);
        Ok(cmd)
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
        let gives_a_version = || ends_well(version, VERSION_LIMIT);
        if !self.gives_a_version.get_or_init(gives_a_version) {
            bail!(
                "the check of this pane runs only in the sandbox of codex, and {} does not start \
                 or gives no version in {} s. Tell the orchestrator that this host needs codex",
                self.codex.display(),
                VERSION_LIMIT.as_secs()
            );
        }
        Ok(())
    }
}

fn ends_well(mut command: Command, limit: Duration) -> bool {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let ended = process::wait_until(&mut child, Instant::now() + limit, VERSION_POLL);
    if let Ok(Some(status)) = ended {
        return status.success();
    }
    process::kill_group(&mut child);
    let _ = child.wait();
    false
}

#[cfg(all(test, unix))]
mod tests;
