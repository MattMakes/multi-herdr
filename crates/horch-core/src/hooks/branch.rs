use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use horch_marketplace::git::GitRunner;

use super::Call;

const NO_FILE: &str = "000000";
const SYMLINK: &str = "120000";
const SUBMODULE: &str = "160000";

pub(super) struct Branch {
    git: GitRunner,
    dir: PathBuf,
    run_branch: Option<String>,
}

impl Branch {
    pub(super) fn of(call: &Call<'_>) -> Branch {
        let task = call.session.task.as_ref();
        let worktree = task.and_then(|task| task.worktree.clone());
        Branch {
            git: GitRunner::new(&call.host.git),
            dir: worktree.unwrap_or_else(|| call.session.spec.workdir.clone()),
            run_branch: task.and_then(|task| task.run_branch.clone()),
        }
    }

    pub(super) fn fork_point(&self) -> Result<String> {
        let run_branch = self
            .run_branch
            .as_deref()
            .context("the run has no run branch")?;
        self.text(&["merge-base", "HEAD", run_branch])
    }

    pub(super) fn top(&self) -> Result<PathBuf> {
        self.text(&["rev-parse", "--show-toplevel"])
            .map(PathBuf::from)
    }

    pub(super) fn changes(&self, from: &str, to: &str) -> Result<Vec<Change>> {
        let raw = self.bytes(&[
            "diff-tree",
            "-r",
            "--raw",
            "-z",
            "--no-renames",
            "--no-abbrev",
            from,
            to,
        ])?;
        let raw = String::from_utf8_lossy(&raw);
        let mut fields = raw.split_terminator('\0');
        let mut changes = Vec::new();
        while let Some(entry) = fields.next() {
            let path = fields
                .next()
                .context("git diff-tree ended before a file name")?;
            changes.push(Change::parse(entry, path)?);
        }
        Ok(changes)
    }

    pub(super) fn content(&self, file: &FileState) -> Result<Vec<u8>> {
        self.bytes(&["cat-file", "blob", &file.blob])
    }

    fn text(&self, args: &[&str]) -> Result<String> {
        let bytes = self.bytes(args)?;
        Ok(String::from_utf8_lossy(&bytes).trim_end().to_string())
    }

    fn bytes(&self, args: &[&str]) -> Result<Vec<u8>> {
        let done = self.git.output(&self.dir, args)?;
        ensure!(
            done.status == 0,
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&done.stderr).trim_end()
        );
        Ok(done.stdout)
    }
}

pub(super) struct Change {
    pub(super) path: String,
    pub(super) before: FileState,
    pub(super) after: FileState,
}

impl Change {
    fn parse(entry: &str, path: &str) -> Result<Change> {
        let words: Vec<&str> = entry.trim_start_matches(':').split(' ').collect();
        let [mode_before, mode_after, blob_before, blob_after, _status] = words[..] else {
            bail!("git diff-tree gave the entry {entry:?}");
        };
        Ok(Change {
            path: path.to_string(),
            before: FileState::new(mode_before, blob_before),
            after: FileState::new(mode_after, blob_after),
        })
    }

    pub(super) fn folder_in(&self, top: &Path) -> PathBuf {
        let folder = top.join(&self.path);
        folder
            .ancestors()
            .skip(1)
            .find(|folder| folder.is_dir())
            .unwrap_or(top)
            .to_path_buf()
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct FileState {
    mode: String,
    blob: String,
}

impl FileState {
    fn new(mode: &str, blob: &str) -> FileState {
        FileState {
            mode: mode.to_string(),
            blob: blob.to_string(),
        }
    }

    pub(super) fn exists(&self) -> bool {
        self.mode != NO_FILE
    }

    pub(super) fn is_regular(&self) -> bool {
        self.exists() && self.mode != SYMLINK && self.mode != SUBMODULE
    }
}
