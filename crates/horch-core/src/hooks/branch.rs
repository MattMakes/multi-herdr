use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use horch_marketplace::git::{GitRunner, StrictCommand};

use super::command;
use super::text::quoted;
use super::Call;

const NO_FILE: &str = "000000";
const SYMLINK: &str = "120000";
const SUBMODULE: &str = "160000";

pub(super) struct Branch {
    git: PathBuf,
    worktree: PathBuf,
    run_branch: Option<String>,
    deadline: Instant,
}

impl Branch {
    pub(super) fn of_worktree(call: &Call<'_>, deadline: Instant) -> Option<Branch> {
        let task = call.session.task.as_ref()?;
        Some(Branch {
            git: call.host.git.clone(),
            worktree: task.worktree.clone()?,
            run_branch: task.run_branch.clone(),
            deadline,
        })
    }

    pub(super) fn fork_point(&self) -> Result<String> {
        let run_branch = self
            .run_branch
            .as_deref()
            .context("the run has no run branch")?;
        self.common_ancestor("HEAD", run_branch)
    }

    pub(super) fn common_ancestor(&self, one: &str, other: &str) -> Result<String> {
        self.text(&["merge-base", one, other])
    }

    pub(super) fn worktree(&self) -> &Path {
        &self.worktree
    }

    pub(super) fn committed_files(&self, names: &[&str]) -> Result<HashMap<PathBuf, FileState>> {
        let list = self.bytes(&["ls-tree", "-r", "-z", "--full-tree", "HEAD"])?;
        let list = String::from_utf8_lossy(&list);
        let mut files = HashMap::new();
        for entry in list.split_terminator('\0') {
            let (about, path) = entry
                .split_once('\t')
                .context("git ls-tree gave an entry with no file name")?;
            let path = Path::new(path);
            if !names.iter().any(|name| path.ends_with(name)) {
                continue;
            }
            let words: Vec<&str> = about.split(' ').collect();
            let [mode, _kind, blob] = words[..] else {
                bail!("git ls-tree gave the entry {entry:?}");
            };
            files.insert(path.to_path_buf(), FileState::new(mode, blob));
        }
        Ok(files)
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

    pub(super) fn line_changes(&self, from: &FileState, to: &FileState) -> Result<String> {
        let diff = self.bytes(&[
            "diff",
            "--unified=0",
            "--inter-hunk-context=0",
            "--diff-algorithm=myers",
            "--no-color",
            &from.blob,
            &to.blob,
        ])?;
        Ok(String::from_utf8_lossy(&diff).into_owned())
    }

    fn text(&self, args: &[&str]) -> Result<String> {
        let bytes = self.bytes(args)?;
        Ok(String::from_utf8_lossy(&bytes).trim_end().to_string())
    }

    fn bytes(&self, args: &[&str]) -> Result<Vec<u8>> {
        let name = args[0];
        ensure!(
            self.worktree.join(".git").exists(),
            "{} is not the top of a git worktree",
            quoted(&self.worktree)
        );
        let StrictCommand {
            mut command,
            args: strict_args,
            ..
        } = self.strict(args)?;
        command.args(strict_args);
        let ran =
            command::feed_with_its_env(command.into(), Vec::new(), self.deadline, usize::MAX)?;
        let status = ran
            .status
            .with_context(|| format!("git {name} reached the time limit"))?;
        ensure!(
            status.success(),
            "git {name} failed: {}",
            ran.errors.trim_end()
        );
        ensure!(ran.is_whole, "the output of git {name} is not complete");
        Ok(ran.output)
    }

    fn strict(&self, args: &[&str]) -> Result<StrictCommand> {
        let runner = GitRunner::new(&self.git);
        let worktree = self.worktree.clone();
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let args: Vec<&str> = owned.iter().map(String::as_str).collect();
            drop(send.send(runner.strict(&worktree, &args)));
        });
        let left = self.deadline.saturating_duration_since(Instant::now());
        let strict = receive
            .recv_timeout(left)
            .with_context(|| format!("git {} reached the time limit", args[0]))?;
        Ok(strict?)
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

    pub(super) fn has_content_of(&self, other: &FileState) -> bool {
        self.blob == other.blob
    }

    pub(super) fn is_regular(&self) -> bool {
        self.exists() && self.mode != SYMLINK && self.mode != SUBMODULE
    }
}
