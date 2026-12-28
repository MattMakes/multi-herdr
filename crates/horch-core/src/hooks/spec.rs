use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::levels::Level;
use super::text::{line, quoted};
use super::Host;
use crate::fsx;
use crate::harness::HarnessKind;
use crate::roster::hooks::HookMap;
use crate::roster::{HorchAccess, PermissionMode, Roster, Teammate};
use crate::taskledger::workers::Worker;

pub(crate) const VERSION: u32 = 1;
pub(super) const RUNNER_FAILED: &str = "runner-failed";
const SPEC_FILE: &str = "spec.json";
const TASK_FILE: &str = "task.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub spec: Spec,
    pub task: Option<TaskFile>,
}

impl Session {
    pub fn of_worker(host: &Host, roster: &Roster, worker: &Worker) -> Result<Option<Session>> {
        if let Some(record_id) = &worker.legacy_record_id {
            let path = folder(&host.data_root, record_id)?.join(SPEC_FILE);
            if path.exists() {
                return Session::read(&path).map(Some);
            }
        }
        let spec = Spec::from_roster(host, roster, worker)?;
        Ok(spec.map(|spec| Session { spec, task: None }))
    }

    pub(super) fn read(spec_path: &Path) -> Result<Session> {
        let spec: Spec = read_json(spec_path)?
            .with_context(|| format!("{} does not exist", quoted(spec_path)))?;
        ensure!(
            spec.version == VERSION,
            "{} has version {}, and this horch reads version {VERSION}",
            quoted(spec_path),
            spec.version
        );
        let task: Option<TaskFile> = read_json(&spec_path.with_file_name(TASK_FILE))?;
        let task = task.filter(|task| spec.worker_id.as_ref() == Some(&task.worker_id));
        Ok(Session { spec, task })
    }

    pub(super) fn on_task(self, task: TaskFile) -> Session {
        let claimed = self.task.filter(|claimed| claimed.task == task.task);
        let levels = claimed.map_or(task.levels, |claimed| claimed.levels);
        Session {
            spec: self.spec,
            task: Some(TaskFile { levels, ..task }),
        }
    }

    pub(super) fn levels(&self) -> Vec<(Level, &HookMap)> {
        let launch = &self.spec.levels;
        let mut levels = vec![
            (Level::Base, &launch.base),
            (Level::Teammate, &launch.teammate),
        ];
        if let Some(task) = &self.task {
            levels.push((Level::Workflow, &task.levels.workflow));
            levels.push((Level::Phase, &task.levels.phase));
        }
        levels
    }

    pub(super) fn task_id(&self) -> Option<&str> {
        self.task.as_ref().map(|task| task.task_id.as_str())
    }

    pub(super) fn task_name(&self) -> Option<&str> {
        self.task.as_ref().map(|task| task.task.as_str())
    }

    pub(super) fn workdir(&self) -> &Path {
        self.task
            .as_ref()
            .and_then(|task| task.worktree.as_deref())
            .filter(|worktree| worktree.is_dir())
            .unwrap_or(&self.spec.workdir)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    pub version: u32,
    pub harness: HarnessKind,
    pub persona: String,
    pub role: String,
    pub record_id: String,
    pub worker_id: Option<String>,
    pub ledger: PathBuf,
    pub workdir: PathBuf,
    pub run_limit: RunLimit,
    pub levels: LaunchLevels,
}

impl Spec {
    pub(crate) fn of_launch(pane: &Pane<'_>, teammate: &Teammate, base: Option<&HookMap>) -> Spec {
        Spec {
            version: VERSION,
            harness: teammate.agent,
            persona: teammate.name.clone(),
            role: pane.role.to_string(),
            record_id: pane.record_id.to_string(),
            worker_id: pane.worker_id.map(str::to_string),
            ledger: pane.ledger.to_path_buf(),
            workdir: pane.workdir.to_path_buf(),
            run_limit: RunLimit::of(teammate),
            levels: LaunchLevels {
                base: base.cloned().unwrap_or_default(),
                teammate: teammate.hooks.clone(),
            },
        }
    }

    fn from_roster(host: &Host, roster: &Roster, worker: &Worker) -> Result<Option<Spec>> {
        let persona = worker.persona.as_deref().with_context(|| {
            format!("the ledger has no persona for worker {}", worker.worker_id)
        })?;
        let Some(mut teammate) = roster.find(persona)?.cloned() else {
            return Ok(None);
        };
        if let Some(ran_on) = HarnessKind::ALL
            .iter()
            .find(|kind| Some(kind.as_str()) == worker.harness.as_deref())
        {
            teammate.agent = *ran_on;
        }
        let pane = Pane {
            role: worker.label(),
            record_id: worker.legacy_record_id.as_deref().unwrap_or_default(),
            worker_id: Some(&worker.worker_id),
            ledger: &host.ledger,
            workdir: &host.workdir,
        };
        let base = roster.base_hooks(&teammate);
        Ok(Some(Spec::of_launch(&pane, &teammate, base)))
    }

