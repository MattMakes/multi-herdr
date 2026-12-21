use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::Ctx;
use crate::messaging::broker::{self, Request};
use crate::taskledger::git::Git;
use crate::taskledger::worktree_ops;

const NO_COPY: &str = "the check fails in the shared worktree, and horch cannot check a clean copy";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyOf {
    Head,
    OwnCommits,
}

pub(crate) struct Source<'a> {
    pub commit: String,
    pub picks: &'a [String],
}

pub(crate) struct Place<'a> {
    git: Git,
    root: &'a Path,
    dir: PathBuf,
}

impl<'a> Place<'a> {
    pub(crate) fn of(
        git: &Git,
        root: &'a Path,
        evidence_root: &Path,
        task_id: &str,
        worker_id: &str,
    ) -> Result<Place<'a>> {
        let evidence = evidence_root.canonicalize()?.join(task_id).join(worker_id);
        let real = evidence
            .canonicalize()
            .with_context(|| format!("resolving {}", evidence.display()))?;
        if real != evidence {
            bail!("{} goes through a symlink", evidence.display());
        }
        Ok(Place {
            git: git.clone().with_outside(&evidence)?,
            root,
            dir: evidence.join(format!("verify-snapshot-{task_id}")),
        })
    }

    pub(crate) fn make(&self, source: &Source<'_>) -> Result<Option<PathBuf>> {
        self.remove();
        let path = self.dir.to_string_lossy();
        let args = [
            "worktree",
            "add",
            "--quiet",
            "--detach",
            &path,
            &source.commit,
        ];
        self.git.run(self.root, &args)?;
        if !source.picks.is_empty() {
            let mut pick = vec!["cherry-pick", "--allow-empty"];
            pick.extend(source.picks.iter().map(String::as_str));
            if !self.git.try_run(&self.dir, &pick)?.ok {
                self.remove();
                return Ok(None);
            }
        }
        Ok(Some(self.dir.clone()))
    }

    pub(crate) fn remove(&self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        let path = self.dir.to_string_lossy();
        let _ = worktree_ops::remove_stale_entry(&self.git, self.root, &path);
    }
}

enum Maker<'a> {
    Here(Box<Place<'a>>),
    Broker(&'a Path),
}

impl<'a> Maker<'a> {
    fn of(cx: &'a Ctx<'_>) -> Result<Maker<'a>> {
        if let Some(socket) = &cx.tools.broker {
            return Ok(Maker::Broker(socket));
        }
        let ids = (&cx.task.task_id, &cx.worker.worker_id);
        let evidence_root = &cx.tools.evidence_root;
        let place = Place::of(&cx.tools.git, &cx.root, evidence_root, ids.0, ids.1)?;
        Ok(Maker::Here(Box::new(place)))
    }

    fn make(&self, of: CopyOf, source: &Source<'_>) -> Result<Option<PathBuf>> {
        let socket = match self {
            Maker::Here(place) => return place.make(source),
            Maker::Broker(socket) => socket,
        };
        let reply = broker::send(socket, &Request::CleanCopyNew { of })?;
        if reply.conflict {
            return Ok(None);
        }
        let path = reply.path.context("the broker reply has no path")?;
        Ok(Some(path.into()))
    }
}

impl Drop for Maker<'_> {
    fn drop(&mut self) {
        match self {
            Maker::Here(place) => place.remove(),
            Maker::Broker(socket) => {
                let _ = broker::send(socket, &Request::CleanCopyRemove {});
            }
        }
    }
}

pub(super) fn judge_copy<T>(
    cx: &Ctx<'_>,
    of: CopyOf,
    source: &Source<'_>,
    judge: impl FnOnce(&Path) -> Result<T>,
) -> Result<Option<T>> {
    let maker = Maker::of(cx).context(NO_COPY)?;
    let copy = maker.make(of, source).context(NO_COPY)?;
    copy.map(|dir| judge(&dir)).transpose()
}
