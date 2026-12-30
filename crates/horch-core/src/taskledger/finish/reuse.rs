use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::digest::{sha256_bytes, Digest};
use crate::fsx;
use crate::harness::pane_check::PaneCheck;
use crate::runtime::{EnvSource, ProcessEnv};
use crate::taskledger::git::Git;
use crate::taskledger::util;

const EMPTY_FOR_EACH_COMMAND: &str = "CODEX_HOME";

const RESULT_FILE: &str = "passed-check.json";

#[derive(Debug, Default)]
pub struct PassedCheck(RefCell<Option<Passed>>);

#[derive(Debug, Serialize, Deserialize)]
struct Passed {
    judged: Digest,
    files: Digest,
    run: EarlierRun,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct EarlierRun {
    pub ended_at: String,
    pub log: PathBuf,
}

impl std::fmt::Display for EarlierRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "passed on the same code at {}", self.ended_at)
    }
}

impl PassedCheck {
    pub(super) fn on(&self, now: &Judged) -> Option<EarlierRun> {
        let passed = self.0.take().filter(|passed| passed.judged == now.digest)?;
        let is_untouched = all_files(&now.dir).is_ok_and(|files| files == passed.files);
        let run = is_untouched.then(|| passed.run.clone());
        self.0.replace(is_untouched.then_some(passed));
        run
    }

    pub(super) fn remember(&self, judged: &Judged, log: &Path, worker_dir: &Path) -> Result<()> {
        let Ok(files) = all_files(&judged.dir) else {
            return Ok(());
        };
        let passed = Passed {
            judged: judged.digest,
            files,
            run: EarlierRun {
                ended_at: util::now(),
                log: log.to_path_buf(),
            },
        };
        let result = worker_dir.join(RESULT_FILE);
        fsx::write_atomic(&result, &serde_json::to_vec(&passed)?, fsx::PRIVATE_FILE)?;
        self.0.replace(Some(passed));
        Ok(())
    }

    pub(super) fn take_from_an_earlier_finish(&self, worker_dir: &Path) {
        let result = std::fs::read(worker_dir.join(RESULT_FILE)).ok();
        self.0
            .replace(result.and_then(|json| serde_json::from_slice(&json).ok()));
    }

    pub(super) fn forget(&self, worker_dir: &Path) -> Result<()> {
        self.0.take();
        let result = worker_dir.join(RESULT_FILE);
        match std::fs::remove_file(&result) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).with_context(|| format!("removing {}", result.display()))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Judged {
    dir: PathBuf,
    digest: Digest,
}

impl Judged {
    pub(super) fn of(
        git: &Git,
        dir: &Path,
        check: &Command,
        pane: Option<&PaneCheck>,
    ) -> Result<Judged> {
        if !git.dirty(dir)?.is_empty() {
            bail!("{} has uncommitted changes", dir.display());
        }
        let tracked = git.run(dir, &["ls-files", "-z"])?;
        let tracked = tracked.split_terminator('\0').map(|file| dir.join(file));
        let state = serde_json::to_vec(&(
            dir.as_os_str().as_encoded_bytes(),
            git.rev(dir, "HEAD")?,
            stamps(tracked.collect())?,
            command_of(check, pane),
            ProcessEnv.var_os("PATH"),
        ))?;
        Ok(Judged {
            dir: dir.to_path_buf(),
            digest: sha256_bytes(&state),
        })
    }
}

type Words = Vec<String>;

fn command_of(check: &Command, pane: Option<&PaneCheck>) -> (Words, Vec<(String, Option<String>)>) {
    let own_folder = pane.map(PaneCheck::scratch_name);
    let word = |text: &std::ffi::OsStr| {
        let text = text.to_string_lossy();
        match &own_folder {
            Some(name) => text.replace(name.as_str(), "scratch"),
            None => text.into_owned(),
        }
    };
    let program = std::iter::once(check.get_program()).chain(check.get_args());
    let env = check
        .get_envs()
        .filter(|(key, _)| *key != EMPTY_FOR_EACH_COMMAND)
        .map(|(key, value)| (word(key), value.map(word)));
    (program.map(word).collect(), env.collect())
}

fn all_files(dir: &Path) -> Result<Digest> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_name() == ".git" {
                continue;
            }
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            }
            found.push(entry.path());
        }
    }
    stamps(found)
}

fn stamps(mut paths: Vec<PathBuf>) -> Result<Digest> {
    paths.sort_unstable();
    let mut all = Vec::new();
    for path in paths {
        let found = std::fs::symlink_metadata(&path)?;
        all.extend_from_slice(path.as_os_str().as_encoded_bytes());
        all.push(0);
        for field in stamp(&found)? {
            all.extend_from_slice(&field.to_le_bytes());
        }
    }
    Ok(sha256_bytes(&all))
}

#[cfg(unix)]
fn stamp(found: &std::fs::Metadata) -> Result<[i64; 7]> {
    use std::os::unix::fs::MetadataExt;

    if found.is_dir() {
        return Ok([found.mode().into(), 0, 0, 0, 0, 0, 0]);
    }
    Ok([
        found.mode().into(),
        found.ino() as i64,
        found.size() as i64,
        found.mtime(),
        found.mtime_nsec(),
        found.ctime(),
        found.ctime_nsec(),
    ])
}

#[cfg(not(unix))]
fn stamp(_found: &std::fs::Metadata) -> Result<[i64; 7]> {
    bail!("only unix gives the time of the last change of a file, so horch runs each check again")
}

#[cfg(test)]
mod tests;