    pub(crate) fn write(&self, data_root: &Path) -> Result<PathBuf> {
        let folder = folder(data_root, &self.record_id)?;
        fsx::ensure_private_dir(&folder)?;
        let task = folder.join(TASK_FILE);
        match std::fs::remove_file(&task) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("removing {}", quoted(&task)));
            }
            _ => {}
        }
        write_json(&folder.join(SPEC_FILE), self)
    }
}

impl TaskFile {
    pub fn write(&self, data_root: &Path, record_id: &str) -> Result<()> {
        let folder = folder(data_root, record_id)?;
        fsx::ensure_private_dir(&folder)?;
        write_json(&folder.join(TASK_FILE), self).map(|_| ())
    }
}

pub fn mark_runner_failure(spec_path: &Path) -> Result<()> {
    let marker = spec_path.with_file_name(RUNNER_FAILED);
    std::fs::write(&marker, "").with_context(|| format!("writing {}", quoted(&marker)))
}

pub(crate) fn take_runner_failure(host: &Host, worker: &Worker) -> Option<String> {
    let record_id = worker.legacy_record_id.as_deref()?;
    let marker = folder(&host.data_root, record_id).ok()?.join(RUNNER_FAILED);
    if !marker.exists() {
        return None;
    }
    let kept = std::fs::remove_file(&marker).err();
    let kept = kept.map(|e| format!(" horch cannot remove {}: {e}", quoted(&marker)));
    Some(line(
        "runner",
        &format!(
            "horch hook run failed at least 1 time in this pane, so a native hook did not run.{}",
            kept.unwrap_or_default()
        ),
    ))
}

pub(crate) struct Pane<'a> {
    pub(crate) role: &'a str,
    pub(crate) record_id: &'a str,
    pub(crate) worker_id: Option<&'a str>,
    pub(crate) ledger: &'a Path,
    pub(crate) workdir: &'a Path,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchLevels {
    #[serde(default)]
    pub base: HookMap,
    #[serde(default)]
    pub teammate: HookMap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunLimit {
    Unlimited,
    BuiltinsOnly,
    CodexSandbox,
    LedgerEventsOnly,
}

impl RunLimit {
    pub fn of(teammate: &Teammate) -> RunLimit {
        let is_auto = teammate.permission_mode == Some(PermissionMode::Auto);
        if teammate.sandbox.is_some() || teammate.horch_access == HorchAccess::Report {
            RunLimit::BuiltinsOnly
        } else if teammate.agent == HarnessKind::Codex {
            RunLimit::CodexSandbox
        } else if teammate.agent == HarnessKind::Antigravity && is_auto {
            RunLimit::LedgerEventsOnly
        } else {
            RunLimit::Unlimited
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskFile {
    pub version: u32,
    pub task: String,
    #[serde(default)]
    pub task_id: String,
    pub worker_id: String,
    pub run: String,
    pub worktree: Option<PathBuf>,
    pub run_branch: Option<String>,
    pub base_commit: Option<String>,
    #[serde(default)]
    pub levels: TaskLevels,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLevels {
    #[serde(default)]
    pub workflow: HookMap,
    #[serde(default)]
    pub phase: HookMap,
}

fn folder(data_root: &Path, record_id: &str) -> Result<PathBuf> {
    if matches!(record_id, "" | "." | "..") || record_id.contains(['/', '\\', ':', '\0']) {
        bail!("{record_id:?} is not a record id");
    }
    Ok(data_root.join("hooks").join(record_id))
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<PathBuf> {
    let text = serde_json::to_vec_pretty(value)?;
    fsx::write_atomic(path, &text, fsx::PRIVATE_FILE)?;
    Ok(path.to_path_buf())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", quoted(path))),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .with_context(|| format!("{} is not valid", quoted(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit_of(change: impl FnOnce(&mut Teammate)) -> RunLimit {
        let mut teammate = Teammate::default();
        change(&mut teammate);
        RunLimit::of(&teammate)
    }

    #[test]
    fn the_run_limit_follows_the_sandbox_the_access_and_the_harness() {
        let auto = Some(PermissionMode::Auto);
        assert_eq!(
            limit_of(|t| t.agent = HarnessKind::Claude),
            RunLimit::Unlimited
        );
        assert_eq!(
            limit_of(|t| t.agent = HarnessKind::Codex),
            RunLimit::CodexSandbox
        );
        assert_eq!(
            limit_of(|t| t.agent = HarnessKind::Antigravity),
            RunLimit::Unlimited
        );
        assert_eq!(
            limit_of(|t| {
                t.agent = HarnessKind::Antigravity;
                t.permission_mode = auto;
            }),
            RunLimit::LedgerEventsOnly
        );
        assert_eq!(
            limit_of(|t| {
                t.agent = HarnessKind::Codex;
                t.horch_access = HorchAccess::Report;
            }),
            RunLimit::BuiltinsOnly
        );
        assert_eq!(
            limit_of(|t| {
                t.agent = HarnessKind::Codex;
                t.sandbox = Some(serde_json::Map::new());
            }),
            RunLimit::BuiltinsOnly
        );
    }
}
